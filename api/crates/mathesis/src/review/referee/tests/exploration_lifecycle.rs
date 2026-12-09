use super::*;
use mathesis_core::model::{
    AI_PROCESSING_REQUEST_VERSION, ExplorationState, NewExplorationRun, NewResearchProject,
};
use serde_json::{Value, json};

pub(super) struct Sources(pub(super) AtomicUsize);
#[async_trait]
impl mathesis_review::exploration::BibliographicSearch for Sources {
    async fn search(&self, query: &str) -> ReviewResult<Value> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(
            json!({"status":"retrieved","query":query,"provider":"engineering-fixture","sources":[],"limits":["No real bibliography or mathematical claim is tested here."]}),
        )
    }
}
struct Carrier {
    inner: ManagedTransport,
    interrupt_first: std::sync::atomic::AtomicBool,
    entered: tokio::sync::Notify,
    keys: Mutex<Vec<Option<String>>>,
    prompts: Mutex<Vec<String>>,
}
#[async_trait]
impl mathesis_review::cma::Transport for Carrier {
    async fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
        key: Option<&str>,
    ) -> ReviewResult<mathesis_review::cma::TransportReply> {
        if method == "POST" && path.ends_with("/responses") {
            self.inner
                .calls
                .lock()
                .await
                .push((method.into(), path.into()));
            self.keys.lock().await.push(key.map(str::to_owned));
            let prompt = body
                .as_ref()
                .and_then(|b| b["input"].as_str())
                .unwrap()
                .to_owned();
            assert!(prompt.contains("engineering-fixture"));
            assert!(prompt.contains("metadata"));
            self.prompts.lock().await.push(prompt);
            let id = format!("resp_{}", self.inner.created.load(Ordering::SeqCst));
            self.inner.answers.lock().await.insert(id.clone(),json!({"summary":"Fixture research round saved.","assumptions":["Engineering fixture"],"findings":["No mathematical validation claimed"],"next_steps":["Continue from saved inputs"],"limits":["Synthetic provider; no live service evidence"]}).to_string());
            if self.interrupt_first.swap(false, Ordering::SeqCst) {
                self.entered.notify_one();
                std::future::pending::<()>().await;
            }
            return Ok(mathesis_review::cma::TransportReply {
                status: 200,
                body: String::new(),
                response_id: Some(id),
            });
        }
        self.inner.request(method, path, body, key).await
    }
}
async fn setup(interrupt: bool, rounds: u32) -> (World, Arc<Carrier>, Arc<Sources>, String) {
    let mut w = World::new(vec![], false).await;
    let transport = Arc::new(Carrier {
        inner: ManagedTransport {
            created: AtomicUsize::new(0),
            calls: Mutex::new(vec![]),
            answers: Mutex::new(Default::default()),
        },
        interrupt_first: std::sync::atomic::AtomicBool::new(interrupt),
        entered: tokio::sync::Notify::new(),
        keys: Mutex::new(vec![]),
        prompts: Mutex::new(vec![]),
    });
    let source = Arc::new(Sources(AtomicUsize::new(0)));
    w.worker.literature = source.clone();
    w.worker.knowledge = None;
    let client = Arc::new(mathesis_review::cma::Client {
        transport: transport.clone(),
        workspace: "wks_test".into(),
        profile: Some(json!({"id":"agp_published","revision":1})),
        poll: Duration::from_millis(1),
    });
    w.worker.advisor = Some(Arc::new(mathesis_review::cma::CmaAdvisor {
        client,
        timeout: Duration::from_secs(30),
        audit_timeout: Duration::from_secs(30),
    }));
    let project = w
        .worker
        .app
        .new_research_project(
            &w.author,
            NewResearchProject {
                request_key: None,
                title: String::new(),
                seed: "Can every finite connected simple graph be colored with two colors?".into(),
            },
        )
        .await
        .unwrap();
    let run = w
        .worker
        .app
        .start_exploration(
            &w.author,
            &project.id,
            NewExplorationRun {
                revision: project.revision,
                request_key: "durable-research-request".into(),
                rounds,
                minutes: 15,
                processing_request: AI_PROCESSING_REQUEST_VERSION.into(),
            },
        )
        .await
        .unwrap();
    (w, transport, source, run.id)
}
#[tokio::test]
async fn shutdown_resumes_the_exact_uncertain_response_and_original_budget() {
    let (w, carrier, source, run) = setup(true, 1).await;
    let job = w.jobs.claim().await.unwrap().unwrap();
    let initial_attempts = job.attempts;
    let (stop, mut shutdown) = tokio::sync::watch::channel(false);
    let handle = w.worker.handle_until_shutdown(job, &mut shutdown);
    let interrupt = async {
        carrier.entered.notified().await;
        stop.send(true).unwrap();
    };
    tokio::join!(handle, interrupt);
    let (_, saved) = w
        .worker
        .app
        .exploration_execution(&w.worker.reviewer, &run)
        .await
        .unwrap();
    assert_eq!(saved.progress["agent_id"], "agt_1");
    assert!(saved.rounds.is_empty());
    let retry = w.jobs.claim().await.unwrap().unwrap();
    assert_eq!(retry.attempts, initial_attempts);
    w.worker.handle(retry).await;
    let (project, saved) = w
        .worker
        .app
        .exploration_execution(&w.worker.reviewer, &run)
        .await
        .unwrap();
    assert_eq!(saved.state, ExplorationState::Completed);
    assert_eq!(saved.rounds.len(), 1);
    assert_eq!(saved.max_rounds, 1);
    assert_eq!(carrier.inner.created.load(Ordering::SeqCst), 1);
    assert_eq!(source.0.load(Ordering::SeqCst), 1);
    let keys = carrier.keys.lock().await;
    assert_eq!(keys.len(), 2);
    assert!(keys[0].is_some());
    assert_eq!(keys[0], keys[1]);
    assert_eq!(saved.provider_history[0]["agent_id"], "agt_1");
    assert_eq!(saved.provider_history[0]["deleted"], true);
    let public_view = serde_json::to_value(
        w.worker
            .app
            .exploration_runs(&w.author, &project.id, None, None)
            .await
            .unwrap(),
    )
    .unwrap();
    assert!(!public_view.to_string().contains("agt_1"));
    assert!(w.file().await.rounds.is_empty());
}
#[tokio::test]
async fn requested_rounds_continue_from_saved_results_and_stop_at_the_authorized_bound() {
    let (w, carrier, source, run) = setup(false, 2).await;
    w.worker
        .handle(w.jobs.claim().await.unwrap().unwrap())
        .await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    w.worker
        .handle(w.jobs.claim().await.unwrap().unwrap())
        .await;
    let (_, saved) = w
        .worker
        .app
        .exploration_execution(&w.worker.reviewer, &run)
        .await
        .unwrap();
    assert_eq!(saved.state, ExplorationState::Completed);
    assert_eq!(saved.rounds.len(), 2);
    assert_eq!(carrier.inner.created.load(Ordering::SeqCst), 2);
    assert_eq!(source.0.load(Ordering::SeqCst), 1);
    assert!(carrier.prompts.lock().await[1].contains("Fixture research round saved."));
    assert!(w.jobs.claim().await.unwrap().is_none());
}

#[tokio::test]
async fn two_private_projects_on_one_operator_principal_wait_without_shared_file_or_model_calls() {
    use mathesis_core::model::{NewWorkspaceExecution, NewWorkspaceSnapshot};
    let (w, carrier, source, old) = setup(false, 1).await;
    let (p, _) = w
        .worker
        .app
        .exploration_execution(&w.worker.reviewer, &old)
        .await
        .unwrap();
    w.worker
        .app
        .control_exploration(&w.author, &p.id, &old, false)
        .await
        .unwrap();
    // Same configured Client, transport, operator credential and workspace for both projects.
    for n in 0..2 {
        let p = w
            .worker
            .app
            .new_research_project(
                &w.author,
                NewResearchProject {
                    request_key: Some(format!("isolated-project-{n}")),
                    seed: format!("Non-sensitive private project {n}"),
                    title: String::new(),
                },
            )
            .await
            .unwrap();
        let s = w
            .worker
            .app
            .commit_workspace_snapshot(
                &w.author,
                &p.id,
                NewWorkspaceSnapshot {
                    request_key: format!("isolated-snapshot-{n}"),
                    project_revision: p.revision,
                    artifacts: vec![],
                    parent: None,
                },
            )
            .await
            .unwrap();
        let r = w
            .worker
            .app
            .request_workspace_execution(
                &w.author,
                &p.id,
                NewWorkspaceExecution {
                    snapshot: s.id,
                    exploration: NewExplorationRun {
                        revision: p.revision,
                        request_key: format!("isolation-run-{n}"),
                        rounds: 1,
                        minutes: 5,
                        processing_request: AI_PROCESSING_REQUEST_VERSION.into(),
                    },
                },
            )
            .await
            .unwrap();
        assert_eq!(r.status, "queued");
    }
    while let Some(job) = w.jobs.claim().await.unwrap() {
        w.worker.handle(job).await;
    }
    assert!(carrier.inner.calls.lock().await.is_empty());
    assert_eq!(carrier.inner.created.load(Ordering::SeqCst), 0);
    assert_eq!(source.0.load(Ordering::SeqCst), 0);
}
