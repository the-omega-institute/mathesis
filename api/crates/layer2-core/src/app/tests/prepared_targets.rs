use super::*;
use crate::{
    app::PreparedTargetsQuery,
    ports::{CollectedPaperStore, MaterialsStore},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(super) struct SourceReader;
const RAW_TEX: &[u8] = b"\\documentclass{article}\n\\begin{document}Text.\\end{document}";

impl PaperReader for SourceReader {
    fn read(&self, bytes: &[u8], filename: &str) -> Result<ReadPaper, String> {
        FakeReader.read(bytes, filename)
    }
    fn files(&self, bytes: &[u8], filename: &str) -> Result<BTreeMap<String, Vec<u8>>, String> {
        let upload = if bytes.starts_with(b"PK\x03\x04\x14\x00") {
            ("uploaded-note.tex", RAW_TEX)
        } else if filename.ends_with(".tex") {
            (filename, bytes)
        } else {
            ("main.tex", bytes)
        };
        Ok(BTreeMap::from([(upload.0.into(), upload.1.to_vec())]))
    }
}
pub(super) fn fixture() -> Value {
    serde_json::from_slice(include_bytes!(
        "../../../../../fixtures/prepared-paper-targets-index.json"
    ))
    .unwrap()
}
pub(super) fn encoded(value: &Value) -> Vec<u8> {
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

#[tokio::test]
async fn prepared_authors_accept_only_the_existing_unambiguous_spelling_rule() {
    let (w, _) = world().await;
    let mut feed = fixture();
    feed["targets"][0]["source"]["authors"] = json!(["Author, Original"]);
    assert_eq!(
        w.app
            .reconcile_prepared_targets_index(&encoded(&feed))
            .await
            .unwrap(),
        1
    );
    let id = feed["targets"][0]["identity"].as_str().unwrap();
    assert!(w.app.prepared_target(id).await.is_ok());
    assert_eq!(
        w.app
            .prepared_targets(PreparedTargetsQuery::default())
            .await
            .unwrap()
            .items
            .len(),
        1
    );
    // Initials, substring matching, different people and extra authors confer no binding.
    for names in [
        json!(["O. Author"]),
        json!(["Author"]),
        json!(["Other Author"]),
        json!(["Original Author", "Other Author"]),
    ] {
        feed["targets"][0]["source"]["authors"] = names;
        feed["generated_at"] = json!("2026-12-02T00:00:01Z");
        assert_eq!(
            w.app
                .reconcile_prepared_targets_index(&encoded(&feed))
                .await
                .unwrap(),
            0
        );
    }
}

#[tokio::test]
async fn prepared_sync_detects_metadata_changes_and_removals_without_starting_work() {
    use crate::app::{PreparedTargetFingerprint, PreparedTargetsSync};
    let (w, _) = world().await;
    let mut feed = fixture();
    w.app
        .reconcile_prepared_targets_index(&encoded(&feed))
        .await
        .unwrap();
    let queued = w.stores.queued().await;
    let first = w
        .app
        .prepared_targets_export(PreparedTargetsSync::default())
        .await
        .unwrap();
    assert_eq!(first.targets.len(), 1);
    let unchanged = w
        .app
        .prepared_targets_export(PreparedTargetsSync {
            known: first.entries.clone(),
        })
        .await
        .unwrap();
    assert!(unchanged.targets.is_empty() && unchanged.removed.is_empty());
    assert_eq!(first.snapshot_sha256, unchanged.snapshot_sha256);
    feed["generated_at"] = json!("2026-12-02T00:00:01Z");
    feed["targets"][0]["target"]["reading"]["en"]["motivation"] =
        json!("Corrected mathematical motivation.");
    w.app
        .reconcile_prepared_targets_index(&encoded(&feed))
        .await
        .unwrap();
    let changed = w
        .app
        .prepared_targets_export(PreparedTargetsSync {
            known: first.entries.clone(),
        })
        .await
        .unwrap();
    assert_eq!(changed.targets.len(), 1);
    assert_ne!(changed.snapshot_sha256, first.snapshot_sha256);
    feed["generated_at"] = json!("2026-12-02T00:00:02Z");
    feed["targets"] = json!([]);
    w.app
        .reconcile_prepared_targets_index(&encoded(&feed))
        .await
        .unwrap();
    let removed = w
        .app
        .prepared_targets_export(PreparedTargetsSync {
            known: changed.entries,
        })
        .await
        .unwrap();
    assert!(removed.entries.is_empty() && removed.targets.is_empty());
    assert_eq!(removed.removed, vec![first.entries[0].identity.clone()]);
    let duplicate = PreparedTargetFingerprint {
        identity: "duplicate".into(),
        sha256: "a".repeat(64),
    };
    assert!(
        w.app
            .prepared_targets_export(PreparedTargetsSync {
                known: vec![duplicate.clone(), duplicate]
            })
            .await
            .is_err()
    );
    assert_eq!(w.stores.queued().await, queued);
}

#[tokio::test]
async fn unified_catalog_keeps_solving_formalization_and_closed_history_distinct() {
    use crate::app::PreparedTargetsSync;
    let (w, publisher) = world().await;
    w.app
        .reconcile_prepared_targets_index(&encoded(&fixture()))
        .await
        .unwrap();
    let mut problem = json!({"schema":"mathesis.collected-problem.v1","producer":"publisher",
        "problem_id":"catalog-problem","version":1,"previous_version":null,"authorize_publication":true,
        "problem":{"name":"A source conjecture","statement":"For every positive integer n, P(n).",
            "posers":[{"name":"Original Poser"}],"source":{"kind":"url","locator":"https://example.org/problem"},
            "status":"open","status_evidence":[{"url":"https://example.org/problem","checked_on":"2026-11-11","observed":"The source poses this question."}],
            "source_license":"Restated in the curator's words","license":"CC-BY-4.0"}});
    w.app
        .collect_problem(&publisher, serde_json::from_value(problem.clone()).unwrap())
        .await
        .unwrap();
    let before = w.stores.queued().await;
    let first = w
        .app
        .proposition_catalog(PreparedTargetsSync::default())
        .await
        .unwrap();
    let value = serde_json::to_value(&first).unwrap();
    assert_eq!(first.entries.len(), 2);
    assert_eq!(value["propositions"][0]["task"], "formalize");
    assert_eq!(value["propositions"][1]["task"], "solve");
    assert!(first.entries[0].identity.starts_with("prepared:"));
    assert!(first.entries[1].identity.starts_with("research:"));
    let repeat = w
        .app
        .proposition_catalog(PreparedTargetsSync {
            known: first.entries.clone(),
        })
        .await
        .unwrap();
    assert!(repeat.propositions.is_empty() && repeat.removed.is_empty());
    assert_eq!(first.snapshot_sha256, repeat.snapshot_sha256);
    problem["version"] = json!(2);
    problem["previous_version"] = json!(1);
    problem["problem"]["status"] = json!("refuted");
    problem["problem"]["status_evidence"][0]["observed"] = json!(
        "A later source provides a counterexample; this dated reading is not a Mathesis verifier receipt."
    );
    w.app
        .collect_problem(&publisher, serde_json::from_value(problem).unwrap())
        .await
        .unwrap();
    let next = w
        .app
        .proposition_catalog(PreparedTargetsSync {
            known: first.entries,
        })
        .await
        .unwrap();
    assert_eq!(next.propositions.len(), 1);
    assert_eq!(
        serde_json::to_value(&next.propositions[0]).unwrap()["task"],
        "reference"
    );
    assert_eq!(next.propositions[0].source_version, Some(2));
    assert_eq!(w.stores.queued().await, before);
}

#[tokio::test]
async fn zipped_text_cannot_use_a_standalone_tex_alias() {
    use sha2::{Digest, Sha256};
    let (w, publisher) = world().await;
    let (mut delivery, pdf, _) = super::collected::package(2);
    // This ZIP contains one entry, uploaded-note.tex, with the RAW_TEX bytes.
    let hex = concat!(
        "504b0304140000000800000021006f0b1b1e2e0000003b0000001100000075706c6f616465642d6e6f74652e7465788b",
        "49c94f2ecd4dcd2b49ce492c2eae4e2c2ac94cce49ade58a494a4dcfccab86c9d686a45694e8c5a4e6a5208400504b01",
        "021403140000000800000021006f0b1b1e2e0000003b00000011000000000000000000000080010000000075706c6f61",
        "6465642d6e6f74652e746578504b050600000000010001003f0000005d0000000000",
    );
    let source = Upload {
        filename: "fixture.zip".into(),
        bytes: (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect(),
    };
    delivery.review.source_sha256 = format!("{:x}", Sha256::digest(&source.bytes));
    w.app
        .collect_pre_reviewed(&publisher, delivery, pdf, source)
        .await
        .unwrap();
    let saved = w.stores.get("a-note", Some(2)).await.unwrap().unwrap();
    let mut feed = fixture();
    feed["targets"][0]["version"] = json!(2);
    feed["targets"][0]["archive_sha256"] = json!(saved.source.sha256);
    feed["targets"][0]["source"]["sha256"] = json!(format!("{:x}", Sha256::digest(RAW_TEX)));
    feed["targets"][0]["source"]["bytes"] = json!(RAW_TEX.len());
    for (i, path, count) in [
        (1, "main.tex", 0),
        (2, "manuscript.tex", 0),
        (3, "uploaded-note.tex", 1),
    ] {
        set_fixture_member(&mut feed, 2, path, i);
        assert_eq!(
            w.app
                .reconcile_prepared_targets_index(&encoded(&feed))
                .await
                .unwrap(),
            count
        );
    }
    set_fixture_member(&mut feed, 2, "uploaded-note.tex", 4);
    feed["targets"][0]["source"]["sha256"] = json!(saved.source.sha256);
    assert_eq!(
        w.app
            .reconcile_prepared_targets_index(&encoded(&feed))
            .await
            .unwrap(),
        0
    );
}

fn set_fixture_member(feed: &mut Value, version: u64, name: &str, second: u32) {
    let source = &mut feed["targets"][0]["source"];
    let old_path = source["path"].as_str().unwrap();
    let original_url = source["url"].as_str().unwrap();
    let root = original_url.strip_suffix(old_path).unwrap();
    let path = format!("versions/v{version}/manuscript/{name}");
    source["url"] = json!(format!("{root}{path}"));
    source["path"] = json!(path);
    feed["generated_at"] = json!(format!("2026-12-02T00:00:{second:02}Z"));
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

fn template_json(feed: &Value, passed: bool) -> Value {
    let field = |name: &str| json!(format!("{name} text"));
    let open = feed["targets"][0]["target"]["kind"] == "open-question";
    let lean_check = if passed {
        json!({
            "state": "passed",
            "checker": "mathesis.target-elaboration.v1",
            "target_sha256": feed["targets"][0]["target"]["sha256"],
            "closed_prop_guard": true,
            "checked_at": "2026-12-01T00:00:00Z"
        })
    } else {
        json!({"state": "pending"})
    };
    json!({
        "schema": "mathesis.formalization-target-template.v1",
        "role": if open { "open_question" } else { "main_result" },
        "status": if open { "open" } else { "awaiting_formalization" },
        "fields": {
            "definitions": field("definitions"), "domains": field("domains"),
            "quantifiers": field("quantifiers"), "assumptions": field("assumptions"),
            "conclusions": field("conclusions"), "boundaries": field("boundaries"),
            "nonvacuity": field("nonvacuity"), "why_useful": field("why_useful"),
            "prerequisites": field("prerequisites")
        },
        "coverage": {
            "state": "new",
            "checked": ["paper_repository_targets"],
            "external": "not_checked"
        },
        "lean_check": lean_check
    })
}

#[test]
fn feed_size_bound_is_thirty_two_mebibytes() {
    assert_eq!(PREPARED_TARGETS_MAX_BYTES, 32 * 1024 * 1024);
    let mut bytes = encoded(&fixture());
    let compact = bytes.len();
    // JSON whitespace pads the valid feed past the previous 8 MiB cap.
    bytes.resize(9 * 1024 * 1024, b' ');
    assert!(bytes.len() > 8 * 1024 * 1024 && bytes.len() > compact);
    assert!(parse_prepared_targets_index(&bytes).is_ok());
    bytes.resize(PREPARED_TARGETS_MAX_BYTES, b' ');
    assert!(parse_prepared_targets_index(&bytes).is_ok());
    bytes.push(b' ');
    assert!(parse_prepared_targets_index(&bytes).is_err());
}

#[test]
fn entries_without_template_parse_and_roundtrip_unchanged() {
    let feed = fixture();
    assert!(feed["targets"][0].get("template").is_none());
    let parsed = parse_prepared_targets_index(&encoded(&feed)).unwrap();
    assert!(parsed.targets[0].template.is_none());
    assert_eq!(serde_json::to_value(&parsed).unwrap(), feed);
}

#[test]
fn optional_template_with_passed_or_pending_statement_check_roundtrips() {
    for passed in [true, false] {
        let mut feed = fixture();
        feed["targets"][0]["template"] = template_json(&feed, passed);
        let parsed = parse_prepared_targets_index(&encoded(&feed)).unwrap();
        assert!(parsed.targets[0].template.is_some());
        assert_eq!(serde_json::to_value(&parsed).unwrap(), feed);
    }
}

#[test]
fn coverage_comparisons_retain_pinned_sources_without_accepting_unbound_declarations() {
    let mut feed = fixture();
    feed["targets"][0]["template"] = template_json(&feed, true);
    let coverage = &mut feed["targets"][0]["template"]["coverage"];
    coverage["external"] = json!("checked");
    coverage["comparison"] = json!({"relation":"partial","query_receipt_sha256":"a".repeat(64),
        "review_sha256":"b".repeat(64),"checked_at":"2026-12-06T00:00:00Z",
        "sources":[{"name":"mathlib","repository":"fixture/library","revision":"c".repeat(40),
            "source_url":"https://github.com/fixture/library","license":"Apache-2.0"}],
        "declarations":[{"name":"Nat.add_zero","url":format!("https://github.com/fixture/library/blob/{}/Number.lean","c".repeat(40)),
            "source_sha256":"d".repeat(64)}],"limits":["Bounded source comparison, not a compiled coverage certificate."]});
    assert_eq!(
        serde_json::to_value(parse_prepared_targets_index(&encoded(&feed)).unwrap()).unwrap(),
        feed
    );
    for kind in ["pin", "hash", "missing_declaration", "unchecked"] {
        let mut wrong = feed.clone();
        let c = &mut wrong["targets"][0]["template"]["coverage"];
        match kind {
            "pin" => {
                c["comparison"]["declarations"][0]["url"] =
                    json!("https://github.com/fixture/library/blob/main/Number.lean")
            }
            "hash" => c["comparison"]["query_receipt_sha256"] = json!("unbound"),
            "missing_declaration" => c["comparison"]["declarations"] = json!([]),
            _ => c["external"] = json!("not_checked"),
        }
        assert!(
            parse_prepared_targets_index(&encoded(&wrong)).is_err(),
            "{kind}"
        );
    }
}

#[test]
fn invalid_template_fails_the_whole_index() {
    type Mutation = (&'static str, fn(&mut Value));
    let mutations: [Mutation; 9] = [
        ("status/kind mismatch", |t| t["status"] = json!("open")),
        ("role/kind mismatch", |t| t["role"] = json!("open_question")),
        ("sha mismatch", |t| {
            t["lean_check"]["target_sha256"] = json!("0".repeat(64))
        }),
        ("guard false", |t| {
            t["lean_check"]["closed_prop_guard"] = json!(false)
        }),
        ("checker", |t| t["lean_check"]["checker"] = json!("other")),
        ("unknown key", |t| t["proof"] = json!("x")),
        ("unknown nested key", |t| t["fields"]["score"] = json!("x")),
        ("duplicate coverage", |t| {
            t["coverage"]["checked"] =
                json!(["paper_repository_targets", "paper_repository_targets"])
        }),
        ("blank field", |t| t["fields"]["domains"] = json!("  ")),
    ];
    for (name, mutate) in mutations {
        let mut feed = fixture();
        let mut template = template_json(&feed, true);
        mutate(&mut template);
        feed["targets"][0]["template"] = template;
        assert!(
            parse_prepared_targets_index(&encoded(&feed)).is_err(),
            "{name}"
        );
    }
    let mut feed = fixture();
    let mut template = template_json(&feed, false);
    template["lean_check"]["checker"] = json!("x");
    feed["targets"][0]["template"] = template;
    assert!(parse_prepared_targets_index(&encoded(&feed)).is_err());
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
    let raw = w.app.ports.blobs.put(RAW_TEX, "text/plain").await.unwrap();
    let version = paper.versions.last_mut().unwrap();
    version.filename = "uploaded-note.tex".into();
    version.archive = raw;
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
    for (i, path, count) in [
        (2, "manuscript.tex", 1),
        (3, "another-name.tex", 0),
        (4, "main.tex", 1),
    ] {
        set_fixture_member(&mut feed, 1, path, i);
        assert_eq!(
            w.app
                .reconcile_prepared_targets_index(&encoded(&feed))
                .await
                .unwrap(),
            count
        );
    }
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
