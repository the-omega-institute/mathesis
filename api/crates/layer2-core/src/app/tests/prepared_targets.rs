use super::*;
use crate::{
    app::PreparedTargetsQuery,
    ports::{CollectedPaperStore, MaterialsStore},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

struct SourceReader;
impl PaperReader for SourceReader {
    fn read(&self, bytes: &[u8], filename: &str) -> Result<ReadPaper, String> {
        FakeReader.read(bytes, filename)
    }
    fn files(&self, bytes: &[u8], _: &str) -> Result<BTreeMap<String, Vec<u8>>, String> {
        Ok(BTreeMap::from([("main.tex".into(), bytes.to_vec())]))
    }
}
fn fixture() -> Value {
    serde_json::from_slice(include_bytes!(
        "../../../../../fixtures/prepared-paper-targets-index.json"
    ))
    .unwrap()
}
fn encoded(value: &Value) -> Vec<u8> {
    serde_json::to_vec(value).unwrap()
}
async fn world() -> (World, Caller) {
    let mut w = World::new().await;
    w.app = App::with_internal_accounts(
        w.stores
            .ports(Arc::new(SystemClock), Arc::new(SourceReader)),
        Policy::default(),
        BTreeSet::new(),
        20,
        BTreeSet::from(["publisher".into()]),
    );
    let publisher = w.person("publisher", &[]).await;
    let (delivery, pdf, source) = super::collected::package(1);
    w.app
        .collect_pre_reviewed(&publisher, delivery, pdf, source)
        .await
        .unwrap();
    (w, publisher)
}

#[tokio::test]
async fn prepared_source_member_version_and_credit_remain_independent_and_fail_closed() {
    let (w, publisher) = world().await;
    let feed = fixture();
    let identity = feed["targets"][0]["identity"].as_str().unwrap();
    let queued = w.stores.queued().await;
    let before = w.stores.get("a-note", Some(1)).await.unwrap();
    assert_eq!(
        w.app
            .reconcile_prepared_targets_index(&encoded(&feed))
            .await
            .unwrap(),
        1
    );
    let saved = w.stores.load_prepared_targets().await.unwrap();
    w.app
        .reconcile_prepared_targets_index(&encoded(&feed))
        .await
        .unwrap();
    assert_eq!(w.stores.load_prepared_targets().await.unwrap(), saved);
    let row = w.app.prepared_target(identity).await.unwrap();
    assert_eq!(row.status, PreparedTargetStatus::Prepared);
    assert_eq!(
        w.app
            .prepared_targets(PreparedTargetsQuery::default())
            .await
            .unwrap()
            .items
            .len(),
        1
    );
    assert_eq!(
        w.app
            .prepared_paper_source("a-note", Some(1))
            .await
            .unwrap()
            .title,
        "A note"
    );
    assert_eq!(w.stores.queued().await, queued);
    assert_eq!(w.stores.get("a-note", Some(1)).await.unwrap(), before);
    assert!(
        w.stores
            .load_paper_targets()
            .await
            .unwrap()
            .targets
            .is_empty()
    );
    assert!(
        w.app
            .reconcile_prepared_targets_index(b"broken")
            .await
            .is_err()
    );
    assert_eq!(w.stores.load_prepared_targets().await.unwrap(), saved);
    let mut changed = feed.clone();
    changed["targets"][0]["target"]["reading"]["en"]["motivation"] =
        json!("Different same-time material");
    assert!(
        w.app
            .reconcile_prepared_targets_index(&encoded(&changed))
            .await
            .is_err()
    );
    let (delivery, pdf, source) = super::collected::package(2);
    w.app
        .collect_pre_reviewed(&publisher, delivery, pdf, source)
        .await
        .unwrap();
    assert!(w.app.prepared_target(identity).await.is_err());
    assert!(
        w.app
            .prepared_paper_source("a-note", Some(1))
            .await
            .is_err()
    );
    assert!(
        w.app
            .prepared_targets(PreparedTargetsQuery::default())
            .await
            .unwrap()
            .items
            .is_empty()
    );
    assert_eq!(w.stores.load_prepared_targets().await.unwrap(), saved);
}

#[tokio::test]
async fn incorrect_members_archives_authors_and_version_do_not_enter_the_snapshot() {
    for kind in ["member", "archive", "bytes", "version", "authors"] {
        let (w, _) = world().await;
        let mut feed = fixture();
        match kind {
            "member" => feed["targets"][0]["source"]["sha256"] = json!("d".repeat(64)),
            "archive" => feed["targets"][0]["archive_sha256"] = json!("d".repeat(64)),
            "bytes" => feed["targets"][0]["source"]["bytes"] = json!(999),
            "version" => feed["targets"][0]["version"] = json!(2),
            _ => feed["targets"][0]["source"]["authors"] = json!(["Invented Author"]),
        }
        assert_eq!(
            w.app
                .reconcile_prepared_targets_index(&encoded(&feed))
                .await
                .unwrap(),
            0,
            "{kind}"
        );
    }
}

#[test]
fn strict_feed_refuses_proof_labels_bad_hashes_unknown_private_fields_duplicates_and_cycles() {
    for kind in [
        "ready",
        "hash",
        "private",
        "duplicate",
        "revision",
        "source_url",
        "cycle",
    ] {
        let mut feed = fixture();
        match kind {
            "ready" => feed["targets"][0]["status"] = json!("ready"),
            "hash" => feed["targets"][0]["target"]["sha256"] = json!("d".repeat(64)),
            "private" => feed["targets"][0]["raw_audit"] = json!({"private":"never public"}),
            "revision" => feed["targets"][0]["source"]["revision"] = json!("d".repeat(40)),
            "source_url" => {
                feed["targets"][0]["source"]["url"] = json!("https://foreign.test/private")
            }
            "duplicate" => {
                let duplicate = feed["targets"][0].clone();
                feed["targets"].as_array_mut().unwrap().push(duplicate);
            }
            _ => {
                use sha2::{Digest, Sha256};
                let id = feed["targets"][0]["identity"].clone();
                let sibling = "mathesis-papers/example/sibling";
                let mut row = feed["targets"][0].clone();
                row["identity"] = json!(sibling);
                row["target"]["id"] = json!("sibling");
                row["package"]["path"] = json!(format!(
                    "prepared-paper-targets/{:x}.json",
                    Sha256::digest(sibling.as_bytes())
                ));
                row["selection"]["dependencies"] =
                    json!([{"entry_id":"first","target_identity":id}]);
                feed["targets"][0]["selection"]["dependencies"] =
                    json!([{"entry_id":"second","target_identity":sibling}]);
                feed["targets"].as_array_mut().unwrap().push(row);
            }
        }
        assert!(
            parse_prepared_targets_index(&encoded(&feed)).is_err(),
            "{kind}"
        );
    }
}

#[tokio::test]
async fn prepared_search_filters_before_priority_pagination_and_stale_cursor_is_explicit() {
    use sha2::{Digest, Sha256};
    let (w, _) = world().await;
    let mut feed = fixture();
    let template = feed["targets"][0].clone();
    for (id, priority) in [("second", "next"), ("third", "deep")] {
        let mut row = template.clone();
        let identity = format!("mathesis-papers/example/{id}");
        row["identity"] = json!(identity);
        row["target"]["id"] = json!(id);
        row["selection"]["priority"] = json!(priority);
        row["package"]["path"] = json!(format!(
            "prepared-paper-targets/{:x}.json",
            Sha256::digest(identity.as_bytes())
        ));
        row["target"]["reading"]["en"]["motivation"] =
            json!(format!("Unique {id} mathematical use"));
        feed["targets"].as_array_mut().unwrap().push(row);
    }
    w.app
        .reconcile_prepared_targets_index(&encoded(&feed))
        .await
        .unwrap();
    let page = w
        .app
        .prepared_targets(PreparedTargetsQuery {
            limit: Some(1),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        page.items[0].selection.priority,
        PreparedTargetPriority::StartHere
    );
    let next = w
        .app
        .prepared_targets(PreparedTargetsQuery {
            limit: Some(1),
            before: page.next_before,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(next.items[0].target.id, "second");
    let matched = w
        .app
        .prepared_targets(PreparedTargetsQuery {
            q: Some("Unique THIRD".into()),
            limit: Some(1),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(matched.items[0].target.id, "third");
    assert!(matched.next_before.is_none());
    assert!(
        w.app
            .prepared_targets(PreparedTargetsQuery {
                before: Some("missing".into()),
                ..Default::default()
            })
            .await
            .is_err()
    );
    assert!(
        w.app
            .prepared_targets(PreparedTargetsQuery {
                q: Some("x".repeat(201)),
                ..Default::default()
            })
            .await
            .is_err()
    );
    let saved = w.stores.load_prepared_targets().await.unwrap();
    assert!(matches!(
        w.stores.replace_prepared_targets(&saved, 0).await,
        Err(CoreError::StaleRevision { .. }) | Err(CoreError::Invalid(_))
    ));
}

#[test]
#[ignore = "caller-selected actual Catalog source-first public projection; read-only, no models or Lean"]
fn emitted_catalog_preparations_roundtrip_with_original_public_packages() {
    use sha2::{Digest, Sha256};
    let path = std::path::PathBuf::from(
        std::env::var_os("WISHPOOL_TEST_PREPARED_TARGETS_INDEX").expect("actual emitted feed path"),
    );
    let bytes = std::fs::read(&path).unwrap();
    let feed = parse_prepared_targets_index(&bytes).unwrap();
    assert!(!feed.targets.is_empty());
    let original: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(serde_json::to_value(&feed).unwrap(), original);
    for row in feed.targets {
        let bytes = std::fs::read(path.parent().unwrap().join(&row.package.path)).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), row.package.sha256);
        let packet: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            packet["schema"],
            "mathesis.prepared-paper-target-package.v1"
        );
        assert_eq!(packet["identity"], row.identity);
        assert_eq!(packet["archive_sha256"], row.archive_sha256);
        assert_eq!(packet["target"], serde_json::to_value(&row.target).unwrap());
        let source = packet["source_utf8"].as_str().unwrap();
        assert_eq!(source.len() as u64, row.source.bytes);
        assert_eq!(
            format!("{:x}", Sha256::digest(source.as_bytes())),
            row.source.sha256
        );
    }
}

#[tokio::test]
async fn accepted_author_sources_require_live_consent_and_public_current_version_on_every_read() {
    let (w, _) = world().await;
    let author = w.person("author", &[]).await;
    let submitted = w.submit(&author, "t", false).await;
    let record_id = RecordId("WP-2026-0001".into());
    let mut paper = submitted.clone();
    paper.status = SubmissionStatus::Accepted {
        record: record_id.clone(),
    };
    paper.analysis_visibility = Visibility::Public;
    paper.revision += 1;
    crate::ports::SubmissionStore::replace(w.stores.as_ref(), &paper, submitted.revision)
        .await
        .unwrap();
    crate::ports::RecordStore::insert(
        w.stores.as_ref(),
        &Record {
            kind: paper.kind,
            id: record_id.clone(),
            publication: Some(Box::new(paper.clone())),
            submission: paper.id.clone(),
            title: paper.title.clone(),
            authors: paper.authors.clone(),
            basis: AdmissionBasis::EscapeWitness,
            accepted_by: author.person.clone(),
            accepted_at: chrono::Utc::now(),
        },
    )
    .await
    .unwrap();
    let mut feed = fixture();
    let v = paper.current_version().unwrap();
    feed["targets"][0]["work"] = json!(record_id.as_str());
    feed["targets"][0]["source"]["kind"] = json!("record");
    feed["targets"][0]["archive_sha256"] = json!(v.archive.sha256);
    feed["targets"][0]["source"]["sha256"] = json!(v.archive.sha256);
    feed["targets"][0]["source"]["bytes"] = json!(v.archive.bytes);
    feed["targets"][0]["source"]["authors"] = json!(
        paper
            .authors
            .iter()
            .map(|a| a.name.clone())
            .collect::<Vec<_>>()
    );
    let identity = feed["targets"][0]["identity"].as_str().unwrap().to_string();
    assert_eq!(
        w.app
            .reconcile_prepared_targets_index(&encoded(&feed))
            .await
            .unwrap(),
        0
    );
    let previous = paper.revision;
    paper.versions.last_mut().unwrap().archive_consent = Some(ArchiveConsent {
        marker: PUBLIC_ARCHIVE_CONSENT_VERSION.into(),
        version: 1,
        source_sha256: paper.current_version().unwrap().archive.sha256.clone(),
        at: chrono::Utc::now(),
    });
    paper.revision += 1;
    crate::ports::SubmissionStore::replace(w.stores.as_ref(), &paper, previous)
        .await
        .unwrap();
    feed["generated_at"] = json!("2026-12-02T00:00:01Z");
    assert_eq!(
        w.app
            .reconcile_prepared_targets_index(&encoded(&feed))
            .await
            .unwrap(),
        1
    );
    assert!(w.app.prepared_target(&identity).await.is_ok());
    let previous = paper.revision;
    paper.analysis_visibility = Visibility::Private;
    paper.revision += 1;
    crate::ports::SubmissionStore::replace(w.stores.as_ref(), &paper, previous)
        .await
        .unwrap();
    assert!(matches!(
        w.app.prepared_target(&identity).await,
        Err(CoreError::NotFound { .. })
    ));
    assert!(
        w.app
            .prepared_targets(PreparedTargetsQuery::default())
            .await
            .unwrap()
            .items
            .is_empty()
    );
    assert!(
        w.app
            .prepared_paper_source(record_id.as_str(), None)
            .await
            .is_err()
    );
    let previous = paper.revision;
    paper.analysis_visibility = Visibility::Public;
    paper.status = SubmissionStatus::Withdrawn;
    paper.revision += 1;
    crate::ports::SubmissionStore::replace(w.stores.as_ref(), &paper, previous)
        .await
        .unwrap();
    assert!(w.app.prepared_target(&identity).await.is_err());
    let previous = paper.revision;
    paper.status = SubmissionStatus::Accepted { record: record_id };
    paper.versions.last_mut().unwrap().number = 2;
    paper.revision += 1;
    crate::ports::SubmissionStore::replace(w.stores.as_ref(), &paper, previous)
        .await
        .unwrap();
    assert!(w.app.prepared_target(&identity).await.is_err());
}
