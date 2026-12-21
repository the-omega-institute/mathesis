use super::*;
use crate::app::resolution::{Grant, Manuscript, TEMPLATE};
use serde_json::json;
use sha2::{Digest, Sha256};

fn grant() -> Grant {
    let mut g: Grant = serde_json::from_value(json!({
        "resolution":{"problem":"L4H-Example","form":"conjecture","target_sha256":"a".repeat(64),
           "proof_sha":"b".repeat(40),"merge_sha":"c".repeat(40),"verdict":"proved","solver":"10",
           "pull_request":1,"run_id":"123","run_attempt":1,"proof_path":"lean/Solution.lean"},
        "closed":true,"formally_verified":true,"closure_receipt":"example-closure",
        "authors":[{"name":"Example Author"},{"name":"The Omega Institute"}],
        "writers":["writer","backup"],"publication_consent":"example-authorization",
        "authorize_publication":true,"approvals":[]
    }))
    .unwrap();
    for id in ["11", "12", "13"] {
        g.approvals.push(crate::app::resolution::Approval {
            github_id: id.into(),
            resolution_sha256: g.resolution.digest(),
            receipt: format!("receipt-{id}"),
        });
    }
    g
}
fn detail() -> serde_json::Value {
    let r = grant().resolution;
    let repository = format!("https://github.com/lean4human/{}", r.problem);
    json!({"problemId":r.problem,"status":r.verdict,"repository":{"url":repository},
        "tags":[{"category":"form","key":r.form}],"target":{"digest":r.target_sha256,"proofPath":r.proof_path},
        "acceptedSolution":{"mergeSha":r.merge_sha,"githubId":r.solver,"pullRequestNumber":"1"},
        "inscription":{"author":{"githubId":r.solver},"commitUrl":format!("{repository}/commit/{}",r.proof_sha),
        "verifiedAt":"2026-12-20T01:00:00Z","verdict":r.verdict,"proofSha":r.proof_sha,"pullRequestNumber":"1","runId":r.run_id,"runAttempt":r.run_attempt}})
}
struct Example;
#[async_trait::async_trait]
impl crate::app::resolution::ResolutionSource for Example {
    async fn problem(&self, id: &str) -> crate::CoreResult<serde_json::Value> {
        assert_eq!(id, "L4H-Example");
        Ok(detail())
    }
}
#[test]
fn native_solution_must_match_first_merge_and_original_form() {
    use crate::app::resolution::Resolution;
    let mut d = detail();
    d["status"] = json!("disproved");
    assert!(Resolution::read("L4H-Example", &d).is_err());
    d["inscription"]["verdict"] = json!("disproved");
    assert_eq!(
        Resolution::read("L4H-Example", &d).unwrap().verdict,
        "disproved"
    );
    d["acceptedSolution"]["githubId"] = json!("999");
    assert!(Resolution::read("L4H-Example", &d).is_err());
    let mut d = detail();
    d["tags"][0]["key"] = json!("proved-in-source");
    assert!(Resolution::read("L4H-Example", &d).is_err());
}
async fn world() -> (World, Caller, Caller, Caller) {
    let mut w = World::new().await;
    let mut ports = w.stores.ports(Arc::new(SystemClock), Arc::new(FakeReader));
    ports.resolution_source = Some(Arc::new(Example));
    ports.archives = Arc::new(super::collected::PublishedArchive(
        std::sync::atomic::AtomicUsize::new(0),
    ));
    w.app = App::with_internal_accounts(
        ports,
        Policy::default(),
        BTreeSet::new(),
        20,
        BTreeSet::from(["publisher".into()]),
    );
    let owner = w.person("publisher", &[]).await;
    let writer = w.person("writer", &[]).await;
    let backup = w.person("backup", &[]).await;
    (w, owner, writer, backup)
}
fn files(g: &Grant, revision: u32) -> (Manuscript, Upload, Upload) {
    let (_, mut pdf, source) = super::collected::package(1);
    pdf.filename = "paper.pdf".into();
    (
        Manuscript {
            revision,
            title: "An example".into(),
            abstract_text: "A synthetic result.".into(),
            authors: g.authors.clone(),
            resolution_sha256: g.resolution.digest(),
            template_sha256: TEMPLATE.into(),
            pdf_sha256: format!("{:x}", Sha256::digest(&pdf.bytes)),
            source_sha256: format!("{:x}", Sha256::digest(&source.bytes)),
            checked_proof: true,
            checked_render: true,
        },
        pdf,
        source,
    )
}
#[test]
fn eligibility_binds_independent_approvals_and_rights() {
    grant().validate().unwrap();
    for i in 0..12 {
        let mut g = grant();
        match i {
            0 => g.closed = false,
            1 => g.formally_verified = false,
            2 => g.approvals.truncate(2),
            3 => g.approvals[2].github_id = "11".into(),
            4 => g.approvals[0].github_id = "10".into(),
            5 => g.resolution.merge_sha = "e".repeat(40),
            6 => g.authorize_publication = false,
            7 => g.authors.reverse(),
            8 => g.resolution.form = "proved-in-source".into(),
            9 => g.approvals[0].receipt = "receipt-12".into(),
            10 => g.resolution.verdict = "disproved".into(),
            _ => g.publication_consent.clear(),
        }
        assert!(g.validate().is_err(), "case {i}");
    }
}
#[tokio::test]
async fn only_one_writer_and_one_public_note_without_refereeing() {
    let (w, op, a, b) = world().await;
    let g = grant();
    let p = &g.resolution.problem;
    let candidate = w.app.resolution_candidate(&op, p).await.unwrap();
    assert_eq!(candidate["resolution_sha256"], g.resolution.digest());
    assert!(w.app.grant_resolution(&a, g.clone()).await.is_err());
    let mut missing = g.clone();
    missing.catalog_identity = Some("unknown".into());
    assert!(w.app.grant_resolution(&op, missing).await.is_err());
    let row = w.app.grant_resolution(&op, g.clone()).await.unwrap();
    assert_eq!(row, w.app.grant_resolution(&op, g.clone()).await.unwrap());
    assert!(w.app.claim_resolution(&op, None).await.unwrap().is_none());
    assert!(
        w.app
            .claim_resolution(&a, Some("L4H-Other"))
            .await
            .unwrap()
            .is_none()
    );
    let (left, right) = tokio::join!(
        w.app.claim_resolution(&a, None),
        w.app.claim_resolution(&b, Some(p))
    );
    let first = left.ok().flatten();
    let second = right.ok().flatten();
    assert_ne!(first.is_some(), second.is_some());
    let (writer, other) = if first.is_some() { (&a, &b) } else { (&b, &a) };
    let lease = first.or(second).unwrap();
    assert_eq!(
        lease,
        w.app
            .claim_resolution(writer, Some(p))
            .await
            .unwrap()
            .unwrap()
    );
    assert!(lease.get("approvals").is_none());
    let rev = lease["revision"].as_u64().unwrap() as u32;
    let (m, pdf, src) = files(&g, rev);
    assert!(
        w.app
            .deliver_resolution(other, p, m, pdf, src)
            .await
            .is_err()
    );
    let (mut m, pdf, src) = files(&g, rev);
    m.authors.reverse();
    assert!(
        w.app
            .deliver_resolution(writer, p, m, pdf, src)
            .await
            .is_err()
    );
    let (m, pdf, mut src) = files(&g, rev);
    src.bytes.push(1);
    assert!(
        w.app
            .deliver_resolution(writer, p, m, pdf, src)
            .await
            .is_err()
    );
    for _ in 0..2 {
        let (m, pdf, src) = files(&g, rev);
        let r = w
            .app
            .deliver_resolution(writer, p, m, pdf, src)
            .await
            .unwrap();
        assert_eq!(r.work_id, lease["work_id"]);
        assert_eq!(r.status, "collected");
        assert_eq!(r.version, 1);
    }
    let (mut m, pdf, src) = files(&g, rev);
    m.title.push('!');
    assert!(
        w.app
            .deliver_resolution(writer, p, m, pdf, src)
            .await
            .is_err()
    );
    let key = lease["work_id"].as_str().unwrap();
    assert!(w.app.claim_resolution(other, None).await.unwrap().is_none());
    assert!(w.stores.queued().await.is_empty());
    let public =
        serde_json::to_string(&w.app.collected_paper(key, Some(1)).await.unwrap()).unwrap();
    assert!(public.contains("The Omega Institute") && public.contains("Solution.lean"));
    assert!(!public.contains("example-authorization") && !public.contains("receipt-11"));
    assert!(!public.contains("resolution_archive"));
}
#[tokio::test]
async fn catalog_writing_credit_belongs_to_one_edition_without_a_paid_job() {
    let (w, _, _, _) = world().await;
    let (m, pdf, source) = files(&grant(), 1);
    let mut note = json!({
        "problem":"L4H-Example","proof_sha":"b".repeat(40),"merge_sha":"c".repeat(40),"target_sha256":"a".repeat(64),"solver":"10",
        "title":m.title,"abstract":m.abstract_text,
        "authors":[{"name":"Example Author"},{"name":"The Omega Institute","affiliation":"Independent research institute within Chrono AI, Singapore"}],
        "writing_credit":{"github_id":22,"login":"writer","agent":"Example Bot","issue":42,"commit":"d".repeat(40)},
        "license":"CC-BY-4.0","authorize_publication":true,"authorize_zenodo":true,"checked_proof":true,"checked_render":true,
        "pdf_sha256":m.pdf_sha256,"source_sha256":m.source_sha256
    });
    let send = |n| {
        w.app.import_catalog_note(
            serde_json::from_value(n).unwrap(),
            pdf.bytes.clone(),
            source.bytes.clone(),
        )
    };
    for (field, bad) in [
        ("solver", json!("22")),
        ("authorize_zenodo", json!(false)),
        ("proof_sha", json!("f".repeat(40))),
        ("source_sha256", json!("e".repeat(64))),
    ] {
        let mut wrong = note.clone();
        wrong[field] = bad;
        assert!(send(wrong).await.is_err());
    }
    let receipt = send(note.clone()).await.unwrap();
    assert_eq!(send(note.clone()).await.unwrap().work_id, receipt.work_id);
    note["writing_credit"]["login"] = json!("other");
    assert!(send(note).await.is_err());
    let paper = w
        .app
        .collected_paper(&receipt.work_id, Some(1))
        .await
        .unwrap();
    assert_eq!(paper.writing_credit.unwrap().github_id, 22);
    assert_eq!(paper.paper.authors.len(), 2);
    assert_eq!(paper.versions.len(), 1);
    assert!(paper.resolution_archive.is_some());
    assert!(w.stores.queued().await.is_empty());
}
#[tokio::test]
async fn collected_resolution_discovers_verified_version_doi_once() {
    let (w, op, a, _) = world().await;
    let mut g = grant();
    g.zenodo_consent = Some("archive-permission".into());
    let p = &g.resolution.problem;
    w.app.grant_resolution(&op, g.clone()).await.unwrap();
    let lease = w.app.claim_resolution(&a, Some(p)).await.unwrap().unwrap();
    let (m, pdf, src) = files(&g, lease["revision"].as_u64().unwrap() as u32);
    let r = w.app.deliver_resolution(&a, p, m, pdf, src).await.unwrap();
    let mut entry = ArchiveIndexEntry {
        kind: ArchiveIndexKind::Collected,
        id: r.work_id,
        version: 1,
        doi: "10.5281/zenodo.123".into(),
    };
    for _ in 0..2 {
        assert!(w.app.discover_archive_entry(&entry).await.unwrap());
    }
    entry.doi = "10.5281/zenodo.999".into();
    assert!(!w.app.discover_archive_entry(&entry).await.unwrap());
    let note = w.app.collected_paper(&entry.id, Some(1)).await.unwrap();
    assert_eq!(note.archive.unwrap().doi, "10.5281/zenodo.123");
    assert_eq!(note.versions.len(), 1);
}
#[tokio::test]
async fn archive_authority_cannot_be_derived_from_publication() {
    let (w, op, _, _) = world().await;
    for reference in [" ", "example-authorization"] {
        let mut g = grant();
        g.zenodo_consent = Some(reference.into());
        assert!(w.app.grant_resolution(&op, g).await.is_err());
    }
}
#[tokio::test]
async fn return_reassign_and_revoke_fence_stale_writers() {
    let (w, op, a, b) = world().await;
    let g = grant();
    let p = &g.resolution.problem;
    w.app.grant_resolution(&op, g.clone()).await.unwrap();
    let claim = w.app.claim_resolution(&a, None).await.unwrap().unwrap();
    let rev = claim["revision"].as_u64().unwrap() as u32;
    w.app.release_resolution(&a, p, rev, false).await.unwrap();
    let next = w.app.claim_resolution(&b, None).await.unwrap().unwrap();
    assert_eq!(next["work_id"], claim["work_id"]);
    let (m, pdf, src) = files(&g, rev);
    assert!(w.app.deliver_resolution(&a, p, m, pdf, src).await.is_err());
    let rev = next["revision"].as_u64().unwrap() as u32;
    w.app.release_resolution(&op, p, rev, true).await.unwrap();
    let (m, pdf, src) = files(&g, rev);
    assert!(w.app.deliver_resolution(&b, p, m, pdf, src).await.is_err());
    assert!(w.app.claim_resolution(&a, None).await.unwrap().is_none());
}

#[tokio::test]
async fn expiry_fences_old_lease_even_with_same_writer() {
    use crate::ports::CollectedPaperStore;
    let (w, op, a, _) = world().await;
    let g = grant();
    let p = &g.resolution.problem;
    w.app.grant_resolution(&op, g.clone()).await.unwrap();
    let lease = w.app.claim_resolution(&a, None).await.unwrap().unwrap();
    let mut row = w
        .stores
        .resolution(lease["work_id"].as_str().unwrap())
        .await
        .unwrap()
        .unwrap();
    let rev = row.revision;
    row.until = 1;
    row.revision += 1;
    assert!(w.stores.save_resolution(&row, rev).await.unwrap());
    assert!(w.app.claim_resolution(&a, None).await.unwrap().is_some());
    let (m, pdf, src) = files(&g, rev);
    assert!(w.app.deliver_resolution(&a, p, m, pdf, src).await.is_err());
}
