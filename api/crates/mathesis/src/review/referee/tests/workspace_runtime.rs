//! End-to-end leased worker tests against a stateful protocol fixture. No live
//! provider success or mathematical verification is inferred from this fixture.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use mathesis_core::{
    model::*,
    ports::{ExplorationStore as _, ReviewQueue as _},
};
use mathesis_review::cma::{Client, CmaAdvisor, Transport, TransportReply};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
struct Remote {
    creates: BTreeMap<String, (Value, usize)>,
    turns: BTreeMap<String, (Value, String)>,
    answers: BTreeMap<String, String>,
    files: BTreeMap<(usize, String), Vec<u8>>,
    directories: BTreeSet<(usize, String)>,
    deleted: BTreeSet<usize>,
    retired: BTreeSet<usize>,
    calls: Vec<(String, String)>,
}
#[derive(Default)]
struct Provider {
    state: Mutex<Remote>,
    epoch: AtomicUsize,
    interrupt: AtomicUsize,
    entered: tokio::sync::Notify,
    corrupt: AtomicBool,
    lose_capture: AtomicBool,
}
fn missing() -> mathesis_review::ReviewError {
    mathesis_review::ReviewError::Provider {
        status: 404,
        body: "not_found".into(),
    }
}
fn n(path: &str) -> usize {
    path.split('/')
        .find_map(|s| {
            s.strip_prefix("agt_")
                .or_else(|| s.strip_prefix("wks_"))
                .or_else(|| s.strip_prefix("sbx_"))
                .or_else(|| s.strip_prefix("op_"))
        })
        .unwrap()
        .parse()
        .unwrap()
}
fn query(path: &str) -> String {
    url::Url::parse(&format!("https://fixture.invalid/{path}"))
        .unwrap()
        .query_pairs()
        .find(|(k, _)| k == "path")
        .unwrap()
        .1
        .into_owned()
}
#[async_trait]
impl Transport for Provider {
    async fn namespace(&self) -> ReviewResult<String> {
        Ok(format!(
            "one-operator-generation-{}",
            self.epoch.load(Ordering::SeqCst)
        ))
    }
    async fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
        key: Option<&str>,
    ) -> ReviewResult<TransportReply> {
        let mut s = self.state.lock().await;
        s.calls.push((method.into(), path.into()));
        let mut response = None;
        let mut phase = 0;
        let value = if path == "api/v1/agents" && method == "POST" {
            let key = key.unwrap().to_string();
            let body = body.unwrap();
            assert!(body.get("workspace_id").is_none());
            assert!(body.get("sandbox_id").is_none());
            let next = s.creates.len() + 1;
            let (old, id) = s.creates.entry(key).or_insert((body.clone(), next));
            assert_eq!(*old, body);
            let id = *id;
            phase = 1;
            json!({"id":format!("op_{id}"),"status":"accepted"})
        } else if path.starts_with("api/v1/agent-lifecycle/") {
            let id = n(path);
            json!({"id":format!("op_{id}"),"status":"succeeded","agent_id":format!("agt_{id}")})
        } else if path.starts_with("api/v1/workspaces/") {
            let id = n(path);
            json!({"sandbox_id":format!("sbx_{id}"),"status":"ready"})
        } else if path.starts_with("api/v1/sandboxes/") {
            let id = n(path);
            if method == "DELETE" {
                s.retired.insert(id);
            }
            json!({"owner":"same-provider-principal","status":if s.retired.contains(&id){"retired"}else{"active"},"profile":{"id":"sbp_fixture","revision":1},"model_access":"own_credentials"})
        } else if path.contains("/files/tree?") {
            let id = n(path);
            let p = query(path);
            if !s.directories.contains(&(id, p.clone())) {
                return Err(missing());
            }
            json!({"path":p,"entries":[]})
        } else if path.contains("/files/content?") {
            let id = n(path);
            let p = query(path);
            if self.lose_capture.load(Ordering::SeqCst)
                && s.answers.contains_key(&format!("resp_{id}"))
            {
                s.retired.insert(id);
                s.files.retain(|(sandbox, _), _| *sandbox != id);
                return Err(missing());
            }
            let bytes = s.files.get(&(id, p.clone())).ok_or_else(missing)?;
            let mut hash = format!("{:x}", Sha256::digest(bytes));
            if self.corrupt.load(Ordering::SeqCst) && p.ends_with("result.txt") {
                hash = "0".repeat(64);
            }
            if p.ends_with("result.txt") {
                phase = 4;
            }
            json!({"path":p,"size_bytes":bytes.len(),"sha256":hash,"content_base64":STANDARD.encode(bytes)})
        } else if path.ends_with("/files") && method == "POST" {
            let id = n(path);
            let b = body.unwrap();
            let p = b["path"].as_str().unwrap().to_string();
            if b["directory"] == true {
                s.directories.insert((id, p));
                phase = 5;
            } else {
                assert!(
                    s.directories
                        .contains(&(id, p.rsplit_once('/').unwrap().0.into()))
                );
                s.files.insert(
                    (id, p),
                    STANDARD
                        .decode(b["content_base64"].as_str().unwrap())
                        .unwrap(),
                );
                phase = 2;
            }
            json!({})
        } else if path.ends_with("/responses") && method == "POST" {
            let id = n(path);
            let b = body.unwrap();
            let key = key.unwrap().to_string();
            if let Some((old, r)) = s.turns.get(&key) {
                assert_eq!(old, &b);
                response = Some(r.clone());
            } else {
                let prompt = b["input"].as_str().unwrap();
                let root = prompt
                    .split("restored under relative directory ")
                    .nth(1)
                    .unwrap()
                    .split_whitespace()
                    .next()
                    .unwrap();
                let input = s
                    .files
                    .get(&(id, format!("{root}/notes/input.txt")))
                    .expect("research turn dispatched before exact selected files restored")
                    .clone();
                let output = [b"captured:".as_slice(), &input].concat();
                s.files
                    .insert((id, format!("{root}/notes/result.txt")), output.clone());
                let files=vec![("notes/input.txt",input),("notes/result.txt",output)].into_iter().map(|(path,b)|json!({"path":path,"bytes":b.len(),"sha256":format!("{:x}",Sha256::digest(&b))})).collect::<Vec<_>>();
                let answer=json!({"summary":"Fixture private research completed.","assumptions":[],"findings":["Engineering test only"],"next_steps":[],"limits":["No real provider or mathematical verification"],"workspace_files":files}).to_string();
                let r = format!("resp_{id}");
                s.answers.insert(r.clone(), answer);
                s.turns.insert(key, (b, r.clone()));
                response = Some(r);
            }
            phase = 3;
            json!(null)
        } else if path.starts_with("api/v2/responses/") {
            let r = path.rsplit('/').next().unwrap();
            json!({"status":"completed","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":s.answers.get(r).unwrap()}]}]})
        } else if path.starts_with("api/v1/agents/") {
            let id = n(path);
            if method == "DELETE" {
                s.deleted.insert(id);
                json!({})
            } else {
                if s.deleted.contains(&id) {
                    return Err(missing());
                }
                json!({"id":format!("agt_{id}"),"workspace":{"id":format!("wks_{id}")},"sandbox":{"id":format!("sbx_{id}")},"status":"idle"})
            }
        } else {
            panic!("unexpected workspace provider request {method} {path}")
        };
        drop(s);
        if phase != 0
            && self
                .interrupt
                .compare_exchange(phase, 0, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
        {
            self.entered.notify_one();
            std::future::pending::<()>().await;
        }
        Ok(TransportReply {
            status: 200,
            body: value.to_string(),
            response_id: response,
        })
    }
}
async fn world() -> (World, Arc<Provider>) {
    let mut w = World::new(vec![], false).await;
    w.worker.knowledge = None;
    w.worker.literature = Arc::new(super::exploration_lifecycle::Sources(AtomicUsize::new(0)));
    let p = Arc::new(Provider::default());
    let client = Arc::new(Client {
        transport: p.clone(),
        workspace: "shared-report-workspace-not-admitted".into(),
        profile: Some(json!({"model":"fixture","reasoning_effort":"low"})),
        poll: Duration::from_millis(1),
    });
    w.worker.advisor = Some(Arc::new(CmaAdvisor {
        client,
        timeout: Duration::from_secs(30),
        audit_timeout: Duration::from_secs(30),
    }));
    (w, p)
}
async fn start(
    w: &World,
    owner: &Caller,
    key: &str,
    bytes: &[u8],
    rounds: u32,
) -> (ResearchProject, String) {
    let p = w
        .worker
        .app
        .new_research_project(
            owner,
            NewResearchProject {
                title: String::new(),
                seed: "Synthetic private workspace question".into(),
                request_key: Some(format!("project-{key}")),
            },
        )
        .await
        .unwrap();
    let a = w
        .worker
        .app
        .contribute_workspace(
            owner,
            &p.id,
            WorkspaceContribution {
                request_key: format!("input-{key}"),
                text: "Synthetic input".into(),
                context: WorkspaceContext::Project,
                url: None,
                file: Some(WorkspaceFileInput {
                    path: "notes/input.txt".into(),
                    base_version: 0,
                    content_base64: STANDARD.encode(bytes),
                    rights: ResourceRights::Owned,
                }),
            },
        )
        .await
        .unwrap();
    let s = w
        .worker
        .app
        .commit_workspace_snapshot(
            owner,
            &p.id,
            NewWorkspaceSnapshot {
                request_key: format!("snapshot-{key}"),
                project_revision: p.revision,
                artifacts: vec![a.id],
                parent: None,
            },
        )
        .await
        .unwrap();
    let input = NewWorkspaceExecution {
        snapshot: s.id,
        exploration: NewExplorationRun {
            request_key: format!("run-{key}"),
            revision: p.revision,
            rounds,
            minutes: 10,
            processing_request: AI_PROCESSING_REQUEST_VERSION.into(),
        },
    };
    let r = w
        .worker
        .app
        .request_workspace_execution(owner, &p.id, input.clone())
        .await
        .unwrap();
    assert_eq!(
        r.run.id,
        w.worker
            .app
            .request_workspace_execution(owner, &p.id, input)
            .await
            .unwrap()
            .run
            .id
    );
    (p, r.run.id)
}
async fn run(w: &World, id: &str) -> ExplorationRun {
    w.worker
        .app
        .exploration_execution(&w.worker.reviewer, id)
        .await
        .unwrap()
        .1
}
#[tokio::test]
async fn same_operator_distinct_owners_capture_restore_replacement_and_private_attribution() {
    let (w, provider) = world().await;
    let other = w
        .worker
        .app
        .ensure_service_account(&"workspace-other".into(), "Other owner", Role::Endorser)
        .await
        .unwrap();
    let (a, ra) = start(&w, &w.author, "isolation-a", b"private-A", 2).await;
    let (b, rb) = start(&w, &other, "isolation-b", b"private-B", 1).await;
    let source = run(&w, &ra).await.provider_binding.unwrap()["snapshot"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        w.worker
            .app
            .request_workspace_execution(
                &other,
                &b.id,
                NewWorkspaceExecution {
                    snapshot: source,
                    exploration: NewExplorationRun {
                        revision: b.revision,
                        request_key: "foreign-snapshot-binding".into(),
                        rounds: 1,
                        minutes: 5,
                        processing_request: AI_PROCESSING_REQUEST_VERSION.into()
                    }
                }
            )
            .await
            .is_err()
    );
    assert!(
        w.worker
            .app
            .control_exploration(&w.author, &a.id, &rb, true)
            .await
            .is_err()
    );
    assert!(provider.state.lock().await.calls.is_empty());
    for _ in 0..2 {
        let job = w.jobs.claim().await.unwrap().unwrap();
        assert!(w.worker.exploration_job(&job).await.is_ok());
        w.jobs.complete(&job).await.unwrap();
    }
    let first = run(&w, &ra).await;
    assert_eq!(first.rounds.len(), 1);
    let ea = first.workspace_history[0].environment.as_ref().unwrap();
    let second = run(&w, &rb).await;
    let eb = second.workspace_history[0].environment.as_ref().unwrap();
    assert_eq!(ea.owner, eb.owner);
    assert_ne!(ea.sandbox, eb.sandbox);
    assert_ne!(ea.agent, eb.agent);
    assert!(first.workspace_history[0].retired);
    assert!(second.workspace_history[0].retired);
    assert!(matches!(
        w.worker.app.workspace_file(&other, &a.id, "missing").await,
        Err(mathesis_core::CoreError::NotFound { .. })
    ));
    assert!(
        w.stores
            .claim_workspace_environment(&b.id, &rb, 0, ea)
            .await
            .is_err()
    );
    let checkpoint = first.workspace_history[0].checkpoint.clone().unwrap();
    let artifacts = w
        .worker
        .app
        .workspace_history(&w.author, &a.id, None, None)
        .await
        .unwrap();
    let produced = artifacts
        .items
        .iter()
        .find(|a| {
            a.file
                .as_ref()
                .is_some_and(|f| f.path == "notes/result.txt")
        })
        .unwrap();
    assert_eq!(produced.provenance.as_ref().unwrap().run, ra);
    assert_eq!(
        w.worker
            .app
            .workspace_file(&w.author, &a.id, &produced.id)
            .await
            .unwrap()
            .1,
        b"captured:private-A"
    );
    tokio::time::sleep(Duration::from_millis(1100)).await;
    // Re-enqueue the same admitted run: the previous agent/sandbox is retired.
    w.stores
        .enqueue(
            &mathesis_core::app::exploration_job_id(&ra),
            JobKind::Exploration,
        )
        .await
        .unwrap();
    let job = w.jobs.claim().await.unwrap().unwrap();
    w.worker.exploration_job(&job).await.unwrap();
    let saved = run(&w, &ra).await;
    assert_eq!(saved.state, ExplorationState::Completed);
    assert_eq!(saved.workspace_history[1].source_snapshot, checkpoint);
    assert_ne!(
        saved.workspace_history[1]
            .environment
            .as_ref()
            .unwrap()
            .sandbox,
        ea.sandbox
    );
    let s = provider.state.lock().await;
    assert_eq!(s.creates.len(), 3);
    assert_eq!(s.turns.len(), 3);
    assert_eq!(s.retired.len(), 3);
    // Same root in another environment has no bytes, despite the operator owning both.
    let path = format!("{}/notes/input.txt", first.workspace_history[0].root);
    assert!(s.files.contains_key(&(n(&ea.agent), path.clone())));
    assert!(!s.files.contains_key(&(n(&eb.agent), path)));
}
#[tokio::test]
async fn unknown_create_restore_write_and_paid_turn_resume_original_identities() {
    for phase in [1, 2, 3, 5] {
        let (w, p) = world().await;
        let (_, id) = start(&w, &w.author, &format!("crash-{phase}"), b"known-bytes", 1).await;
        p.interrupt.store(phase, Ordering::SeqCst);
        let job = w.jobs.claim().await.unwrap().unwrap();
        {
            let work = w.worker.exploration_job(&job);
            tokio::pin!(work);
            tokio::select! { _=p.entered.notified()=>{},result=&mut work=>panic!("did not reach crash boundary: {result:?}") }
        }
        // A second lease holder resumes persisted state; no new key or environment.
        assert!(w.worker.exploration_job(&job).await.is_ok());
        let saved = run(&w, &id).await;
        assert_eq!(saved.state, ExplorationState::Completed);
        let s = p.state.lock().await;
        assert_eq!(s.creates.len(), 1);
        assert_eq!(s.turns.len(), 1);
        assert_eq!(s.retired.len(), 1);
    }
}
#[tokio::test]
async fn capture_mismatch_preserves_source_and_cleans_owned_environment() {
    let (w, p) = world().await;
    p.corrupt.store(true, Ordering::SeqCst);
    let (project, id) = start(&w, &w.author, "bad-capture", b"original", 1).await;
    let job = w.jobs.claim().await.unwrap().unwrap();
    w.worker.exploration_job(&job).await.unwrap();
    let saved = run(&w, &id).await;
    assert_eq!(saved.state, ExplorationState::Completed);
    let state = &saved.workspace_history[0];
    assert_eq!(state.status, "partial");
    assert!(state.checkpoint.is_none());
    assert!(state.retired);
    assert_eq!(
        w.worker
            .app
            .workspace_snapshots(&w.author, &project.id, None, None)
            .await
            .unwrap()
            .items
            .len(),
        1
    );
    assert_eq!(p.state.lock().await.retired.len(), 1);
}

#[tokio::test]
async fn lost_lease_cannot_capture_promote_or_dispatch_and_next_holder_resumes() {
    let (w, p) = world().await;
    let (_, id) = start(&w, &w.author, "lease-fence", b"lease-input", 1).await;
    p.interrupt.store(4, Ordering::SeqCst);
    let job = w.jobs.claim().await.unwrap().unwrap();
    {
        let work = w.worker.exploration_job(&job);
        tokio::pin!(work);
        tokio::select! {_=p.entered.notified()=>{},result=&mut work=>panic!("missing capture interruption {result:?}")}
    }
    let before = run(&w, &id).await;
    assert_eq!(before.workspace_runtime.as_ref().unwrap().captured.len(), 1);
    assert!(
        before
            .workspace_runtime
            .as_ref()
            .unwrap()
            .checkpoint
            .is_none()
    );
    assert!(
        w.worker
            .app
            .commit_workspace_capture(&w.worker.reviewer, &id, 0)
            .await
            .is_err()
    );
    let current = before.workspace_runtime.as_ref().unwrap();
    let mut forged = current.clone();
    forged.checkpoint = Some("foreign-checkpoint".into());
    forged.status = "captured".into();
    assert!(
        w.worker
            .app
            .save_workspace_runtime(&w.worker.reviewer, &id, current, forged)
            .await
            .is_err()
    );
    w.jobs.defer(&job, Duration::ZERO).await.unwrap();
    let next = w.jobs.claim().await.unwrap().unwrap();
    assert_ne!(job.lease, next.lease);
    let calls = p.state.lock().await.calls.len();
    assert!(w.worker.exploration_job(&job).await.is_err());
    assert_eq!(p.state.lock().await.calls.len(), calls);
    w.worker.exploration_job(&next).await.unwrap();
    let saved = run(&w, &id).await;
    assert_eq!(saved.state, ExplorationState::Completed);
    assert!(saved.workspace_history[0].checkpoint.is_some());
    assert_eq!(p.state.lock().await.turns.len(), 1);
}
#[tokio::test]
async fn revocation_during_capture_preserves_partial_receipts_without_checkpoint_promotion() {
    let (w, p) = world().await;
    let (project, id) = start(&w, &w.author, "revoke-capture", b"revoked-input", 1).await;
    p.interrupt.store(4, Ordering::SeqCst);
    let job = w.jobs.claim().await.unwrap().unwrap();
    {
        let work = w.worker.exploration_job(&job);
        tokio::pin!(work);
        tokio::select! {_=p.entered.notified()=>{},result=&mut work=>panic!("missing capture interruption {result:?}")}
    }
    w.worker
        .app
        .control_exploration(&w.author, &project.id, &id, false)
        .await
        .unwrap();
    w.worker.exploration_job(&job).await.unwrap();
    let saved = run(&w, &id).await;
    assert_eq!(saved.state, ExplorationState::Stopped);
    let runtime = saved.workspace_runtime.unwrap();
    assert!(runtime.checkpoint.is_none());
    assert_eq!(runtime.captured.len(), 1);
    assert!(runtime.retired);
    assert!(saved.rounds.is_empty());
    assert_eq!(p.state.lock().await.turns.len(), 1);
    assert_eq!(
        w.worker
            .app
            .workspace_snapshots(&w.author, &project.id, None, None)
            .await
            .unwrap()
            .items
            .len(),
        1
    );
}
#[tokio::test]
async fn credential_replacement_and_foreign_agent_binding_stop_before_provider_file_access() {
    for foreign in [false, true] {
        let (w, p) = world().await;
        let (_, id) = start(
            &w,
            &w.author,
            if foreign {
                "foreign-binding"
            } else {
                "changed-token"
            },
            b"bound-input",
            1,
        )
        .await;
        p.interrupt.store(3, Ordering::SeqCst);
        let job = w.jobs.claim().await.unwrap().unwrap();
        {
            let work = w.worker.exploration_job(&job);
            tokio::pin!(work);
            tokio::select! {_=p.entered.notified()=>{},result=&mut work=>panic!("missing turn interruption {result:?}")}
        }
        let mut saved = run(&w, &id).await;
        if foreign {
            let previous = saved.workspace_runtime.clone().unwrap();
            let mut changed = previous.clone();
            changed.environment.as_mut().unwrap().agent = "agt_foreign".into();
            assert!(
                w.worker
                    .app
                    .save_workspace_runtime(&w.worker.reviewer, &id, &previous, changed.clone())
                    .await
                    .is_err()
            );
            // Inject corrupt persistence to verify the worker also refuses before I/O.
            saved.workspace_runtime = Some(changed);
            let revision = saved.revision;
            saved.revision += 1;
            w.stores.replace_run(&saved, revision).await.unwrap();
        } else {
            p.epoch.store(1, Ordering::SeqCst);
        }
        let calls = p.state.lock().await.calls.len();
        let result = w.worker.exploration_job(&job).await;
        if foreign {
            assert!(result.is_err());
        } else {
            assert!(!result.unwrap());
        }
        assert_eq!(p.state.lock().await.calls.len(), calls);
        assert_eq!(p.state.lock().await.turns.len(), 1);
    }
}

#[tokio::test]
async fn real_mongo_restart_preserves_partial_capture_claim_and_exact_replacement_restore() {
    let Ok(uri) = std::env::var("WISHPOOL_TEST_MONGODB_URI") else {
        eprintln!("WISHPOOL_TEST_MONGODB_URI not set; skipping actual Mongo workspace runtime");
        return;
    };
    let db = format!(
        "wishpool_test_workspace_{}",
        mathesis_core::ids::new_uuid().replace('-', "")
    );
    let first = crate::store::MongoStore::connect(&uri, &db).await.unwrap();
    let (mut w, p) = world().await;
    let mut ports = w.stores.ports(Arc::new(SystemClock), Arc::new(LatexReader));
    ports.exploration = Arc::new(first.clone());
    ports.blobs = Arc::new(first.clone());
    w.worker.app = App::new(ports, Policy::default(), BTreeSet::new());
    let (project, id) = start(&w, &w.author, "mongo-runtime", b"mongo-exact\0\xff", 2).await;
    p.interrupt.store(4, Ordering::SeqCst);
    let job = w.jobs.claim().await.unwrap().unwrap();
    {
        let work = w.worker.exploration_job(&job);
        tokio::pin!(work);
        tokio::select! {_=p.entered.notified()=>{},result=&mut work=>panic!("missing Mongo capture interruption {result:?}")}
    }
    let reopened = crate::store::MongoStore::connect(&uri, &db).await.unwrap();
    let persisted = mathesis_core::ports::ExplorationStore::run(&reopened, &id)
        .await
        .unwrap()
        .unwrap();
    let runtime = persisted.workspace_runtime.unwrap();
    assert_eq!(runtime.captured.len(), 1);
    assert!(runtime.checkpoint.is_none());
    let e = runtime.environment.unwrap();
    assert!(
        reopened
            .claim_workspace_environment("foreign-project", "foreign-run", 0, &e)
            .await
            .is_err()
    );
    let mut changed = e.clone();
    changed.namespace = "replacement-credential".into();
    assert!(
        reopened
            .claim_workspace_environment("foreign-project", "foreign-run", 0, &changed)
            .await
            .is_err()
    );
    let mut ports = w.stores.ports(Arc::new(SystemClock), Arc::new(LatexReader));
    ports.exploration = Arc::new(reopened.clone());
    ports.blobs = Arc::new(reopened.clone());
    w.worker.app = App::new(ports, Policy::default(), BTreeSet::new());
    assert!(w.worker.exploration_job(&job).await.unwrap());
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let next = w.jobs.claim().await.unwrap().unwrap();
    assert!(!w.worker.exploration_job(&next).await.unwrap());
    let saved = run(&w, &id).await;
    assert_eq!(saved.state, ExplorationState::Completed);
    assert_eq!(saved.workspace_history.len(), 2);
    let checkpoint = saved.workspace_history[0].checkpoint.as_ref().unwrap();
    assert_eq!(&saved.workspace_history[1].source_snapshot, checkpoint);
    let h = reopened.workspace(&project.id).await.unwrap();
    assert_eq!(h.snapshots.len(), 3);
    assert_eq!(
        h.snapshots.last().unwrap().provenance.as_ref().unwrap().run,
        id
    );
    let artifact = h
        .artifacts
        .iter()
        .rev()
        .find(|a| {
            a.file
                .as_ref()
                .is_some_and(|f| f.path == "notes/result.txt")
        })
        .unwrap();
    assert_eq!(
        w.worker
            .app
            .workspace_file(&w.author, &project.id, &artifact.id)
            .await
            .unwrap()
            .1,
        b"captured:mongo-exact\0\xff"
    );
    assert_eq!(p.state.lock().await.turns.len(), 2);
    reopened.shutdown().await;
    first.shutdown().await;
    mongodb::Client::with_uri_str(&uri)
        .await
        .unwrap()
        .database(&db)
        .drop()
        .await
        .unwrap();
}

async fn reject_changed_append_candidates(
    store: &crate::store::MongoStore,
    project: &str,
    collection: &str,
    original: &mongodb::bson::Document,
) {
    let artifact = collection == "research_workspace_artifacts";
    let original: Value = if artifact {
        json!(crate::store::from_document::<WorkspaceArtifact>(original.clone()).unwrap())
    } else {
        json!(crate::store::from_document::<WorkspaceSnapshot>(original.clone()).unwrap())
    };
    let mut fields = vec![
        "project",
        "actor",
        "request_key",
        "request_digest",
        "provenance",
        "rights",
        "blob",
        "sha256",
        "bytes",
        "path",
        "creator",
        "version",
    ];
    fields.extend(if artifact {
        vec!["text", "context", "url", "agent_owner"]
    } else {
        vec![
            "project_revision",
            "question_revision",
            "parent",
            "artifacts",
            "digest",
        ]
    });
    for field in fields {
        let mut changed = original.clone();
        match field {
            "provenance" => changed["provenance"]["authorization_generation"] = json!(999),
            "rights" | "blob" | "version" | "sha256" | "bytes" | "path" | "creator" => {
                let f = if artifact {
                    &mut changed["file"]
                } else {
                    &mut changed["files"][0]
                };
                match field {
                    "rights" => f["rights"] = json!(ResourceRights::ReferenceOnly),
                    "blob" => f["blob"]["id"] = json!("foreign-gridfs-identity"),
                    "version" => f["version"] = json!(999),
                    "sha256" => f["blob"]["sha256"] = json!("0".repeat(64)),
                    "bytes" => f["blob"]["bytes"] = json!(999),
                    _ => f[field] = json!("foreign-candidate"),
                }
            }
            "project_revision" | "question_revision" => changed[field] = json!(999),
            "artifacts" => changed[field] = json!(["foreign-artifact"]),
            "context" => changed[field] = json!({"kind":"question", "version":999}),
            _ => changed[field] = json!("foreign-candidate"),
        }
        let mut h = store.workspace(project).await.unwrap();
        let expected = h.revision;
        h.revision += 1;
        if artifact {
            h.artifacts.push(serde_json::from_value(changed).unwrap());
        } else {
            h.snapshots.push(serde_json::from_value(changed).unwrap());
        }
        assert!(
            matches!(
                store.save_workspace(&h, expected).await,
                Err(mathesis_core::CoreError::Conflict(_))
            ),
            "accepted changed {field}"
        );
    }
}

#[derive(Clone, Copy)]
enum OrdinaryCommand {
    SamePathSave,
    ProjectEdit,
}

async fn mongo_append_recovery(
    collection: &'static str,
    point: crate::store::append_fault::Point,
    pause: bool,
    competing_commit: bool,
    restore_next: bool,
    ordinary: Option<(OrdinaryCommand, bool)>,
) {
    use crate::store::append_fault::{FAULT, Fault, Point};
    use mathesis_core::ports::BlobStore;
    use mongodb::bson::doc;

    let Ok(uri) = std::env::var("WISHPOOL_TEST_MONGODB_URI") else {
        eprintln!("WISHPOOL_TEST_MONGODB_URI not set; skipping Mongo append recovery");
        return;
    };
    let db = format!(
        "wishpool_test_append_{}",
        mathesis_core::ids::new_uuid().replace('-', "")
    );
    let first = crate::store::MongoStore::connect(&uri, &db).await.unwrap();
    let (mut w, provider) = world().await;
    let mut ports = w.stores.ports(Arc::new(SystemClock), Arc::new(LatexReader));
    ports.exploration = Arc::new(first.clone());
    ports.blobs = Arc::new(first.clone());
    ports.queue = Arc::new(first.clone());
    w.worker.app = App::new(ports, Policy::default(), BTreeSet::new());
    w.worker.jobs = Arc::new(first.clone());
    let (project, id) = start(
        &w,
        &w.author,
        "append-recovery",
        b"selected\0\xff",
        if restore_next { 2 } else { 1 },
    )
    .await;
    let job = first.claim().await.unwrap().unwrap();
    let mut intervening_file = None;
    let mut intervening_project = None;
    let fault = Fault::new(collection, point, pause);
    {
        let work = FAULT.scope(fault.clone(), w.worker.exploration_job(&job));
        tokio::pin!(work);
        if pause {
            tokio::select! {
                _=fault.entered.notified()=>{},
                result=&mut work=>panic!("missing metadata interruption: {result:?}"),
                _=tokio::time::sleep(Duration::from_secs(20))=>panic!("append boundary timed out"),
            }
            if let Some((command, resume)) = ordinary {
                // Exercise the ordinary authorized App input with a DIFFERENT
                // actor/body, while Mongo has an invisible capture candidate.
                assert_ne!(w.author.person, w.worker.reviewer.person);
                match command {
                    OrdinaryCommand::SamePathSave => {
                        let h = first.workspace(&project.id).await.unwrap();
                        let base = h
                            .artifacts
                            .iter()
                            .filter_map(|a| a.file.as_ref())
                            .filter(|f| f.path == "notes/input.txt")
                            .max_by_key(|f| f.version)
                            .unwrap();
                        let saved = w
                            .worker
                            .app
                            .contribute_workspace(
                                &w.author,
                                &project.id,
                                WorkspaceContribution {
                                    request_key: "ordinary-intervening-save".into(),
                                    text: "Human edit while original capture is interrupted".into(),
                                    context: WorkspaceContext::Project,
                                    file: Some(WorkspaceFileInput {
                                        path: base.path.clone(),
                                        base_version: base.version,
                                        content_base64: STANDARD.encode(b"human intervening edit"),
                                        rights: ResourceRights::Owned,
                                    }),
                                    url: None,
                                },
                            )
                            .await
                            .unwrap();
                        assert!(saved.file.as_ref().unwrap().version > base.version);
                        intervening_file = Some(saved);
                    }
                    OrdinaryCommand::ProjectEdit => {
                        let current = w
                            .worker
                            .app
                            .research_project(&w.author, &project.id)
                            .await
                            .unwrap();
                        let edited = w
                            .worker
                            .app
                            .edit_research_project(
                                &w.author,
                                &project.id,
                                EditResearchProject {
                                    revision: current.revision,
                                    title: "Intervening human title".into(),
                                    seed: "Intervening human research question".into(),
                                },
                            )
                            .await
                            .unwrap();
                        assert!(edited.revision > current.revision);
                        intervening_project = Some(edited);
                    }
                }
                if resume {
                    // Also exercise an actual header CAS loss and immediate
                    // rebase, without abandoning the original worker future.
                    fault.resume.notify_one();
                    assert_eq!(work.await.unwrap(), restore_next);
                }
            } else if competing_commit {
                // Another matching writer commits while the original holder is
                // paused. Its later CAS loss must not delete the shared metadata.
                let candidate = first
                    .raw(collection)
                    .find_one(doc! {"provenance.run":&id})
                    .await
                    .unwrap()
                    .unwrap();
                let mut h = first.workspace(&project.id).await.unwrap();
                let expected = h.revision;
                h.revision += 1;
                if collection == "research_workspace_artifacts" {
                    h.artifacts
                        .push(crate::store::from_document(candidate).unwrap());
                } else {
                    h.snapshots
                        .push(crate::store::from_document(candidate).unwrap());
                }
                first.save_workspace(&h, expected).await.unwrap();
                fault.resume.notify_one();
                assert!(!work.await.unwrap());
            }
            // Drop the worker future exactly after the real insert, before CAS.
        } else {
            let result = work.await;
            assert_eq!(result.is_err(), point == Point::BeforeHeader);
        }
    }
    assert!(fault.fired.load(Ordering::SeqCst));
    let original = first
        .raw(collection)
        .find_one(doc! {"provenance.run":&id})
        .await
        .unwrap()
        .unwrap();
    let candidate_id = original.get_str("id").unwrap();
    let persisted = first.run(&id).await.unwrap().unwrap();
    let runtime = persisted
        .workspace_runtime
        .as_ref()
        .or_else(|| persisted.workspace_history.last())
        .unwrap()
        .clone();
    assert_eq!(runtime.captured.len(), 2);
    let checkpoint_pending =
        (pause && !competing_commit && !ordinary.is_some_and(|(_, resume)| resume))
            || point == Point::BeforeHeader;
    if checkpoint_pending {
        assert!(runtime.checkpoint.is_none());
        let h = first.workspace(&project.id).await.unwrap();
        assert!(!h.artifacts.iter().any(|a| a.id == candidate_id));
        assert!(!h.snapshots.iter().any(|s| s.id == candidate_id));
        assert!(provider.state.lock().await.deleted.is_empty());
        assert!(provider.state.lock().await.retired.is_empty());
        reject_changed_append_candidates(&first, &project.id, collection, &original).await;
        let mut changed = runtime.clone();
        changed.capture_commit = None;
        assert!(
            w.worker
                .app
                .save_workspace_runtime(&w.worker.reviewer, &id, &runtime, changed)
                .await
                .is_err()
        );
    }
    // Expire only this test's lease. The next holder claims the existing Mongo
    // job; there is no new request, queue identity, run, round or paid turn.
    first
        .raw("review_jobs")
        .update_one(
            doc! {"lease":&job.lease},
            doc! {"$set":{"lease_until":mongodb::bson::DateTime::from_millis(0)}},
        )
        .await
        .unwrap();
    let reopened = crate::store::MongoStore::connect(&uri, &db).await.unwrap();
    let mut ports = w.stores.ports(Arc::new(SystemClock), Arc::new(LatexReader));
    ports.exploration = Arc::new(reopened.clone());
    ports.blobs = Arc::new(reopened.clone());
    ports.queue = Arc::new(reopened.clone());
    w.worker.app = App::new(ports, Policy::default(), BTreeSet::new());
    w.worker.jobs = Arc::new(reopened.clone());
    let replacement = reopened.claim().await.unwrap().unwrap();
    assert_eq!(replacement.submission, job.submission);
    assert_ne!(replacement.lease, job.lease);
    let calls = provider.state.lock().await.calls.len();
    let stale = w.worker.exploration_job(&job).await;
    if checkpoint_pending {
        assert!(stale.is_err());
    } else {
        assert!(!stale.unwrap()); // already settled; no execution or file access
    }
    assert_eq!(provider.state.lock().await.calls.len(), calls);
    assert_eq!(
        w.worker.exploration_job(&replacement).await.unwrap(),
        restore_next
    );
    if !restore_next {
        reopened.complete(&replacement).await.unwrap();
        assert!(reopened.claim().await.unwrap().is_none());
    }
    let saved = run(&w, &id).await;
    if !restore_next {
        assert_eq!(saved.state, ExplorationState::Completed);
    }
    assert_eq!(saved.rounds.len(), 1);
    assert_eq!(
        saved.authorization_generation,
        persisted.authorization_generation
    );
    assert_eq!(saved.workspace_history.len(), 1);
    let complete = &saved.workspace_history[0];
    assert_eq!(complete.environment, runtime.environment);
    assert_eq!(complete.source_snapshot, runtime.source_snapshot);
    assert_eq!(complete.source_digest, runtime.source_digest);
    assert!(complete.retired);
    let checkpoint = complete.checkpoint.as_ref().unwrap();
    let h = reopened.workspace(&project.id).await.unwrap();
    assert_eq!(h.snapshots.len(), 2); // original source + exactly one complete output
    assert_eq!(
        h.artifacts.len(),
        3 + usize::from(intervening_file.is_some())
    );
    // Every committed path/version pair is unique, even when visibility order
    // differs from reservation order. The human save remains the latest version.
    let mut versions = BTreeSet::new();
    for f in h.artifacts.iter().filter_map(|a| a.file.as_ref()) {
        assert!(versions.insert((&f.path, f.version)));
    }
    if let Some(human) = &intervening_file {
        let stored = h.artifacts.iter().find(|a| a.id == human.id).unwrap();
        assert_eq!(json!(stored), json!(human));
        assert_eq!(stored.actor, w.author.person);
        let file = stored.file.as_ref().unwrap();
        assert_eq!(
            w.worker
                .app
                .workspace_file(&w.author, &project.id, &human.id)
                .await
                .unwrap()
                .1,
            b"human intervening edit"
        );
        assert_eq!(
            h.artifacts
                .iter()
                .filter_map(|a| a.file.as_ref())
                .filter(|f| f.path == file.path)
                .map(|f| f.version)
                .max(),
            Some(file.version)
        );
    }
    if let Some(edited) = &intervening_project {
        let current = w
            .worker
            .app
            .research_project(&w.author, &project.id)
            .await
            .unwrap();
        assert_eq!(json!(current), json!(edited));
        let pinned = runtime
            .capture_commit
            .as_ref()
            .unwrap()
            .snapshot
            .project_revision;
        assert!(pinned < current.revision);
    }
    let s = h.snapshots.iter().find(|s| &s.id == checkpoint).unwrap();
    assert_eq!(json!(s.files), json!(runtime.captured));
    assert_eq!(
        json!(s),
        json!(runtime.capture_commit.as_ref().unwrap().snapshot)
    );
    assert_eq!(s.parent.as_ref(), Some(&runtime.source_snapshot));
    assert_eq!(s.actor, w.worker.reviewer.person);
    assert_eq!(s.provenance.as_ref().unwrap().run, id);
    assert_eq!(s.provenance.as_ref().unwrap().round, 0);
    assert_eq!(
        s.provenance.as_ref().unwrap().authorization_generation,
        saved.authorization_generation
    );
    for file in &runtime.captured {
        let a = h
            .artifacts
            .iter()
            .find(|a| {
                a.provenance.as_ref().is_some_and(|p| p.run == id)
                    && a.file.as_ref().is_some_and(|f| f.path == file.path)
            })
            .unwrap();
        let f = a.file.as_ref().unwrap();
        assert_eq!(
            serde_json::to_value(f).unwrap(),
            serde_json::to_value(file).unwrap()
        );
        assert_eq!(a.actor, s.actor);
        assert_eq!(a.provenance, s.provenance);
        let expected = if f.path == "notes/input.txt" {
            b"selected\0\xff".as_slice()
        } else {
            b"captured:selected\0\xff".as_slice()
        };
        assert_eq!(reopened.get(&f.blob.id).await.unwrap().unwrap(), expected);
        assert_eq!(
            w.worker
                .app
                .workspace_file(&w.author, &project.id, &a.id)
                .await
                .unwrap()
                .1,
            expected
        );
    }
    // The original raw candidate (including its first timestamp) was adopted,
    // not reconstructed or overwritten after reopening.
    assert_eq!(
        reopened
            .raw(collection)
            .find_one(doc! {"id":candidate_id})
            .await
            .unwrap()
            .unwrap(),
        original
    );
    assert_eq!(
        reopened
            .raw(collection)
            .count_documents(doc! {"id":candidate_id})
            .await
            .unwrap(),
        1
    );
    let snapshots = w
        .worker
        .app
        .workspace_snapshots(&w.author, &project.id, None, None)
        .await
        .unwrap();
    assert!(snapshots.items.iter().any(|s| &s.id == checkpoint));
    let remote = provider.state.lock().await;
    assert_eq!(remote.creates.len(), 1);
    assert_eq!(remote.turns.len(), 1);
    assert_eq!(remote.deleted.len(), 1);
    assert_eq!(remote.retired.len(), 1);
    drop(remote);
    if restore_next {
        // Recovery above completed and cleaned up with only the original turn.
        // Now exercise the already-authorized second round of that same run,
        // restoring the recovered checkpoint through the ordinary worker path.
        tokio::time::sleep(Duration::from_millis(1100)).await;
        let next = reopened.claim().await.unwrap().unwrap();
        assert_eq!(next.submission, job.submission);
        assert!(!w.worker.exploration_job(&next).await.unwrap());
        reopened.complete(&next).await.unwrap();
        let continued = run(&w, &id).await;
        assert_eq!(continued.state, ExplorationState::Completed);
        let restored = &continued.workspace_history[1];
        assert_eq!(&restored.source_snapshot, checkpoint);
        assert_eq!(restored.source_digest, s.digest);
        assert!(restored.restored);
        assert!(restored.retired);
        let env = restored.environment.as_ref().unwrap();
        let remote = provider.state.lock().await;
        for f in &s.files {
            let bytes = reopened.get(&f.blob.id).await.unwrap().unwrap();
            assert_eq!(
                remote
                    .files
                    .get(&(n(&env.agent), format!("{}/{}", restored.root, f.path))),
                Some(&bytes)
            );
        }
        assert_eq!(remote.turns.len(), 2); // original, explicitly admitted round budget
        assert_eq!(remote.retired.len(), 2);
    }
    reopened.shutdown().await;
    first.shutdown().await;
    mongodb::Client::with_uri_str(&uri)
        .await
        .unwrap()
        .database(&db)
        .drop()
        .await
        .unwrap();
}

#[tokio::test]
async fn real_mongo_metadata_append_interruption_recovers_original_capture() {
    use crate::store::append_fault::Point;
    for collection in [
        "research_workspace_artifacts",
        "research_workspace_snapshots",
    ] {
        mongo_append_recovery(collection, Point::Candidate, true, false, false, None).await;
    }
}

#[tokio::test]
async fn real_mongo_uncertain_workspace_append_acknowledgements_recover() {
    use crate::store::append_fault::Point;
    for collection in [
        "research_workspace_artifacts",
        "research_workspace_snapshots",
    ] {
        for point in [Point::Candidate, Point::BeforeHeader, Point::AfterHeader] {
            mongo_append_recovery(collection, point, false, false, false, None).await;
        }
    }
}

#[tokio::test]
async fn real_mongo_adopted_workspace_candidate_survives_losing_header_writer() {
    use crate::store::append_fault::Point;
    for collection in [
        "research_workspace_artifacts",
        "research_workspace_snapshots",
    ] {
        mongo_append_recovery(collection, Point::Candidate, true, true, false, None).await;
    }
}

#[tokio::test]
async fn real_mongo_recovered_checkpoint_restores_next_original_run_round() {
    use crate::store::append_fault::Point;
    for collection in [
        "research_workspace_artifacts",
        "research_workspace_snapshots",
    ] {
        mongo_append_recovery(collection, Point::Candidate, true, false, true, None).await;
    }
}

#[tokio::test]
async fn real_mongo_original_capture_survives_ordinary_same_path_save() {
    use crate::store::append_fault::Point;
    for resume in [false, true] {
        mongo_append_recovery(
            "research_workspace_artifacts",
            Point::Candidate,
            true,
            false,
            !resume,
            Some((OrdinaryCommand::SamePathSave, resume)),
        )
        .await;
    }
}

#[tokio::test]
async fn real_mongo_original_checkpoint_survives_ordinary_project_edit() {
    use crate::store::append_fault::Point;
    for resume in [false, true] {
        mongo_append_recovery(
            "research_workspace_snapshots",
            Point::Candidate,
            true,
            false,
            !resume,
            Some((OrdinaryCommand::ProjectEdit, resume)),
        )
        .await;
    }
}

#[tokio::test]
async fn real_mongo_captured_original_source_survives_restart_and_owner_selected_preparation() {
    let Ok(uri) = std::env::var("WISHPOOL_TEST_MONGODB_URI") else {
        eprintln!("WISHPOOL_TEST_MONGODB_URI not set; skipping Mongo capture/publication join");
        return;
    };
    let db = format!(
        "wishpool_test_workspace_{}",
        mathesis_core::ids::new_uuid().replace('-', "")
    );
    let first = crate::store::MongoStore::connect(&uri, &db).await.unwrap();
    let (mut w, provider) = world().await;
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../../../../fixtures/preprint-preparation-input.json"
    ))
    .unwrap();
    let source = fixture["manuscript"].as_str().unwrap();
    let mut ports = w.stores.ports(Arc::new(SystemClock), Arc::new(LatexReader));
    ports.exploration = Arc::new(first.clone());
    ports.blobs = Arc::new(first.clone());
    w.worker.app = App::new(ports, Policy::default(), BTreeSet::new());
    let (project, id) = start(&w, &w.author, "capture-publication", source.as_bytes(), 1).await;
    let job = w.jobs.claim().await.unwrap().unwrap();
    assert!(!w.worker.exploration_job(&job).await.unwrap());
    w.jobs.complete(&job).await.unwrap();
    let saved = run(&w, &id).await;
    assert_eq!(saved.state, ExplorationState::Completed);
    assert!(saved.workspace_history[0].checkpoint.is_some());
    assert!(saved.workspace_history[0].retired);
    assert_eq!(provider.state.lock().await.turns.len(), 1);

    let reopened = crate::store::MongoStore::connect(&uri, &db).await.unwrap();
    let mut ports = w.stores.ports(Arc::new(SystemClock), Arc::new(LatexReader));
    ports.exploration = Arc::new(reopened.clone());
    ports.blobs = Arc::new(reopened.clone());
    w.worker.app = App::new(ports, Policy::default(), BTreeSet::new());
    let project = w
        .worker
        .app
        .research_project(&w.author, &project.id)
        .await
        .unwrap();
    let history = reopened.workspace(&project.id).await.unwrap();
    let captured = history
        .artifacts
        .iter()
        .find(|a| {
            a.provenance.as_ref().is_some_and(|p| p.run == id)
                && a.file.as_ref().is_some_and(|f| f.path == "notes/input.txt")
        })
        .unwrap();
    let generated = history
        .artifacts
        .iter()
        .find(|a| {
            a.file
                .as_ref()
                .is_some_and(|f| f.path == "notes/result.txt")
        })
        .unwrap();
    let file = captured.file.as_ref().unwrap();
    assert_eq!(file.creator, w.author.person);
    assert_eq!(file.rights, ResourceRights::Owned);
    assert_eq!(
        generated.file.as_ref().unwrap().rights,
        ResourceRights::ReferenceOnly
    );
    let selection = |a: &WorkspaceArtifact| {
        let f = a.file.as_ref().unwrap();
        PublishWorkspaceVersion {
            artifact: a.id.clone(),
            title: "Complete original source".into(),
            kind: "manuscript".into(),
            file_version: Some(f.version),
            file_sha256: Some(f.blob.sha256.clone()),
            rights: f.rights,
        }
    };
    let mut input = NewPreprintRelease {
        revision: project.revision,
        request_key: "publish-captured-original".into(),
        authors: vec!["Original Author".into()],
        abstract_text: "Exact restored source, selected after capture.".into(),
        resource_versions: vec![],
        workspace_artifacts: vec![selection(captured)],
        research_rounds: vec![],
        rights_confirmed: true,
        license: "CC-BY-4.0".into(),
    };
    let app = &w.worker.app;
    assert!(
        app.publish_preprint(
            &w.author,
            AuthenticationMethod::Bearer,
            &project.id,
            input.clone()
        )
        .await
        .is_err()
    );
    input.workspace_artifacts = vec![selection(generated)];
    assert!(
        app.publish_preprint(
            &w.author,
            AuthenticationMethod::CookieSession,
            &project.id,
            input.clone()
        )
        .await
        .is_err()
    );
    input.workspace_artifacts = vec![selection(captured)];
    let release = app
        .publish_preprint(
            &w.author,
            AuthenticationMethod::CookieSession,
            &project.id,
            input.clone(),
        )
        .await
        .unwrap();
    assert_eq!(
        app.publish_preprint(
            &w.author,
            AuthenticationMethod::CookieSession,
            &project.id,
            input
        )
        .await
        .unwrap()
        .digest,
        release.digest
    );
    assert_eq!(release.resources.len(), 1);
    assert_eq!(release.resources[0].editor, captured.actor);
    assert_eq!(release.source_markdown().as_bytes(), source.as_bytes());
    assert_eq!(
        app.preprint_media(&release.id, &captured.id, file.version)
            .await
            .unwrap()
            .1,
        source.as_bytes()
    );
    assert!(
        app.preprint_preparation(&release.id)
            .await
            .unwrap()
            .is_none()
    );
    assert!(app.preprint_archive(&release.id).await.unwrap().is_none());
    let prepared = app
        .select_preprint_preparation(
            &w.author,
            AuthenticationMethod::CookieSession,
            &release.id,
            SelectPreprintPreparation {
                request_key: "prepare-captured-original".into(),
                release_sha256: release.digest.clone(),
                marker: PREPRINT_PREPARATION_MARKER.into(),
                context: serde_json::from_value(fixture["input"]["context"].clone()).unwrap(),
                self_contained: true,
                rights_confirmed: true,
                license: release.license.clone(),
            },
        )
        .await
        .unwrap();
    let archive = app.preprint_preparation_source(&release.id).await.unwrap();
    let members = mathesis_latex::source_members::read(&archive)
        .unwrap()
        .members;
    prepared.input.validate_members(&archive, &members).unwrap();
    assert_eq!(members["source.md"], source.as_bytes());
    assert_eq!(members.len(), 2);
    assert!(app.preprint_archive(&release.id).await.unwrap().is_none());
    assert!(
        app.preprint_external_progress(&release.id)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(w.jobs.claim().await.unwrap().is_none());
    assert_eq!(provider.state.lock().await.turns.len(), 1);
    reopened.shutdown().await;
    first.shutdown().await;
    mongodb::Client::with_uri_str(&uri)
        .await
        .unwrap()
        .database(&db)
        .drop()
        .await
        .unwrap();
}

#[tokio::test]
async fn confirmed_environment_loss_retains_prior_checkpoint_for_the_next_authorized_round() {
    let (w, p) = world().await;
    let (_, id) = start(&w, &w.author, "lost-environment", b"durable-before-loss", 3).await;
    let first = w.jobs.claim().await.unwrap().unwrap();
    assert!(w.worker.exploration_job(&first).await.unwrap());
    let saved = run(&w, &id).await;
    let checkpoint = saved.workspace_history[0].checkpoint.clone().unwrap();
    p.lose_capture.store(true, Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let second = w.jobs.claim().await.unwrap().unwrap();
    assert!(w.worker.exploration_job(&second).await.unwrap());
    let partial = run(&w, &id).await;
    assert_eq!(partial.workspace_history[1].status, "partial");
    assert!(partial.workspace_history[1].checkpoint.is_none());
    p.lose_capture.store(false, Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let third = w.jobs.claim().await.unwrap().unwrap();
    assert!(!w.worker.exploration_job(&third).await.unwrap());
    let complete = run(&w, &id).await;
    assert_eq!(complete.state, ExplorationState::Completed);
    assert_eq!(complete.workspace_history[2].source_snapshot, checkpoint);
    assert!(complete.workspace_history[2].checkpoint.is_some());
    let remote = p.state.lock().await;
    assert_eq!(remote.creates.len(), 3);
    assert_eq!(remote.turns.len(), 3);
    assert_eq!(remote.retired.len(), 3);
}
