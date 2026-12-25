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
    with_site(Example).await
}
async fn with_site(
    site: impl crate::app::resolution::ResolutionSource + 'static,
) -> (World, Caller, Caller, Caller) {
    let mut w = World::new().await;
    let mut ports = w.stores.ports(Arc::new(SystemClock), Arc::new(FakeReader));
    ports.resolution_source = Some(Arc::new(site));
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
fn catalog_receipt(joint: bool) -> serde_json::Value {
    let (m, _, _) = files(&grant(), 1);
    let mut receipt = json!({
        "problem":"L4H-Example","proof_sha":"b".repeat(40),"merge_sha":"c".repeat(40),"target_sha256":"a".repeat(64),"solver":"10",
        "title":m.title,"abstract":m.abstract_text,
        "authors":[{"name":"Example Author"}],
        "authorship":{
            "platform":"Lean4Human","project":"The Omega Institute","company":"ChronoAI Pte. Ltd.",
            "track":if joint {"joint"} else {"individual"},
            "contributions":["The first author formalized the cited argument in Lean, reviewed the proof, approved the final text and accepts responsibility for corrections to the formalization."],
            "corresponding_author":0,"authors_approved":true,
            "ai_use":"Example Bot checked the author's proof in Lean and helped prepare the TeX draft using the project's tools."
        },
        "writing_credit":{"github_id":22,"login":"writer","agent":"Example Bot","issue":42,"commit":"d".repeat(40)},
        "license":"CC-BY-4.0","authorize_publication":true,"authorize_zenodo":joint,"checked_proof":true,"checked_render":true,
        "pdf_sha256":m.pdf_sha256,"source_sha256":m.source_sha256
    });
    if joint {
        receipt["authors"].as_array_mut().unwrap().push(json!({
            "name":"The Omega Institute","affiliation":"A project of ChronoAI Pte. Ltd., Singapore"
        }));
        receipt["authorship"]["contributions"]
            .as_array_mut()
            .unwrap()
            .push(json!(
                "R. Lee developed the key lemma and answers for its proof."
            ));
        receipt["authorship"]["company_approval"] = json!("e".repeat(40));
    } else {
        receipt["authorship"]["archive_doi"] = json!("10.5281/zenodo.123");
    }
    receipt
}

const STAGING_PROBLEM: &str = "L4H-20990101-000001-ABCD-SyntheticAlpha";
const STAGING_TARGET: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const STAGING_WORK: &str =
    "lean4human-1ce49c2e1e9888ccbde878dd3d33f1fc36c8a4045dc1961fe72f00f57dca3d07";

fn staging_note(joint: bool) -> serde_json::Value {
    let mut note = catalog_receipt(joint);
    note["problem"] = json!(STAGING_PROBLEM);
    note["target_sha256"] = json!(STAGING_TARGET);
    note["staging"] =
        json!({"repository_id":"900001","paper_commit":"f".repeat(40),"tex_sha256":"7".repeat(64)});
    note
}

#[test]
fn staging_receipt_requires_a_canonical_identity_and_edition_permission() {
    use crate::app::resolution::CatalogNote;
    let key = |v| {
        serde_json::from_value::<CatalogNote>(v)
            .ok()
            .and_then(|n| n.work_id().ok())
    };
    let note = staging_note(true);
    assert_eq!(key(note.clone()).as_deref(), Some(STAGING_WORK));
    let mut missing = note.clone();
    missing.as_object_mut().unwrap().remove("staging");
    assert_ne!(key(missing).as_deref(), Some(STAGING_WORK));
    let mut long = note.clone();
    long["problem"] = json!(format!("L4H-20000229-235959-ABCD-{}", "x".repeat(75)));
    assert_eq!(long["problem"].as_str().unwrap().len(), 100);
    assert!(key(long).is_some());
    for (pointer, bad) in [
        ("/problem", json!("L4H-Example")),
        ("/problem", json!("L4H-00000101-000001-ABCD-Example")),
        ("/problem", json!("L4H-20990229-000001-ABCD-Example")),
        ("/problem", json!("L4H-20990101-240000-ABCD-Example")),
        ("/problem", json!("L4H-20990101-235960-ABCD-Example")),
        ("/problem", json!("L4H-20990101-000001-ABCDF-Example")),
        ("/problem", json!("L4H-20990101-000001-abcd-Example")),
        ("/problem", json!("L4H-20990101-000001-ABCD-12-34")),
        ("/problem", json!("L4H-20990101-000001-ABCD-A--B")),
        ("/problem", json!(format!("{STAGING_PROBLEM}/other"))),
        ("/problem", json!(format!("{STAGING_PROBLEM}?other"))),
        (
            "/problem",
            json!(format!("{STAGING_PROBLEM}{}", "a".repeat(100))),
        ),
        ("/target_sha256", json!("A".repeat(64))),
        ("/authorize_publication", json!(false)),
        ("/authorize_zenodo", json!(false)),
        ("/authorship/authors_approved", json!(false)),
        ("/staging", json!(null)),
        (
            "/staging",
            json!(["900001", "f".repeat(40), "7".repeat(64)]),
        ),
        ("/staging/repository_id", json!("0")),
        ("/staging/repository_id", json!("0900001")),
        ("/staging/repository_id", json!("900001x")),
        ("/staging/repository_id", json!(900001)),
        ("/staging/paper_commit", json!("F".repeat(40))),
        ("/staging/tex_sha256", json!("7".repeat(63))),
    ] {
        let mut n = note.clone();
        *n.pointer_mut(pointer).unwrap() = bad;
        assert!(key(n).is_none(), "{pointer}");
    }
    let mut n = note.clone();
    n["staging"]["origin"] = json!("https://invalid.example");
    assert!(key(n).is_none());
    for k in ["repository_id", "paper_commit", "tex_sha256"] {
        let mut n = note.clone();
        n["staging"].as_object_mut().unwrap().remove(k);
        assert!(key(n).is_none());
    }
    for (joint, field) in [(false, "archive_doi"), (true, "company_approval")] {
        let mut n = staging_note(joint);
        n["authorship"].as_object_mut().unwrap().remove(field);
        assert!(key(n).is_none(), "{field}");
    }
}

struct StagingSite(serde_json::Value);

fn staging_site() -> StagingSite {
    site_for(&staging_note(true), "open-question")
}

fn site_for(note: &serde_json::Value, form: &str) -> StagingSite {
    let mut d = detail();
    let problem = note["problem"].as_str().unwrap();
    let repo = format!("lean4human-staging/{problem}");
    let url = format!("https://github.com/{repo}");
    d["problemId"] = json!(problem);
    d["tags"][0]["key"] = json!(form);
    d["repository"] = json!({"id":note["staging"]["repository_id"],"url":url});
    d["target"] =
        json!({"digest":note["target_sha256"],"proofPath":"lean/proofs/proposition/Solution.lean"});
    d["inscription"]["commitUrl"] = json!(format!("{url}/commit/{}", "b".repeat(40)));
    let commit = "f".repeat(40);
    let path = format!("/api/v1/problems/{problem}/solution-paper/{commit}");
    StagingSite(json!({"detail":d, "paper":{
        "repository":repo,"commit":commit,"tag":format!("solution-paper-{commit}"),
        "targetDigest":note["target_sha256"],"texSha256":"7".repeat(64),
        "pdfSha256":note["pdf_sha256"],"sourceSha256":note["source_sha256"],
        "pdfUrl":format!("{path}/paper.pdf"), "sourceUrl":format!("{path}/source.zip")
    }}))
}

#[async_trait::async_trait]
impl crate::app::resolution::ResolutionSource for StagingSite {
    async fn problem(&self, _: &str) -> crate::CoreResult<serde_json::Value> {
        // A staging record cannot stand in for a same-named production record.
        Ok(self.0["detail"].clone())
    }
    async fn staging_edition(
        &self,
        _problem: &str,
    ) -> crate::CoreResult<(serde_json::Value, serde_json::Value)> {
        Ok((self.0["detail"].clone(), self.0["paper"].clone()))
    }
}
async fn import_staged(
    w: &World,
    note: serde_json::Value,
) -> crate::CoreResult<crate::app::CollectionReceipt> {
    let (_, pdf, source) = files(&grant(), 1);
    w.app
        .import_catalog_note(
            serde_json::from_value(note).unwrap(),
            pdf.bytes,
            source.bytes,
        )
        .await
}

#[tokio::test]
async fn staging_edition_follows_another_receipt_without_a_shared_grant() {
    let mut note = staging_note(true);
    note["problem"] = json!("L4H-20990102-000002-BCDE-SyntheticBeta");
    note["target_sha256"] = json!("2".repeat(64));
    note["staging"]["repository_id"] = json!("900002");
    let (w, _, _, _) = with_site(site_for(&note, "conjecture")).await;
    assert!(import_staged(&w, staging_note(true)).await.is_err());
    let r = import_staged(&w, note).await.unwrap();
    assert_eq!(
        r.work_id,
        "lean4human-27f5f9b35723948580aa023f2972feb0a2ea25515b5b7957850a1ae5d383a455"
    );
    assert!(!w.app.catalog_note_exists(STAGING_WORK).await.unwrap());
}

#[tokio::test]
async fn staging_edition_matches_first_solution_files_and_exact_public_origin() {
    for joint in [false, true] {
        let (w, op, _, _) = with_site(staging_site()).await;
        let note = staging_note(joint);
        let mut stripped = note.clone();
        stripped.as_object_mut().unwrap().remove("staging");
        assert!(import_staged(&w, stripped).await.is_err());
        assert!(
            w.app
                .resolution_candidate(&op, STAGING_PROBLEM)
                .await
                .is_err()
        );
        let mut g = grant();
        g.resolution.problem = STAGING_PROBLEM.to_owned();
        for a in &mut g.approvals {
            a.resolution_sha256 = g.resolution.digest();
        }
        g.validate().unwrap();
        assert!(w.app.grant_resolution(&op, g).await.is_err());
        let r = import_staged(&w, note.clone()).await.unwrap();
        assert_eq!(r.work_id, STAGING_WORK);
        assert_eq!(
            import_staged(&w, note.clone()).await.unwrap().work_id,
            STAGING_WORK
        );
        assert!(import_staged(&w, staging_note(!joint)).await.is_err());
        let saved = w
            .app
            .ports
            .collected
            .get(STAGING_WORK, Some(1))
            .await
            .unwrap()
            .unwrap();
        assert!(saved.delivery.review.record.get("zenodo_consent").is_none());
        let public = w.app.collected_paper(STAGING_WORK, Some(1)).await.unwrap();
        assert_eq!(public.versions.len(), 1);
        let list = w
            .app
            .collected_papers(Default::default(), None, None)
            .await
            .unwrap();
        assert_eq!(list.items.len(), 1);
        for entry in [&public, &list.items[0]] {
            let item = serde_json::to_value(entry).unwrap();
            assert_eq!(item["staging"], note["staging"]);
            assert_eq!(item["authorship"], note["authorship"]);
            assert_eq!(
                item["problems"][0]["source"]["locator"],
                format!(
                    "https://just-for-staging.lean4human.org/api/v1/problems/{STAGING_PROBLEM}"
                )
            );
            assert_eq!(
                item["lean"]["url"],
                format!(
                    "https://github.com/lean4human-staging/{STAGING_PROBLEM}/blob/{}/lean/proofs/proposition/Solution.lean",
                    "b".repeat(40)
                )
            );
            if joint {
                assert_eq!(
                    item["resolution_archive"]["marker"],
                    "lean4human-staging-zenodo-v1"
                );
                assert!(item.get("archive").is_none());
            } else {
                assert_eq!(item["archive"]["doi"], note["authorship"]["archive_doi"]);
                assert!(item.get("resolution_archive").is_none());
            }
        }
        assert!(w.stores.queued().await.is_empty());
    }
}

#[tokio::test]
async fn staging_edition_rejects_drift_and_missing_evidence_before_storage() {
    let note = staging_note(true);
    let (w, _, _, _) = world().await;
    assert!(import_staged(&w, note.clone()).await.is_err());
    for (field, bad) in [
        ("/detail/problemId", json!("L4H-Other")),
        ("/detail/repository/id", json!(900001)),
        ("/detail/repository/id", json!("900002")),
        ("/detail/tags/0/key", json!("theorem")),
        (
            "/detail/repository/url",
            json!(format!("https://github.com/lean4human/{STAGING_PROBLEM}")),
        ),
        ("/detail/target/digest", json!("0".repeat(64))),
        ("/detail/target/proofPath", json!("other.lean")),
        ("/detail/acceptedSolution/githubId", json!("22")),
        ("/detail/acceptedSolution/mergeSha", json!("f".repeat(40))),
        ("/detail/inscription/proofSha", json!("f".repeat(40))),
        ("/detail/inscription/runAttempt", json!(0)),
        (
            "/paper/repository",
            json!(format!("lean4human/{STAGING_PROBLEM}")),
        ),
        ("/paper/commit", json!("c".repeat(40))),
        ("/paper/tag", json!("solution-paper-latest")),
        ("/paper/targetDigest", json!("0".repeat(64))),
        ("/paper/texSha256", json!("0".repeat(64))),
        ("/paper/pdfSha256", json!("0".repeat(64))),
        ("/paper/sourceSha256", json!("0".repeat(64))),
        ("/paper/pdfUrl", json!("https://invalid.example/paper.pdf")),
        ("/paper/sourceUrl", json!(null)),
    ] {
        let mut site = staging_site();
        *site.0.pointer_mut(field).unwrap() = bad;
        let (w, _, _, _) = with_site(site).await;
        assert!(import_staged(&w, note.clone()).await.is_err(), "{field}");
        assert!(!w.app.catalog_note_exists(STAGING_WORK).await.unwrap());
    }
    for (field, bad) in [
        ("/target_sha256", json!("2".repeat(64))),
        ("/staging/repository_id", json!("900002")),
        ("/staging/paper_commit", json!("a".repeat(40))),
        ("/staging/tex_sha256", json!("8".repeat(64))),
    ] {
        let (w, _, _, _) = with_site(staging_site()).await;
        let mut changed = note.clone();
        *changed.pointer_mut(field).unwrap() = bad;
        assert!(import_staged(&w, changed).await.is_err(), "{field}");
        assert!(!w.app.catalog_note_exists(STAGING_WORK).await.unwrap());
    }
    for doi in [json!("10.5281/zenodo.51"), json!(true)] {
        let mut site = staging_site();
        site.0["paper"]["doi"] = doi;
        let (w, _, _, _) = with_site(site).await;
        assert!(import_staged(&w, note.clone()).await.is_err());
    }
}

#[tokio::test]
async fn catalog_individual_verifies_the_publication_without_delegating_an_archive() {
    let (w, _, _, _) = world().await;
    let (_, pdf, source) = files(&grant(), 1);
    let note = catalog_receipt(false);
    let send = |n| {
        w.app.import_catalog_note(
            serde_json::from_value(n).unwrap(),
            pdf.bytes.clone(),
            source.bytes.clone(),
        )
    };
    let mut wrong = note.clone();
    wrong["authorship"]["archive_doi"] = json!("10.5281/zenodo.999");
    assert!(send(wrong).await.is_err());
    let receipt = send(note.clone()).await.unwrap();
    assert_eq!(send(note.clone()).await.unwrap().work_id, receipt.work_id);
    let detail = w
        .app
        .collected_paper(&receipt.work_id, Some(1))
        .await
        .unwrap();
    let list = w
        .app
        .collected_papers(Default::default(), None, None)
        .await
        .unwrap();
    for paper in [&detail, &list.items[0]] {
        let public = serde_json::to_value(paper).unwrap();
        assert_eq!(public["authors"], note["authors"]);
        assert_eq!(public["authorship"], note["authorship"]);
        assert_eq!(public["archive"]["doi"], note["authorship"]["archive_doi"]);
        assert!(public.get("staging").is_none());
        assert!(public.get("resolution_archive").is_none());
        assert!(public.get("authorize_zenodo").is_none());
        assert!(public.get("review").is_none());
    }
    assert!(send(catalog_receipt(true)).await.is_err());
    assert!(w.stores.queued().await.is_empty());
}

#[test]
fn catalog_receipt_requires_an_explicit_track_and_its_exact_grant() {
    let valid = |row| {
        serde_json::from_value::<crate::app::resolution::CatalogNote>(row)
            .is_ok_and(|note| note.work_id().is_ok())
    };
    for joint in [false, true] {
        let mut row = catalog_receipt(joint);
        row["authorship"]["ai_use"] = json!("é".repeat(500));
        row["authorship"]["contributions"][0] = json!("é".repeat(250));
        assert!(valid(row.clone()));
        for (path, value) in [
            ("/authorship/track", json!("unknown")),
            ("/authorship/platform", json!("another platform")),
            ("/authorship/project", json!("another project")),
            ("/authorship/company", json!("another company")),
            ("/authorship/contributions", json!([])),
            ("/authorship/contributions/0", json!(" ")),
            ("/authorship/contributions/0", json!("é".repeat(251))),
            ("/authorship/ai_use", json!("é".repeat(501))),
            ("/authorship/ai_use", json!(" ")),
            ("/authorship/authors_approved", json!(false)),
            ("/authorship/corresponding_author", json!(1)),
            ("/authors/0/name", json!(" the omega institute ")),
            ("/authors/0/name", json!("ChronoAI Pte. Ltd.")),
            ("/authors/0/name", json!("Lean4Human")),
            ("/authorize_publication", json!(false)),
            ("/authorize_zenodo", json!(!joint)),
        ] {
            let mut bad = row.clone();
            *bad.pointer_mut(path).unwrap() = value;
            assert!(!valid(bad), "{joint} {path}");
        }
        for key in ["version", "company_approval", "previous_version"] {
            let mut bad = row.clone();
            bad[key] = json!(2);
            assert!(!valid(bad));
        }
        let mut bad = row.clone();
        bad["authorship"]["extra"] = json!("untrusted");
        assert!(!valid(bad));
        let mut bad = row.clone();
        bad["authors"][0]["person"] = json!("operator");
        assert!(!valid(bad));
        let mut bad = row.clone();
        bad.as_object_mut().unwrap().remove("authorship");
        assert!(!valid(bad));
        let (required, forbidden) = if joint {
            ("company_approval", "archive_doi")
        } else {
            ("archive_doi", "company_approval")
        };
        let mut bad = row.clone();
        bad["authorship"].as_object_mut().unwrap().remove(required);
        assert!(!valid(bad));
        for value in [
            json!(null),
            json!("10.5281/zenodo.123"),
            json!("e".repeat(40)),
        ] {
            let mut bad = row.clone();
            bad["authorship"][forbidden] = value;
            assert!(!valid(bad));
        }
        for value in [
            json!("A".repeat(40)),
            json!("abc"),
            json!("10.5281/zenodo.0"),
        ] {
            let mut bad = row.clone();
            bad["authorship"][required] = value;
            assert!(!valid(bad));
        }
    }
    for (key, value) in [
        ("name", "Someone else"),
        ("affiliation", "Different organization"),
        ("orcid", "0000-0002-1825-0097"),
    ] {
        let mut bad = catalog_receipt(true);
        bad["authors"][1][key] = json!(value);
        assert!(!valid(bad));
    }
}

#[tokio::test]
async fn catalog_frozen_first_edition_keeps_its_original_byline_and_citation() {
    use crate::app::resolution::CATALOG;
    let (w, _, _, _) = world().await;
    let (mut original, pdf, source) = super::collected::package(1);
    original.producer = "lean4human-paper".into();
    original.work_id = format!("lean4human-{:x}", Sha256::digest(b"L4H-Example"));
    let mut authors = catalog_receipt(true)["authors"].clone();
    authors[1]["affiliation"] = json!("Independent research institute within Chrono AI, Singapore");
    original.paper.authors = serde_json::from_value(authors.clone()).unwrap();
    original.review.verdict = "INTERNAL_EDITORIAL".into();
    original.review.record = json!({"writing_credit":catalog_receipt(true)["writing_credit"],
        "checked_proof":true, "checked_render":true,"zenodo_consent":"original-private-reference"});
    // Seed the storage boundary with a previously frozen edition.
    let saved = w
        .app
        .store_edition(&PersonId::from(CATALOG), original, pdf, source)
        .await
        .unwrap();
    let entry = ArchiveIndexEntry {
        kind: ArchiveIndexKind::Collected,
        id: saved.work_id.clone(),
        version: 1,
        doi: "10.5281/zenodo.123".into(),
    };
    assert!(w.app.discover_archive_entry(&entry).await.unwrap());
    let read = || w.app.collected_paper(&saved.work_id, Some(1));
    let before = serde_json::to_value(read().await.unwrap()).unwrap();
    assert_eq!(before["authors"], authors);
    assert_eq!(before["archive"]["doi"], entry.doi);
    assert_eq!(before["writing_credit"]["login"], "writer");
    assert!(before.get("authorship").is_none());
    assert!(!before.to_string().contains("original-private-reference"));
    for joint in [false, true] {
        let (_, pdf, src) = files(&grant(), 1);
        let input = serde_json::from_value(catalog_receipt(joint)).unwrap();
        assert!(
            w.app
                .import_catalog_note(input, pdf.bytes, src.bytes)
                .await
                .is_err()
        );
    }
    assert_eq!(before, serde_json::to_value(read().await.unwrap()).unwrap());
}

#[tokio::test]
async fn catalog_writing_credit_belongs_to_one_edition_without_a_paid_job() {
    let (w, _, _, _) = world().await;
    let (_, pdf, source) = files(&grant(), 1);
    let mut note = catalog_receipt(true);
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
    assert!(send(note.clone()).await.is_err());
    let mut changed = catalog_receipt(true);
    changed["authorship"]["company_approval"] = json!("f".repeat(40));
    assert!(send(changed).await.is_err());
    let paper = w
        .app
        .collected_paper(&receipt.work_id, Some(1))
        .await
        .unwrap();
    let public = serde_json::to_value(&paper).unwrap();
    assert_eq!(public["authorship"], note["authorship"]);
    assert_eq!(
        public["resolution_archive"]["marker"],
        "lean4human-zenodo-v1"
    );
    assert!(public.get("archive").is_none());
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
