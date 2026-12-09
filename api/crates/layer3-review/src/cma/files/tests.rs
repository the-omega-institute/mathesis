use super::*;
use crate::cma::{RunStore, Transport, TransportReply};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::sync::Mutex;
struct Provider {
    calls: Mutex<Vec<(String, String)>>,
    deleted: AtomicBool,
    bytes: Mutex<Option<Vec<u8>>>,
}
#[async_trait]
impl Transport for Provider {
    async fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<serde_json::Value>,
        _: Option<&str>,
    ) -> ReviewResult<TransportReply> {
        self.calls.lock().await.push((method.into(), path.into()));
        let v = if path.contains("/files/content?") {
            match self.bytes.lock().await.as_ref() {
                Some(b) => {
                    json!({"path":"mathesis-workspaces/project-a/result.txt","size_bytes":b.len(),"sha256":format!("{:x}",Sha256::digest(b)),"content_base64":STANDARD.encode(b)})
                }
                None => {
                    return Err(ReviewError::Provider {
                        status: 404,
                        body: "file_not_found".into(),
                    });
                }
            }
        } else if method == "POST" && path.ends_with("/files") {
            *self.bytes.lock().await = Some(
                STANDARD
                    .decode(body.unwrap()["content_base64"].as_str().unwrap())
                    .unwrap(),
            );
            json!({})
        } else if method == "DELETE" {
            self.deleted.store(true, Ordering::SeqCst);
            json!({})
        } else if method == "GET" && self.deleted.load(Ordering::SeqCst) {
            return Err(ReviewError::Provider {
                status: 404,
                body: "not_found".into(),
            });
        } else if method == "GET" {
            json!({"status":"stopped"})
        } else {
            json!({})
        };
        Ok(TransportReply {
            status: 200,
            body: v.to_string(),
            response_id: None,
        })
    }
}
struct Checkpoint {
    active: AtomicBool,
    interrupt: AtomicBool,
    intent: Mutex<Option<String>>,
    saved: Mutex<Vec<SelectedFile>>,
    committed: AtomicBool,
    failed: AtomicBool,
}
impl Checkpoint {
    fn new() -> Self {
        Self {
            active: AtomicBool::new(true),
            interrupt: AtomicBool::new(false),
            intent: Mutex::new(None),
            saved: Mutex::new(vec![]),
            committed: AtomicBool::new(false),
            failed: AtomicBool::new(false),
        }
    }
}
#[async_trait]
impl CaptureStore for Checkpoint {
    async fn active(&self) -> ReviewResult<bool> {
        Ok(self.active.load(Ordering::SeqCst))
    }
    async fn intent(&self, i: &CaptureIntent) -> ReviewResult<()> {
        let s = serde_json::to_string(i).unwrap();
        let mut current = self.intent.lock().await;
        if current.as_ref().is_some_and(|v| v != &s) {
            return Err(invalid("changed capture intent"));
        }
        *current = Some(s);
        Ok(())
    }
    async fn captured(&self, path: &str) -> ReviewResult<Option<SelectedFile>> {
        Ok(self
            .saved
            .lock()
            .await
            .iter()
            .find(|f| f.path == path)
            .cloned())
    }
    async fn save_file(&self, f: &SelectedFile, b: &[u8]) -> ReviewResult<()> {
        assert_eq!(format!("{:x}", Sha256::digest(b)), f.sha256);
        let mut saved = self.saved.lock().await;
        if !saved.contains(f) {
            saved.push(f.clone());
        }
        if self.interrupt.swap(false, Ordering::SeqCst) {
            self.active.store(false, Ordering::SeqCst);
        }
        Ok(())
    }
    async fn commit(&self, i: &CaptureIntent) -> ReviewResult<()> {
        assert_eq!(*self.saved.lock().await, i.files);
        self.committed.store(true, Ordering::SeqCst);
        Ok(())
    }
    async fn failed(&self, _: &str) -> ReviewResult<()> {
        self.failed.store(true, Ordering::SeqCst);
        Ok(())
    }
}
struct AnswerStore {
    state: Mutex<serde_json::Value>,
    checkpoint: Option<Arc<Checkpoint>>,
    intent: CaptureIntent,
}
#[async_trait]
impl RunStore for AnswerStore {
    fn key(&self) -> &str {
        "capture-fixture-key"
    }
    async fn load(&self) -> ReviewResult<Option<serde_json::Value>> {
        Ok(Some(self.state.lock().await.clone()))
    }
    async fn save(&self, v: serde_json::Value) -> ReviewResult<()> {
        *self.state.lock().await = v;
        Ok(())
    }
    async fn before_cleanup(&self, c: &Client, s: &RunState) -> ReviewResult<()> {
        if let Some(cp) = &self.checkpoint {
            c.capture_selected(cp.as_ref(), &self.intent, s).await?;
        }
        Ok(())
    }
}
fn intent() -> CaptureIntent {
    CaptureIntent {
        key: "capture-fixture-key".into(),
        agent: "agt_fixture".into(),
        response: "resp_fixture".into(),
        root: "mathesis-workspaces/project-a".into(),
        files: vec![SelectedFile {
            path: "result.txt".into(),
            bytes: 7,
            sha256: format!("{:x}", Sha256::digest(b"fixture")),
        }],
    }
}
fn setup(cp: Option<Arc<Checkpoint>>) -> (Client, Arc<Provider>, AnswerStore) {
    let transport = Arc::new(Provider {
        calls: Mutex::new(vec![]),
        deleted: AtomicBool::new(false),
        bytes: Mutex::new(Some(b"fixture".to_vec())),
    });
    let state = RunState {
        agent_id: Some("agt_fixture".into()),
        response_id: Some("resp_fixture".into()),
        answer: Some("{}".into()),
        input: format!("{:x}", Sha256::digest(b"prompt")),
        deadline: super::super::now() + 60,
        delivery_contract: 1,
        ..Default::default()
    };
    let store = AnswerStore {
        state: Mutex::new(serde_json::to_value(state).unwrap()),
        checkpoint: cp,
        intent: intent(),
    };
    (
        Client {
            transport: transport.clone(),
            workspace: "wks_fixture".into(),
            profile: None,
            poll: Duration::from_millis(1),
        },
        transport,
        store,
    )
}
#[tokio::test]
async fn capture_precedes_cleanup_and_lease_loss_restores_same_capture_without_duplicate_file() {
    let cp = Arc::new(Checkpoint::new());
    cp.interrupt.store(true, Ordering::SeqCst);
    let (c, p, s) = setup(Some(cp.clone()));
    assert!(matches!(
        c.answer(&s, "prompt".into(), Duration::from_secs(60)).await,
        Err(ReviewError::PersistenceFence)
    ));
    assert!(!p.deleted.load(Ordering::SeqCst));
    assert!(!cp.committed.load(Ordering::SeqCst));
    assert_eq!(cp.saved.lock().await.len(), 1);
    cp.active.store(true, Ordering::SeqCst);
    assert_eq!(
        c.answer(&s, "prompt".into(), Duration::from_secs(60))
            .await
            .unwrap(),
        "{}"
    );
    assert!(cp.committed.load(Ordering::SeqCst));
    assert!(p.deleted.load(Ordering::SeqCst));
    let calls = p.calls.lock().await;
    assert_eq!(
        calls
            .iter()
            .filter(|(_, p)| p.contains("/files/content"))
            .count(),
        1
    );
    assert!(
        calls
            .iter()
            .position(|(_, p)| p.contains("/files/content"))
            .unwrap()
            < calls.iter().position(|(m, _)| m == "DELETE").unwrap()
    );
}
#[tokio::test]
async fn failed_capture_cleans_agent_and_does_not_commit_partial_snapshot() {
    let cp = Arc::new(Checkpoint::new());
    let (c, p, s) = setup(Some(cp.clone()));
    *p.bytes.lock().await = Some(b"changed".to_vec());
    assert!(
        c.answer(&s, "prompt".into(), Duration::from_secs(60))
            .await
            .is_err()
    );
    assert!(cp.failed.load(Ordering::SeqCst));
    assert!(!cp.committed.load(Ordering::SeqCst));
    assert!(p.deleted.load(Ordering::SeqCst));
}
#[tokio::test]
async fn ordinary_terminal_answer_keeps_cleanup_without_any_file_calls() {
    let (c, p, s) = setup(None);
    assert_eq!(
        c.answer(&s, "prompt".into(), Duration::from_secs(60))
            .await
            .unwrap(),
        "{}"
    );
    assert!(p.deleted.load(Ordering::SeqCst));
    assert!(
        !p.calls
            .lock()
            .await
            .iter()
            .any(|(_, p)| p.contains("/files"))
    );
}
#[tokio::test]
async fn restore_reads_back_selected_committed_bytes_and_refuses_changed_or_revoked_environment() {
    let cp = Checkpoint::new();
    let (c, p, _) = setup(None);
    *p.bytes.lock().await = None;
    c.restore_selected(
        &cp,
        &intent(),
        &[(intent().files[0].clone(), b"fixture".to_vec())],
    )
    .await
    .unwrap();
    assert!(cp.committed.load(Ordering::SeqCst));
    // Repeating restore observes the original write; no second mutation.
    c.restore_selected(
        &cp,
        &intent(),
        &[(intent().files[0].clone(), b"fixture".to_vec())],
    )
    .await
    .unwrap();
    assert_eq!(
        p.calls
            .lock()
            .await
            .iter()
            .filter(|(m, _)| m == "POST")
            .count(),
        1
    );
    cp.active.store(false, Ordering::SeqCst);
    let calls = p.calls.lock().await.len();
    assert!(matches!(
        c.restore_selected(
            &cp,
            &intent(),
            &[(intent().files[0].clone(), b"fixture".to_vec())]
        )
        .await,
        Err(ReviewError::PersistenceFence)
    ));
    assert_eq!(p.calls.lock().await.len(), calls);
}

/// Opt-in provider probe uses two already-owned disposable agents, the SAME token,
/// and distinct verified sandboxes. It writes only a unique non-sensitive root.
/// It does not create agents, execute commands or claim independent proof verification.
#[tokio::test]
#[ignore = "requires two owned isolated CMA agents/workspaces and a token file; never runs in ordinary CI"]
async fn live_same_principal_two_sandbox_selected_file_probe() {
    use crate::cma::{HttpTransport, TokenSource, resources};
    struct Token(std::path::PathBuf);
    #[async_trait]
    impl TokenSource for Token {
        async fn token(&self) -> ReviewResult<String> {
            tokio::fs::read_to_string(&self.0)
                .await
                .map_err(|_| invalid("probe token file unavailable"))
        }
    }
    let env = |key: &str| {
        std::env::var(key)
            .unwrap_or_else(|_| panic!("set {key} for owned non-sensitive probe resources"))
    };
    let transport = Arc::new(HttpTransport {
        base_url: env("WISHPOOL_CMA_PROBE_URL"),
        tokens: Arc::new(Token(env("WISHPOOL_CMA_PROBE_TOKEN_FILE").into())),
    });
    let wa = env("WISHPOOL_CMA_PROBE_WORKSPACE_A");
    let wb = env("WISHPOOL_CMA_PROBE_WORKSPACE_B");
    let a = resources::workspace_facts(transport.as_ref(), &wa)
        .await
        .unwrap();
    let b = resources::workspace_facts(transport.as_ref(), &wb)
        .await
        .unwrap();
    assert_eq!(
        a.owner, b.owner,
        "probe must use the same provider principal"
    );
    assert_ne!(
        a.sandbox_id, b.sandbox_id,
        "shared sandbox is not admissible"
    );
    let root = format!(
        "mathesis-workspaces/probe-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    for (workspace, agent, marker) in [
        (
            wa,
            env("WISHPOOL_CMA_PROBE_AGENT_A"),
            b"owned project A".as_slice(),
        ),
        (
            wb,
            env("WISHPOOL_CMA_PROBE_AGENT_B"),
            b"owned project B".as_slice(),
        ),
    ] {
        let c = Client {
            transport: transport.clone(),
            workspace: workspace.clone(),
            profile: None,
            poll: Duration::from_secs(1),
        };
        let detail = c
            .request("GET", format!("api/v1/agents/{agent}"), None, None)
            .await
            .unwrap();
        assert_eq!(
            resources::agent_lineage(&detail).unwrap().0,
            workspace,
            "agent lineage must match the admitted owned workspace"
        );
        let i = CaptureIntent {
            key: format!("probe-{agent}"),
            agent: agent.clone(),
            response: "not-an-executed-turn".into(),
            root: root.clone(),
            files: vec![SelectedFile {
                path: "result.txt".into(),
                bytes: marker.len() as u64,
                sha256: format!("{:x}", Sha256::digest(marker)),
            }],
        };
        // Explicit directories only, never a recursive home traversal.
        for dir in ["mathesis-workspaces", &root] {
            c.request(
                "POST",
                format!("api/v1/agents/{agent}/files"),
                Some(json!({"path":dir,"directory":true,"content_base64":""})),
                Some(format!("probe-dir-{agent}-{}", dir.replace('/', "-"))),
            )
            .await
            .unwrap();
        }
        c.restore_selected(
            &Checkpoint::new(),
            &i,
            &[(i.files[0].clone(), marker.to_vec())],
        )
        .await
        .unwrap();
    }
    // After both writes, each environment must still return its own bytes at the same path.
    for (agent, marker) in [
        (
            env("WISHPOOL_CMA_PROBE_AGENT_A"),
            b"owned project A".as_slice(),
        ),
        (
            env("WISHPOOL_CMA_PROBE_AGENT_B"),
            b"owned project B".as_slice(),
        ),
    ] {
        let c = Client {
            transport: transport.clone(),
            workspace: String::new(),
            profile: None,
            poll: Duration::from_secs(1),
        };
        let i = CaptureIntent {
            key: format!("probe-{agent}"),
            agent: agent.clone(),
            response: "not-an-executed-turn".into(),
            root: root.clone(),
            files: vec![SelectedFile {
                path: "result.txt".into(),
                bytes: marker.len() as u64,
                sha256: format!("{:x}", Sha256::digest(marker)),
            }],
        };
        assert_eq!(c.selected_read(&i, &i.files[0]).await.unwrap(), marker);
        c.request(
            "DELETE",
            format!(
                "api/v1/agents/{agent}/files?path={}&recursive=true",
                url_query(&root)
            ),
            None,
            None,
        )
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn restore_two_paths_with_identical_bytes_uses_distinct_exact_operation_keys() {
    struct ExactKeys(Mutex<std::collections::BTreeMap<String, serde_json::Value>>);
    #[async_trait]
    impl Transport for ExactKeys {
        async fn request(
            &self,
            method: &str,
            path: &str,
            body: Option<serde_json::Value>,
            key: Option<&str>,
        ) -> ReviewResult<TransportReply> {
            let mut writes = self.0.lock().await;
            let value = if method == "POST" {
                let body = body.unwrap();
                let key = key.unwrap().to_string();
                if writes.get(&key).is_some_and(|old| old != &body) {
                    return Err(ReviewError::Provider {
                        status: 409,
                        body: "idempotency_key_reused".into(),
                    });
                }
                writes.insert(key, body);
                json!({})
            } else {
                let found = writes
                    .values()
                    .find(|b| path.contains(&url_query(b["path"].as_str().unwrap())));
                let Some(b) = found else {
                    return Err(ReviewError::Provider {
                        status: 404,
                        body: "file_not_found".into(),
                    });
                };
                json!({"path":b["path"],"size_bytes":7,"sha256":format!("{:x}",Sha256::digest(b"fixture")),"content_base64":b["content_base64"]})
            };
            Ok(TransportReply {
                status: 200,
                body: value.to_string(),
                response_id: None,
            })
        }
    }
    let transport = Arc::new(ExactKeys(Mutex::new(Default::default())));
    let c = Client {
        transport: transport.clone(),
        workspace: "fixture".into(),
        profile: None,
        poll: Duration::from_secs(1),
    };
    let mut i = intent();
    let mut second = i.files[0].clone();
    second.path = "same-bytes.txt".into();
    i.files.push(second);
    let files = i
        .files
        .iter()
        .cloned()
        .map(|f| (f, b"fixture".to_vec()))
        .collect::<Vec<_>>();
    c.restore_selected(&Checkpoint::new(), &i, &files)
        .await
        .unwrap();
    assert_eq!(transport.0.lock().await.len(), 2);
}
