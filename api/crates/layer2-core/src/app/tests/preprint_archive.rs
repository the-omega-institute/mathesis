use super::*;
use crate::ports::{ArchiveRegistry, BlobStore, ExplorationStore};
use async_trait::async_trait;
use serde_json::json;

struct CheckedRegistry;
#[async_trait]
impl ArchiveRegistry for CheckedRegistry {
    async fn verify(&self, _: &str, _: &BlobRef, _: &BlobRef) -> CoreResult<ArchiveCitation> {
        panic!("preprints must not use the accepted archive verification path")
    }
    async fn verify_preprint(
        &self,
        e: &PreprintArchiveVerification,
    ) -> CoreResult<ArchiveCitation> {
        assert!(e.files.contains_key("release.json"));
        assert!(e.files.contains_key("mathesis-archive.json"));
        Ok(ArchiveCitation {
            doi: e.doi.clone(),
            concept_doi: Some(e.concept_doi.clone()),
        })
    }
}
async fn fixture() -> (
    World,
    Caller,
    ResearchProject,
    PreprintRelease,
    PreprintArchiveSelection,
) {
    let mut w = World::new().await;
    let mut ports = w.stores.ports(Arc::new(SystemClock), Arc::new(FakeReader));
    ports.archives = Arc::new(CheckedRegistry);
    w.app = App::new(ports, Policy::default(), BTreeSet::new());
    let owner = w.person("owner", &[]).await;
    let p = w
        .app
        .new_research_project(
            &owner,
            NewResearchProject {
                request_key: None,
                title: "A finite argument".into(),
                seed: "What is the finite sum?".into(),
            },
        )
        .await
        .unwrap();
    let p = w.app.add_project_resource(&owner,&p.id,NewProjectResource{revision:p.revision,id:None,title:"Complete manuscript".into(),kind:"manuscript".into(),text:"Theorem. The sum telescopes. Proof. Cancel the intermediate terms. The endpoints give the claim.".into(),url:None,rights:ResourceRights::Owned}).await.unwrap();
    let p = w
        .app
        .add_project_media(
            &owner,
            &p.id,
            NewProjectResource {
                revision: p.revision,
                id: None,
                title: "Selected data".into(),
                kind: "experiment".into(),
                text: "Exact selected data".into(),
                url: None,
                rights: ResourceRights::Permitted,
            },
            "data.txt".into(),
            b"selected bytes".to_vec(),
        )
        .await
        .unwrap();
    let p = w
        .app
        .add_project_resource(
            &owner,
            &p.id,
            NewProjectResource {
                revision: p.revision,
                id: None,
                title: "Private work".into(),
                kind: "note".into(),
                text: "PRIVATE DO NOT PUBLISH".into(),
                url: None,
                rights: ResourceRights::Owned,
            },
        )
        .await
        .unwrap();
    let r = publish(
        &w,
        &owner,
        &p,
        "public-edition-1",
        vec![
            format!("{}@1", p.resources[0].id),
            format!("{}@1", p.resources[1].id),
        ],
    )
    .await;
    let selection = PreprintArchiveSelection {
        manuscript_resources: vec![format!("{}@1", r.resources[0].id)],
    };
    (w, owner, p, r, selection)
}
async fn publish(
    w: &World,
    c: &Caller,
    p: &ResearchProject,
    key: &str,
    resources: Vec<String>,
) -> PreprintRelease {
    w.app
        .publish_preprint(
            c,
            AuthenticationMethod::CookieSession,
            &p.id,
            NewPreprintRelease {
                workspace_artifacts: vec![],
                revision: p.revision,
                request_key: key.into(),
                authors: vec!["First Author".into(), "Second Author".into()],
                abstract_text: "We give a finite telescoping argument.".into(),
                resource_versions: resources,
                research_rounds: vec![],
                rights_confirmed: true,
                license: "CC-BY-4.0".into(),
            },
        )
        .await
        .unwrap()
}
fn confirmation(p: &PreprintArchivePreview, key: &str) -> ConfirmPreprintArchive {
    ConfirmPreprintArchive {
        request_key: key.into(),
        selection: p.selection.clone(),
        release_sha256: p.package.release.sha256.clone(),
        package_sha256: p.package_sha256.clone(),
        marker: PREPRINT_ARCHIVE_CONSENT.into(),
        self_contained: true,
        rights_confirmed: true,
        license: p.package.manuscript.license.clone(),
    }
}
fn entry(
    r: &PreprintRelease,
    d: &PreprintArchiveInput,
    id: u32,
    concept: u32,
) -> PreprintArchiveIndexEntry {
    PreprintArchiveIndexEntry {
        kind: "preprint".into(),
        id: r.id.clone(),
        paper: r.paper.clone(),
        version: r.version,
        release_sha256: r.digest.clone(),
        package_sha256: d.consent.package_sha256.clone(),
        doi: format!("10.5281/zenodo.{id}"),
        concept_doi: format!("10.5281/zenodo.{concept}"),
    }
}
#[tokio::test]
async fn owner_cookie_exact_package_consent_retry_acl_and_frozen_release() {
    let (w, owner, p, r, selection) = fixture().await;
    let before = serde_json::to_vec(&r).unwrap();
    let source = r.source_markdown();
    assert!(w.app.preprint_archive(&r.id).await.unwrap().is_none());
    let outsider = w.person("outsider", &[]).await;
    assert!(matches!(
        w.app
            .prepare_preprint_archive(&outsider, &r.id, selection.clone())
            .await,
        Err(CoreError::NotFound { .. })
    ));
    let p = w
        .app
        .set_project_member(
            &owner,
            &p.id,
            p.revision,
            outsider.person.clone(),
            Some(ProjectRole::Editor),
        )
        .await
        .unwrap();
    let preview = w
        .app
        .prepare_preprint_archive(&owner, &r.id, selection.clone())
        .await
        .unwrap();
    assert_eq!(preview.authors, vec!["First Author", "Second Author"]);
    let serialized = serde_json::to_string(&preview).unwrap();
    assert!(!serialized.contains("PRIVATE"));
    assert_eq!(preview.package.media.len(), 1);
    assert_eq!(
        preview.package.manuscript.sha256,
        archive_sha256(source.as_bytes())
    );
    let input = confirmation(&preview, "archive-request-1");
    for (who, method) in [
        (&owner, AuthenticationMethod::Bearer),
        (&outsider, AuthenticationMethod::CookieSession),
    ] {
        assert!(
            w.app
                .confirm_preprint_archive(who, method, &r.id, input.clone())
                .await
                .is_err()
        );
    }
    for bad in 0..6 {
        let mut bad_input = input.clone();
        match bad {
            0 => bad_input.package_sha256 = "0".repeat(64),
            1 => bad_input.release_sha256 = "0".repeat(64),
            2 => bad_input.marker = "public-archive-2026-11-12".into(),
            3 => bad_input.self_contained = false,
            4 => bad_input.rights_confirmed = false,
            _ => bad_input.license = "CC0-1.0".into(),
        };
        assert!(
            w.app
                .confirm_preprint_archive(
                    &owner,
                    AuthenticationMethod::CookieSession,
                    &r.id,
                    bad_input
                )
                .await
                .is_err()
        );
    }
    let (a, b) = tokio::join!(
        w.app.confirm_preprint_archive(
            &owner,
            AuthenticationMethod::CookieSession,
            &r.id,
            input.clone()
        ),
        w.app.confirm_preprint_archive(
            &owner,
            AuthenticationMethod::CookieSession,
            &r.id,
            input.clone()
        )
    );
    let descriptor = a.unwrap();
    assert_eq!(descriptor, b.unwrap());
    assert!(descriptor.consent.time >= r.published_at);
    assert_eq!(
        descriptor.package.digest(),
        descriptor.consent.package_sha256
    );
    assert_eq!(
        w.app.preprint_archive(&r.id).await.unwrap(),
        Some(descriptor.clone())
    );
    let mut altered = input.clone();
    altered.rights_confirmed = false;
    assert!(
        w.app
            .confirm_preprint_archive(&owner, AuthenticationMethod::CookieSession, &r.id, altered)
            .await
            .is_err()
    );
    let second = publish(
        &w,
        &owner,
        &p,
        "public-edition-2",
        vec![format!("{}@1", r.resources[0].id)],
    )
    .await;
    let preview2 = w
        .app
        .prepare_preprint_archive(&owner, &second.id, selection)
        .await
        .unwrap();
    assert!(
        w.app
            .confirm_preprint_archive(
                &owner,
                AuthenticationMethod::CookieSession,
                &second.id,
                confirmation(&preview2, "archive-request-1")
            )
            .await
            .is_err()
    );
    assert_eq!(
        before,
        serde_json::to_vec(&w.app.preprint_release(&r.id).await.unwrap()).unwrap()
    );
    assert_eq!(
        source,
        w.app
            .preprint_release(&r.id)
            .await
            .unwrap()
            .source_markdown()
    );
    assert!(!source.contains("PRIVATE"));
    // A retry preserves the original intent even after current bytes become unavailable;
    // a fresh public projection fails closed and cannot be exported to the producer.
    struct CorruptBlobs;
    #[async_trait]
    impl BlobStore for CorruptBlobs {
        async fn put(&self, _: &[u8], _: &str) -> CoreResult<BlobRef> {
            unreachable!()
        }
        async fn get(&self, _: &str) -> CoreResult<Option<Vec<u8>>> {
            Ok(Some(b"changed".to_vec()))
        }
        async fn discard(&self, _: &str) -> CoreResult<()> {
            unreachable!()
        }
    }
    let mut ports = w.stores.ports(Arc::new(SystemClock), Arc::new(FakeReader));
    ports.blobs = Arc::new(CorruptBlobs);
    let corrupt_app = App::new(ports, Policy::default(), BTreeSet::new());
    assert_eq!(
        corrupt_app
            .confirm_preprint_archive(&owner, AuthenticationMethod::CookieSession, &r.id, input)
            .await
            .unwrap(),
        descriptor
    );
    assert!(corrupt_app.preprint_archive(&r.id).await.unwrap().is_none());
}
#[tokio::test]
async fn eligibility_rejects_notes_reference_only_stale_selection_changed_bytes_and_aggregate_limit()
 {
    let (w, owner, p, r, selection) = fixture().await;
    let empty = PreprintArchiveSelection {
        manuscript_resources: vec![],
    };
    assert!(
        w.app
            .prepare_preprint_archive(&owner, &r.id, empty)
            .await
            .is_err()
    );
    for pin in [
        format!("{}@1", p.resources[2].id),
        format!("{}@2", r.resources[0].id),
        format!("{}@1", r.resources[1].id),
    ] {
        assert!(
            w.app
                .prepare_preprint_archive(
                    &owner,
                    &r.id,
                    PreprintArchiveSelection {
                        manuscript_resources: vec![pin]
                    }
                )
                .await
                .is_err()
        );
    }
    for mutation in 0..5 {
        let mut altered = r.clone();
        altered.id = crate::ids::new_uuid();
        altered.version += mutation + 1;
        altered.request_key = format!("bad-release-{mutation}");
        match mutation {
            0 => altered.resources[1].rights = ResourceRights::ReferenceOnly,
            1 => altered.license = "MIT".into(),
            2 => {
                altered.resources[1].media.as_mut().unwrap().blob.bytes = PREPRINT_ARCHIVE_MAX_BYTES
            }
            3 => altered.resources[1].media.as_mut().unwrap().blob.sha256 = "0".repeat(64),
            _ => altered.resources[0].kind = "note".into(),
        };
        altered.digest = altered.content_digest();
        w.stores.insert_release(&altered).await.unwrap();
        assert!(
            w.app
                .prepare_preprint_archive(&owner, &altered.id, selection.clone())
                .await
                .is_err()
        );
    }
    let blob = &r.resources[1].media.as_ref().unwrap().blob;
    assert!(
        w.app
            .preprint_media(&r.id, &p.resources[2].id, 1)
            .await
            .is_err()
    );
    assert_eq!(
        BlobStore::get(w.stores.as_ref(), &blob.id)
            .await
            .unwrap()
            .unwrap(),
        b"selected bytes"
    );
}
#[tokio::test]
async fn independent_citation_join_is_set_once_and_paper_concept_is_atomic() {
    let (w, owner, p, r, selection) = fixture().await;
    let preview = w
        .app
        .prepare_preprint_archive(&owner, &r.id, selection.clone())
        .await
        .unwrap();
    let d = w
        .app
        .confirm_preprint_archive(
            &owner,
            AuthenticationMethod::CookieSession,
            &r.id,
            confirmation(&preview, "archive-first"),
        )
        .await
        .unwrap();
    let e = entry(&r, &d, 123, 122);
    for mutation in 0..4 {
        let mut bad = e.clone();
        match mutation {
            0 => bad.paper = crate::ids::new_uuid(),
            1 => bad.version += 1,
            2 => bad.release_sha256 = "0".repeat(64),
            _ => bad.package_sha256 = "0".repeat(64),
        };
        assert!(w.app.discover_preprint_archive(&bad).await.is_err());
    }
    let r2 = publish(
        &w,
        &owner,
        &p,
        "public-second",
        vec![format!("{}@1", r.resources[0].id)],
    )
    .await;
    assert!(
        !w.app
            .discover_preprint_archive(&entry(&r2, &d, 124, 122))
            .await
            .unwrap()
    );
    assert!(w.app.discover_preprint_archive(&e).await.unwrap());
    assert!(!w.app.discover_preprint_archive(&e).await.unwrap());
    let mut changed = e.clone();
    changed.doi = "10.5281/zenodo.125".into();
    assert!(w.app.discover_preprint_archive(&changed).await.is_err());
    let preview2 = w
        .app
        .prepare_preprint_archive(&owner, &r2.id, selection)
        .await
        .unwrap();
    let d2 = w
        .app
        .confirm_preprint_archive(
            &owner,
            AuthenticationMethod::CookieSession,
            &r2.id,
            confirmation(&preview2, "archive-second"),
        )
        .await
        .unwrap();
    assert!(
        w.app
            .discover_preprint_archive(&entry(&r2, &d2, 126, 121))
            .await
            .is_err()
    );
    assert!(
        w.app
            .discover_preprint_archive(&entry(&r2, &d2, 126, 122))
            .await
            .unwrap()
    );
    let frozen = w.app.preprint_release(&r.id).await.unwrap();
    assert_eq!(frozen.digest, r.digest);
    assert_eq!(frozen.content_digest(), r.digest);
    let attached = w.app.preprint_archive(&r.id).await.unwrap().unwrap();
    assert_eq!(attached.consent, d.consent);
    assert_eq!(attached.doi.as_deref(), Some("10.5281/zenodo.123"));
    assert!(
        w.app
            .discover_preprint_archive(&entry(&r, &d, 126, 122))
            .await
            .is_err()
    );
}
#[test]
fn exact_catalog_fixture_wire_manifest_package_and_archive_file_identities() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/preprint-archive-input.json")).unwrap();
    let input: PreprintArchiveInput = serde_json::from_value(fixture["input"].clone()).unwrap();
    assert_eq!(serde_json::to_value(&input).unwrap(), fixture["input"]);
    let mut unknown = fixture["input"].clone();
    unknown["private"] = json!(true);
    assert!(serde_json::from_value::<PreprintArchiveInput>(unknown).is_err());
    assert_eq!(input.package.digest(), input.consent.package_sha256);
    assert_eq!(
        archive_sha256(fixture["manuscript"].as_str().unwrap().as_bytes()),
        input.package.manuscript.sha256
    );
    let mut release = fixture["release"].clone();
    release["request_key"] = json!("fixture-key");
    release["request_digest"] = json!("fixture-digest");
    let r: PreprintRelease = serde_json::from_value(release).unwrap();
    assert_eq!(r.content_digest(), r.digest);
    let files = input
        .verification(&r, "10.5281/zenodo.123", "10.5281/zenodo.122")
        .unwrap();
    assert_eq!(files.files.len(), 4);
    assert_eq!(
        files.files["release.json"].sha256,
        archive_sha256(&preprint_archive_json(&r.manifest()))
    );
    assert_eq!(
        files.metadata["metadata"]["creators"],
        json!([{"name":"Wenlin Zhang"},{"name":"Haobo Ma"}])
    );
}
