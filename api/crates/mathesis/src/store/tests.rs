//! MongoDB integration tests. They run when `WISHPOOL_TEST_MONGODB_URI` names
//! a disposable server and are skipped otherwise; CI provides a MongoDB
//! service. Each test uses its own database and drops it afterwards.

use std::{collections::BTreeSet, sync::Arc};

use chrono::Utc;
use mathesis_core::{
    CoreError,
    app::{App, ResearchProblemStatus, Upload},
    ids::{ClaimId, PersonId, RecordId, SubmissionId},
    model::*,
    policy::Policy,
    ports::*,
};

use super::*;
use crate::{
    auth::{AuthStore, LoginAttempt, SessionRecord},
    latex::LatexReader,
    review::JobLease,
};

struct TestDb {
    store: MongoStore,
    client: Client,
    name: String,
}

impl TestDb {
    async fn open() -> Option<Self> {
        let Ok(uri) = std::env::var("WISHPOOL_TEST_MONGODB_URI") else {
            eprintln!("WISHPOOL_TEST_MONGODB_URI not set; skipping MongoDB test");
            return None;
        };
        let name = format!("wishpool_test_{}", uuid_like());
        let store = MongoStore::connect(&uri, &name)
            .await
            .expect("connect to test MongoDB");
        let client = Client::with_uri_str(&uri).await.unwrap();
        Some(Self {
            store,
            client,
            name,
        })
    }

    async fn drop(self) {
        self.client.database(&self.name).drop().await.unwrap();
    }
}

fn uuid_like() -> String {
    crate::auth::random_token()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(16)
        .collect()
}

#[tokio::test]
async fn resolution_lease_survives_reopen_and_excludes_competing_claims() {
    use mathesis_core::app::resolution::Task;
    let Some(db) = TestDb::open().await else {
        return;
    };
    let mut row:Task=serde_json::from_value(serde_json::json!({
       "_id":"sample","revision":1,"owner":"publisher","until":0,"active":true,
       "grant":{"resolution":{"problem":"L4H-A","form":"conjecture","target_sha256":"a".repeat(64),
       "proof_sha":"b".repeat(40),"merge_sha":"c".repeat(40),"verdict":"proved","solver":"10",
       "pull_request":1,"run_id":"123","run_attempt":1,"proof_path":"Solution.lean"},
       "closed":true,"formally_verified":true,"closure_receipt":"demo","approvals":[],
       "writers":["writer","other"],"authors":[],"publication_consent":"demo","authorize_publication":true}
    })).unwrap();
    assert!(db.store.save_resolution(&row, 0).await.unwrap());
    assert!(!db.store.save_resolution(&row, 0).await.unwrap());
    let who = PersonId::from("writer");
    assert!(
        db.store
            .resolution_candidate(&who, 1, false)
            .await
            .unwrap()
            .is_some()
    );
    row.writer = Some(who);
    row.until = 200;
    row.revision = 2;
    let mut other = row.clone();
    other.writer = Some(PersonId::from("other"));
    let (a, b) = tokio::join!(
        db.store.save_resolution(&row, 1),
        db.store.save_resolution(&other, 1)
    );
    assert_ne!(a.unwrap(), b.unwrap());
    let reopened = MongoStore::connect(
        &std::env::var("WISHPOOL_TEST_MONGODB_URI").unwrap(),
        &db.name,
    )
    .await
    .unwrap();
    let saved = reopened.resolution("sample").await.unwrap().unwrap();
    let writer = saved.writer.unwrap();
    assert!(
        reopened
            .resolution_candidate(&writer, 199, true)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        reopened
            .resolution_candidate(&writer, 199, false)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        reopened
            .resolution_candidate(&writer, 200, false)
            .await
            .unwrap()
            .is_some()
    );
    db.drop().await;
}

#[tokio::test]
async fn knowledge_snapshots_survive_restart_and_preserve_large_index_and_artifacts() {
    use mathesis_review::knowledge::{
        DeclarationIdentity, PublicationIdentity, PublishedDeclaration, index::SourceIndex, sha256,
    };
    let Some(db) = TestDb::open().await else {
        return;
    };
    let publication = PublicationIdentity {
        bundle_digest: sha256(b"publication"),
        source_commit: "a".repeat(40),
        source_tree: "b".repeat(40),
    };
    let source = "x".repeat(1_800_000);
    let catalog = (0..10)
        .map(|i| PublishedDeclaration {
            identity: DeclarationIdentity {
                snapshot: publication.bundle_digest.clone(),
                module_path: format!("M{i}.lean"),
                name_key: "x".into(),
                statement_id: sha256(format!("decl{i}").as_bytes()),
                type_sha256: sha256(b"type"),
            },
            name: "x".into(),
            kind: "theorem".into(),
            frozen_node_id: sha256(format!("node{i}").as_bytes()),
            freeze_status: "frozen".into(),
            source_sha256: sha256(source.as_bytes()),
            axioms: vec![],
            module_imports: vec![],
            prerequisite_frozen_node_ids: vec![],
        })
        .collect();
    let index = SourceIndex::build(publication.clone(), catalog, |_| {
        Ok(source.as_bytes().to_vec())
    })
    .unwrap();
    let blob = db.store.put_knowledge_index(&index).await.unwrap();
    assert!(blob.bytes > 16 * 1024 * 1024);
    let artifact = db
        .store
        .put(b"original artifact", "application/json")
        .await
        .unwrap();
    let snapshot = super::knowledge::KnowledgeSnapshot {
        id: index.revision.clone(),
        publication,
        index: blob,
        artifacts: std::collections::BTreeMap::from([("original.json".into(), artifact.clone())]),
        candidate_modules: 10,
        indexed_modules: 10,
        omitted_modules: 0,
        admitted_at: Utc::now(),
        admission: serde_json::json!({"test_only":true}),
    };
    db.store.insert_knowledge_snapshot(&snapshot).await.unwrap();
    let reopened = MongoStore::connect(
        &std::env::var("WISHPOOL_TEST_MONGODB_URI").unwrap(),
        &db.name,
    )
    .await
    .unwrap();
    let loaded = reopened
        .load_knowledge_index(&index.revision)
        .await
        .unwrap();
    assert_eq!(loaded.revision, index.revision);
    assert_eq!(loaded.modules[9].source, source);
    assert_eq!(
        reopened.read_checked_blob(&artifact, 100).await.unwrap(),
        b"original artifact"
    );
    assert!(reopened.read_checked_blob(&artifact, 1).await.is_err());
    // Exact re-admission preserves the original immutable snapshot.
    let replay = reopened.insert_knowledge_snapshot(&snapshot).await.unwrap();
    assert_eq!(replay.index.id, snapshot.index.id);
    let mut different = snapshot.clone();
    different.index.sha256 = "0".repeat(64);
    assert!(matches!(
        reopened.insert_knowledge_snapshot(&different).await,
        Err(CoreError::Conflict(_))
    ));
    // Existing offline GC sees index and original artifacts in the Mongo header.
    reopened.raw("papers.files").update_many(mongodb::bson::doc! {}, mongodb::bson::doc! {"$set":{"uploadDate":mongodb::bson::DateTime::from_chrono(Utc::now()-chrono::Duration::days(10))}}).await.unwrap();
    let audit = reopened.collect_orphan_files_offline().await.unwrap();
    assert!(audit.orphan_files.is_empty());
    assert!(audit.missing_files.is_empty());
    // Header corruption must fail before any query can consume the index.
    reopened
        .raw(super::knowledge::KNOWLEDGE_SNAPSHOTS)
        .update_one(
            mongodb::bson::doc! {"id":&index.revision},
            mongodb::bson::doc! {"$set":{"index.sha256":"0".repeat(64)}},
        )
        .await
        .unwrap();
    assert!(
        reopened
            .load_knowledge_index(&index.revision)
            .await
            .unwrap_err()
            .to_string()
            .contains("checksum mismatch")
    );
    reopened.shutdown().await;
    db.drop().await;
}

#[tokio::test]
async fn knowledge_archive_upload_rejects_changed_or_oversized_bytes() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("public.zip");
    std::fs::write(&path, b"bounded public archive").unwrap();
    let hash = mathesis_review::knowledge::sha256(b"bounded public archive");
    let blob = db
        .store
        .put_knowledge_file(&path, &hash, 100)
        .await
        .unwrap();
    assert_eq!(
        db.store.read_checked_blob(&blob, 100).await.unwrap(),
        b"bounded public archive"
    );
    assert!(db.store.put_knowledge_file(&path, &hash, 1).await.is_err());
    assert!(
        db.store
            .put_knowledge_file(
                &path,
                &mathesis_review::knowledge::sha256(b"different"),
                100
            )
            .await
            .is_err()
    );
    assert_eq!(
        db.store
            .raw("papers.files")
            .count_documents(mongodb::bson::doc! {})
            .await
            .unwrap(),
        1
    );
    db.drop().await;
}

fn submission(id: &str, submitter: &str, status: SubmissionStatus) -> Submission {
    Submission {
        repository_access: Default::default(),
        removed_from_work_at: None,
        intake: None,
        manuscript: None,
        purpose: Default::default(),
        review_scope: Default::default(),
        processing_consent: None,
        problem_check_requested: false,
        conjecture_dependencies: vec![],
        kind: mathesis_core::model::SubmissionKind::Paper,
        lean_statements: vec![],
        id: SubmissionId(id.into()),
        submitter: PersonId(submitter.into()),
        title: "t".into(),
        abstract_text: String::new(),
        authors: vec![],
        ai_disclosure: AiDisclosure {
            level: AiUse::None,
            statement: "none".into(),
        },
        msc: vec![],
        doi: None,
        versions: vec![],
        extracted: vec![],
        claims: vec![],
        claims_revision: 0,
        reports: vec![],
        status,
        decision: None,
        open_to_contributors: false,
        analysis_visibility: Visibility::Undecided,
        formalization: FormalizationPlan::default(),
        conjectures: vec![],
        published_progress: None,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        revision: 0,
    }
}

#[tokio::test]
async fn people_submissions_and_revision_fencing() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let s = &db.store;
    let identity = VerifiedIdentity {
        subject: "u1".into(),
        name: Some("Ada".into()),
        email: Some("a@x.org".into()),
        picture: None,
    };
    let person = s.upsert_sign_in(&identity, Utc::now()).await.unwrap();
    assert_eq!(person.display_name, "Ada");
    let person = s
        .set_roles(&person.id, &[Role::Editor, Role::Editor, Role::Admin])
        .await
        .unwrap();
    assert_eq!(person.roles, BTreeSet::from([Role::Editor, Role::Admin]));
    // Signing in again refreshes the profile and keeps roles.
    let again = s
        .upsert_sign_in(
            &VerifiedIdentity {
                email: None,
                ..identity
            },
            Utc::now(),
        )
        .await
        .unwrap();
    assert_eq!(again.roles.len(), 2);
    assert_eq!(again.email, None);

    let statuses = [
        SubmissionStatus::Draft,
        SubmissionStatus::InReview,
        SubmissionStatus::NotAccepted,
        SubmissionStatus::Withdrawn,
        SubmissionStatus::InReview,
    ];
    for (i, status) in statuses.into_iter().enumerate() {
        SubmissionStore::insert(s, &submission(&format!("s{i}"), "u1", status))
            .await
            .unwrap();
    }
    assert_eq!(s.active_count(&"u1".into()).await.unwrap(), 3);
    let mine = SubmissionFilter {
        involving: Some("u1".into()),
        status: None,
        removed_from_work: None,
    };
    let first = SubmissionStore::list(s, &mine, 2, None).await.unwrap();
    assert_eq!(
        first
            .items
            .iter()
            .map(|w| w.id.as_str())
            .collect::<Vec<_>>(),
        ["s4", "s3"]
    );
    let second = SubmissionStore::list(s, &mine, 2, first.next_before)
        .await
        .unwrap();
    assert_eq!(
        second
            .items
            .iter()
            .map(|w| w.id.as_str())
            .collect::<Vec<_>>(),
        ["s2", "s1"]
    );
    let queue = SubmissionFilter {
        involving: None,
        status: Some("in_review".into()),
        removed_from_work: None,
    };
    assert_eq!(
        SubmissionStore::list(s, &queue, 10, None)
            .await
            .unwrap()
            .items
            .len(),
        2
    );

    let mut one = SubmissionStore::get(s, &"s1".into())
        .await
        .unwrap()
        .unwrap();
    one.title = "changed".into();
    SubmissionStore::replace(s, &one, 0).await.unwrap();
    assert!(matches!(
        SubmissionStore::replace(s, &one, 0).await,
        Err(CoreError::StaleRevision { .. })
    ));
    assert_eq!(
        SubmissionStore::get(s, &"s1".into())
            .await
            .unwrap()
            .unwrap()
            .revision,
        1
    );
    let ghost = submission("nope", "u1", SubmissionStatus::Draft);
    assert!(matches!(
        SubmissionStore::replace(s, &ghost, 0).await,
        Err(CoreError::NotFound { .. })
    ));
    let mut removed = submission("z-removed", "u1", SubmissionStatus::Withdrawn);
    removed.removed_from_work_at = Some(Utc::now());
    SubmissionStore::insert(s, &removed).await.unwrap();
    let visible = SubmissionFilter {
        removed_from_work: Some(false),
        ..mine.clone()
    };
    let page = SubmissionStore::list(s, &visible, 1, None).await.unwrap();
    assert_eq!(page.items[0].id.as_str(), "s4");
    let removed_only = SubmissionFilter {
        removed_from_work: Some(true),
        ..mine
    };
    let page = SubmissionStore::list(s, &removed_only, 1, None)
        .await
        .unwrap();
    assert_eq!(page.items[0].id.as_str(), "z-removed");
    assert!(page.next_before.is_none());
    db.drop().await;
}

#[tokio::test]
async fn populated_gridfs_bucket_recovers_its_file_lookup_index_on_restart() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let stored = db
        .store
        .put(b"reviewed source", "application/zip")
        .await
        .unwrap();
    db.store
        .raw("papers.chunks")
        .drop_index("files_id_1_n_1")
        .await
        .unwrap();
    // A populated bucket makes the driver's upload-time index creation skip
    // recovery. Startup must restore it, before any further upload or download.
    let reopened = MongoStore::connect(
        &std::env::var("WISHPOOL_TEST_MONGODB_URI").unwrap(),
        &db.name,
    )
    .await
    .unwrap();
    let count = reopened
        .raw("papers.chunks")
        .count_documents(doc! { "files_id": &stored.id })
        .hint(mongodb::options::Hint::Keys(doc! { "files_id": 1, "n": 1 }))
        .await
        .unwrap();
    assert_eq!(count, 1);
    assert_eq!(
        BlobStore::get(&reopened, &stored.id)
            .await
            .unwrap()
            .unwrap(),
        b"reviewed source"
    );
    reopened
        .raw("papers.chunks")
        .drop_index("files_id_1_n_1")
        .await
        .unwrap();
    reopened
        .raw("papers.chunks")
        .create_index(
            IndexModel::builder()
                .keys(doc! { "files_id": 1, "n": 1 })
                .options(
                    IndexOptions::builder()
                        .name("restored_unique_chunks".to_owned())
                        .unique(true)
                        .build(),
                )
                .build(),
        )
        .await
        .unwrap();
    // A restored bucket may already have a compatible custom/unique index;
    // startup must accept it rather than replacing its name or options.
    let compatible = MongoStore::connect(
        &std::env::var("WISHPOOL_TEST_MONGODB_URI").unwrap(),
        &db.name,
    )
    .await
    .unwrap();
    assert_eq!(
        BlobStore::get(&compatible, &stored.id)
            .await
            .unwrap()
            .unwrap(),
        b"reviewed source"
    );
    db.drop().await;
}

#[tokio::test]
async fn blobs_empty_small_and_chunk_boundaries() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    for size in [0, 1, 31, 32, 33, 84_411, 255 * 1024, 255 * 1024 + 1] {
        let bytes: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
        let stored = db
            .store
            .put(&bytes, "application/octet-stream")
            .await
            .unwrap();
        let read = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            BlobStore::get(&db.store, &stored.id),
        )
        .await
        .unwrap_or_else(|_| panic!("blob read timed out for {size} bytes"))
        .unwrap();
        assert_eq!(read, Some(bytes));
        db.store.discard(&stored.id).await.unwrap();
    }
    db.drop().await;
}

#[tokio::test]
async fn blobs_reject_incomplete_and_corrupt_gridfs_files() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    for corruption in ["missing", "sequence", "short", "extra", "zero-chunk-size"] {
        let stored = db
            .store
            .put(&[42; 256 * 1024], "application/pdf")
            .await
            .unwrap();
        let filter = doc! { "files_id": &stored.id, "n": 0 };
        match corruption {
            "missing" => {
                db.store
                    .raw("papers.chunks")
                    .delete_one(filter)
                    .await
                    .unwrap();
            }
            "sequence" => {
                db.store
                    .raw("papers.chunks")
                    .update_one(filter, doc! { "$set": { "n": 10 } })
                    .await
                    .unwrap();
            }
            "short" => {
                db.store
                    .raw("papers.chunks")
                    .update_one(
                        filter,
                        doc! { "$set": { "data": mongodb::bson::Binary {
                            subtype: mongodb::bson::spec::BinarySubtype::Generic, bytes: vec![42],
                        } } },
                    )
                    .await
                    .unwrap();
            }
            "extra" => {
                db.store.raw("papers.chunks").insert_one(doc! {
                    "files_id": &stored.id, "n": 2,
                    "data": mongodb::bson::Binary { subtype: mongodb::bson::spec::BinarySubtype::Generic, bytes: vec![42] },
                }).await.unwrap();
            }
            "zero-chunk-size" => {
                db.store
                    .raw("papers.files")
                    .update_one(
                        doc! { "_id": &stored.id },
                        doc! { "$set": { "chunkSize": 0 } },
                    )
                    .await
                    .unwrap();
            }
            _ => unreachable!(),
        }
        assert!(
            matches!(
                BlobStore::get(&db.store, &stored.id).await,
                Err(CoreError::Unavailable(_))
            ),
            "{corruption}"
        );
        db.store.discard(&stored.id).await.unwrap();
    }
    db.drop().await;
}

#[tokio::test]
async fn blobs_beyond_the_document_limit() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let s = &db.store;
    let big: Vec<u8> = (0..17 * 1024 * 1024).map(|i| (i % 251) as u8).collect();
    let stored = BlobStore::put(s, &big, "application/octet-stream")
        .await
        .unwrap();
    assert_eq!(stored.bytes, big.len() as u64);
    assert_eq!(stored.sha256.len(), 64);
    assert_eq!(BlobStore::get(s, &stored.id).await.unwrap(), Some(big));
    assert_eq!(BlobStore::get(s, "missing").await.unwrap(), None);
    BlobStore::discard(s, &stored.id).await.unwrap();
    assert_eq!(BlobStore::get(s, &stored.id).await.unwrap(), None);
    db.drop().await;
}

const PAPER: &str = r"\documentclass{article}
\usepackage{amsthm}
\newtheorem{theorem}{Theorem}
\newtheorem{lemma}[theorem]{Lemma}
\newtheorem{conjecture}{Conjecture}
\title{Gaps between zero runs}
\author{A. Author}
\begin{document}
\maketitle
\begin{abstract}We bound the gaps.\end{abstract}
\begin{lemma}\label{lem:count} The count is finite.\end{lemma}
\begin{proof}By compactness.\end{proof}
\begin{theorem}[Main]\label{thm:main} Every gap is at most $3$.\end{theorem}
\begin{proof}By Lemma~\ref{lem:count}.\end{proof}
\begin{conjecture} Every gap is at most $2$.\end{conjecture}
\end{document}
";

#[tokio::test]
async fn paper_flow_against_mongo() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let shared = Arc::new(db.store.clone());
    let ports = Ports {
        resolution_source: None,
        lean_text: Some(Arc::new(crate::verifier::TextRules)),
        knowledge_search: None,
        exploration: shared.clone(),
        materials: Arc::new(db.store.clone()),
        archives: Arc::new(mathesis_core::ports::UnavailableArchiveRegistry),
        collected: Arc::new(db.store.clone()),
        collected_problems: Arc::new(db.store.clone()),
        deposits: Arc::new(db.store.clone()),
        cma_bindings: shared.clone(),
        cma_setup: Arc::new(mathesis_core::ports::UnavailableCmaSetup),
        solving: shared.clone(),
        verifier: Arc::new(mathesis_core::ports::UnavailableVerifier),
        clock: Arc::new(SystemClock),
        people: shared.clone(),
        submissions: shared.clone(),
        endorsements: shared.clone(),
        records: shared.clone(),
        blobs: shared.clone(),
        reader: Arc::new(LatexReader),
        queue: shared.clone(),
        tasks: shared.clone(),
        contributions: shared.clone(),
        judgements: shared.clone(),
        grants: shared.clone(),
        referees: shared.clone(),
    };
    let app = App::new(
        ports,
        Policy::default(),
        BTreeSet::from([PersonId::from("admin")]),
    );
    let caller = |sub: &'static str, roles: &'static [Role]| {
        let app = app.clone();
        async move {
            let identity = |s: &str| VerifiedIdentity {
                subject: s.into(),
                name: Some(s.into()),
                email: None,
                picture: None,
            };
            app.sign_in(&identity(sub)).await.unwrap();
            if !roles.is_empty() {
                let admin = app.caller(&identity("admin")).await.unwrap();
                app.set_roles(&admin, &sub.into(), roles).await.unwrap();
            }
            app.caller(&identity(sub)).await.unwrap()
        }
    };
    let author = caller("author", &[]).await;
    let editor = caller("editor", &[Role::Editor]).await;
    let engine = caller("engine", &[Role::Reviewer]).await;
    let helper = caller("helper", &[]).await;

    let new = NewPaper {
        title: None,
        abstract_text: None,
        purpose: Default::default(),
        review_scope: Default::default(),
        processing_consent: Some("ai-review-2026-10-11".into()),
        archive_consent: None,
        kind: mathesis_core::model::SubmissionKind::Paper,
        make_public_after_acceptance: true,
        typed_conjecture: None,
        ai_disclosure: AiDisclosure {
            level: AiUse::Assisted,
            statement: "A model proofread the lemma.".into(),
        },
        authors: vec![],
        msc: vec!["11B83".into()],
        doi: Some("  doi:10.48550/arXiv.2609.33421  ".into()),
        open_to_contributors: true,
    };
    let upload = Upload {
        filename: "gaps.tex".into(),
        bytes: PAPER.as_bytes().to_vec(),
    };
    let paper = app.submit_paper(&author, new, upload).await.unwrap();
    assert_eq!(paper.doi.as_deref(), Some("10.48550/arXiv.2609.33421"));
    assert_eq!(
        app.submission(&author, &paper.id).await.unwrap().doi,
        paper.doi
    );
    assert_eq!(paper.title, "Gaps between zero runs");
    assert_eq!(paper.authors[0].name, "A. Author");
    let kinds: Vec<ClaimKind> = paper.extracted.iter().map(|c| c.kind).collect();
    assert_eq!(
        kinds,
        [ClaimKind::Lemma, ClaimKind::Theorem, ClaimKind::Conjecture]
    );
    let source = app
        .paper_file(Some(&author), &paper.id, None, false)
        .await
        .unwrap();
    assert_eq!(source.bytes, PAPER.as_bytes());

    let job = JobLease::claim(&db.store).await.unwrap().unwrap();
    assert_eq!(job.kind, JobKind::Compile);
    app.record_compilation(&engine, &paper.id, 1, Ok(b"%PDF-1.7".to_vec()))
        .await
        .unwrap();
    JobLease::complete(&db.store, &job).await.unwrap();

    let confirmations = paper
        .extracted
        .iter()
        .map(|c| ClaimConfirmation {
            depends_on_conjectures: vec![],
            id: c.id.clone(),
            kind: c.kind,
            role: c.role,
            depends_on: if c.kind == ClaimKind::Theorem {
                vec!["C1".into()]
            } else {
                vec![]
            },
            settles: None,
            excluded: false,
        })
        .collect();
    let paper = app
        .confirm_claims(&author, &paper.id, confirmations)
        .await
        .unwrap();
    assert_eq!(paper.status, SubmissionStatus::InReview);
    let next = JobLease::claim(&db.store).await.unwrap().unwrap();
    assert_eq!(next.kind, JobKind::Stage(Stage::Literature));

    // Contributors corroborate nothing alone; the editor's report and
    // judgement decide.
    let tasks = app
        .list_tasks(
            TaskFilter {
                submission: Some(paper.id.clone()),
                ..TaskFilter::default()
            },
            None,
            None,
        )
        .await
        .unwrap()
        .items;
    assert_eq!(tasks.len(), 3);
    let judge_main = tasks
        .iter()
        .find(|t| t.kind == TaskKind::JudgeEscape && t.target.claim == ClaimId::from("C2"))
        .unwrap();
    app.lease_task(&helper, &judge_main.id, ContributionMode::OwnAgent)
        .await
        .unwrap();
    app.submit_contribution(
        &helper,
        &judge_main.id,
        NewContribution {
            agent: AgentInfo {
                tool: "codex".into(),
                model: "gpt-5.5".into(),
            },
            output: ContributionOutput::Judgement {
                shape: ProofShape::Content,
                witnesses: vec!["the counting bound".into()],
                rationale: "New estimate.".into(),
            },
            tokens: None,
        },
    )
    .await
    .unwrap();

    let literature = ReportDraft {
        outcome: Outcome::Pass,
        summary: "Inspected reported sources.".into(),
        payload: StagePayload::Literature {
            prior: vec![],
            searched: vec!["Opened source: zero run gaps".into()],
        },
        evidence: vec![],
    };
    app.file_report(&editor, &paper.id, Stage::Literature, literature, None)
        .await
        .unwrap();
    app.judge_claim(
        &editor,
        &paper.id,
        &"C2".into(),
        ProofShape::Content,
        vec!["the counting bound".into()],
        "Agreed.".into(),
    )
    .await
    .unwrap();
    assert_eq!(app.judgements(&editor, &paper.id).await.unwrap().len(), 2);
    let contributions = app
        .list_contributions(
            ContributionFilter {
                contributor: Some("helper".into()),
                ..Default::default()
            },
            None,
            None,
        )
        .await
        .unwrap();
    assert!(matches!(
        contributions.items[0].status,
        ContributionStatus::Verified { .. }
    ));
    app.adopt_judgements(&editor, &paper.id).await.unwrap();
    let paper = app.decide(&editor, &paper.id).await.unwrap();
    let SubmissionStatus::Accepted { record } = &paper.status else {
        panic!("expected acceptance, got {:?}", paper.decision)
    };
    assert!(record.as_str().starts_with("WP-"));

    let public = app.paper(record).await.unwrap();
    assert_eq!(
        public.summary.doi.as_deref(),
        Some("10.48550/arXiv.2609.33421")
    );
    assert_eq!(public.claims.len(), 3);
    assert!(
        serde_json::to_value(&public)
            .unwrap()
            .get("analysis")
            .is_none()
    );
    app.set_analysis_visibility(&author, &paper.id, Visibility::Public)
        .await
        .unwrap();
    let public = app.paper(&RecordId(record.0.clone())).await.unwrap();
    assert_eq!(public.claims.len(), 3);
    assert_eq!(
        app.analysis(&author, &paper.id)
            .await
            .unwrap()
            .main_with_content,
        1
    );
    assert_eq!(app.list_papers(None, None).await.unwrap().items.len(), 1);
    let pdf = app.paper_file(None, &paper.id, None, true).await.unwrap();
    assert_eq!(pdf.bytes, b"%PDF-1.7");
    assert_eq!(app.credits(None).await.unwrap()[0].verified, 1);
    let mut enriched = SubmissionStore::get(&db.store, &paper.id)
        .await
        .unwrap()
        .expect("stored paper");
    let version = enriched.versions.last_mut().unwrap();
    version.archive_consent = Some(ArchiveConsent {
        marker: PUBLIC_ARCHIVE_CONSENT_VERSION.into(),
        at: Utc::now(),
        version: version.number,
        source_sha256: version.archive.sha256.clone(),
    });
    version.archive_record = Some(PaperArchive {
        citation: ArchiveCitation {
            doi: "10.5281/zenodo.123".into(),
            concept_doi: Some("10.5281/zenodo.122".into()),
        },
        pdf_sha256: version.pdf.as_ref().unwrap().sha256.clone(),
        source_sha256: version.archive.sha256.clone(),
        checked_at: Utc::now(),
    });
    let expected = enriched.revision;
    SubmissionStore::replace(&db.store, &enriched, expected)
        .await
        .unwrap();
    let round_trip = SubmissionStore::get(&db.store, &paper.id)
        .await
        .unwrap()
        .expect("round-tripped paper");
    assert!(round_trip.versions[0].archive_consent.is_some());
    assert_eq!(
        round_trip.versions[0]
            .archive_record
            .as_ref()
            .unwrap()
            .citation
            .concept_doi
            .as_deref(),
        Some("10.5281/zenodo.122")
    );
    db.store
        .raw("submissions")
        .update_one(
            doc! { "id": paper.id.as_str() },
            doc! { "$unset": { "versions.0.archive_consent": "", "versions.0.archive_record": "" } },
        )
        .await
        .unwrap();
    let legacy = SubmissionStore::get(&db.store, &paper.id)
        .await
        .unwrap()
        .expect("legacy paper");
    assert!(legacy.versions[0].archive_consent.is_none());
    assert!(legacy.versions[0].archive_record.is_none());
    db.drop().await;
}

#[tokio::test]
async fn sessions_attempts_and_job_retries() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let s = &db.store;
    let live = SessionRecord {
        subject: "u".into(),
        expires_at: Utc::now() + chrono::Duration::hours(1),
    };
    let dead = SessionRecord {
        subject: "u".into(),
        expires_at: Utc::now() - chrono::Duration::hours(1),
    };
    s.create_session("live", &live).await.unwrap();
    s.create_session("dead", &dead).await.unwrap();
    assert_eq!(
        s.session("live").await.unwrap().unwrap().subject,
        PersonId::from("u")
    );
    assert!(
        s.session("dead").await.unwrap().is_none(),
        "expired sessions are not honoured before TTL deletion"
    );
    s.delete_session("live").await.unwrap();
    assert!(s.session("live").await.unwrap().is_none());

    let attempt = LoginAttempt {
        cma_review: None,
        binding: "b".into(),
        verifier: "v".into(),
        nonce: "n".into(),
        return_to: "/".into(),
        // BSON dates hold milliseconds.
        expires_at: chrono::DateTime::from_timestamp_millis(
            Utc::now().timestamp_millis() + 600_000,
        )
        .unwrap(),
        donation: None,
    };
    s.put_attempt("st", &attempt).await.unwrap();
    assert_eq!(s.take_attempt("st").await.unwrap(), Some(attempt));
    assert_eq!(s.take_attempt("st").await.unwrap(), None);

    let sub = SubmissionId("s1".into());
    ReviewQueue::enqueue(s, &sub, JobKind::Compile)
        .await
        .unwrap();
    let job = JobLease::claim(s).await.unwrap().unwrap();
    assert_eq!((job.attempts, job.kind), (1, JobKind::Compile));
    JobLease::retry(s, &job, "boom").await.unwrap();
    assert!(
        JobLease::claim(s).await.unwrap().is_none(),
        "retry is delayed"
    );
    // A new enqueue makes the job available immediately.
    ReviewQueue::enqueue(s, &sub, JobKind::Compile)
        .await
        .unwrap();
    let again = JobLease::claim(s).await.unwrap().unwrap();
    // Completing with a stale lease does nothing.
    JobLease::complete(s, &job).await.unwrap();
    assert_eq!(
        s.raw(REVIEW_JOBS).count_documents(doc! {}).await.unwrap(),
        1
    );
    JobLease::complete(s, &again).await.unwrap();
    assert_eq!(
        s.raw(REVIEW_JOBS)
            .count_documents(doc! {"state":"completed"})
            .await
            .unwrap(),
        1
    );
    assert!(JobLease::claim(s).await.unwrap().is_none());
    ReviewQueue::enqueue(s, &sub, JobKind::Stage(Stage::Literature))
        .await
        .unwrap();
    let stage = JobLease::claim(s).await.unwrap().unwrap();
    assert_eq!(stage.kind, JobKind::Stage(Stage::Literature));
    db.drop().await;
}

#[tokio::test]
async fn referee_files_are_unique_and_revision_fenced() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let s = &db.store;
    let mut file = RefereeFile::new("paper".into());
    file.agent_steps.insert("wishpool:p:r1:audit:a0".into(),AgentStep{cma_attempts: vec![],version:1,claims_revision:2,progress:serde_json::json!({"agent_id":"agt_saved","response_id":"resp_saved","next_chunk":2,"deadline":1800000000,"answer":null})});
    assert!(RefereeStore::get(s, &file.id).await.unwrap().is_none());
    RefereeStore::insert(s, &file).await.unwrap();
    assert!(matches!(
        RefereeStore::insert(s, &file).await,
        Err(CoreError::Conflict(_))
    ));
    file.letters.push(FeedbackLetter {
        round: None,
        assessment: Some(Recommendation::MinorRevision),
        subject: "Feedback".into(),
        body: "Useful point".into(),
        note: String::new(),
        edited: true,
        sent_by: "editor".into(),
        sent_at: Utc::now(),
    });
    RefereeStore::replace(s, &file, 0).await.unwrap();
    let stored = RefereeStore::get(s, &file.id).await.unwrap().unwrap();
    assert_eq!(stored.revision, 1);
    assert_eq!(stored.letters, file.letters);
    assert_eq!(stored.agent_steps, file.agent_steps);
    assert!(matches!(
        RefereeStore::replace(s, &file, 0).await,
        Err(CoreError::StaleRevision { .. })
    ));
    db.drop().await;
}

#[tokio::test]
async fn onprem_dispatch_follows_the_live_lease_and_saved_deadline() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let s = &db.store;
    for size in [16, 600_000] {
        let mut file = RefereeFile::new(format!("handoff-{size}").into());
        let id = file.id.clone();
        file.agent_steps.insert(
            "step".into(),
            AgentStep {
                cma_attempts: vec![],
                version: 1,
                claims_revision: 1,
                progress: serde_json::json!({
                    "carrier":"onprem-v1", "deadline":200, "prompt":"x".repeat(size),
                    "job":"original-job"
                }),
            },
        );
        RefereeStore::insert(s, &file).await.unwrap();
        ReviewQueue::enqueue(s, &id, JobKind::Referee)
            .await
            .unwrap();
        assert!(s.onprem_candidates(100).await.unwrap().is_empty());
        let job = JobLease::claim(s).await.unwrap().unwrap();
        assert_eq!(
            s.onprem_candidates(100).await.unwrap(),
            std::slice::from_ref(&id)
        );
        assert!(s.onprem_candidates(200).await.unwrap().is_empty());
        s.raw(REVIEW_JOBS)
            .update_one(
                doc! {"lease":&job.lease},
                doc! {"$set":{
                    "lease_until":mongodb::bson::DateTime::from_millis(0)
                }},
            )
            .await
            .unwrap();
        assert!(s.onprem_candidates(100).await.unwrap().is_empty());
        let resumed = JobLease::claim(s).await.unwrap().unwrap();
        assert_ne!(resumed.lease, job.lease);
        assert_eq!(
            s.onprem_candidates(100).await.unwrap(),
            std::slice::from_ref(&id)
        );
        let saved = RefereeStore::get(s, &id).await.unwrap().unwrap();
        assert_eq!(saved.agent_steps["step"].progress["job"], "original-job");
        file.agent_steps.get_mut("step").unwrap().progress["receipt"] = "done".into();
        RefereeStore::replace(s, &file, 0).await.unwrap();
        assert!(s.onprem_candidates(100).await.unwrap().is_empty());
        JobLease::complete(s, &resumed).await.unwrap();
    }
    db.drop().await;
}

#[tokio::test]
async fn referee_job_deferral_preserves_attempts_and_lease_fence() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let s = &db.store;
    ReviewQueue::enqueue(s, &"paper".into(), JobKind::Referee)
        .await
        .unwrap();
    let first = JobLease::claim(s).await.unwrap().unwrap();
    assert_eq!(first.attempts, 1);
    JobLease::defer(s, &first, std::time::Duration::ZERO)
        .await
        .unwrap();
    let document = s
        .raw(REVIEW_JOBS)
        .find_one(doc! { "kind": "referee" })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(document.get_i32("attempts").unwrap(), 0);
    assert!(!document.contains_key("lease"));
    assert!(!document.contains_key("lease_until"));
    assert!(document.get("last_error").unwrap().as_null().is_some());
    let second = JobLease::claim(s).await.unwrap().unwrap();
    assert_eq!(second.attempts, 1);
    assert_ne!(second.lease, first.lease);
    JobLease::defer(s, &first, std::time::Duration::ZERO)
        .await
        .unwrap();
    assert!(JobLease::claim(s).await.unwrap().is_none());
    JobLease::defer(s, &second, std::time::Duration::from_secs(60))
        .await
        .unwrap();
    assert!(JobLease::claim(s).await.unwrap().is_none());
    db.drop().await;
}

#[tokio::test]
async fn oversized_review_history_migrates_without_losing_revision_fences_or_sources() {
    let Some(database) = TestDb::open().await else {
        return;
    };
    let store = &database.store;
    let mut file = RefereeFile::new("large-history".into());
    store
        .raw(REFEREE_FILES)
        .insert_one(to_document(&file).unwrap())
        .await
        .unwrap();
    for step in 0..10 {
        file.agent_steps.insert(
            format!("step-{step}"),
            AgentStep {
                cma_attempts: vec![],
                version: 1,
                claims_revision: 1,
                progress: serde_json::json!({"answer": "x".repeat(1_850_000), "deleted": true}),
            },
        );
    }
    assert!(serde_json::to_vec(&file).unwrap().len() > 16 * 1024 * 1024);
    RefereeStore::replace(store, &file, 0).await.unwrap();
    let stored = RefereeStore::get(store, &file.id).await.unwrap().unwrap();
    assert_eq!(stored.agent_steps, file.agent_steps);
    assert_eq!(stored.revision, 1);
    let header = store
        .raw(REFEREE_FILES)
        .find_one(doc! { "id": file.id.as_str() })
        .await
        .unwrap()
        .unwrap();
    assert!(mongodb::bson::to_vec(&header).unwrap().len() < 4096);
    assert_eq!(header.get_str("storage_format").unwrap(), "gridfs-json-v1");
    let files_before = store
        .raw("papers.files")
        .count_documents(doc! {})
        .await
        .unwrap();
    assert!(matches!(
        RefereeStore::replace(store, &file, 0).await,
        Err(CoreError::StaleRevision { .. })
    ));
    assert_eq!(
        store
            .raw("papers.files")
            .count_documents(doc! {})
            .await
            .unwrap(),
        files_before
    );
    let audit = store.storage_audit().await.unwrap();
    assert!(audit.missing_files.is_empty());
    assert!(audit.orphan_files.is_empty());
    database.drop().await;
}

#[tokio::test]
async fn offline_collection_refuses_unreadable_review_snapshots_before_deleting_files() {
    let Some(database) = TestDb::open().await else {
        return;
    };
    let store = &database.store;
    let mut file = RefereeFile::new("corrupt-history".into());
    file.agent_steps.insert(
        "audit".into(),
        AgentStep {
            cma_attempts: vec![],
            version: 1,
            claims_revision: 1,
            progress: serde_json::json!({"answer": "x".repeat(600_000)}),
        },
    );
    RefereeStore::insert(store, &file).await.unwrap();
    let original = store
        .raw(REFEREE_FILES)
        .find_one(doc! { "id": file.id.as_str() })
        .await
        .unwrap()
        .unwrap();
    let orphan = BlobStore::put(store, b"recovery material", "text/plain")
        .await
        .unwrap();
    store.raw("papers.files").update_one(doc! { "_id": &orphan.id },
        doc! { "$set": { "uploadDate": mongodb::bson::DateTime::from_chrono(Utc::now() - chrono::Duration::days(8)) } }).await.unwrap();

    for mutation in [
        doc! { "snapshot.sha256": "0".repeat(64) },
        doc! { "snapshot.id": "missing-snapshot" },
        doc! { "revision": 99_i64 },
        doc! { "storage_format": 1_i32 },
        doc! { "storage_format": "unknown" },
    ] {
        store
            .raw(REFEREE_FILES)
            .update_one(doc! { "id": file.id.as_str() }, doc! { "$set": mutation })
            .await
            .unwrap();
        assert!(store.storage_audit().await.is_err());
        assert!(store.collect_orphan_files_offline().await.is_err());
        assert_eq!(
            BlobStore::get(store, &orphan.id).await.unwrap().unwrap(),
            b"recovery material"
        );
        store
            .raw(REFEREE_FILES)
            .replace_one(doc! { "id": file.id.as_str() }, original.clone())
            .await
            .unwrap();
    }
    assert_eq!(
        store.storage_audit().await.unwrap().orphan_files,
        vec![orphan.id.clone()]
    );
    store.collect_orphan_files_offline().await.unwrap();
    assert!(BlobStore::get(store, &orphan.id).await.unwrap().is_none());
    assert_eq!(
        RefereeStore::get(store, &file.id).await.unwrap().unwrap(),
        file
    );
    database.drop().await;
}

#[tokio::test]
async fn offline_collection_preserves_references_recent_uploads_and_live_jobs() {
    let Some(database) = TestDb::open().await else {
        return;
    };
    let store = &database.store;
    let kept = BlobStore::put(store, b"saved", "text/plain").await.unwrap();
    let orphan = BlobStore::put(store, b"orphan", "text/plain")
        .await
        .unwrap();
    let recent = BlobStore::put(store, b"recent", "text/plain")
        .await
        .unwrap();
    let old_chunk = mongodb::bson::oid::ObjectId::from_parts(
        (Utc::now() - chrono::Duration::days(8)).timestamp() as u32,
        [0; 5],
        [0; 3],
    );
    for (id, file) in [
        (old_chunk, "interrupted-old"),
        (mongodb::bson::oid::ObjectId::new(), "interrupted-new"),
    ] {
        store.raw("papers.chunks").insert_one(doc! { "_id": id, "files_id": file, "n": 0,
            "data": mongodb::bson::Binary { subtype: mongodb::bson::spec::BinarySubtype::Generic, bytes: vec![1] } })
            .await.unwrap();
    }
    store
        .raw(SUBMISSIONS)
        .insert_one(doc! { "id": "fixture", "source": to_document(&kept).unwrap() })
        .await
        .unwrap();
    store.raw("papers.files").update_many(doc! { "_id": { "$in": [&kept.id, &orphan.id] } },
        doc! { "$set": { "uploadDate": mongodb::bson::DateTime::from_chrono(Utc::now() - chrono::Duration::days(8)) } }).await.unwrap();
    let audit = store.storage_audit().await.unwrap();
    assert_eq!(audit.orphan_files, vec![orphan.id.clone()]);
    assert_eq!(audit.orphan_chunk_files, vec!["interrupted-old"]);
    assert_eq!(audit.orphan_chunks, 1);
    ReviewQueue::enqueue(store, &"fixture".into(), JobKind::Compile)
        .await
        .unwrap();
    let job = JobLease::claim(store).await.unwrap().unwrap();
    assert!(store.collect_orphan_files_offline().await.is_err());
    JobLease::complete(store, &job).await.unwrap();
    store.collect_orphan_files_offline().await.unwrap();
    assert!(
        store
            .raw("papers.chunks")
            .find_one(doc! { "files_id": "interrupted-old" })
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        store
            .raw("papers.chunks")
            .find_one(doc! { "files_id": "interrupted-new" })
            .await
            .unwrap()
            .is_some()
    );
    assert!(BlobStore::get(store, &orphan.id).await.unwrap().is_none());
    assert_eq!(
        BlobStore::get(store, &kept.id).await.unwrap().unwrap(),
        b"saved"
    );
    assert_eq!(
        BlobStore::get(store, &recent.id).await.unwrap().unwrap(),
        b"recent"
    );
    database.drop().await;
}

#[tokio::test]
async fn compile_and_verification_jobs_are_available_while_reviews_are_leased() {
    let Some(database) = TestDb::open().await else {
        return;
    };
    let store = &database.store;
    for (paper, kind) in [
        ("review", JobKind::Referee),
        ("compile", JobKind::Compile),
        ("verify", JobKind::VerifyAttempt),
        ("research-verify", JobKind::VerifyResearch),
        (
            "collected-problem:gap-question:1",
            JobKind::CollectedProblemTarget,
        ),
    ] {
        ReviewQueue::enqueue(store, &paper.into(), kind)
            .await
            .unwrap();
    }
    let review = store
        .claim_in(Some(JobLane::Review))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(review.kind, JobKind::Referee);
    assert!(
        store
            .claim_in(Some(JobLane::Review))
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        store
            .claim_in(Some(JobLane::Compile))
            .await
            .unwrap()
            .unwrap()
            .kind,
        JobKind::Compile
    );
    assert_eq!(
        store
            .claim_in(Some(JobLane::Verify))
            .await
            .unwrap()
            .unwrap()
            .kind,
        JobKind::VerifyAttempt
    );
    assert_eq!(
        store
            .claim_in(Some(JobLane::Verify))
            .await
            .unwrap()
            .unwrap()
            .kind,
        JobKind::VerifyResearch
    );
    // A curated target check is verifier work: the review lane above left it.
    let target = store
        .claim_in(Some(JobLane::Verify))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(target.kind, JobKind::CollectedProblemTarget);
    assert_eq!(target.kind.lane(), JobLane::Verify);
    assert_eq!(target.submission.0, "collected-problem:gap-question:1");
    database.drop().await;
}

#[tokio::test]
async fn job_renewal_extends_live_lease_and_never_revives_a_stale_token() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let s = &db.store;
    ReviewQueue::enqueue(s, &"paper".into(), JobKind::Referee)
        .await
        .unwrap();
    let first = JobLease::claim(s).await.unwrap().unwrap();
    s.raw(REVIEW_JOBS).update_one(
        doc! { "lease": &first.lease },
        doc! { "$set": { "lease_until": mongodb::bson::DateTime::from_chrono(Utc::now() + chrono::Duration::minutes(2)) } },
    ).await.unwrap();
    let before = Utc::now();
    assert!(JobLease::renew(s, &first).await.unwrap());
    let renewed = s
        .raw(REVIEW_JOBS)
        .find_one(doc! { "lease": &first.lease })
        .await
        .unwrap()
        .unwrap();
    let until = renewed.get_datetime("lease_until").unwrap().to_chrono();
    assert!(until >= before + chrono::Duration::minutes(30) - chrono::Duration::milliseconds(1));
    assert_eq!(renewed.get_i32("attempts").unwrap(), 1);
    assert!(JobLease::claim(s).await.unwrap().is_none());

    s.raw(REVIEW_JOBS).update_one(
        doc! { "lease": &first.lease },
        doc! { "$set": { "lease_until": mongodb::bson::DateTime::from_chrono(Utc::now() - chrono::Duration::seconds(1)) } },
    ).await.unwrap();
    assert!(!JobLease::renew(s, &first).await.unwrap());
    JobLease::complete(s, &first).await.unwrap();
    let second = JobLease::claim(s)
        .await
        .unwrap()
        .expect("expired lease is reclaimable");
    assert_eq!(second.attempts, 2);
    assert_ne!(second.lease, first.lease);
    assert!(!JobLease::renew(s, &first).await.unwrap());
    JobLease::complete(s, &first).await.unwrap();
    JobLease::defer(s, &first, std::time::Duration::ZERO)
        .await
        .unwrap();
    JobLease::retry(s, &first, "stale worker").await.unwrap();
    assert!(JobLease::renew(s, &second).await.unwrap());
    let current = s
        .raw(REVIEW_JOBS)
        .find_one(doc! { "lease": &second.lease })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(current.get_i32("attempts").unwrap(), 2);
    assert_eq!(current.get_str("state").unwrap(), "leased");
    assert!(current.get("last_error").unwrap().as_null().is_some());
    JobLease::complete(s, &second).await.unwrap();
    assert!(!JobLease::renew(s, &second).await.unwrap());
    db.drop().await;
}

#[tokio::test]
async fn solving_aggregates_and_agent_names_are_unique_and_revision_fenced() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let store = &db.store;
    let agent = Entrant {
        id: "agent:one".into(),
        name: "Solver".into(),
        kind: EntrantKind::Agent,
        owner: Some(Owner {
            id: "owner".into(),
            name: "Owner".into(),
        }),
        retired: false,
        revision: 0,
    };
    let duplicate = Entrant {
        id: "agent:two".into(),
        ..agent.clone()
    };
    let (one, two) = tokio::join!(store.insert_agent(&agent), store.insert_agent(&duplicate));
    assert_eq!(usize::from(one.is_ok()) + usize::from(two.is_ok()), 1);
    let mut saved = store.agents().await.unwrap().pop().unwrap();
    saved.name = "Renamed".into();
    saved.revision = 1;
    store.replace_agent(&saved, 0).await.unwrap();
    assert!(matches!(
        store.replace_agent(&saved, 0).await,
        Err(CoreError::StaleRevision { .. })
    ));
    assert_eq!(store.agents().await.unwrap()[0].name, "Renamed");
    // Storage fixture only: proof authority is exercised in the independent verifier suite.
    let helper_source = "import Mathlib\ntheorem saved_helper : True := True.intro\n";
    let adapter = "import Target\nimport Saved.Work\ntheorem wishpool_solution : wishpool_target_prop := saved_helper\n";
    let module_blob = store
        .put(helper_source.as_bytes(), "text/plain")
        .await
        .unwrap();
    let adapter_blob = store.put(adapter.as_bytes(), "text/plain").await.unwrap();
    let proposition = IntermediateProposition {
        name: "saved_helper".into(),
        title: "Saved bridge".into(),
        proposition: "True".into(),
        license: "Apache-2.0".into(),
    };
    let helper_digest = lean_solution_digest(
        adapter,
        &std::collections::BTreeMap::from([("Saved.Work".into(), helper_source.into())]),
    );
    let file = SolveFile {
        collected: None,
        referee_backend: Default::default(),
        authorization: Some(FormalizationAuthorization {
            target_digest: "target-pin".into(),
            authorized_by: "author".into(),
            total_generations: 1,
            expires_at: Utc::now() + chrono::Duration::hours(1),
            paused: false,
            admitted_rounds: BTreeSet::from([0]),
            contexts: std::collections::BTreeMap::from([(
                "0".into(),
                GenerationContext {
                    contract: 1,
                    contributions: vec!["original-helper".into()],
                },
            )]),
        }),
        review_contract: 0,
        agent_attempted: Default::default(),
        agent_rounds: Default::default(),
        agent_after_attempt: Default::default(),
        id: "WP-2026-0001:C1:v1:c1".into(),
        record: "WP-2026-0001".into(),
        submission: "source".into(),
        claim: "C1".into(),
        version: 1,
        claims_revision: 1,
        revision: 0,
        admitted: true,
        failure: None,
        review_round: 1,
        task: None,
        report: None,
        audit: None,
        attempts: vec![Attempt {
            intermediate: Some(proposition.clone()),
            reuses: vec![],
            modules: std::collections::BTreeMap::from([("Saved.Work".into(), module_blob)]),
            attribution: None,
            id: "original-helper".into(),
            owner: "author".into(),
            entrant: agent.clone(),
            target_digest: "target-pin".into(),
            solution_digest: helper_digest.clone(),
            solution: adapter_blob,
            note: "storage fixture".into(),
            submitted_at: Utc::now(),
            invalidated: None,
            receipt: Some(VerificationReceipt {
                used_constants: vec![],
                library_use: None,
                verdict: Verdict::Proved,
                reason: "fixture receipt, not a proof assertion".into(),
                target_digest: lean_solution_digest(
                    &proposition.target(&std::collections::BTreeMap::from([(
                        "Saved.Work".into(),
                        helper_source,
                    )])),
                    &Default::default(),
                ),
                solution_digest: helper_digest,
                toolchain: "fixture-pin".into(),
                axioms: vec![],
                checked_at: Utc::now(),
                duration: 0,
            }),
        }],
        dependencies: vec![],
        downstream: 0,
    };
    SolvingStore::insert(store, &file).await.unwrap();
    assert!(SolvingStore::insert(store, &file).await.is_err());
    let mut a = file.clone();
    a.revision = 1;
    a.downstream = 1;
    let mut b = file.clone();
    b.revision = 1;
    b.downstream = 2;
    let (one, two) = tokio::join!(
        SolvingStore::replace(store, &a, 0),
        SolvingStore::replace(store, &b, 0)
    );
    assert_eq!(usize::from(one.is_ok()) + usize::from(two.is_ok()), 1);
    let stored = SolvingStore::get(store, &file.id).await.unwrap().unwrap();
    assert_eq!(stored.authorization, file.authorization);
    assert_eq!(stored.attempts, file.attempts);
    let reopened = MongoStore::connect(
        &std::env::var("WISHPOOL_TEST_MONGODB_URI").unwrap(),
        &db.name,
    )
    .await
    .unwrap();
    assert_eq!(
        SolvingStore::get(&reopened, &file.id)
            .await
            .unwrap()
            .unwrap()
            .authorization,
        file.authorization
    );
    let restored = SolvingStore::get(&reopened, &file.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(restored.attempts, file.attempts);
    assert_eq!(
        reopened
            .read_checked_blob(&restored.attempts[0].solution, 1024)
            .await
            .unwrap(),
        adapter.as_bytes()
    );
    assert_eq!(
        reopened
            .read_checked_blob(&restored.attempts[0].modules["Saved.Work"], 1024)
            .await
            .unwrap(),
        helper_source.as_bytes()
    );
    reopened.shutdown().await;
    assert_eq!(stored.revision, 1);
    assert!([1, 2].contains(&stored.downstream));
    assert_eq!(SolvingStore::all(store).await.unwrap().len(), 1);
    let mut pending = file.clone();
    pending.id = "collected:s1:v1:c0".into();
    pending.admitted = false;
    pending.collected = Some(CollectedProof {
        toolchain: Some("fixture-pin".into()),
        libraries: vec![PreparedLibrary {
            name: "trureturing".into(),
            revision: "c".repeat(40),
            roots: vec!["D5".into(), "Trureturing".into()],
            url: Some("https://github.com/example/library".into()),
        }],
        source_sha256: "a".repeat(64),
        statement_sha256: "b".repeat(64),
        requested_by: "owner".into(),
        target: None,
        proposal: None,
        faithfulness: None,
        blocked: None,
        runs: Default::default(),
    });
    // A library report is stored with its receipt; receipts without one are unchanged.
    pending.attempts[0].receipt.as_mut().unwrap().library_use = Some(LibraryUse {
        libraries: vec![LibraryPin {
            name: "trureturing".into(),
            revision: "c".repeat(40),
            url: None,
        }],
        declarations: vec![LibraryDeclaration {
            library: "trureturing".into(),
            module: "D5.S3.Result".into(),
            name: "D5.S3.Result.result".into(),
        }],
        total: 70,
        complete: false,
    });
    SolvingStore::insert(store, &pending).await.unwrap();
    let saved = SolvingStore::get(store, &pending.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(saved.collected, pending.collected);
    assert_eq!(saved.attempts, pending.attempts);
    assert!(
        stored.attempts[0]
            .receipt
            .as_ref()
            .unwrap()
            .library_use
            .is_none()
    );
    let legacy = SolvingStore::list_formalization_candidates(store, 20, None, false)
        .await
        .unwrap();
    assert!(legacy.items.iter().all(|row| row.id != pending.id));
    let expanded = SolvingStore::list_formalization_candidates(store, 1, None, true)
        .await
        .unwrap();
    assert_eq!(expanded.items[0].id, pending.id);
    let rest = SolvingStore::list_formalization_candidates(store, 20, expanded.next_before, true)
        .await
        .unwrap();
    assert_eq!(rest.items.len(), 1);
    assert!(rest.items.iter().all(|row| row.id != pending.id));
    db.drop().await;
}

#[tokio::test]
async fn cma_binding_mongo_has_unique_person_and_revision_cas() {
    use mathesis_core::{model::CmaBinding, ports::CmaBindingStore};
    let Some(db) = TestDb::open().await else {
        return;
    };
    let mut binding = CmaBinding::disconnected("author".into(), chrono::Utc::now());
    binding.revision = 1;
    CmaBindingStore::replace(&db.store, &binding, 0)
        .await
        .unwrap();
    assert!(
        CmaBindingStore::replace(&db.store, &binding, 0)
            .await
            .is_err()
    );
    let old = binding.clone();
    binding.revision = 2;
    binding.generation = 1;
    CmaBindingStore::replace(&db.store, &binding, 1)
        .await
        .unwrap();
    assert!(CmaBindingStore::replace(&db.store, &old, 1).await.is_err());
    assert_eq!(
        CmaBindingStore::get(&db.store, &"author".into())
            .await
            .unwrap()
            .unwrap(),
        binding
    );
    db.drop().await;
}

#[tokio::test]
async fn error_reports_round_trip_with_atomic_per_entrant_revision() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let store = &db.store;
    let mut file = ErrorReportFile {
        id: "reporter".into(),
        revision: 0,
        reports: vec![],
    };
    store.insert_report_file(&file).await.unwrap();
    assert!(store.insert_report_file(&file).await.is_err());
    let now = chrono::Utc::now();
    file.reports.push(ErrorReport {
        id: "report-one".into(),
        record: "WP-2026-0001".into(),
        submission: "source".into(),
        version: 1,
        claims_revision: 1,
        reporter: Entrant {
            id: "reporter".into(),
            name: "Reporter".into(),
            kind: EntrantKind::Person,
            owner: None,
            retired: false,
            revision: 0,
        },
        owner: "reporter".into(),
        subject: ErrorSubject::Statement { claim: "C1".into() },
        text: "At zero the two sides differ.".into(),
        solution: None,
        attempt: None,
        receipt: None,
        resolution: Some(ErrorResolution {
            verdict: ErrorVerdict::Confirmed,
            reason: "A counterexample.".into(),
            evidence: "Left=0, right=1.".into(),
            at: now,
        }),
        effects_applied: false,
        created_at: now,
    });
    file.revision = 1;
    let (one, two) = tokio::join!(
        store.replace_report_file(&file, 0),
        store.replace_report_file(&file, 0)
    );
    assert_eq!(usize::from(one.is_ok()) + usize::from(two.is_ok()), 1);
    let stored = store.report_files().await.unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].revision, 1);
    assert_eq!(stored[0].reports[0].text, file.reports[0].text);
    assert_eq!(
        stored[0].reports[0].resolution.as_ref().unwrap().verdict,
        ErrorVerdict::Confirmed
    );
    db.drop().await;
}

#[tokio::test]
async fn archive_text_search_and_formalization_receipts_survive_reconnect() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let mut s = submission("search-sub", "author", SubmissionStatus::Draft);
    s.analysis_visibility = Visibility::Public;
    s.title = "Prime gaps".into();
    s.abstract_text = "spectral witnesses".into();
    s.msc = vec!["11B83".into()];
    s.authors = vec![Author {
        name: "A. Author".into(),
        person: None,
        orcid: None,
        affiliation: None,
        google_scholar: None,
        website: None,
    }];
    let record = Record {
        id: "WP-2026-0001".into(),
        kind: SubmissionKind::Paper,
        title: s.title.clone(),
        authors: s.authors.clone(),
        submission: s.id.clone(),
        publication: Some(Box::new(s)),
        basis: mathesis_core::policy::AdmissionBasis::EscapeWitness,
        accepted_by: "editor".into(),
        accepted_at: Utc::now(),
    };
    SubmissionStore::insert(&db.store, record.publication.as_ref().unwrap())
        .await
        .unwrap();
    RecordStore::insert(&db.store, &record).await.unwrap();
    let q = PaperSearch {
        exclude_kind: None,
        q: Some("spectral".into()),
        msc: Some("11".into()),
        author: Some("A. Author".into()),
        kind: Some(SubmissionKind::Paper),
    };
    assert_eq!(
        RecordStore::search(&db.store, &q, 1, None)
            .await
            .unwrap()
            .items
            .len(),
        1
    );
    let mut literal = q.clone();
    literal.author = Some(".*".into());
    assert!(
        RecordStore::search(&db.store, &literal, 1, None)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    let exact = PaperSearch {
        q: Some("WP-2026-0001".into()),
        ..Default::default()
    };
    assert_eq!(
        RecordStore::search(&db.store, &exact, 1, None)
            .await
            .unwrap()
            .items
            .len(),
        1
    );
    assert!(
        RecordStore::search(&db.store, &exact, 1, Some("WP-2026-0001".into()))
            .await
            .unwrap()
            .items
            .is_empty()
    );
    // Revoking visibility must stop indexed discovery without changing the immutable record.
    let mut current = SubmissionStore::get(&db.store, &record.submission)
        .await
        .unwrap()
        .unwrap();
    current.analysis_visibility = Visibility::Private;
    SubmissionStore::replace(&db.store, &current, current.revision)
        .await
        .unwrap();
    assert!(
        RecordStore::search(&db.store, &q, 1, None)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    let blob = BlobStore::put(&db.store, b"import Target", "text/plain")
        .await
        .unwrap();
    let mut deposit = LeanDeposit {
        project_files: Default::default(),
        modules: std::collections::BTreeMap::from([("Helpers".into(), blob.clone())]),
        formalizers: vec!["Formalizer".into()],
        source_revision: Some("a".repeat(40)),
        id: "lean-test".into(),
        owner: "author".into(),
        title: "A formalization".into(),
        authors: vec!["Original author".into()],
        statement: "True".into(),
        source_reference: Source {
            kind: SourceKind::Url,
            locator: "https://example.org/source".into(),
            year: None,
        },
        toolchain: "test".into(),
        license: "Apache-2.0".into(),
        source: blob,
        submitted_at: Utc::now(),
        attempts: vec![],
        revision: 0,
    };
    LeanDepositStore::insert(&db.store, &deposit).await.unwrap();
    assert!(LeanDepositStore::insert(&db.store, &deposit).await.is_err());
    deposit.revision = 1;
    deposit.attempts.push("attempt".into());
    LeanDepositStore::replace(&db.store, &deposit, 0)
        .await
        .unwrap();
    assert!(matches!(
        LeanDepositStore::replace(&db.store, &deposit, 0).await,
        Err(CoreError::StaleRevision { .. })
    ));
    let uri = std::env::var("WISHPOOL_TEST_MONGODB_URI").unwrap();
    let reopened = MongoStore::connect(&uri, &db.name).await.unwrap();
    let saved = LeanDepositStore::get(&reopened, "lean-test")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(saved.authors, vec!["Original author"]);
    assert_eq!(saved.attempts, vec!["attempt"]);
    assert_eq!(
        BlobStore::get(&reopened, &saved.source.id)
            .await
            .unwrap()
            .unwrap(),
        b"import Target"
    );
    assert!(
        LeanDepositStore::list(&reopened, &"other".into(), 25, None)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    reopened.shutdown().await;
    db.drop().await;
}

#[tokio::test]
async fn research_attempt_sources_survive_offline_collection_from_gridfs_history() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let store = &db.store;
    let solution = BlobStore::put(store, b"private research solution", "text/plain")
        .await
        .unwrap();
    let module = BlobStore::put(store, b"private research module", "text/plain")
        .await
        .unwrap();
    store.raw("papers.files").update_many(doc! {"_id":{"$in":[&solution.id,&module.id]}},
        doc! {"$set":{"uploadDate":mongodb::bson::DateTime::from_chrono(Utc::now()-chrono::Duration::days(10))}}).await.unwrap();
    let mut file = RefereeFile::new("research-history".into());
    file.research_obligations.push(ResearchObligation {
        id: "research".into(),
        candidate: ResearchCandidate {
            digest: "fixture".into(),
            subject: CoverageSubject {
                submission: file.id.clone(),
                version: 1,
                claims_revision: 1,
                round: 1,
                claim: "C1".into(),
                source_digest: "source".into(),
                claim_digest: "claim".into(),
            },
            gap: ResearchGap::Bridge { index: 0 },
            unresolved_text: "bridge".into(),
            original_statement: "claim".into(),
            receipt_ids: vec![],
            binding: KnowledgeBinding {
                premises: vec![],
                relation: BindingRelation::Implies,
                parameters: vec![],
                hypotheses: vec![],
                argument: "fixture".into(),
                unresolved: vec![],
                source_lineage: vec![],
            },
        },
        goal: ResearchGoal {
            definitions: vec![],
            hypotheses: vec![],
            quantifiers: "all".into(),
            conclusion: "fixture".into(),
            correspondence: "fixture".into(),
        },
        budget: ResearchBudget {
            max_attempts: 1,
            expires_at: Utc::now(),
        },
        consent: RESEARCH_CONSENT.into(),
        authorized_by: "author".into(),
        authorized_at: Utc::now(),
        events: vec![ResearchEvent::AttemptAdmitted {
            attempt: Box::new(Attempt {
                intermediate: None,
                reuses: vec![],
                id: "attempt".into(),
                owner: "author".into(),
                entrant: Entrant {
                    id: "author".into(),
                    name: "Author".into(),
                    kind: EntrantKind::Person,
                    owner: None,
                    retired: false,
                    revision: 0,
                },
                target_digest: "target".into(),
                solution_digest: "solution".into(),
                solution: solution.clone(),
                modules: std::collections::BTreeMap::from([("Lemma".into(), module.clone())]),
                note: "Private".into(),
                submitted_at: Utc::now(),
                receipt: None,
                invalidated: None,
                attribution: None,
            }),
        }],
    });
    // Force the normal checksummed GridFS history representation.
    file.agent_steps.insert(
        "large".into(),
        AgentStep {
            cma_attempts: vec![],
            version: 1,
            claims_revision: 1,
            progress: serde_json::json!({"answer":"x".repeat(600_000)}),
        },
    );
    RefereeStore::insert(store, &file).await.unwrap();
    let read = RefereeStore::get(store, &file.id).await.unwrap().unwrap();
    assert_eq!(read.research_obligations, file.research_obligations);
    let audit = store.storage_audit().await.unwrap();
    assert!(!audit.orphan_files.contains(&solution.id));
    assert!(!audit.orphan_files.contains(&module.id));
    store.collect_orphan_files_offline().await.unwrap();
    assert!(BlobStore::get(store, &solution.id).await.unwrap().is_some());
    assert!(BlobStore::get(store, &module.id).await.unwrap().is_some());
    db.drop().await;
}

#[tokio::test]
async fn binding_global_admission_is_atomic_idempotent_and_expires() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let s = &db.store;
    let person = PersonId::from("binding-person");
    let now = Utc::now();
    let outcomes = futures::future::join_all((0..8).map(|n| {
        let key = format!("summary-{n}:request");
        let person = person.clone();
        async move { RefereeStore::admit_binding_submission(s, &person, &key, now).await }
    }))
    .await;
    assert_eq!(outcomes.iter().filter(|r| r.is_ok()).count(), 5);
    let first = outcomes.iter().position(|r| r.is_ok()).unwrap();
    RefereeStore::admit_binding_submission(s, &person, &format!("summary-{first}:request"), now)
        .await
        .unwrap();
    assert!(
        RefereeStore::admit_binding_submission(s, &person, "different-summary", now)
            .await
            .is_err()
    );
    RefereeStore::admit_binding_submission(
        s,
        &person,
        "different-summary",
        now + chrono::Duration::hours(25),
    )
    .await
    .unwrap();
    db.drop().await;
}
#[tokio::test]
async fn binding_directory_projects_small_metadata_from_checksumming_gridfs_history() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let s = &db.store;
    let mut file = RefereeFile::new("binding-history".into());
    file.binding_boards.push(BindingBoard {
        id: "board".into(),
        target: BindingTarget {
            subject: CoverageSubject {
                submission: file.id.clone(),
                version: 1,
                claims_revision: 1,
                round: 1,
                claim: "C1".into(),
                source_digest: "fixture".into(),
                claim_digest: "fixture".into(),
            },
            statement: "Authorized fixture".into(),
            sources: vec![],
        },
        context: "context".into(),
        license: BINDING_LICENSE.into(),
        consent: BINDING_SHARING_CONSENT.into(),
        authorized_by: "author".into(),
        authorized_at: Utc::now(),
        receipt_ids: vec![],
        events: vec![BindingEvent::Revoked {
            by: "author".into(),
            reason: "x".repeat(600_000),
            at: Utc::now(),
        }],
    });
    RefereeStore::insert(s, &file).await.unwrap();
    let doc = s
        .raw(REFEREE_FILES)
        .find_one(doc! {"id":file.id.as_str()})
        .await
        .unwrap()
        .unwrap();
    assert_eq!(doc.get_str("storage_format"), Ok("gridfs-json-v1"));
    assert_eq!(doc.get_bool("binding_directory"), Ok(true));
    assert!(doc.get("binding_boards").is_none());
    let page = RefereeStore::binding_sources(s, 1, None).await.unwrap();
    assert_eq!(page.items, vec![file.id.clone()]);
    assert_eq!(
        RefereeStore::get(s, &file.id)
            .await
            .unwrap()
            .unwrap()
            .binding_boards,
        file.binding_boards
    );
    let snapshot: BlobRef =
        super::from_document(doc.get_document("snapshot").unwrap().clone()).unwrap();
    BlobStore::discard(s, &snapshot.id).await.unwrap();
    assert!(RefereeStore::get(s, &file.id).await.is_err());
    db.drop().await;
}

#[tokio::test]
async fn feedback_history_retains_payload_and_observation_blobs_in_offline_collection() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let s = &db.store;
    let payload = BlobStore::put(s, b"exact authorized payload", "application/json")
        .await
        .unwrap();
    let evidence = BlobStore::put(s, b"exact observation evidence", "application/json")
        .await
        .unwrap();
    let orphan = BlobStore::put(s, b"unreferenced retry blob", "application/json")
        .await
        .unwrap();
    let mut file = RefereeFile::new("feedback-history".into());
    let now = Utc::now();
    file.feedback_proposals.push(FeedbackProposal {
        id: "proposal".into(),
        digest: format!("sha256:{}", payload.sha256),
        producer: "fixture".into(),
        source: FeedbackSource {
            submission: file.id.clone(),
            record: "WP-2026-0001".into(),
            version: 1,
            claims_revision: 1,
            source_digest: "fixture".into(),
        },
        kind: FeedbackKind::OpenProblem { claim: "C1".into() },
        payload: payload.clone(),
        required_signers: vec!["author".into()],
        prepared_by: "author".into(),
        prepared_at: now,
        preparation_consent: FEEDBACK_PREPARATION_CONSENT.into(),
        events: vec![FeedbackEvent::Observed {
            observation: Box::new(FeedbackObservation {
                request: "fixture".into(),
                pull_request: 9,
                upstream_repository: "the-omega-institute/trureturing".into(),
                upstream_base: String::new(),
                reference_state: "unavailable".into(),
                merge_commit: None,
                merged_at: None,
                consumed_source_commit: String::new(),
                consumed_source_tree: String::new(),
                snapshot: String::new(),
                index_revision: String::new(),
                merge_in_consumed_source: false,
                declarations: vec![],
                evidence: evidence.clone(),
                observed_at: now,
                limits: vec!["x".repeat(600_000)],
            }),
        }],
    });
    RefereeStore::insert(s, &file).await.unwrap();
    let doc = s
        .raw(REFEREE_FILES)
        .find_one(doc! {"id":file.id.as_str()})
        .await
        .unwrap()
        .unwrap();
    assert_eq!(doc.get_str("storage_format"), Ok("gridfs-json-v1"));
    assert_eq!(doc.get_bool("feedback_directory"), Ok(true));
    assert!(doc.get("feedback_proposals").is_none());
    let loaded = RefereeStore::get(s, &file.id).await.unwrap().unwrap();
    assert_eq!(loaded.feedback_proposals, file.feedback_proposals);
    assert_eq!(
        RefereeStore::feedback_sources(s, 1, None)
            .await
            .unwrap()
            .items,
        vec![file.id]
    );
    s.raw("papers.files").update_many(doc!{},doc!{"$set":{"uploadDate":mongodb::bson::DateTime::from_chrono(now-chrono::Duration::days(10))}}).await.unwrap();
    let audit = s.storage_audit().await.unwrap();
    assert!(audit.missing_files.is_empty());
    assert!(audit.orphan_files.contains(&orphan.id));
    assert!(!audit.orphan_files.contains(&payload.id));
    assert!(!audit.orphan_files.contains(&evidence.id));
    db.drop().await;
}

#[tokio::test]
async fn review_summary_index_backfills_legacy_histories_and_fences_new_rounds() {
    let Some(database) = TestDb::open().await else {
        return;
    };
    let store = &database.store;
    for large in [false, true] {
        let mut file = RefereeFile::new(
            if large {
                "summary-large"
            } else {
                "summary-inline"
            }
            .into(),
        );
        file.rounds.push(serde_json::from_value(serde_json::json!({
            "number":1,"version":1,"claims_revision":2,"started_at":Utc::now(),
            "referee":{"state":{"state":"failed","reason":"Saved earlier failure","at":Utc::now()}},
            "advice":{"state":{"state":"skipped","reason":"No report"}},
            "letter":{"state":{"state":"skipped","reason":"No report"}}
        })).unwrap());
        if large {
            file.agent_steps.insert(
                "large-step".into(),
                AgentStep {
                    cma_attempts: vec![],
                    version: 1,
                    claims_revision: 2,
                    progress: serde_json::json!({"answer":"x".repeat(600_000)}),
                },
            );
        }
        RefereeStore::insert(store, &file).await.unwrap();
        let before = store
            .raw(REFEREE_FILES)
            .find_one(doc! {"id":file.id.as_str()})
            .await
            .unwrap()
            .unwrap();
        assert!(before.contains_key("review_status_v1"));
        assert_eq!(
            store.interrupted_candidates(1).await.unwrap(),
            [file.id.clone()]
        );
        // Legacy read derives only the new index, retaining revision and exact history.
        store
            .raw(REFEREE_FILES)
            .update_one(
                doc! {"id":file.id.as_str()},
                doc! {"$unset":{"review_status_v1":""}},
            )
            .await
            .unwrap();
        let expected = file.summary_for(Some(1), 2);
        assert!(expected.interrupted);
        assert_eq!(
            store.interrupted_candidates(1).await.unwrap(),
            [file.id.clone()]
        );
        assert_eq!(
            RefereeStore::summary(store, &file.id, Some(1), 2)
                .await
                .unwrap(),
            expected
        );
        assert_eq!(
            RefereeStore::get(store, &file.id).await.unwrap(),
            Some(file.clone())
        );
        let after = store
            .raw(REFEREE_FILES)
            .find_one(doc! {"id":file.id.as_str()})
            .await
            .unwrap()
            .unwrap();
        assert_eq!(before, after);
        let old_index = after.get_document("review_status_v1").unwrap().clone();
        let mut next = file.rounds[0].clone();
        next.number = 2;
        next.referee = Step::pending();
        file.rounds.push(next);
        RefereeStore::replace(store, &file, 0).await.unwrap();
        file.revision = 1;
        let current = file.summary_for(Some(1), 2);
        assert!(current.in_progress && !current.interrupted);
        assert!(store.interrupted_candidates(1).await.unwrap().is_empty());
        assert_eq!(
            RefereeStore::summary(store, &file.id, Some(1), 2)
                .await
                .unwrap(),
            current
        );
        assert_eq!(
            RefereeStore::summary(store, &file.id, Some(2), 2)
                .await
                .unwrap()
                .round,
            None
        );
        // An index from an older revision cannot hide the newly admitted round.
        store
            .raw(REFEREE_FILES)
            .update_one(
                doc! {"id":file.id.as_str()},
                doc! {"$set":{"review_status_v1":old_index}},
            )
            .await
            .unwrap();
        assert_eq!(
            RefereeStore::summary(store, &file.id, Some(1), 2)
                .await
                .unwrap(),
            current
        );
        let header = store
            .raw(REFEREE_FILES)
            .find_one(doc! {"id":file.id.as_str()})
            .await
            .unwrap()
            .unwrap();
        // A new store reads only the index, even when the report body is unavailable.
        // The full report still refuses missing/corrupted evidence.
        if large {
            let snapshot: BlobRef =
                from_document(header.get_document("snapshot").unwrap().clone()).unwrap();
            BlobStore::discard(store, &snapshot.id).await.unwrap();
        } else {
            store
                .raw(REFEREE_FILES)
                .update_one(
                    doc! {"id":file.id.as_str()},
                    doc! {"$set":{"rounds":"invalid"}},
                )
                .await
                .unwrap();
        }
        let reopened = MongoStore::connect(
            &std::env::var("WISHPOOL_TEST_MONGODB_URI").unwrap(),
            &database.name,
        )
        .await
        .unwrap();
        assert_eq!(
            RefereeStore::summary(&reopened, &file.id, Some(1), 2)
                .await
                .unwrap(),
            current
        );
        assert!(RefereeStore::get(&reopened, &file.id).await.is_err());
    }
    database.drop().await;
}

#[tokio::test]
async fn manuscript_delivery_identity_is_unique_persistent_and_legacy_safe() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let mut first = submission("manuscript-one", "author", SubmissionStatus::Draft);
    first.manuscript = Some(ManuscriptIdentity {
        key: "stable-owner-work-purpose".into(),
        producer: "paper".into(),
        work_id: "note-a".into(),
    });
    let mut duplicate = first.clone();
    duplicate.id = "manuscript-two".into();
    let (a, b) = tokio::join!(
        SubmissionStore::insert(&db.store, &first),
        SubmissionStore::insert(&db.store, &duplicate)
    );
    assert_ne!(a.is_ok(), b.is_ok());
    let winner = SubmissionStore::manuscript(&db.store, "stable-owner-work-purpose")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(winner.id, if a.is_ok() { first.id } else { duplicate.id });
    let restarted = MongoStore {
        client: db.store.client.clone(),
        db: db.store.db.clone(),
    };
    assert_eq!(
        SubmissionStore::manuscript(&restarted, "stable-owner-work-purpose")
            .await
            .unwrap()
            .unwrap(),
        winner
    );
    for id in ["legacy-a", "legacy-b"] {
        SubmissionStore::insert(
            &db.store,
            &submission(id, "author", SubmissionStatus::Draft),
        )
        .await
        .unwrap();
    }
    assert_eq!(
        SubmissionStore::active_count(&db.store, &"author".into())
            .await
            .unwrap(),
        3
    );
    db.drop().await;
}

#[tokio::test]
async fn formalization_recovery_preserves_queued_backoff() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let s = &db.store;
    ReviewQueue::enqueue(s, &"proof".into(), JobKind::AgentAttempt)
        .await
        .unwrap();
    let job = JobLease::claim(s).await.unwrap().unwrap();
    JobLease::defer(s, &job, std::time::Duration::from_secs(900))
        .await
        .unwrap();
    let before = s
        .raw(REVIEW_JOBS)
        .find_one(doc! { "kind": "agent_attempt" })
        .await
        .unwrap()
        .unwrap();
    ReviewQueue::enqueue(s, &"proof".into(), JobKind::AgentAttempt)
        .await
        .unwrap();
    let after = s
        .raw(REVIEW_JOBS)
        .find_one(doc! { "kind": "agent_attempt" })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(before, after);
    assert!(JobLease::claim(s).await.unwrap().is_none());
    db.drop().await;
}

#[tokio::test]
async fn research_graph_persists_source_observations_and_rechecks_live_visibility() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let memory = Arc::new(mathesis_core::memory::MemoryStores::default());
    let mut ports = memory.ports(Arc::new(SystemClock), Arc::new(LatexReader));
    let shared = Arc::new(db.store.clone());
    ports.submissions = shared.clone();
    ports.records = shared.clone();
    ports.blobs = shared;
    let app = App::new(ports, Policy::default(), BTreeSet::new());
    let author = app
        .ensure_service_account(&"synthetic-author".into(), "A. Synthetic", Role::Endorser)
        .await
        .unwrap();
    let mut sources = vec![];
    for n in 1..=2 {
        let source = format!(
            r"\documentclass{{article}}
\title{{Synthetic manuscript {n}}}\author{{A. Synthetic}}
\begin{{document}}\cite{{old}}
\begin{{theorem}}A synthetic theorem.\end{{theorem}}\begin{{proof}}Synthetic proof.\end{{proof}}
\begin{{thebibliography}}{{9}}\bibitem{{old}}E. Earlier, İpek Earlier, HATİCE ÇELİK and Ali İpek, An old result: On İdeals (1901). \doi{{10.1234/OLD}}\end{{thebibliography}}
\end{{document}}"
        );
        let metadata:NewPaper=serde_json::from_value(serde_json::json!({
            "title":format!("Synthetic manuscript {n}"),"processing_consent":"ai-review-request-2026-10-29",
            "ai_disclosure":{"level":"none","statement":"Synthetic local fixture"},"authors":[{"name":"A. Synthetic"}]
        })).unwrap();
        let mut s = app
            .submit_paper(
                &author,
                metadata,
                Upload {
                    filename: "main.tex".into(),
                    bytes: source.into_bytes(),
                },
            )
            .await
            .unwrap();
        let id = RecordId::from(format!("WP-2026-{n:04}"));
        s.status = SubmissionStatus::Accepted { record: id.clone() };
        let expected = s.revision;
        s.revision += 1;
        SubmissionStore::replace(&db.store, &s, expected)
            .await
            .unwrap();
        // Synthetic publication fixture only: no real review/publication endpoint.
        RecordStore::insert(
            &db.store,
            &Record {
                id,
                kind: s.kind,
                publication: Some(Box::new(s.clone())),
                submission: s.id.clone(),
                title: s.title.clone(),
                authors: s.authors.clone(),
                basis: mathesis_core::policy::AdmissionBasis::EscapeWitness,
                accepted_by: "test-fixture".into(),
                accepted_at: Utc::now(),
            },
        )
        .await
        .unwrap();
        sources.push(s);
    }
    // More unrelated inputs than the old 500-record focus window. They cannot
    // consume search/focus pages. These are isolated local synthetic records.
    let mut unrelated_submissions = Vec::new();
    let mut unrelated_records = Vec::new();
    for n in 3..=553 {
        let mut current = sources[0].clone();
        current.id = SubmissionId::from(format!("unrelated-{n}"));
        current.title = format!("Unrelated manuscript {n}");
        if n <= 35 {
            let reference = &mut current.versions[0]
                .bibliography
                .as_mut()
                .unwrap()
                .references[0];
            reference.doi = Some("10.1234/old-extra".into());
            reference.title = Some("Unrelated citation".into());
            reference.raw = "Unrelated citation".into();
            reference.authors.clear();
        } else {
            current.versions[0].bibliography = None;
        }
        let id = RecordId::from(format!("WP-2026-{n:04}"));
        current.status = SubmissionStatus::Accepted { record: id.clone() };
        let record = Record {
            id,
            kind: current.kind,
            publication: Some(Box::new(current.clone())),
            submission: current.id.clone(),
            title: current.title.clone(),
            authors: current.authors.clone(),
            basis: mathesis_core::policy::AdmissionBasis::EscapeWitness,
            accepted_by: "test-fixture".into(),
            accepted_at: Utc::now(),
        };
        unrelated_submissions.push(mongodb::bson::to_document(&current).unwrap());
        unrelated_records.push(mongodb::bson::to_document(&record).unwrap());
    }
    db.store
        .raw(SUBMISSIONS)
        .insert_many(unrelated_submissions)
        .await
        .unwrap();
    db.store
        .raw(RECORDS)
        .insert_many(unrelated_records)
        .await
        .unwrap();
    // Exercise the actual Mongo and memory adapters/App on identical inputs.
    // The Unicode bibliography above comes through the real LatexReader.
    for document in db
        .store
        .raw(SUBMISSIONS)
        .find(doc! {})
        .await
        .unwrap()
        .try_collect::<Vec<_>>()
        .await
        .unwrap()
    {
        SubmissionStore::insert(
            memory.as_ref(),
            &from_document::<Submission>(document).unwrap(),
        )
        .await
        .unwrap();
    }
    for document in db
        .store
        .raw(RECORDS)
        .find(doc! {})
        .await
        .unwrap()
        .try_collect::<Vec<_>>()
        .await
        .unwrap()
    {
        RecordStore::insert(memory.as_ref(), &from_document::<Record>(document).unwrap())
            .await
            .unwrap();
    }
    let memory_app = App::new(
        memory.ports(Arc::new(SystemClock), Arc::new(LatexReader)),
        Policy::default(),
        BTreeSet::new(),
    );
    let restarted = MongoStore::connect(
        &std::env::var("WISHPOOL_TEST_MONGODB_URI").unwrap(),
        &db.name,
    )
    .await
    .unwrap();
    let persisted = SubmissionStore::get(&restarted, &sources[0].id)
        .await
        .unwrap()
        .unwrap();
    let bibliography = persisted.versions[0].bibliography.as_ref().unwrap();
    assert!(bibliography.references[0].raw.contains("E. Earlier"));
    assert_eq!(
        bibliography.references[0].doi.as_deref(),
        Some("10.1234/OLD")
    );
    let query = || mathesis_core::app::ResearchGraphQuery {
        focus: Some("doi:10.1234/old".into()),
        ..Default::default()
    };
    let graph = app.research_graph(query()).await.unwrap();
    assert_eq!(graph.nodes.len(), 3);
    assert_eq!(graph.edges.len(), 2);
    assert!(graph.nodes.iter().all(|n| !n.id.contains("sha256")));
    assert!(graph.next_before.is_none());
    assert_eq!(graph.coverage.len(), 2);
    assert!(graph.edges.iter().all(|e| !e.display_text.contains(r"\bibitem") && e.display_text.contains("E. Earlier")));
    // Candidate selection + domain confirmation both precede pagination.
    // Text search, typed DOI, exact focus and reopening discovered identity agree.
    for q in [
        "An old result",
        "E. Earlier",
        "10.1234/old",
        "DOI: 10.1234/OLD",
        "İpek Earlier",
        "hati",
        "on i",
        "Ali I",
        "HATİCE ÇELİK",
        "i\u{307}pek",
    ] {
        let selection = ResearchSearch::from_text(q);
        assert!(
            selection.matches_source(&RecordId::from("WP-2026-0001"), &sources[0]),
            "domain: {q}"
        );
        let page = RecordStore::search_research(&db.store, &selection, 1, None)
            .await
            .unwrap();
        let memory_page = RecordStore::search_research(memory.as_ref(), &selection, 1, None)
            .await
            .unwrap();
        assert_eq!(page.items, memory_page.items, "Mongo/memory records: {q}");
        assert_eq!(
            page.next_before, memory_page.next_before,
            "Mongo/memory cursor: {q}"
        );
        assert_eq!(page.items.len(), 1, "{q}");
        assert_eq!(page.items[0].id.as_str(), "WP-2026-0002");
        assert_eq!(page.next_before.as_deref(), Some("WP-2026-0002"));
        let first = app
            .research_graph(mathesis_core::app::ResearchGraphQuery {
                q: Some(q.into()),
                limit: Some(1),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(first.edges.len(), 1, "{q}");
        let memory_first = memory_app
            .research_graph(mathesis_core::app::ResearchGraphQuery {
                q: Some(q.into()),
                limit: Some(1),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(
            serde_json::to_value(&first).unwrap(),
            serde_json::to_value(&memory_first).unwrap(),
            "Mongo/memory App: {q}"
        );
        let second = app
            .research_graph(mathesis_core::app::ResearchGraphQuery {
                q: Some(q.into()),
                before: first.next_before,
                limit: Some(1),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(second.edges.len(), 1);
        assert!(second.next_before.is_none());
        assert_eq!(second.edges[0].record.as_str(), "WP-2026-0001");
        let memory_second = memory_app
            .research_graph(mathesis_core::app::ResearchGraphQuery {
                q: Some(q.into()),
                before: memory_first.next_before,
                limit: Some(1),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(
            serde_json::to_value(&second).unwrap(),
            serde_json::to_value(&memory_second).unwrap(),
            "Mongo/memory second page: {q}"
        );
        let reopened = app
            .research_graph(mathesis_core::app::ResearchGraphQuery {
                focus: Some(second.edges[0].to.clone()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(reopened.edges.len(), 2);
    }
    // New private source metadata never leaks through the immutable record.
    let mut revised = sources[0].clone();
    let mut version = revised.versions[0].clone();
    version.number = 2;
    version.bibliography.as_mut().unwrap().references[0].doi = Some("10.1234/private".into());
    revised.versions.push(version);
    revised.title = "PRIVATE REVISION TITLE".into();
    revised.status = SubmissionStatus::Draft;
    let expected = revised.revision;
    revised.revision += 1;
    SubmissionStore::replace(&db.store, &revised, expected)
        .await
        .unwrap();
    SubmissionStore::replace(memory.as_ref(), &revised, expected)
        .await
        .unwrap();
    assert!(
        !serde_json::to_string(&app.research_graph(query()).await.unwrap())
            .unwrap()
            .contains("PRIVATE")
    );
    for value in ["PRIVATE REVISION TITLE", "10.1234/private"] {
        let graph = app
            .research_graph(mathesis_core::app::ResearchGraphQuery {
                q: Some(value.into()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert!(graph.nodes.is_empty());
        assert!(graph.coverage.is_empty());
        let memory_graph = memory_app
            .research_graph(mathesis_core::app::ResearchGraphQuery {
                q: Some(value.into()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(
            serde_json::to_value(&graph).unwrap(),
            serde_json::to_value(memory_graph).unwrap()
        );
    }
    // Live visibility must be checked before adapter pagination as well as projection.
    let mut hidden = sources[1].clone();
    hidden.analysis_visibility = Visibility::Private;
    let expected = hidden.revision;
    hidden.revision += 1;
    SubmissionStore::replace(&db.store, &hidden, expected)
        .await
        .unwrap();
    SubmissionStore::replace(memory.as_ref(), &hidden, expected)
        .await
        .unwrap();
    let page = RecordStore::search_research(
        &db.store,
        &ResearchSearch::Identity("doi:10.1234/old".into()),
        1,
        None,
    )
    .await
    .unwrap();
    assert_eq!(page.items[0].id.as_str(), "WP-2026-0001");
    assert!(page.next_before.is_none());
    let graph = app.research_graph(query()).await.unwrap();
    assert_eq!(graph.nodes.len(), 2);
    assert_eq!(graph.edges.len(), 1);
    assert_eq!(graph.edges[0].version, 1);
    assert_eq!(
        serde_json::to_value(&graph).unwrap(),
        serde_json::to_value(memory_app.research_graph(query()).await.unwrap()).unwrap()
    );
    let unicode_graph = app
        .research_graph(mathesis_core::app::ResearchGraphQuery {
            q: Some("hati".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(unicode_graph.edges.len(), 1);
    assert_eq!(unicode_graph.edges[0].version, 1);
    revised.analysis_visibility = Visibility::Private;
    let expected = revised.revision;
    revised.revision += 1;
    SubmissionStore::replace(&db.store, &revised, expected)
        .await
        .unwrap();
    SubmissionStore::replace(memory.as_ref(), &revised, expected)
        .await
        .unwrap();
    assert!(app.research_graph(query()).await.unwrap().nodes.is_empty());
    // Legacy accepted input without a record snapshot remains discoverable,
    // without rewriting its serialized document or source digest.
    let mut legacy = sources[0].clone();
    legacy.id = SubmissionId::from("legacy-public-source");
    let legacy_id = RecordId::from("WP-2025-0001");
    legacy.status = SubmissionStatus::Accepted {
        record: legacy_id.clone(),
    };
    SubmissionStore::insert(&db.store, &legacy).await.unwrap();
    SubmissionStore::insert(memory.as_ref(), &legacy)
        .await
        .unwrap();
    let legacy_record = Record {
        id: legacy_id,
        publication: None,
        submission: legacy.id.clone(),
        kind: legacy.kind,
        title: legacy.title.clone(),
        authors: legacy.authors.clone(),
        basis: mathesis_core::policy::AdmissionBasis::EscapeWitness,
        accepted_by: "test-fixture".into(),
        accepted_at: Utc::now(),
    };
    RecordStore::insert(&db.store, &legacy_record)
        .await
        .unwrap();
    RecordStore::insert(memory.as_ref(), &legacy_record)
        .await
        .unwrap();
    assert_eq!(app.research_graph(query()).await.unwrap().edges.len(), 1);
    let saved = SubmissionStore::get(&db.store, &legacy.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        serde_json::to_value(&saved).unwrap(),
        serde_json::to_value(&legacy).unwrap()
    );
    for value in [
        "hati",
        "on i",
        "Ali I",
        "HATİCE ÇELİK",
        "10.1234/OLD",
        "math/0301234v2",
        "absent citation",
    ] {
        let selection = ResearchSearch::from_text(value);
        let mongo_page = RecordStore::search_research(&db.store, &selection, 1, None)
            .await
            .unwrap();
        let memory_page = RecordStore::search_research(memory.as_ref(), &selection, 1, None)
            .await
            .unwrap();
        assert_eq!(
            mongo_page.items, memory_page.items,
            "legacy/private records: {value}"
        );
        assert_eq!(
            mongo_page.next_before, memory_page.next_before,
            "legacy/private cursor: {value}"
        );
        let query = || mathesis_core::app::ResearchGraphQuery {
            q: Some(value.into()),
            ..Default::default()
        };
        let graph = app.research_graph(query()).await.unwrap();
        let memory_graph = memory_app.research_graph(query()).await.unwrap();
        assert_eq!(
            serde_json::to_value(&graph).unwrap(),
            serde_json::to_value(memory_graph).unwrap(),
            "legacy/private App: {value}"
        );
        assert_eq!(
            graph.edges.len(),
            usize::from(!["math/0301234v2", "absent citation"].contains(&value)),
            "legacy/private match: {value}"
        );
    }
    db.drop().await;
}

#[tokio::test]
async fn collected_exposition_cas_upgrades_legacy_records_without_touching_delivery() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let version: CollectedVersion = serde_json::from_value(serde_json::json!({
        "id":"test-collection-version", "owner":"publisher", "request_digest":"immutable-reviewed-request", "published_on":Utc::now(),
        "pdf":{"id":"pdf", "bytes":10,"sha256":"a".repeat(64)},
        "source":{"id":"source", "bytes":20,"sha256":"b".repeat(64)},
        "delivery":{"schema":"mathesis.pre-reviewed-delivery.v1", "producer":"publisher", "work_id":"a-note", "version":1,
          "previous_version":null,"authorize_publication":true,
          "paper":{"title":"A note", "abstract":"A bound on gaps", "authors":[{"name":"Original Author"}],"license":"CC-BY-4.0"},
          "review":{"verdict":"PASS","pdf_sha256":"a".repeat(64),"source_sha256":"b".repeat(64),"record":{"private_review":"preserved"}}}
    })).unwrap();
    let mut legacy = to_document(&version).unwrap();
    legacy.remove("explanation");
    legacy.remove("archive");
    db.store
        .raw(collected::COLLECTION)
        .insert_one(legacy)
        .await
        .unwrap();
    let job_id = SubmissionId::from("collected:a-note:1");
    ReviewQueue::enqueue(&db.store, &job_id, JobKind::CollectedExplanation)
        .await
        .unwrap();
    assert!(
        db.store
            .claim_delivered_explanation()
            .await
            .unwrap()
            .is_none()
    );
    let value = CollectedExplanation {
        revision: 1,
        text: Some(PlainLanguageText {
            en: "A reading guide.".into(),
            zh: "论文解读。".into(),
        }),
        progress: serde_json::json!({"answer":"saved"}),
        generator: Some("operator".into()),
        prepared_at: Some(Utc::now()),
    };
    db.store
        .save_explanation("a-note", 1, &value, 0)
        .await
        .unwrap();
    assert!(matches!(
        db.store.save_explanation("a-note", 1, &value, 0).await,
        Err(CoreError::StaleRevision { .. })
    ));
    let mut saved = CollectedPaperStore::get(&db.store, "a-note", Some(1))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(saved.explanation, value);
    let job = db
        .store
        .claim_delivered_explanation()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(job.submission, job_id);
    assert_eq!(job.attempts, 1);
    db.store.complete(&job).await.unwrap();
    let index = CollectedSourceIndex {
        results: Some(CollectedResults {
            statements: vec![CollectedStatement {
                id: "s1".into(),
                kind: ClaimKind::Theorem,
                name: "Theorem".into(),
                title: Some("A bound".into()),
                statement: "For every $n$, $g(n) \u{2264} 2$.".into(),
                section: Some("Main result".into()),
            }],
            connections: vec![],
            macros: [("\\gap".into(), "g".into())].into(),
        }),
        revision: 1,
        source_sha256: saved.source.sha256.clone(),
        bibliography: Some(Bibliography {
            method: "source_test".into(),
            references: vec![BibliographicReference {
                key: "prior".into(),
                title: Some("An old result".into()),
                authors: vec!["Earlier mathematician".into()],
                year: None,
                doi: Some("10.1234/old".into()),
                arxiv: None,
                url: None,
                source_location: "main.tex".into(),
                raw: "An old result".into(),
                raw_truncated: false,
            }],
            limitations: vec![],
        }),
        limitations: vec![],
    };
    db.store
        .save_source_index("a-note", 1, &index, 0)
        .await
        .unwrap();
    assert!(matches!(
        db.store.save_source_index("a-note", 1, &index, 0).await,
        Err(CoreError::StaleRevision { .. })
    ));
    let mut changed = index.clone();
    changed.revision = 2;
    changed.source_sha256 = "c".repeat(64);
    assert!(matches!(
        db.store.save_source_index("a-note", 1, &changed, 1).await,
        Err(CoreError::StaleRevision { .. })
    ));
    let matches = CollectedPaperStore::search_research(
        &db.store,
        &ResearchSearch::Identity("doi:10.1234/old".into()),
        1,
        None,
    )
    .await
    .unwrap();
    assert_eq!(matches.items.len(), 1);
    assert_eq!(matches.items[0].delivery.work_id, "a-note");
    saved = CollectedPaperStore::get(&db.store, "a-note", Some(1))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(saved.source_index.as_ref(), Some(&index));
    saved.source_index = None;
    saved.explanation = CollectedExplanation::default();
    assert_eq!(saved, version);
    let archive = CollectedArchive {
        citation: ArchiveCitation {
            doi: "10.5281/zenodo.123".into(),
            concept_doi: Some("10.5281/zenodo.122".into()),
        },
        pdf_sha256: saved.pdf.sha256.clone(),
        source_sha256: saved.source.sha256.clone(),
        checked_at: Utc::now(),
    };
    let mut wrong = archive.clone();
    wrong.source_sha256 = "0".repeat(64);
    assert!(db.store.attach_archive("a-note", 1, &wrong).await.is_err());
    let (first, retry) = tokio::join!(
        db.store.attach_archive("a-note", 1, &archive),
        db.store.attach_archive("a-note", 1, &archive)
    );
    first.unwrap();
    retry.unwrap();
    let mut conflict = archive.clone();
    conflict.citation.doi = "10.5281/zenodo.124".into();
    assert!(
        db.store
            .attach_archive("a-note", 1, &conflict)
            .await
            .is_err()
    );
    let mut enriched = CollectedPaperStore::get(&db.store, "a-note", Some(1))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(enriched.archive.as_ref(), Some(&archive));
    enriched.archive = None;
    enriched.source_index = None;
    enriched.explanation = CollectedExplanation::default();
    assert_eq!(enriched, version);
    db.drop().await;
}

#[tokio::test]
async fn collected_problems_read_each_work_at_its_latest_stored_version_across_pages() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let memory = Arc::new(mathesis_core::memory::MemoryStores::default());
    let mut ports = memory.ports(Arc::new(SystemClock), Arc::new(LatexReader));
    ports.collected = Arc::new(db.store.clone());
    let app = App::new(ports, Policy::default(), BTreeSet::new());
    fn version(sequence: u32, work: &str, n: u32, named: bool) -> CollectedVersion {
        let problems = if named {
            serde_json::json!([{"name":"A poser's conjecture in OEIS A123456","source":{"kind":"oeis","locator":"A123456"}}])
        } else {
            serde_json::json!([])
        };
        serde_json::from_value(serde_json::json!({
            "id":format!("version-{sequence:04}"), "owner":"publisher",
            "request_digest":format!("request-{sequence}"), "published_on":Utc::now(),
            "pdf":{"id":"pdf", "bytes":10,"sha256":"a".repeat(64)},
            "source":{"id":"source", "bytes":20,"sha256":"b".repeat(64)},
            "delivery":{"schema":"mathesis.pre-reviewed-delivery.v1", "producer":"outreach", "work_id":work, "version":n,
              "previous_version":(n > 1).then(|| n - 1),"authorize_publication":true,
              "paper":{"title":format!("{work} v{n}"), "abstract":"A bound on gaps", "authors":[{"name":"Original Author"}],
                "license":"CC-BY-4.0", "problems":problems},
              "review":{"verdict":"PASS","pdf_sha256":"a".repeat(64),"source_sha256":"b".repeat(64),"record":{"private_review":"preserved"}}}
        })).unwrap()
    }
    // More works than one store page, stored in an order unrelated to their identities.
    for i in 0..101 {
        let work = format!("note-{:03}", (i * 37) % 101 + 1);
        CollectedPaperStore::insert(&db.store, &version(i, &work, 1, true))
            .await
            .unwrap();
    }
    CollectedPaperStore::insert(&db.store, &version(200, "note-001", 2, true))
        .await
        .unwrap();
    CollectedPaperStore::insert(&db.store, &version(201, "note-002", 2, false))
        .await
        .unwrap();

    let listing = app.list_research_problems(None, None).await.unwrap();
    assert_eq!(listing.items.len(), 1);
    assert_eq!(listing.items[0].notes, 100);
    let id = &listing.items[0].id;
    let mut works = vec![];
    let mut before = None;
    loop {
        let page = app
            .research_problem_page(id, before.as_deref())
            .await
            .unwrap();
        assert_eq!(page.summary.notes, 100);
        assert!(page.collected_notes.len() <= 25);
        works.extend(
            page.collected_notes
                .into_iter()
                .map(|n| (n.work, n.version)),
        );
        before = page.next_before;
        if before.is_none() {
            break;
        }
    }
    let expected: Vec<_> = (1..=101)
        .rev()
        .filter(|n| *n != 2)
        .map(|n| (format!("note-{n:03}"), if n == 1 { 2 } else { 1 }))
        .collect();
    assert_eq!(works, expected);
    // Earlier versions stay readable; only a still-named problem keeps its link.
    let kept = app.collected_paper("note-001", Some(1)).await.unwrap();
    assert_eq!(&kept.problem_links[0].as_ref().unwrap().id, id);
    let dropped = app.collected_paper("note-002", Some(1)).await.unwrap();
    assert_eq!(dropped.paper.problems.len(), 1);
    assert_eq!(dropped.problem_links, vec![None]);
    db.drop().await;
}

#[tokio::test]
async fn author_search_matches_either_written_form_like_the_memory_adapter() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let memory = mathesis_core::memory::MemoryStores::default();
    let stored = [
        vec!["Ma, Haobo", "Zhang, Wenlin"],
        vec!["Haobo Ma", "Wenlin Zhang"],
        vec!["Smith, John, Jr."],
        vec!["张文林"],
        vec!["Mao, Haobo"],
        vec!["Haobo", "Ma"],
        vec!["Ma, Haobo"],
        vec!["Erdős, Paul"],
    ];
    for (n, names) in stored.iter().enumerate() {
        let authors: Vec<Author> = names
            .iter()
            .map(|name| serde_json::from_value(serde_json::json!({ "name": name })).unwrap())
            .collect();
        let mut s = submission(
            &format!("author-sub-{n}"),
            "author",
            SubmissionStatus::Draft,
        );
        s.analysis_visibility = Visibility::Public;
        s.authors = authors.clone();
        let record = Record {
            id: RecordId::format(2026, n as u64 + 1),
            kind: SubmissionKind::Paper,
            title: s.title.clone(),
            authors: authors.clone(),
            submission: s.id.clone(),
            publication: Some(Box::new(s)),
            basis: mathesis_core::policy::AdmissionBasis::EscapeWitness,
            accepted_by: "editor".into(),
            accepted_at: Utc::now(),
        };
        let version: CollectedVersion = serde_json::from_value(serde_json::json!({
            "id": format!("collected-{n}"), "owner":"publisher", "request_digest":"reviewed-request", "published_on":Utc::now(),
            "pdf":{"id":"pdf", "bytes":10,"sha256":"a".repeat(64)},
            "source":{"id":"source", "bytes":20,"sha256":"b".repeat(64)},
            "delivery":{"schema":"mathesis.pre-reviewed-delivery.v1", "producer":"publisher", "work_id":format!("note-{n}"), "version":1,
              "previous_version":null,"authorize_publication":true,
              "paper":{"title":"A note", "abstract":"A bound on gaps", "authors":authors,"license":"CC-BY-4.0"},
              "review":{"verdict":"PASS","pdf_sha256":"a".repeat(64),"source_sha256":"b".repeat(64),"record":{"checked":true}}}
        })).unwrap();
        SubmissionStore::insert(&db.store, record.publication.as_ref().unwrap())
            .await
            .unwrap();
        SubmissionStore::insert(&memory, record.publication.as_ref().unwrap())
            .await
            .unwrap();
        RecordStore::insert(&db.store, &record).await.unwrap();
        RecordStore::insert(&memory, &record).await.unwrap();
        CollectedPaperStore::insert(&db.store, &version)
            .await
            .unwrap();
        CollectedPaperStore::insert(&memory, &version)
            .await
            .unwrap();
    }
    for (author, expected) in [
        ("Haobo Ma", vec![7, 5, 2, 1]),
        ("Ma, Haobo", vec![7, 5, 2, 1]),
        ("haobo MA", vec![7, 5, 2, 1]),
        ("MA,HAOBO", vec![7, 5, 2, 1]),
        ("Wenlin Zhang", vec![2, 1]),
        ("Zhang, Wenlin", vec![2, 1]),
        ("Ma, H", vec![7, 1]),
        ("Ma Haobo", vec![]),
        ("Smith, John", vec![3]),
        ("John Smith", vec![]),
        ("文林", vec![4]),
        ("paul ERDŐS", vec![8]),
        ("ERDŐS, PAUL", vec![8]),
        ("Ma", vec![7, 6, 5, 2, 1]),
        (".*", vec![]),
        ("Ma|Zhang", vec![]),
        ("(Ma", vec![]),
        ("Haobo Ma $where", vec![]),
    ] {
        let q = PaperSearch {
            author: Some(author.into()),
            ..Default::default()
        };
        // Whole result, then one item per page: the same set in the same order.
        let mut pages: Vec<Vec<String>> = vec![];
        for limit in [100, 1] {
            let (mut ids, mut before) = (vec![], None);
            loop {
                let page = RecordStore::search(&db.store, &q, limit, before)
                    .await
                    .unwrap();
                assert!(page.items.len() <= limit as usize);
                ids.extend(page.items.iter().map(|r| r.id.to_string()));
                before = page.next_before;
                if before.is_none() {
                    break;
                }
            }
            pages.push(ids);
        }
        let wanted: Vec<String> = expected
            .iter()
            .map(|n| RecordId::format(2026, *n).to_string())
            .collect();
        assert_eq!(pages[0], wanted, "records for {author:?}");
        assert_eq!(pages[1], wanted, "paged records for {author:?}");
        let in_memory = RecordStore::search(&memory, &q, 100, None).await.unwrap();
        assert_eq!(
            in_memory
                .items
                .iter()
                .map(|r| r.id.to_string())
                .collect::<Vec<_>>(),
            wanted,
            "memory records for {author:?}"
        );
        let works = |listing: mathesis_core::ports::Listing<CollectedVersion>| {
            let mut ids: Vec<_> = listing
                .items
                .into_iter()
                .map(|v| v.delivery.work_id)
                .collect();
            ids.sort();
            ids
        };
        let mut wanted: Vec<String> = expected.iter().map(|n| format!("note-{}", n - 1)).collect();
        wanted.sort();
        assert_eq!(
            works(
                CollectedPaperStore::list(&db.store, &q, 100, None)
                    .await
                    .unwrap()
            ),
            wanted,
            "collected for {author:?}"
        );
        assert_eq!(
            works(
                CollectedPaperStore::list(&memory, &q, 100, None)
                    .await
                    .unwrap()
            ),
            wanted,
            "memory collected for {author:?}"
        );
    }
    // The other filters still select before pagination, and stored names are unchanged.
    let q = PaperSearch {
        author: Some("Haobo Ma".into()),
        kind: Some(SubmissionKind::Conjecture),
        ..Default::default()
    };
    assert!(
        RecordStore::search(&db.store, &q, 100, None)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    let first = RecordStore::get(&db.store, &RecordId::format(2026, 1))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(first.authors[0].name, "Ma, Haobo");
    db.drop().await;
}

#[tokio::test]
async fn a_curated_target_check_is_attached_once_to_its_exact_version() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let target = "import Mathlib\ndef wishpool_target_prop : Prop := ∀ n : ℕ, n = n\n";
    let version = |n: u32| -> CollectedProblemVersion {
        serde_json::from_value(serde_json::json!({
            "id":format!("target-version-{n}"), "owner":"curator", "key":"target-key",
            "request_digest":format!("request-{n}"), "published_on":Utc::now(),
            "delivery":{"schema":"mathesis.collected-problem.v1", "producer":"outreach",
              "problem_id":"target-question", "version":n,
              "previous_version":(n > 1).then(|| n - 1), "authorize_publication":true,
              "problem":{"name":"Question with a target", "statement":"Is $x = x$?",
                "posers":[], "posers_unknown":"The source names no poser.",
                "source":{"kind":"oeis","locator":"A123456"}, "status":"open",
                "status_evidence":[{"url":"https://oeis.org/A123456","checked_on":"2026-11-10",
                  "observed":"Marked as a conjecture."}],
                "source_license":"CC BY-SA 4.0", "license":"CC-BY-SA-4.0",
                "lean_target":{"text":target, "correspondence":"Literal reading."}}}
        }))
        .unwrap()
    };
    let check = |state: &str, reason: &str| -> CuratedTargetCheck {
        serde_json::from_value(serde_json::json!({
            "state":state, "target_digest":"digest-of-the-text",
            "toolchain":"leanprover/lean4:v4.35.0, Mathlib 56a0058", "reason":reason,
            // BSON dates keep milliseconds.
            "checked_at":"2026-11-11T09:00:00.123Z"
        }))
        .unwrap()
    };
    let store = &db.store;
    let (first, second) = (version(1), version(2));
    CollectedProblemStore::insert(store, &first).await.unwrap();
    CollectedProblemStore::insert(store, &second).await.unwrap();
    // The target text and an absent check survive the BSON round trip.
    assert_eq!(
        CollectedProblemStore::get(store, "target-question", Some(1))
            .await
            .unwrap(),
        Some(first.clone())
    );
    assert!(first.target_check.is_none());

    let elaborated = check("elaborated", "Lean checked the imported target");
    CollectedProblemStore::attach_target_check(store, "target-question", 1, &elaborated)
        .await
        .unwrap();
    // The first check stays; a later one for the same version changes nothing.
    CollectedProblemStore::attach_target_check(
        store,
        "target-question",
        1,
        &check("refused", "a later answer"),
    )
    .await
    .unwrap();
    let saved = CollectedProblemStore::get(store, "target-question", Some(1))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(saved.target_check, Some(elaborated));
    assert_eq!(saved.delivery, first.delivery);
    // Only that version carries it; the current version is still unchecked.
    assert_eq!(
        CollectedProblemStore::get(store, "target-question", None)
            .await
            .unwrap(),
        Some(second)
    );
    assert!(matches!(
        CollectedProblemStore::attach_target_check(
            store,
            "target-question",
            3,
            &check("elaborated", "no such version")
        )
        .await,
        Err(CoreError::NotFound { .. })
    ));
}

#[tokio::test]
async fn collected_problem_versions_keep_one_unforked_chain_per_slug_and_library_entry() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    fn version(sequence: u32, slug: &str, key: &str, n: u32) -> CollectedProblemVersion {
        serde_json::from_value(serde_json::json!({
            "id":format!("version-{sequence:04}"), "owner":"curator", "key":key,
            "request_digest":format!("request-{sequence}"), "published_on":Utc::now(),
            "delivery":{"schema":"mathesis.collected-problem.v1", "producer":"outreach",
              "problem_id":slug, "version":n, "previous_version":(n > 1).then(|| n - 1),
              "authorize_publication":true,
              "problem":{"name":format!("Question {slug}"), "statement":"Is $x = y$?",
                "posers":[], "posers_unknown":"The source names no poser.",
                "source":{"kind":"oeis","locator":"A123456"}, "status":"open",
                "status_evidence":[{"url":"https://oeis.org/A123456","checked_on":"2026-11-10",
                  "observed":"Marked as a conjecture."}],
                "source_license":"CC BY-SA 4.0", "license":"CC-BY-SA-4.0"}}
        }))
        .unwrap()
    }
    let store = &db.store;
    let first = version(1, "a-question", "key-a", 1);
    CollectedProblemStore::insert(store, &first).await.unwrap();
    // Dates and optional fields survive the BSON round trip unchanged.
    assert_eq!(
        CollectedProblemStore::get(store, "a-question", None)
            .await
            .unwrap(),
        Some(first.clone())
    );
    // The same version, a fork of its predecessor, a second slug for the same
    // library entry and a second library entry for the same slug are all refused.
    let mut fork = version(2, "a-question", "key-a", 3);
    fork.delivery.previous_version = None;
    let mut second_entry = version(5, "a-question", "key-b", 2);
    second_entry.delivery.previous_version = None;
    for refused in [
        version(3, "a-question", "key-a", 1),
        fork,
        version(4, "another-slug", "key-a", 1),
        second_entry,
    ] {
        assert!(matches!(
            CollectedProblemStore::insert(store, &refused).await,
            Err(CoreError::Conflict(_))
        ));
    }
    let second = version(6, "a-question", "key-a", 2);
    CollectedProblemStore::insert(store, &second).await.unwrap();
    // A later version cannot fork an already succeeded predecessor either.
    let mut late_fork = version(7, "a-question", "key-a", 3);
    late_fork.delivery.previous_version = Some(1);
    assert!(matches!(
        CollectedProblemStore::insert(store, &late_fork).await,
        Err(CoreError::Conflict(_))
    ));
    // Reads return the exact version, or the current one by slug and by key.
    for (version, expected) in [(Some(1), &first), (Some(2), &second), (None, &second)] {
        assert_eq!(
            CollectedProblemStore::get(store, "a-question", version)
                .await
                .unwrap()
                .as_ref(),
            Some(expected)
        );
    }
    assert_eq!(
        CollectedProblemStore::get_by_key(store, "key-a")
            .await
            .unwrap(),
        Some(second.clone())
    );
    assert!(
        CollectedProblemStore::get_by_key(store, "key-missing")
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        CollectedProblemStore::get(store, "a-question", Some(3))
            .await
            .unwrap()
            .is_none()
    );

    // The listing pages every entry once, at its current version, by descending key.
    for i in 0..30 {
        let slug = format!("question-{:02}", (i * 7) % 30);
        let key = format!("key-q{:02}", (i * 7) % 30);
        CollectedProblemStore::insert(store, &version(100 + i, &slug, &key, 1))
            .await
            .unwrap();
    }
    let mut keys = vec![];
    let mut before = None;
    loop {
        let page = CollectedProblemStore::list(store, 12, before)
            .await
            .unwrap();
        assert!(page.items.len() <= 12);
        keys.extend(page.items.into_iter().map(|v| (v.key, v.delivery.version)));
        before = page.next_before;
        if before.is_none() {
            break;
        }
    }
    let mut expected: Vec<_> = (0..30).map(|i| (format!("key-q{i:02}"), 1)).collect();
    expected.push(("key-a".to_owned(), 2));
    expected.sort();
    expected.reverse();
    assert_eq!(keys, expected);
    db.drop().await;
}

#[tokio::test]
async fn curated_problem_collection_is_idempotent_and_public_against_mongo() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let memory = Arc::new(mathesis_core::memory::MemoryStores::default());
    let mut ports = memory.ports(Arc::new(SystemClock), Arc::new(LatexReader));
    ports.collected_problems = Arc::new(db.store.clone());
    let app = App::with_internal_accounts(
        ports,
        Policy::default(),
        BTreeSet::new(),
        20,
        BTreeSet::from([PersonId::from("curator")]),
    );
    let identity = VerifiedIdentity {
        subject: "curator".into(),
        name: Some("curator".into()),
        email: None,
        picture: None,
    };
    app.sign_in(&identity).await.unwrap();
    let curator = app.caller(&identity).await.unwrap();
    let delivery = |version: u32, status: &str| -> CollectedProblemDelivery {
        serde_json::from_value(serde_json::json!({
            "schema":"mathesis.collected-problem.v1", "producer":"outreach",
            "problem_id":"gap-question", "version":version,
            "previous_version":(version > 1).then(|| version - 1), "authorize_publication":true,
            "problem":{"name":"The gap question", "statement":"Is every gap at most $2$?",
              "background":"Asked after a computation up to $10^6$.",
              "posers":[{"name":"A. Poser","profile_url":"https://example.org/~poser"}],
              "source":{"kind":"arxiv","locator":"2401.12345","year":2024}, "status":status,
              "status_evidence":[{"url":"https://arxiv.org/abs/2401.12345","checked_on":"2026-11-10",
                "observed":"Conjecture 1.2 is stated as open in version 3."}],
              "msc":["11B05"], "directions":["gap-bounds"],
              "source_license":"arXiv non-exclusive distribution licence", "license":"CC-BY-4.0"}
        }))
        .unwrap()
    };
    let receipt = app
        .collect_problem(&curator, delivery(1, "open"))
        .await
        .unwrap();
    let retry = app
        .collect_problem(&curator, delivery(1, "open"))
        .await
        .unwrap();
    assert_eq!(
        serde_json::to_value(&receipt).unwrap(),
        serde_json::to_value(&retry).unwrap()
    );
    assert!(matches!(
        app.collect_problem(&curator, delivery(1, "partially_resolved"))
            .await,
        Err(CoreError::Conflict(_))
    ));
    let listing = app.list_research_problems(None, None).await.unwrap();
    assert_eq!(listing.items.len(), 1);
    assert_eq!(listing.items[0].id, receipt.research_problem);
    assert_eq!(listing.items[0].status, ResearchProblemStatus::CuratedOpen);
    app.collect_problem(&curator, delivery(2, "partially_resolved"))
        .await
        .unwrap();
    let detail = app
        .research_problem(&receipt.research_problem)
        .await
        .unwrap();
    assert_eq!(
        detail.summary.status,
        ResearchProblemStatus::CuratedPartiallyResolved
    );
    let curated = detail.curated.unwrap();
    assert_eq!(curated.version, 2);
    assert_eq!(curated.status_as_of.to_string(), "2026-11-10");
    assert_eq!(
        db.store
            .raw("collected_problems")
            .count_documents(doc! {})
            .await
            .unwrap(),
        2
    );
    db.drop().await;
}

#[tokio::test]
async fn prepared_target_sidecar_is_durable_atomic_and_separate_from_proof_admission() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let feed = parse_prepared_targets_index(include_bytes!(
        "../../../../fixtures/prepared-paper-targets-index.json"
    ))
    .unwrap();
    let snapshot = PreparedTargetsSnapshot {
        revision: 1,
        observed_at: Some(feed.generated_at),
        targets: feed.targets,
    };
    let proof_feed: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../../../../fixtures/paper-targets-catalog-feed.json"
    ))
    .unwrap();
    let proof_snapshot = PaperTargetsSnapshot {
        revision: 1,
        observed_at: snapshot.observed_at,
        targets: vec![serde_json::from_value(proof_feed["targets"][0].clone()).unwrap()],
    };
    db.store
        .replace_paper_targets(&proof_snapshot, 0)
        .await
        .unwrap();
    db.store
        .replace_prepared_targets(&snapshot, 0)
        .await
        .unwrap();
    let reopened = MongoStore::connect(
        &std::env::var("WISHPOOL_TEST_MONGODB_URI").unwrap(),
        &db.name,
    )
    .await
    .unwrap();
    assert_eq!(reopened.load_prepared_targets().await.unwrap(), snapshot);
    assert!(matches!(
        reopened.replace_prepared_targets(&snapshot, 0).await,
        Err(CoreError::StaleRevision { .. })
    ));
    assert_eq!(reopened.load_paper_targets().await.unwrap(), proof_snapshot);
    let empty = PreparedTargetsSnapshot {
        revision: 2,
        observed_at: snapshot.observed_at,
        targets: vec![],
    };
    reopened.replace_prepared_targets(&empty, 1).await.unwrap();
    assert_eq!(db.store.load_prepared_targets().await.unwrap(), empty);
    db.drop().await;
}

#[tokio::test]
async fn prepared_targets_use_a_gridfs_snapshot_and_upgrade_legacy_inline_documents() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let feed = parse_prepared_targets_index(include_bytes!(
        "../../../../fixtures/prepared-paper-targets-index.json"
    ))
    .unwrap();
    let legacy = PreparedTargetsSnapshot {
        revision: 1,
        observed_at: Some(feed.generated_at),
        targets: feed.targets,
    };
    let mut inline = to_document(&legacy).unwrap();
    inline.insert("_id", "prepared-targets");
    inline.insert("revision", 1_i32);
    db.store
        .raw("paper_materials")
        .insert_one(inline)
        .await
        .unwrap();
    assert_eq!(db.store.load_prepared_targets().await.unwrap(), legacy);
    let mut upgraded = legacy.clone();
    upgraded.revision = 2;
    db.store
        .replace_prepared_targets(&upgraded, 1)
        .await
        .unwrap();
    let header = db
        .store
        .raw("paper_materials")
        .find_one(doc! {"_id":"prepared-targets"})
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        header.get_str("storage_format"),
        Ok("prepared-targets-gridfs-json-v1")
    );
    assert!(!header.contains_key("targets"));
    let reference: BlobRef =
        from_document(header.get_document("snapshot").unwrap().clone()).unwrap();
    assert_eq!(db.store.load_prepared_targets().await.unwrap(), upgraded);
    // Unchanged targets with a new revision reuse the same immutable blob.
    let mut refreshed = upgraded.clone();
    refreshed.revision = 3;
    refreshed.observed_at = Some(feed.generated_at + chrono::Duration::minutes(5));
    let files = db
        .store
        .raw("papers.files")
        .count_documents(doc! {})
        .await
        .unwrap();
    db.store
        .replace_prepared_targets(&refreshed, 2)
        .await
        .unwrap();
    assert_eq!(
        db.store
            .raw("papers.files")
            .count_documents(doc! {})
            .await
            .unwrap(),
        files
    );
    let header = db
        .store
        .raw("paper_materials")
        .find_one(doc! {"_id":"prepared-targets"})
        .await
        .unwrap()
        .unwrap();
    let again: BlobRef = from_document(header.get_document("snapshot").unwrap().clone()).unwrap();
    assert_eq!(again.id, reference.id);
    assert_eq!(db.store.load_prepared_targets().await.unwrap(), refreshed);
    assert!(matches!(
        db.store.replace_prepared_targets(&refreshed, 2).await,
        Err(CoreError::StaleRevision { .. })
    ));
    db.drop().await;
}

#[tokio::test]
async fn prepared_target_snapshot_corruption_and_unknown_formats_fail_closed() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let feed = parse_prepared_targets_index(include_bytes!(
        "../../../../fixtures/prepared-paper-targets-index.json"
    ))
    .unwrap();
    let snapshot = PreparedTargetsSnapshot {
        revision: 1,
        observed_at: Some(feed.generated_at),
        targets: feed.targets,
    };
    db.store
        .replace_prepared_targets(&snapshot, 0)
        .await
        .unwrap();
    let header = db
        .store
        .raw("paper_materials")
        .find_one(doc! {"_id":"prepared-targets"})
        .await
        .unwrap()
        .unwrap();
    for update in [
        doc! {"$set":{"storage_format":"unknown"}},
        doc! {"$unset":{"storage_format":""}},
        doc! {"$set":{"snapshot.bytes":1_i64}},
        doc! {"$set":{"snapshot.bytes":67_108_865_i64}},
        doc! {"$set":{"snapshot.sha256":"0".repeat(64)}},
        doc! {"$set":{"identities":["other/identity"]}},
        doc! {"$set":{"snapshot.id":"missing-gridfs-snapshot"}},
        doc! {"$set":{"targets":[]}},
    ] {
        db.store
            .raw("paper_materials")
            .update_one(doc! {"_id":"prepared-targets"}, update)
            .await
            .unwrap();
        assert!(matches!(
            db.store.load_prepared_targets().await,
            Err(CoreError::Unavailable(_))
        ));
        assert!(
            db.store.storage_audit().await.is_err(),
            "collection must stop while the current snapshot is corrupt"
        );
        db.store
            .raw("paper_materials")
            .replace_one(doc! {"_id":"prepared-targets"}, header.clone())
            .await
            .unwrap();
    }
    assert_eq!(db.store.load_prepared_targets().await.unwrap(), snapshot);
    db.drop().await;
}

#[tokio::test]
async fn public_source_reading_cache_is_immutable_and_durable() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let text = "Theorem 1. Every even integer is divisible by two.\n\u{c}";
    let pdf = db
        .store
        .put(b"%PDF-frozen", "application/pdf")
        .await
        .unwrap();
    let receipt = PublicSourceReading::from_extraction(
        "WP-2026-0007",
        1,
        &"a".repeat(64),
        &pdf,
        "/api/v1/prepared-targets/sources/WP-2026-0007/pdf?version=1",
        &PdfTextExtraction {
            text: text.into(),
            extractor: PdfExtractor {
                implementation: "pdftotext".into(),
                version: "pdftotext version test".into(),
                arguments: ["-q", "-layout", "-enc", "UTF-8", "-l", "501"]
                    .map(str::to_owned)
                    .to_vec(),
            },
        },
    )
    .unwrap();
    let blob = db.store.put(text.as_bytes(), "text/plain").await.unwrap();
    let cache = SourceReadingCache {
        key: source_reading_key(&receipt.work, 1, &receipt.archive_sha256, &pdf.sha256),
        reading: Some(CachedSourceReading {
            receipt,
            text: blob,
        }),
    };
    assert_eq!(db.store.insert_source_reading(&cache).await.unwrap(), cache);
    let reopened = MongoStore::connect(
        &std::env::var("WISHPOOL_TEST_MONGODB_URI").unwrap(),
        &db.name,
    )
    .await
    .unwrap();
    assert_eq!(
        reopened.source_reading(&cache.key).await.unwrap(),
        Some(cache.clone())
    );
    let mut retry = cache.clone();
    retry.reading.as_mut().unwrap().text.id = "different-losing-write".into();
    assert_eq!(reopened.insert_source_reading(&retry).await.unwrap(), cache);
    retry.reading.as_mut().unwrap().receipt.pages[0].end += 1;
    assert!(matches!(
        reopened.insert_source_reading(&retry).await,
        Err(CoreError::Conflict(_))
    ));
    assert_eq!(
        reopened.source_reading(&cache.key).await.unwrap(),
        Some(cache)
    );
    db.drop().await;
}

#[tokio::test]
async fn materials_sidecar_replacement_is_durable_atomic_and_revision_fenced() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    assert_eq!(
        db.store.load_materials().await.unwrap(),
        MaterialsSidecar::default()
    );
    let sidecar = MaterialsSidecar {
        revision: 1,
        entries: vec![MaterialsIndexEntry {
            kind: MaterialsKind::Collected,
            id: "paper".into(),
            materials: PaperMaterials {
                version: 2,
                repository_url: "https://github.com/mathesis-papers/paper".into(),
                site_url: "https://papers.trureturing.org/paper/".into(),
                reading: Default::default(),
                slides: vec![],
                visualizations: vec![],
                videos: vec![],
                formalization_requests: vec![],
            },
        }],
    };
    db.store.replace_materials(&sidecar, 0).await.unwrap();
    let reopened = MongoStore::connect(
        &std::env::var("WISHPOOL_TEST_MONGODB_URI").unwrap(),
        &db.name,
    )
    .await
    .unwrap();
    assert_eq!(reopened.load_materials().await.unwrap(), sidecar);
    assert!(matches!(
        reopened.replace_materials(&sidecar, 0).await,
        Err(CoreError::StaleRevision { .. })
    ));
    let empty = MaterialsSidecar {
        revision: 2,
        entries: vec![],
    };
    reopened.replace_materials(&empty, 1).await.unwrap();
    assert!(matches!(
        db.store.replace_materials(&empty, 1).await,
        Err(CoreError::StaleRevision { .. })
    ));
    assert_eq!(db.store.load_materials().await.unwrap(), empty);
    assert_eq!(
        db.store
            .raw("records")
            .count_documents(mongodb::bson::doc! {})
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        db.store
            .raw("collected_papers")
            .count_documents(mongodb::bson::doc! {})
            .await
            .unwrap(),
        0
    );
    reopened.shutdown().await;
    db.drop().await;
}

#[tokio::test]
async fn collection_and_external_admission_are_independent_and_observed_after_restart() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let s = &db.store;
    let internal: SubmissionId = "collected:capacity-note:1".into();
    let external: SubmissionId = "external-author-paper".into();
    ReviewQueue::enqueue(s, &internal, JobKind::CollectedExplanation)
        .await
        .unwrap();
    ReviewQueue::enqueue(s, &external, JobKind::Referee)
        .await
        .unwrap();
    let collection = s
        .claim_in(Some(JobLane::Collection))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(collection.submission, internal);
    assert!(
        s.claim_in(Some(JobLane::Collection))
            .await
            .unwrap()
            .is_none()
    );
    let review = s.claim_in(Some(JobLane::Review)).await.unwrap().unwrap();
    assert_eq!(review.submission, external);
    s.wait(
        &collection,
        std::time::Duration::from_secs(3600),
        "sandbox_not_ready",
    )
    .await
    .unwrap();
    ReviewQueue::enqueue(s, &internal, JobKind::CollectedExplanation)
        .await
        .unwrap();
    assert!(
        s.claim_in(Some(JobLane::Collection))
            .await
            .unwrap()
            .is_none()
    );
    s.complete(&review).await.unwrap();
    let now = Utc::now();
    for (worker, lane, expires_at) in [
        (
            "live",
            JobLane::Collection,
            now + chrono::Duration::minutes(1),
        ),
        (
            "expired",
            JobLane::Review,
            now - chrono::Duration::minutes(1),
        ),
    ] {
        s.observe_worker(&ProcessingWorker {
            worker: worker.into(),
            lane,
            capacity: 1,
            workspace: Some("wks_internal".into()),
            observed_at: now,
            expires_at,
        })
        .await
        .unwrap();
    }
    let restarted = MongoStore::connect(
        &std::env::var("WISHPOOL_TEST_MONGODB_URI").unwrap(),
        &db.name,
    )
    .await
    .unwrap();
    let snapshot = ReviewQueue::processing_status(&restarted).await.unwrap();
    let collection = snapshot
        .iter()
        .find(|s| s.lane == JobLane::Collection)
        .unwrap();
    assert_eq!(
        (collection.queued, collection.running, collection.retries),
        (1, 0, 1)
    );
    assert!(collection.oldest_queued_at.is_some());
    assert_eq!(
        collection.last_failure.as_ref().unwrap().reason.as_deref(),
        Some("sandbox_not_ready")
    );
    assert_eq!(collection.workers.len(), 1);
    let review = snapshot.iter().find(|s| s.lane == JobLane::Review).unwrap();
    assert!(review.workers.is_empty());
    assert_eq!(review.last_success.as_ref().unwrap().submission, external);
    ReviewQueue::enqueue(s, &external, JobKind::PaperExplanation)
        .await
        .unwrap();
    let failed = s.claim_in(Some(JobLane::Review)).await.unwrap().unwrap();
    s.fail(&failed, "invalid source").await.unwrap();
    let snapshot = ReviewQueue::processing_status(s).await.unwrap();
    let review = snapshot.iter().find(|s| s.lane == JobLane::Review).unwrap();
    assert_eq!(review.failed, 1);
    assert_eq!(
        review.last_failure.as_ref().unwrap().stage,
        "paper_explanation"
    );
    assert_eq!(review.last_success.as_ref().unwrap().stage, "referee");
    restarted.shutdown().await;
    db.drop().await;
}

#[tokio::test]
async fn large_shared_request_inventory_migrates_reuses_bytes_and_preserves_readers() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let now = Utc::now();
    let make = |number| SharedFormalizationRequest {
        source_digest: String::new(),
        number,
        title: format!("Result {number}"),
        body: "Mathematical source. ".repeat(1_000),
        comments: vec![],
        url: format!("https://github.com/the-omega-institute/trureturing-requests/issues/{number}"),
        state: "open".into(),
        updated_at: now,
        requested_by: "curator".into(),
        claimants: vec![],
        completions: vec![],
        paper_repository: None,
        lean_source: None,
        curated_target: None,
        contribution_target: None,
        admitted_target: None,
        priority: None,
    };
    let legacy = SharedRequestsSnapshot {
        revision: 1,
        observed_at: Some(now),
        requests: vec![make(97)],
    };
    let mut inline = to_document(&legacy).unwrap();
    inline.insert("_id", "shared-requests");
    inline.insert("revision", 1_i32);
    db.store
        .raw("paper_materials")
        .insert_one(inline)
        .await
        .unwrap();
    assert_eq!(db.store.load_shared_requests().await.unwrap(), legacy);
    assert!(db.store.has_shared_request(97).await.unwrap());
    let large = SharedRequestsSnapshot {
        revision: 2,
        observed_at: Some(now),
        requests: (1..=1_000).map(make).collect(),
    };
    assert!(
        mongodb::bson::to_vec(&to_document(&large).unwrap())
            .unwrap()
            .len()
            > 16 * 1024 * 1024
    );
    db.store.replace_shared_requests(&large, 1).await.unwrap();
    let header = db
        .store
        .raw("paper_materials")
        .find_one(doc! {"_id":"shared-requests"})
        .await
        .unwrap()
        .unwrap();
    assert!(!header.contains_key("requests"));
    assert!(mongodb::bson::to_vec(&header).unwrap().len() < 64 * 1024);
    let reference: BlobRef =
        from_document(header.get_document("snapshot").unwrap().clone()).unwrap();
    assert_eq!(db.store.load_shared_requests().await.unwrap(), large);
    assert!(db.store.has_shared_request(1_000).await.unwrap());
    assert!(!db.store.has_shared_request(1_001).await.unwrap());
    let mut refreshed = large.clone();
    refreshed.revision = 3;
    refreshed.observed_at = Some(now + chrono::Duration::minutes(5));
    let files = db
        .store
        .raw("papers.files")
        .count_documents(doc! {})
        .await
        .unwrap();
    db.store
        .replace_shared_requests(&refreshed, 2)
        .await
        .unwrap();
    assert_eq!(
        db.store
            .raw("papers.files")
            .count_documents(doc! {})
            .await
            .unwrap(),
        files
    );
    let restarted = MongoStore::connect(
        &std::env::var("WISHPOOL_TEST_MONGODB_URI").unwrap(),
        &db.name,
    )
    .await
    .unwrap();
    assert_eq!(restarted.load_shared_requests().await.unwrap(), refreshed);
    let mut next = refreshed.clone();
    next.revision = 4;
    next.requests[0].body.push_str("A genuine source update.");
    let (a, b) = tokio::join!(
        db.store.replace_shared_requests(&next, 3),
        restarted.replace_shared_requests(&next, 3)
    );
    assert!(a.is_ok() ^ b.is_ok());
    assert!(matches!(a, Ok(()) | Err(CoreError::StaleRevision { .. })));
    assert!(matches!(b, Ok(()) | Err(CoreError::StaleRevision { .. })));
    assert_eq!(restarted.load_shared_requests().await.unwrap(), next);
    assert!(
        BlobStore::get(&db.store, &reference.id)
            .await
            .unwrap()
            .is_some(),
        "an older reader retains its immutable bytes"
    );
    drop(large);
    drop(refreshed);
    next.revision = 5;
    for row in &mut next.requests {
        row.body = row.body.repeat(4);
    }
    assert!(next.requests.iter().map(|r| r.body.len()).sum::<usize>() > 64 * 1024 * 1024);
    db.store.replace_shared_requests(&next, 4).await.unwrap();
    assert_eq!(restarted.load_shared_requests().await.unwrap(), next);
    let collection = db.store.raw("paper_materials");
    let key = doc! {"_id":"shared-requests"};
    let chunks = collection.find_one(key.clone()).await.unwrap().unwrap();
    assert_eq!(
        chunks.get_str("storage_format").unwrap(),
        "shared-requests-gridfs-json-v2"
    );
    let tail = chunks.get_array("remaining").unwrap();
    assert_eq!(tail.len(), 7);
    next.revision += 1;
    next.requests.insert(0, make(1001));
    db.store.replace_shared_requests(&next, 5).await.unwrap();
    let added = collection.find_one(key.clone()).await.unwrap().unwrap();
    assert_eq!(added.get_array("remaining").unwrap(), tail);
    assert_ne!(added.get("snapshot"), chunks.get("snapshot"));
    assert_eq!(restarted.load_shared_requests().await.unwrap(), next);
    let mut swapped = tail.clone();
    swapped.swap(0, 1);
    for update in [
        doc! {"$set":{"remaining": swapped}},
        doc! {"$pop":{"remaining":1_i32}},
        doc! {"$set":{"remaining.0.id":"missing"}},
        doc! {"$unset":{"snapshot":"","storage_format":""}},
    ] {
        collection.update_one(key.clone(), update).await.unwrap();
        assert!(restarted.load_shared_requests().await.is_err());
        assert!(db.store.storage_audit().await.is_err());
        collection
            .replace_one(key.clone(), added.clone())
            .await
            .unwrap();
    }
    db.store.storage_audit().await.unwrap();
    restarted.shutdown().await;
    db.drop().await;
}

#[tokio::test]
async fn shared_request_snapshot_corruption_and_unknown_formats_fail_closed() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let snapshot = SharedRequestsSnapshot {
        revision: 1,
        observed_at: Some(Utc::now()),
        requests: vec![],
    };
    db.store
        .replace_shared_requests(&snapshot, 0)
        .await
        .unwrap();
    let header = db
        .store
        .raw("paper_materials")
        .find_one(doc! {"_id":"shared-requests"})
        .await
        .unwrap()
        .unwrap();
    let reference: BlobRef =
        from_document(header.get_document("snapshot").unwrap().clone()).unwrap();
    for update in [
        doc! {"$set":{"storage_format":"unknown"}},
        doc! {"$unset":{"storage_format":""}},
        doc! {"$set":{"snapshot.bytes":1_i64}},
        doc! {"$set":{"snapshot.bytes":67_108_865_i64}},
        doc! {"$set":{"snapshot.sha256":"0".repeat(64)}},
        doc! {"$set":{"request_numbers":[97_i64]}},
        doc! {"$set":{"snapshot.id":"missing-gridfs-snapshot"}},
    ] {
        db.store
            .raw("paper_materials")
            .update_one(doc! {"_id":"shared-requests"}, update)
            .await
            .unwrap();
        assert!(db.store.load_shared_requests().await.is_err());
        assert!(db.store.has_shared_request(97).await.is_err());
        assert!(
            db.store.storage_audit().await.is_err(),
            "collection must stop while the current snapshot is corrupt"
        );
        db.store
            .raw("paper_materials")
            .replace_one(doc! {"_id":"shared-requests"}, header.clone())
            .await
            .unwrap();
    }
    for update in [
        doc! {"$set":{"requests":[{"number":97_i64}]}},
        doc! {"$set":{"storage_format":"unknown","requests":[{"number":97_i64}]}},
        doc! {"$unset":{"storage_format":""},"$set":{"requests":[{"number":97_i64}]}},
    ] {
        db.store
            .raw("paper_materials")
            .update_one(doc! {"_id":"shared-requests"}, update)
            .await
            .unwrap();
        assert!(db.store.has_shared_request(97).await.is_err());
        assert!(db.store.load_shared_requests().await.is_err());
        db.store
            .raw("paper_materials")
            .replace_one(doc! {"_id":"shared-requests"}, header.clone())
            .await
            .unwrap();
    }
    assert!(
        BlobStore::get(&db.store, &reference.id)
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(db.store.load_shared_requests().await.unwrap(), snapshot);
    db.drop().await;
}

#[tokio::test]
async fn shared_requests_survive_restart_and_retire_only_obsolete_unleased_jobs() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let now = mongodb::bson::DateTime::now();
    let expired = mongodb::bson::DateTime::from_millis(now.timestamp_millis() - 1000);
    let live = mongodb::bson::DateTime::from_millis(now.timestamp_millis() + 60_000);
    db.store.raw(REVIEW_JOBS).insert_many([
        doc! {"_id":"obsolete", "kind":"collected_formalization", "state":"queued", "retries":11_i64},
        doc! {"_id":"expired", "kind":"collected_formalization", "state":"leased", "lease_until":expired},
        doc! {"_id":"live", "kind":"collected_formalization", "state":"leased", "lease_until":live},
        doc! {"_id":"receipt", "kind":"collected_formalization", "state":"done"},
        doc! {"_id":"reading", "kind":"collected_explanation", "state":"queued"},
    ]).await.unwrap();
    let snapshot = SharedRequestsSnapshot {
        revision: 1,
        observed_at: Some(Utc::now()),
        requests: vec![],
    };
    db.store
        .replace_shared_requests(&snapshot, 0)
        .await
        .unwrap();
    let reopened = MongoStore::connect(
        &std::env::var("WISHPOOL_TEST_MONGODB_URI").unwrap(),
        &db.name,
    )
    .await
    .unwrap();
    assert_eq!(reopened.load_shared_requests().await.unwrap(), snapshot);
    assert!(matches!(
        reopened.replace_shared_requests(&snapshot, 0).await,
        Err(CoreError::StaleRevision { .. })
    ));
    for (id, state) in [
        ("obsolete", "superseded"),
        ("expired", "superseded"),
        ("live", "leased"),
        ("receipt", "done"),
        ("reading", "queued"),
    ] {
        let saved = reopened
            .raw(REVIEW_JOBS)
            .find_one(doc! {"_id":id})
            .await
            .unwrap()
            .unwrap();
        assert_eq!(saved.get_str("state").unwrap(), state);
    }
    assert_eq!(
        db.store.load_materials().await.unwrap(),
        MaterialsSidecar::default()
    );
    assert!(
        reopened
            .processing_status()
            .await
            .unwrap()
            .iter()
            .all(|lane| lane.retries == 0)
    );
    db.drop().await;
}

#[tokio::test]
async fn request_discussion_survives_mongo_restart_snapshot_refresh_and_concurrent_retry() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let comment = RequestDiscussionComment {
        id: mathesis_core::ids::new_uuid(),
        request: 563,
        body: "Composite exponents are included.".into(),
        author: RequestDiscussionAuthor {
            person: "real-mathesis-person".into(),
            display_name: "Researcher".into(),
        },
        created_at: Utc::now(),
    };
    let (a, b) = tokio::join!(
        db.store.post_request_discussion("retry", &comment),
        db.store.post_request_discussion("retry", &comment)
    );
    assert_eq!(a.unwrap(), b.unwrap());
    let mut changed = comment.clone();
    changed.body.push('!');
    assert!(matches!(
        db.store.post_request_discussion("retry", &changed).await,
        Err(CoreError::Conflict(_))
    ));
    let reopened = MongoStore::connect(
        &std::env::var("WISHPOOL_TEST_MONGODB_URI").unwrap(),
        &db.name,
    )
    .await
    .unwrap();
    reopened
        .replace_shared_requests(
            &SharedRequestsSnapshot {
                revision: 1,
                observed_at: Some(Utc::now()),
                requests: vec![],
            },
            0,
        )
        .await
        .unwrap();
    assert_eq!(
        reopened.request_discussion(563, None).await.unwrap().items,
        vec![comment]
    );
    for _ in 0..52 {
        let c = RequestDiscussionComment {
            id: mathesis_core::ids::new_uuid(),
            ..changed.clone()
        };
        reopened.post_request_discussion(&c.id, &c).await.unwrap();
    }
    let first = reopened.request_discussion(563, None).await.unwrap();
    assert_eq!(first.items.len(), 50);
    let next = reopened
        .request_discussion(563, first.next_before)
        .await
        .unwrap();
    assert_eq!(next.items.len(), 3);
    assert!(next.next_before.is_none());
    assert!(
        first
            .items
            .iter()
            .all(|c| !next.items.iter().any(|d| d.id == c.id))
    );
    db.drop().await;
}

struct PreprintReadbackFixture;
#[async_trait::async_trait]
impl ArchiveRegistry for PreprintReadbackFixture {
    async fn verify(
        &self,
        _: &str,
        _: &BlobRef,
        _: &BlobRef,
    ) -> mathesis_core::CoreResult<ArchiveCitation> {
        unreachable!("independent preprints do not use accepted-paper verification")
    }
    async fn verify_preprint(
        &self,
        p: &PreprintArchiveVerification,
    ) -> mathesis_core::CoreResult<ArchiveCitation> {
        assert!(
            p.files.contains_key("release.json") && p.files.contains_key("mathesis-archive.json")
        );
        Ok(ArchiveCitation {
            doi: p.doi.clone(),
            concept_doi: Some(p.concept_doi.clone()),
        })
    }
}

#[tokio::test]
async fn exploration_mongo_round_trip_cas_membership_unique_identity_and_immutable_releases() {
    let Some(db) = TestDb::open().await else {
        return;
    };
    let memory = Arc::new(mathesis_core::memory::MemoryStores::default());
    let mut ports = memory.ports(Arc::new(SystemClock), Arc::new(LatexReader));
    let shared = Arc::new(db.store.clone());
    ports.people = shared.clone();
    ports.exploration = shared.clone();
    ports.blobs = shared;
    ports.archives = Arc::new(PreprintReadbackFixture);
    let app = App::new(ports, Policy::default(), BTreeSet::new());
    let identity = |name: &str| VerifiedIdentity {
        subject: name.into(),
        name: None,
        email: None,
        picture: None,
    };
    let owner = app.caller(&identity("owner")).await.unwrap();
    let member = app.caller(&identity("member")).await.unwrap();
    let github = GithubIdentity {
        id: 123,
        login: "verified-author".into(),
        verified_at: Utc::now(),
    };
    app.bind_verified_github(&identity("owner"), github.clone())
        .await
        .unwrap();
    assert!(
        app.bind_verified_github(&identity("member"), github)
            .await
            .is_err()
    );
    let p = app
        .new_research_project(
            &owner,
            NewResearchProject {
                request_key: None,
                seed: "Can every connected graph have two colors?".into(),
                title: String::new(),
            },
        )
        .await
        .unwrap();
    let mut p = app
        .set_project_member(
            &owner,
            &p.id,
            p.revision,
            member.person.clone(),
            Some(ProjectRole::Contributor),
        )
        .await
        .unwrap();
    assert_eq!(
        app.research_projects(&member, None, None)
            .await
            .unwrap()
            .items[0]
            .id,
        p.id
    );
    assert!(matches!(
        ExplorationStore::replace_project(&db.store, &p, p.revision - 1).await,
        Err(CoreError::StaleRevision { .. })
    ));
    p = app
        .add_project_media(
            &owner,
            &p.id,
            NewProjectResource {
                revision: p.revision,
                id: None,
                title: "Source figure".into(),
                kind: "manuscript".into(),
                text: "Synthetic figure".into(),
                url: None,
                rights: ResourceRights::Owned,
            },
            "figure.png".into(),
            b"\x89PNG\r\n\x1a\nsynthetic".to_vec(),
        )
        .await
        .unwrap();
    let run = app
        .start_exploration(
            &owner,
            &p.id,
            NewExplorationRun {
                revision: p.revision,
                request_key: "mongo-run".into(),
                rounds: 1,
                minutes: 15,
                processing_request: "ai-review-request-2026-10-29".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        ExplorationStore::run_count(
            &db.store,
            &owner.person,
            Utc::now() - chrono::Duration::minutes(1)
        )
        .await
        .unwrap(),
        1
    );
    let mut duplicate = ExplorationStore::run(&db.store, &run.id)
        .await
        .unwrap()
        .unwrap();
    duplicate.id = uuid_like();
    assert!(
        ExplorationStore::insert_run(&db.store, &duplicate)
            .await
            .is_err()
    );
    assert_eq!(
        ExplorationStore::pending_runs(&db.store, 10, None)
            .await
            .unwrap()
            .items
            .len(),
        1
    );
    p = app.research_project(&owner, &p.id).await.unwrap();
    let release = app
        .publish_preprint(
            &owner,
            AuthenticationMethod::CookieSession,
            &p.id,
            NewPreprintRelease {
                workspace_artifacts: vec![],
                revision: p.revision,
                request_key: "mongo-release".into(),
                authors: vec!["A. Author".into()],
                abstract_text: "Synthetic research fixture".into(),
                resource_versions: vec![format!("{}@1", p.resources[0].id)],
                research_rounds: vec![],
                rights_confirmed: true,
                license: "CC-BY-4.0".into(),
            },
        )
        .await
        .unwrap();
    let frozen_json = serde_json::to_vec(&release).unwrap();
    assert!(app.preprint_archive(&release.id).await.unwrap().is_none());
    let preview = app
        .prepare_preprint_archive(
            &owner,
            &release.id,
            PreprintArchiveSelection {
                manuscript_resources: vec![format!("{}@1", release.resources[0].id)],
            },
        )
        .await
        .unwrap();
    let consent = ConfirmPreprintArchive {
        request_key: "mongo-archive".into(),
        selection: preview.selection.clone(),
        release_sha256: release.digest.clone(),
        package_sha256: preview.package_sha256.clone(),
        marker: PREPRINT_ARCHIVE_CONSENT.into(),
        self_contained: true,
        rights_confirmed: true,
        license: release.license.clone(),
    };
    assert!(
        app.confirm_preprint_archive(
            &owner,
            AuthenticationMethod::Bearer,
            &release.id,
            consent.clone()
        )
        .await
        .is_err()
    );
    assert!(
        app.confirm_preprint_archive(
            &member,
            AuthenticationMethod::CookieSession,
            &release.id,
            consent.clone()
        )
        .await
        .is_err()
    );
    let (first, retry) = tokio::join!(
        app.confirm_preprint_archive(
            &owner,
            AuthenticationMethod::CookieSession,
            &release.id,
            consent.clone()
        ),
        app.confirm_preprint_archive(
            &owner,
            AuthenticationMethod::CookieSession,
            &release.id,
            consent.clone()
        )
    );
    let authorized = first.unwrap();
    assert_eq!(authorized, retry.unwrap());
    let mut changed = consent.clone();
    changed.rights_confirmed = false;
    assert!(
        app.confirm_preprint_archive(
            &owner,
            AuthenticationMethod::CookieSession,
            &release.id,
            changed
        )
        .await
        .is_err()
    );
    let reopened = MongoStore::connect(
        &std::env::var("WISHPOOL_TEST_MONGODB_URI").unwrap(),
        &db.name,
    )
    .await
    .unwrap();
    let saved = ExplorationStore::preprint_archives(&reopened, &release.paper)
        .await
        .unwrap();
    assert_eq!(saved.revision, 1);
    assert_eq!(saved.entries[&release.id].descriptor, authorized);
    assert_eq!(saved.entries[&release.id].request, consent);
    assert_eq!(saved.entries[&release.id].authorized_by, owner.person);
    assert!(matches!(
        ExplorationStore::save_preprint_archives(&reopened, &saved, 0).await,
        Err(CoreError::StaleRevision { .. })
    ));
    assert_eq!(
        frozen_json,
        serde_json::to_vec(
            &ExplorationStore::release(&reopened, &release.id)
                .await
                .unwrap()
                .unwrap()
        )
        .unwrap()
    );
    let entry = PreprintArchiveIndexEntry {
        kind: "preprint".into(),
        id: release.id.clone(),
        paper: release.paper.clone(),
        version: release.version,
        release_sha256: release.digest.clone(),
        package_sha256: authorized.consent.package_sha256.clone(),
        doi: "10.5281/zenodo.123".into(),
        concept_doi: "10.5281/zenodo.122".into(),
    };
    let (a, b) = tokio::join!(
        app.discover_preprint_archive(&entry),
        app.discover_preprint_archive(&entry)
    );
    assert_ne!(a.unwrap(), b.unwrap());
    let cited = ExplorationStore::preprint_archives(&reopened, &release.paper)
        .await
        .unwrap();
    assert_eq!(cited.revision, 2);
    assert_eq!(cited.concept_doi.as_deref(), Some("10.5281/zenodo.122"));
    assert_eq!(
        cited.entries[&release.id].descriptor.doi.as_deref(),
        Some("10.5281/zenodo.123")
    );
    assert_eq!(
        cited.entries[&release.id].descriptor.consent,
        authorized.consent
    );
    let mut replacement = entry.clone();
    replacement.doi = "10.5281/zenodo.124".into();
    assert!(app.discover_preprint_archive(&replacement).await.is_err());
    let second = app
        .publish_preprint(
            &owner,
            AuthenticationMethod::CookieSession,
            &p.id,
            NewPreprintRelease {
                workspace_artifacts: vec![],
                revision: p.revision,
                request_key: "mongo-release-2".into(),
                authors: release.authors.clone(),
                abstract_text: release.abstract_text.clone(),
                resource_versions: vec![format!("{}@1", p.resources[0].id)],
                research_rounds: vec![],
                rights_confirmed: true,
                license: release.license.clone(),
            },
        )
        .await
        .unwrap();
    let second_preview = app
        .prepare_preprint_archive(&owner, &second.id, preview.selection.clone())
        .await
        .unwrap();
    let mut second_consent = consent.clone();
    second_consent.request_key = "mongo-archive-2".into();
    second_consent.release_sha256 = second.digest.clone();
    second_consent.package_sha256 = second_preview.package_sha256;
    app.confirm_preprint_archive(
        &owner,
        AuthenticationMethod::CookieSession,
        &second.id,
        second_consent.clone(),
    )
    .await
    .unwrap();
    let mut next = entry.clone();
    next.id = second.id.clone();
    next.version = second.version;
    next.release_sha256 = second.digest.clone();
    next.package_sha256 = second_consent.package_sha256;
    next.doi = "10.5281/zenodo.126".into();
    next.concept_doi = "10.5281/zenodo.121".into();
    assert!(app.discover_preprint_archive(&next).await.is_err());
    next.concept_doi = entry.concept_doi.clone();
    assert!(app.discover_preprint_archive(&next).await.unwrap());
    let final_state = ExplorationStore::preprint_archives(&reopened, &release.paper)
        .await
        .unwrap();
    assert_eq!(final_state.entries.len(), 2);
    assert_eq!(final_state.concept_doi, cited.concept_doi);
    assert_eq!(
        frozen_json,
        serde_json::to_vec(
            &ExplorationStore::release(&reopened, &release.id)
                .await
                .unwrap()
                .unwrap()
        )
        .unwrap()
    );
    let frozen = ExplorationStore::release(&reopened, &release.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(frozen.digest, frozen.content_digest());
    assert_eq!(frozen.resources.len(), 1);
    let blob = &frozen.resources[0].media.as_ref().unwrap().blob;
    assert_eq!(
        BlobStore::get(&reopened, &blob.id).await.unwrap().unwrap(),
        b"\x89PNG\r\n\x1a\nsynthetic"
    );
    let mut duplicate = frozen.clone();
    duplicate.id = uuid_like();
    duplicate.request_key = "another-key".into();
    assert!(
        ExplorationStore::insert_release(&reopened, &duplicate)
            .await
            .is_err()
    );
    app.set_project_member(&owner, &p.id, p.revision, member.person.clone(), None)
        .await
        .unwrap();
    assert!(
        app.research_projects(&member, None, None)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    assert!(app.research_project(&member, &p.id).await.is_err());
    assert_eq!(
        ExplorationStore::release(&reopened, &release.id)
            .await
            .unwrap()
            .unwrap()
            .digest,
        release.digest
    );
    db.drop().await;
}

#[tokio::test]
async fn workspace_mongo_persistent_bytes_fencing_and_immutable_history() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let Some(db) = TestDb::open().await else {
        return;
    };
    let stores = Arc::new(mathesis_core::memory::MemoryStores::default());
    let mut ports = stores.ports(Arc::new(SystemClock), Arc::new(LatexReader));
    ports.exploration = Arc::new(db.store.clone());
    ports.blobs = Arc::new(db.store.clone());
    let app = App::new(ports, Policy::default(), BTreeSet::new());
    let person = app
        .sign_in(&VerifiedIdentity {
            subject: PersonId("persistent-workspace-owner".into()),
            name: Some("Workspace owner".into()),
            email: None,
            picture: None,
        })
        .await
        .unwrap();
    let caller = Caller::from_person(&person);
    let input = NewResearchProject {
        request_key: Some("persistent-project-0001".into()),
        seed: "A non-sensitive workspace test question".into(),
        title: String::new(),
    };
    let p = app
        .new_research_project(&caller, input.clone())
        .await
        .unwrap();
    assert_eq!(
        app.new_research_project(&caller, input).await.unwrap().id,
        p.id
    );
    let command = WorkspaceContribution {
        request_key: "persistent-file-0001".into(),
        text: "Original file".into(),
        context: WorkspaceContext::Project,
        file: Some(WorkspaceFileInput {
            path: "notes/fixture.bin".into(),
            base_version: 0,
            content_base64: STANDARD.encode(b"persist exact binary\0\xff"),
            rights: ResourceRights::Owned,
        }),
        url: None,
    };
    let a = app
        .contribute_workspace(&caller, &p.id, command.clone())
        .await
        .unwrap();
    assert_eq!(
        app.contribute_workspace(&caller, &p.id, command)
            .await
            .unwrap()
            .id,
        a.id
    );
    let store2 = MongoStore::connect(
        &std::env::var("WISHPOOL_TEST_MONGODB_URI").unwrap(),
        &db.name,
    )
    .await
    .unwrap();
    let h = ExplorationStore::workspace(&store2, &p.id).await.unwrap();
    assert_eq!(h.artifacts.len(), 1);
    assert_eq!(h.artifacts[0].actor, caller.person);
    let file = h.artifacts[0].file.as_ref().unwrap();
    assert_eq!(
        BlobStore::get(&store2, &file.blob.id)
            .await
            .unwrap()
            .unwrap(),
        b"persist exact binary\0\xff"
    );
    let mut next = h.clone();
    next.revision += 1;
    let mut entry = a.clone();
    entry.id = "second-fixture-entry".into();
    entry.request_key = "persistent-file-0002".into();
    entry.file = None;
    next.artifacts.push(entry);
    ExplorationStore::save_workspace(&store2, &next, h.revision)
        .await
        .unwrap();
    assert!(
        ExplorationStore::save_workspace(&db.store, &next, h.revision)
            .await
            .is_err()
    );
    let mut rewrite = next.clone();
    rewrite.revision += 1;
    rewrite.artifacts[0].text = "forbidden rewrite".into();
    assert!(
        ExplorationStore::save_workspace(&store2, &rewrite, next.revision)
            .await
            .is_err()
    );
    let mut orphan = a.clone();
    orphan.id = "zz-uncommitted-candidate".into();
    db.store
        .insert("research_workspace_artifacts", &orphan)
        .await
        .unwrap();
    let first_page = ExplorationStore::workspace_artifacts(&store2, &p.id, 1, None)
        .await
        .unwrap();
    assert_eq!(first_page.items.len(), 1);
    assert_ne!(first_page.items[0].id, orphan.id);
    let second_page =
        ExplorationStore::workspace_artifacts(&store2, &p.id, 1, first_page.next_before)
            .await
            .unwrap();
    assert_eq!(second_page.items.len(), 1);
    assert_ne!(first_page.items[0].id, second_page.items[0].id);
    assert!(
        ExplorationStore::workspace_artifact(&store2, &p.id, &orphan.id)
            .await
            .unwrap()
            .is_none()
    );
    db.store
        .raw("research_workspace_artifacts")
        .delete_one(doc! {"id":&orphan.id})
        .await
        .unwrap();
    let header = db
        .store
        .raw("research_workspaces")
        .find_one(doc! {"id":&p.id})
        .await
        .unwrap()
        .unwrap();
    assert_eq!(header.get_str("storage_format").unwrap(), "references-v1");
    assert!(header.to_string().len() < 2048);
    // Neither file bytes nor prose history is copied into the project/header.
    assert!(!header.to_string().contains("Original file"));
    assert_eq!(
        db.store
            .raw("research_workspace_artifacts")
            .count_documents(doc! {"project":&p.id})
            .await
            .unwrap(),
        2
    );
    store2.shutdown().await;
    db.drop().await;
}

mod preprint_preparation;
