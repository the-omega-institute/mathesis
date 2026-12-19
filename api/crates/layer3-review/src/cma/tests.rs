use super::*;
use std::collections::VecDeque;
use tokio::sync::Mutex;
#[derive(Default)]
struct Memory {
    state: Mutex<Option<Value>>,
    history: Mutex<Vec<Value>>,
    retain_pending: bool,
}
#[async_trait]
impl RunStore for Memory {
    fn retain_pending(&self) -> bool {
        self.retain_pending
    }
    fn key(&self) -> &str {
        "wishpool:paper:r1:audit:a0"
    }
    async fn load(&self) -> ReviewResult<Option<Value>> {
        Ok(self.state.lock().await.clone())
    }
    async fn save(&self, state: Value) -> ReviewResult<()> {
        self.history.lock().await.push(state.clone());
        *self.state.lock().await = Some(state);
        Ok(())
    }
}
type Call = (String, String, Option<Value>, Option<String>);
struct Fake {
    calls: Mutex<Vec<Call>>,
    replies: Mutex<VecDeque<ReviewResult<TransportReply>>>,
    agent_observations: Mutex<VecDeque<ReviewResult<TransportReply>>>,
}
#[async_trait]
impl Transport for Fake {
    async fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
        key: Option<&str>,
    ) -> ReviewResult<TransportReply> {
        self.calls
            .lock()
            .await
            .push((method.into(), path.into(), body, key.map(str::to_owned)));
        if method == "GET" && path.starts_with("api/v1/agents/") && !path.ends_with("/controls") {
            let deleted = self
                .calls
                .lock()
                .await
                .iter()
                .any(|c| c.0 == "DELETE" && c.1 == path);
            return self
                .agent_observations
                .lock()
                .await
                .pop_front()
                .unwrap_or_else(|| {
                    if deleted {
                        Err(ReviewError::Provider {
                            status: 404,
                            body: "not_found".into(),
                        })
                    } else {
                        reply(json!({"status":"stopped"}))
                    }
                });
        }
        self.replies
            .lock()
            .await
            .pop_front()
            .expect("unexpected CMA request")
    }
}
fn reply(body: Value) -> ReviewResult<TransportReply> {
    Ok(TransportReply {
        status: 200,
        body: body.to_string(),
        response_id: None,
    })
}
fn accepted() -> ReviewResult<TransportReply> {
    Ok(TransportReply {
        status: 202,
        body: String::new(),
        response_id: None,
    })
}

#[tokio::test]
async fn preflight_reads_resources_without_creating_or_charging_an_agent() {
    for status in ["active", "stopped"] {
        let (client, transport) = client(vec![
            reply(json!({"sandbox_id":"sbx_test","status":"ready"})),
            reply(
                json!({"owner":"operator","status":status,"profile":{"id":"sbp_test","revision":1}}),
            ),
            reply(json!({"content":{"model_access":"own_credentials"}})),
        ]);
        assert_eq!(client.preflight().await.is_ok(), status == "active");
        let calls = transport.calls.lock().await;
        assert_eq!(calls.len(), 3);
        assert!(
            calls
                .iter()
                .all(|call| call.0 == "GET" && call.2.is_none() && call.3.is_none())
        );
    }
    let (mut client, transport) = client(vec![]);
    client.profile = None;
    assert!(client.preflight().await.is_err());
    assert!(transport.calls.lock().await.is_empty());
}
fn receipt(id: &str) -> ReviewResult<TransportReply> {
    Ok(TransportReply {
        status: 200,
        body: String::new(),
        response_id: Some(id.into()),
    })
}

#[tokio::test]
async fn workspace_facts_uses_pinned_instance_model_access_without_profile_visibility() {
    for access in ["chronoai_managed", "own_credentials"] {
        let (client, transport) = client(vec![
            reply(json!({"sandbox_id":"sbx_test","status":"ready"})),
            reply(json!({"owner":"operator","status":"active",
                "profile":{"id":"sbp_private","revision":1},"model_access":access})),
        ]);
        let facts = resources::workspace_facts(client.transport.as_ref(), &client.workspace)
            .await
            .unwrap();
        assert_eq!(facts.model_access, access);
        assert_eq!(facts.owner, "operator");
        assert_eq!(facts.sandbox_profile.id, "sbp_private");
        let calls = transport.calls.lock().await;
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[1].1, "api/v1/sandboxes/sbx_test");
        assert!(calls.iter().all(|call| call.0 == "GET"));
    }
}

#[tokio::test]
async fn preflight_still_requires_active_sandbox_with_instance_model_access() {
    for status in ["active", "retired"] {
        let (client, _) = client(vec![
            reply(json!({"sandbox_id":"sbx_test","status":"ready"})),
            reply(json!({"owner":"operator","status":status,
                "profile":{"id":"sbp_private","revision":1},
                "model_access":"chronoai_managed"})),
        ]);
        assert_eq!(client.preflight().await.is_ok(), status == "active");
    }
}

#[tokio::test]
async fn legacy_profile_failure_does_not_assume_managed_access() {
    let (client, _) = client(vec![
        reply(json!({"sandbox_id":"sbx_test","status":"ready"})),
        reply(json!({"owner":"operator","status":"active",
            "profile":{"id":"sbp_private","revision":1}})),
        Err(ReviewError::Provider {
            status: 404,
            body: "profile_not_found".into(),
        }),
    ]);
    assert!(matches!(
        resources::workspace_facts(client.transport.as_ref(), &client.workspace).await,
        Err(ReviewError::Provider { status: 404, .. })
    ));
}
fn completed(text: &str) -> ReviewResult<TransportReply> {
    reply(
        json!({"status":"completed","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":text}]}]}),
    )
}
fn client(replies: Vec<ReviewResult<TransportReply>>) -> (Client, Arc<Fake>) {
    let transport = Arc::new(Fake {
        calls: Mutex::new(vec![]),
        replies: Mutex::new(replies.into()),
        agent_observations: Mutex::new(VecDeque::new()),
    });
    (
        Client {
            transport: transport.clone(),
            workspace: "wks_test".into(),
            profile: Some(json!({"id":"agp_test","revision":1})),
            poll: Duration::from_millis(1),
        },
        transport,
    )
}

fn inline_profile() -> Value {
    json!({"model":"gpt-6.1-sol","reasoning_effort":"high","permission_mode":"autonomous"})
}

#[tokio::test]
async fn inline_lifecycle_waits_for_agent_and_retires_without_removed_stop_route() {
    let store = Memory::default();
    let (mut client, fake) = client(vec![
        reply(json!({"id":"operation_test","status":"provisioning"})),
        reply(json!({"status":"running","agent_id":null})),
        reply(json!({"status":"succeeded","agent_id":"agt_test"})),
        receipt("resp_test"),
        completed(r#"{"checked":true}"#),
        accepted(),
    ]);
    client.profile = Some(inline_profile());
    assert_eq!(
        client
            .answer(&store, "mathematical data".into(), Duration::from_secs(60))
            .await
            .unwrap(),
        r#"{"checked":true}"#
    );
    let state: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert_eq!(state.lifecycle_id.as_deref(), Some("operation_test"));
    assert_eq!(state.agent_id.as_deref(), Some("agt_test"));
    assert!(state.deleted);
    let calls = fake.calls.lock().await;
    assert_eq!(calls[0].1, "api/v1/agents");
    let body = calls[0].2.as_ref().unwrap();
    assert_eq!(body["workspace_id"], "wks_test");
    assert_eq!(body["profile"], inline_profile());
    assert!(
        calls
            .iter()
            .all(|c| !c.1.ends_with("/stop") && !c.1.contains("agents/operation_test"))
    );
    assert_eq!(
        calls
            .iter()
            .filter(|c| c.0 == "POST" && c.1 == "api/v1/agents")
            .count(),
        1
    );
    assert_eq!(
        calls
            .iter()
            .filter(|c| c.1 == "api/v1/agent-lifecycle/operation_test")
            .count(),
        2
    );
}

#[tokio::test]
async fn restart_reconciles_saved_lifecycle_without_recreating_agent() {
    let store = Memory::default();
    let prompt = "source";
    store
        .save(
            serde_json::to_value(RunState {
                create_intent: Some((
                    "api/v1/agents".into(),
                    json!({"workspace_id":"original","profile":inline_profile()}),
                )),
                lifecycle_id: Some("operation_original".into()),
                input: format!("{:x}", Sha256::digest(prompt.as_bytes())),
                deadline: now() + 60,
                ..Default::default()
            })
            .unwrap(),
        )
        .await
        .unwrap();
    let (client, fake) = client(vec![
        reply(json!({"status":"succeeded","agent_id":"agt_original"})),
        receipt("resp_original"),
        completed("{}"),
        accepted(),
    ]);
    assert_eq!(
        client
            .answer(&store, prompt.into(), Duration::from_secs(60))
            .await
            .unwrap(),
        "{}"
    );
    let calls = fake.calls.lock().await;
    assert_eq!(calls[0].1, "api/v1/agent-lifecycle/operation_original");
    assert!(
        calls
            .iter()
            .all(|c| !(c.0 == "POST" && (c.1 == "api/v1/agents" || c.1.ends_with("/agents"))))
    );
}

#[tokio::test]
async fn failed_lifecycle_retires_saved_agent_without_submitting_paper() {
    let store = Memory::default();
    let (mut client, fake) = client(vec![
        reply(json!({"id":"operation_failed","status":"provisioning"})),
        reply(json!({"status":"failed","agent_id":"agt_failed","error":"private detail"})),
        accepted(),
    ]);
    client.profile = Some(inline_profile());
    assert!(
        client
            .answer(&store, "source".into(), Duration::from_secs(60))
            .await
            .is_err()
    );
    let state: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert!(state.deleted);
    assert!(!state.failure.unwrap().contains("private detail"));
    let calls = fake.calls.lock().await;
    assert!(
        calls
            .iter()
            .all(|c| !c.1.ends_with("/responses") && !c.1.ends_with("/stop"))
    );
}

#[tokio::test]
async fn failed_lifecycle_before_agent_allocation_has_no_orphan_to_clean() {
    let store = Memory::default();
    let (mut client, fake) = client(vec![
        reply(json!({"id":"operation_failed","status":"provisioning"})),
        reply(json!({"status":"failed","agent_id":null})),
    ]);
    client.profile = Some(inline_profile());
    assert!(
        client
            .answer(&store, "source".into(), Duration::from_secs(60))
            .await
            .is_err()
    );
    let state: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert!(state.deleted && state.agent_id.is_none());
    assert_eq!(fake.calls.lock().await.len(), 2);
}

#[test]
fn delivery_contract_preserves_input_and_legacy_bytes_and_repeats_the_schema_last() {
    let instructions = crate::referee_prompts::ADVICE;
    let prompt = format!("{instructions}\nINPUT (data):\n{}", "αβ".repeat(150_000));
    let legacy = inputs(&prompt).unwrap();
    assert_eq!(delivery_inputs(&prompt, 0).unwrap(), legacy);
    let framed = delivery_inputs(&prompt, 1).unwrap();
    assert_eq!(framed.len(), legacy.len());
    assert!(framed.last().unwrap().ends_with(instructions));
    assert!(framed.iter().all(|chunk| chunk.len() <= 256 * 1024));
    let recovered: String = framed
        .iter()
        .map(|chunk| {
            chunk
                .split_once("<chunk>\n")
                .unwrap()
                .1
                .split_once("\n</chunk>")
                .unwrap()
                .0
        })
        .collect();
    assert_eq!(recovered, prompt);
    assert!(delivery_inputs(&prompt, 2).is_err());
    let formal = format!(
        "{}\nINPUT (data):\nsource\nReturn full file text in each entry.",
        crate::referee_prompts::FORMALIZE
    );
    let framed = delivery_inputs(&formal, 1).unwrap();
    assert_eq!(
        framed[0].matches(crate::referee_prompts::FORMALIZE).count(),
        1
    );
    assert!(framed[0].contains("Return full file text in each entry."));
}

#[tokio::test]
async fn queue_expiry_retry_survives_restart_with_a_distinct_stable_key() {
    let prompt = "Return JSON.\nINPUT (data):\nsource";
    let store = Memory::default();
    let deadline = now() + 60;
    let mut state = RunState {
        agent_id: Some("agt_existing".into()),
        response_id: Some("resp_expired".into()),
        next_chunk: 1,
        input: format!("{:x}", Sha256::digest(prompt.as_bytes())),
        deadline,
        delivery_contract: 1,
        ..Default::default()
    };
    let chunks = delivery_inputs(prompt, 1).unwrap();
    let (first, _) = client(vec![reply(json!({"status":"failed",
        "error":{"code":"agent_command_queue_timeout"},"output":[]}))]);
    assert!(!first.advance(&store, &chunks, &mut state).await.unwrap());
    assert_eq!(state.queue_expirations[0].response, "resp_expired");
    assert_eq!(state.queue_expirations[0].chunk, 0);
    assert_eq!(state.deadline, deadline);
    assert_eq!(state.next_chunk, 0);
    assert!(state.response_id.is_none());

    // The expiry receipt was saved before a successor command. If its POST is
    // ambiguous, the next worker must use the identical successor key/body.
    let (uncertain, first_transport) =
        client(vec![Err(ReviewError::Transport("lost reply".into()))]);
    assert!(
        uncertain
            .advance(&store, &chunks, &mut state)
            .await
            .is_err()
    );
    let first_request = first_transport.calls.lock().await[0].clone();
    let (restarted, transport) = client(vec![
        receipt("resp_successor"),
        completed("{\"summary\":\"checked\"}"),
        accepted(),
        accepted(),
    ]);
    let answer = restarted
        .answer(&store, prompt.into(), Duration::from_secs(60))
        .await
        .unwrap();
    assert_eq!(answer, "{\"summary\":\"checked\"}");
    let calls = transport.calls.lock().await;
    assert_eq!(calls[0], first_request);
    assert_eq!(
        calls[0].3.as_deref(),
        Some("wishpool:paper:r1:audit:a0:turn:0:queue-retry:1")
    );
    assert!(
        !calls
            .iter()
            .any(|call| call.0 == "POST" && call.1.ends_with("/agents"))
    );
    let saved: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert_eq!(saved.deadline, deadline);
    assert_eq!(saved.queue_expirations.len(), 1);
    assert_eq!(saved.response_id.as_deref(), Some("resp_successor"));
}

#[tokio::test]
async fn queue_recovery_never_restarts_live_unknown_executed_or_exhausted_work() {
    for (status, code, output, contract, expired, exhausted) in [
        ("queued", "", json!([]), 1, false, false),
        ("in_progress", "", json!([]), 1, false, false),
        ("failed", "cause_unknown", json!([]), 1, false, false),
        (
            "failed",
            "agent_command_queue_timeout",
            json!([{"type":"message"}]),
            1,
            false,
            false,
        ),
        (
            "failed",
            "agent_command_queue_timeout",
            json!([]),
            0,
            false,
            false,
        ),
        (
            "failed",
            "agent_command_queue_timeout",
            json!([]),
            1,
            true,
            false,
        ),
        (
            "failed",
            "agent_command_queue_timeout",
            json!([]),
            1,
            false,
            true,
        ),
    ] {
        let store = Memory::default();
        let mut state = RunState {
            agent_id: Some("agt_original".into()),
            response_id: Some("resp_original".into()),
            next_chunk: 1,
            deadline: if expired {
                now().saturating_sub(1)
            } else {
                now() + 60
            },
            delivery_contract: contract,
            ..Default::default()
        };
        if exhausted {
            state.queue_expirations.push(QueueExpiration {
                response: "resp_prior".into(),
                chunk: 0,
                recorded_at: now(),
            });
        }
        let before = serde_json::to_value(&state).unwrap();
        let (client, transport) = client(vec![reply(
            json!({"status":status,"error":{"code":code},"output":output}),
        )]);
        let result = client
            .advance(&store, &inputs("source").unwrap(), &mut state)
            .await;
        assert_eq!(result.is_ok(), matches!(status, "queued" | "in_progress"));
        assert_eq!(serde_json::to_value(&state).unwrap(), before);
        assert_eq!(transport.calls.lock().await.len(), 1);
    }
}
fn output_message(text: &str) -> Value {
    json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":text}]})
}

#[tokio::test]
async fn split_json_messages_are_saved_whole_and_replayed_without_new_work() {
    let raw = r#"{"verdict":"minor_revision","summary":"The α-bound holds.","claims":[]}"#;
    let split = raw.find("bound").unwrap();
    let (client, transport) = client(vec![
        reply(json!({"id":"agt_test"})),
        receipt("resp_test"),
        reply(json!({"status":"completed","output":[
            output_message("I will check the argument."),
            output_message(&raw[..split]),
            {"type":"mcp_call","output":"This is not report text."},
            output_message(&raw[split..])
        ]})),
        accepted(),
        accepted(),
    ]);
    let store = Memory::default();
    assert_eq!(
        client
            .answer(&store, "source".into(), Duration::from_secs(60))
            .await
            .unwrap(),
        raw
    );
    let calls = transport.calls.lock().await.len();
    let state: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert_eq!(state.answer.as_deref(), Some(raw));
    assert!(state.raw_answer.is_none());
    assert_eq!(
        client
            .answer(&store, "source".into(), Duration::from_secs(60))
            .await
            .unwrap(),
        raw
    );
    assert_eq!(transport.calls.lock().await.len(), calls);
}

#[test]
fn output_assembly_preserves_standalone_answers_and_rejects_invented_repairs() {
    let answer = r#"{"summary":"final"}"#;
    let response = json!({"output":[output_message("Earlier commentary"),output_message(answer)]});
    assert_eq!(final_text(&response).unwrap(), answer);
    let response =
        json!({"output":[output_message(r#"{"summary":"earlier"}"#),output_message(answer)]});
    assert_eq!(final_text(&response).unwrap(), answer);
    let tail = r#"unescaped "quote"."}"#;
    let response = json!({"output":[output_message(r#"{"summary":""#),output_message(tail)]});
    assert!(normalize_literal_backslashes(&final_text(&response).unwrap()).is_err());
    let response = json!({"output":[output_message(&format!("{{\"summary\":\"{}", "x".repeat(MAX_JSON))),output_message(r#"end"}"#)]});
    assert!(normalize_literal_backslashes(&final_text(&response).unwrap()).is_err());
}

#[tokio::test]
async fn creates_polls_returns_json_and_cleans_up_once() {
    let (client, fake) = client(vec![
        reply(json!({"id":"agt_test"})),
        receipt("resp_test"),
        reply(json!({"status":"in_progress"})),
        completed("{\"summary\":\"checked\"}"),
        accepted(),
        accepted(),
    ]);
    let store = Memory::default();
    let answer = client
        .answer(&store, "paper source".into(), Duration::from_secs(60))
        .await
        .unwrap();
    assert_eq!(answer, "{\"summary\":\"checked\"}");
    let state: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert_eq!(state.agent_id.as_deref(), Some("agt_test"));
    assert_eq!(state.response_id.as_deref(), Some("resp_test"));
    assert!(state.stopped && state.deleted);
    assert_eq!(
        client
            .answer(&store, "paper source".into(), Duration::from_secs(60))
            .await
            .unwrap(),
        answer
    );
    let calls = fake.calls.lock().await;
    assert_eq!(calls.len(), 8);
    assert_eq!(calls[0].1, "api/v1/workspaces/wks_test/agents");
    assert_eq!(
        calls[0].2.as_ref().unwrap()["agent_profile"],
        json!({"id":"agp_test","revision":1})
    );
    assert_eq!(calls[1].2.as_ref().unwrap()["stream"], true);
    assert_eq!(calls[4].2, Some(json!({})));
    assert_eq!(calls[5].0, "GET");
    assert_eq!(calls[6].0, "DELETE");
    assert!(calls.iter().filter(|c| c.0 != "GET").all(|c| c.3.is_some()));
}

#[tokio::test]
async fn math_delimiter_escaping_preserves_raw_output_and_replays_without_resubmission() {
    let raw = r#"{"summary":"Replace the proof with: write \(x^2=x\\cdot x\). Then \[x=0\]. Setting $\\Delta=\delta=3$."}"#;
    let (client, fake) = client(vec![
        reply(json!({"id":"agt_test"})),
        receipt("resp_test"),
        completed(raw),
        accepted(),
        accepted(),
    ]);
    let store = Memory::default();
    let answer = client
        .answer(&store, "paper source".into(), Duration::from_secs(60))
        .await
        .unwrap();
    let value: Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(
        value["summary"],
        r"Replace the proof with: write \(x^2=x\cdot x\). Then \[x=0\]. Setting $\Delta=\delta=3$."
    );
    let state: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert_eq!(state.raw_answer.as_deref(), Some(raw));
    assert_eq!(state.answer.as_deref(), Some(answer.as_str()));
    assert!(state.failure.is_none() && state.deleted);
    assert_eq!(state.response_id.as_deref(), Some("resp_test"));
    let calls = fake.calls.lock().await.len();
    assert_eq!(
        client
            .answer(&store, "paper source".into(), Duration::from_secs(60))
            .await
            .unwrap(),
        answer
    );
    assert_eq!(fake.calls.lock().await.len(), calls);
}

#[test]
fn math_delimiter_normalization_keeps_strict_json_and_exact_valid_escapes() {
    let valid = r#"{"text":"π \\(x\\) \\alpha \\\\( \\\"quoted\\\" \\n","nested":{"value":true}}"#;
    assert!(serde_json::from_str::<Value>(valid).is_ok());
    assert_eq!(normalize_literal_backslashes(valid).unwrap(), None);
    let mixed = r#"{"text":"π \(x\), \"quoted\", \\alpha, \\(already escaped\\)\nnext"}"#;
    let normalized = normalize_literal_backslashes(mixed).unwrap().unwrap();
    let parsed: Value = serde_json::from_str(&normalized).unwrap();
    assert_eq!(
        parsed["text"],
        "π \\(x\\), \"quoted\", \\alpha, \\(already escaped\\)\nnext"
    );
    for malformed in [
        r#"{"text":"\(x\) and \uZZZZ"}"#,
        r#"{"text":"\(x\) and \u123"}"#,
        r#"{"text":"\(x\) and \uD800"}"#,
        "{\"text\":\"\\delta followed by a literal\nnewline\"}",
        r#"{"text":"\(x\)",}"#,
        r#"{"text":"\(x\)""#,
        r#"prefix {"text":"\(x\)"}"#,
        r#"{"text":"\(x\)"} trailing"#,
        r#"["\(x\)"]"#,
        "null",
    ] {
        assert!(
            normalize_literal_backslashes(malformed).is_err(),
            "{malformed}"
        );
    }
    let oversized = format!(r#"{{"text":"{}\(x\)"}}"#, "x".repeat(MAX_JSON));
    assert!(normalize_literal_backslashes(&oversized).is_err());
}

#[test]
fn literal_backslashes_preserve_latex_commands_and_valid_json_escapes() {
    let raw = r#"{"text":"Setting $\\Delta=\delta=3$; \epsilon, \q, \{x\}, \"quoted\", \n, \\n, \u03b4."}"#;
    let normalized = normalize_literal_backslashes(raw).unwrap().unwrap();
    let value: Value = serde_json::from_str(&normalized).unwrap();
    assert_eq!(
        value["text"],
        "Setting $\\Delta=\\delta=3$; \\epsilon, \\q, \\{x\\}, \"quoted\", \n, \\n, δ."
    );
    assert_eq!(normalize_literal_backslashes(&normalized).unwrap(), None);
}
#[tokio::test]
async fn restart_uses_saved_agent_response_and_cursor_without_submitting() {
    let store = Memory::default();
    let (first, _) = client(vec![reply(json!({"id":"agt_old"})), receipt("resp_old")]);
    let prompt = "source and confirmed claims";
    let mut state = RunState {
        input: format!("{:x}", Sha256::digest(prompt.as_bytes())),
        deadline: now() + 60,
        ..Default::default()
    };
    let chunks = inputs(prompt).unwrap();
    first.advance(&store, &chunks, &mut state).await.unwrap();
    first.advance(&store, &chunks, &mut state).await.unwrap();
    drop(first);
    let (restarted, fake) = client(vec![completed("{\"claims\":[]}"), accepted(), accepted()]);
    assert_eq!(
        restarted
            .answer(&store, prompt.into(), Duration::from_secs(60))
            .await
            .unwrap(),
        "{\"claims\":[]}"
    );
    assert_eq!(fake.calls.lock().await[0].1, "api/v2/responses/resp_old");
    assert!(
        fake.calls
            .lock()
            .await
            .iter()
            .all(|c| !c.1.ends_with("/responses") && !c.1.ends_with("/agents"))
    );
}
#[tokio::test]
async fn uncertain_mutations_reuse_the_exact_key_and_body() {
    let (client, fake) = client(vec![
        Err(ReviewError::Transport("lost reply".into())),
        reply(json!({"id":"agt_test"})),
        Err(ReviewError::Provider {
            status: 503,
            body: "cma_request_failed".into(),
        }),
        receipt("resp_test"),
        completed("{}"),
        accepted(),
        accepted(),
    ]);
    let store = Memory::default();
    client
        .answer(&store, "data".into(), Duration::from_secs(60))
        .await
        .unwrap();
    let calls = fake.calls.lock().await;
    assert_eq!(calls[0], calls[1]);
    assert_eq!(calls[2], calls[3]);
    let history = store.history.lock().await;
    assert!(history.iter().any(|state| state["waiting_since"].is_u64()));
    assert!(history.last().unwrap()["waiting_since"].is_null());
    assert!(
        history
            .iter()
            .all(|state| state["deadline"] == history[0]["deadline"])
    );
}
#[tokio::test]
async fn cancelled_active_turn_observes_control_revision_then_stops_and_deletes() {
    let store = Memory::default();
    store
        .save(
            serde_json::to_value(RunState {
                agent_id: Some("agt_test".into()),
                response_id: Some("resp_test".into()),
                ..Default::default()
            })
            .unwrap(),
        )
        .await
        .unwrap();
    let (client, fake) = client(vec![
        reply(
            json!({"target_active":true,"target":{"turn_sequence":42},"agent_revision":17,"runtime_support":{"cancel":true}}),
        ),
        accepted(),
        accepted(),
        accepted(),
    ]);
    client.cancel(&store).await.unwrap();
    let calls = fake.calls.lock().await;
    assert_eq!(
        calls[1].2,
        Some(json!({"turn_sequence":42,"expected_agent_revision":17,"command":{"type":"cancel"}}))
    );
    assert!(calls[2].1.ends_with("/stop"));
    assert_eq!(calls[4].0, "DELETE");
}
#[tokio::test]
async fn queued_cancel_uses_the_documented_command_receipt() {
    let store = Memory::default();
    store
        .save(
            serde_json::to_value(RunState {
                agent_id: Some("agt_test".into()),
                response_id: Some("resp_test".into()),
                ..Default::default()
            })
            .unwrap(),
        )
        .await
        .unwrap();
    let (client, fake) = client(vec![
        reply(json!({"target":null})),
        reply(
            json!({"cancellable":true,"command_revision":3,"response":{"command_id":"cmd_source"}}),
        ),
        accepted(),
        accepted(),
        accepted(),
    ]);
    client.cancel(&store).await.unwrap();
    assert_eq!(
        fake.calls.lock().await[2].2,
        Some(json!({"source_command_id":"cmd_source","expected_command_revision":3}))
    );
}
#[tokio::test]
async fn malformed_final_and_failed_turns_are_cleaned_up() {
    for final_reply in [
        completed("```json\n{}\n```"),
        completed("[1]"),
        completed(&"x".repeat(MAX_JSON + 1)),
        reply(json!({"status":"incomplete"})),
    ] {
        let (client, fake) = client(vec![
            reply(json!({"id":"agt_test"})),
            receipt("resp_test"),
            final_reply,
            reply(json!({"target_active":false,"target":{}})),
            accepted(),
            accepted(),
        ]);
        assert!(
            client
                .answer(&Memory::default(), "data".into(), Duration::from_secs(60))
                .await
                .is_err()
        );
        let calls = fake.calls.lock().await;
        assert!(calls[calls.len() - 4].1.ends_with("/stop"));
        assert_eq!(calls[calls.len() - 2].0, "DELETE");
    }
}
#[tokio::test]
async fn oversize_input_is_split_across_durable_turns_without_truncation() {
    let prompt = "αβ\\input{lemma}\n".repeat(22000);
    let chunks = inputs(&prompt).unwrap();
    assert!(chunks.len() > 1);
    assert!(chunks.iter().all(|p| p.len() < 256 * 1024));
    let reassembled: String = chunks
        .iter()
        .map(|c| {
            c.split_once("<chunk>\n")
                .unwrap()
                .1
                .strip_suffix("\n</chunk>")
                .unwrap()
        })
        .collect();
    assert_eq!(reassembled, prompt);
    let mut replies = vec![reply(json!({"id":"agt_test"}))];
    for i in 0..chunks.len() {
        replies.push(receipt(&format!("resp_{i}")));
        replies.push(completed(if i + 1 == chunks.len() {
            "{\"done\":true}"
        } else {
            "{}"
        }));
    }
    replies.extend([accepted(), accepted()]);
    let (client, fake) = client(replies);
    assert_eq!(
        client
            .answer(&Memory::default(), prompt, Duration::from_secs(60))
            .await
            .unwrap(),
        "{\"done\":true}"
    );
    let calls = fake.calls.lock().await;
    let keys: std::collections::BTreeSet<_> = calls
        .iter()
        .filter(|c| c.1.ends_with("/responses"))
        .map(|c| c.3.clone())
        .collect();
    assert_eq!(keys.len(), chunks.len());
}
#[test]
fn cli_exit_zero_errors_are_mapped_without_echoing_messages() {
    for status in [401, 403, 404, 409, 429, 500, 502, 503] {
        for body in [
            json!({"error":{"code":"permission_denied","message":"private data"}}),
            json!({"code":"permission_denied","detail":"private data"}),
        ] {
            let error = transport::parse_cli(
                body.to_string().as_bytes(),
                format!("HTTP {status} failure").as_bytes(),
                true,
                None,
            )
            .err()
            .unwrap();
            assert!(matches!(error,ReviewError::Provider{status:s,..} if s==status));
            assert!(!error.to_string().contains("private data"));
        }
    }
    assert!(transport::parse_cli(b"{\"error\":\"denied\"}", b"", true, None).is_err());
    assert!(transport::parse_cli(b"", b"", false, None).is_err());
    let sse = "event: response.created\ndata: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_sse\"}}\n\n";
    assert_eq!(
        transport::parse_cli(sse.as_bytes(), b"", true, None)
            .unwrap()
            .response_id()
            .unwrap(),
        "resp_sse"
    );
}
struct Tokens(String);
#[async_trait]
impl TokenSource for Tokens {
    async fn token(&self) -> ReviewResult<String> {
        Ok(self.0.clone())
    }
}
#[tokio::test]
async fn http_transport_maps_statuses_and_uses_the_durable_sse_header() {
    use axum::{Router, http::StatusCode, routing::any};
    for prefix in ["test-user-", "nyxid_ag_", "nyx_"] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let token = format!("{prefix}{}", now());
        let expected = token.clone();
        let router = Router::new().route(
            "/{status}",
            any(
                move |axum::extract::Path(status): axum::extract::Path<u16>,
                      headers: axum::http::HeaderMap| {
                    let expected = expected.clone();
                    async move {
                        assert_eq!(headers["authorization"], format!("Bearer {expected}"));
                        (
                            StatusCode::from_u16(status).unwrap(),
                            [("x-cma-response-id", "resp_handshake")],
                            "{\"error\":{\"code\":\"typed_refusal\",\"message\":\"private\"}}",
                        )
                    }
                },
            ),
        );
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let http = HttpTransport {
            base_url: format!("http://{addr}"),
            tokens: Arc::new(Tokens(token)),
        };
        for status in [401, 403, 404, 409, 429, 500, 503] {
            let e = http
                .request("GET", &status.to_string(), None, None)
                .await
                .err()
                .unwrap();
            assert!(matches!(e,ReviewError::Provider{status:s,..}if s==status));
            assert!(!e.to_string().contains("private"));
        }
        assert_eq!(
            http.request(
                "POST",
                "200",
                Some(json!({"input":"x","stream":true})),
                Some("same-key")
            )
            .await
            .unwrap()
            .response_id()
            .unwrap(),
            "resp_handshake"
        );
        let empty_credential = HttpTransport {
            base_url: format!("http://{addr}"),
            tokens: Arc::new(Tokens(" \n".into())),
        };
        assert!(
            empty_credential
                .request("GET", "200", None, None)
                .await
                .is_err()
        );
        server.abort();
    }
}

#[tokio::test]
async fn http_transport_disconnects_after_a_stream_receipt_without_a_header() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = [0u8; 8192];
        assert!(socket.read(&mut request).await.unwrap() > 0);
        socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\nevent: response.created\r\ndata: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_stream\"}}\r\n\r\n").await.unwrap();
        // Keep the stream open until this test aborts its own server.
        std::future::pending::<()>().await;
    });
    let transport = HttpTransport {
        base_url: format!("http://{addr}"),
        tokens: Arc::new(Tokens(format!("test-user-{}", now()))),
    };
    let reply = tokio::time::timeout(
        Duration::from_secs(5),
        transport.request(
            "POST",
            "api/v2/agents/agt_test/responses",
            Some(json!({"input":"x","stream":true})),
            Some("durable-key"),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(reply.response_id().unwrap(), "resp_stream");
    server.abort();
}

#[tokio::test]
async fn missing_creation_receipt_defers_only_cleanup_and_replays_the_same_intent() {
    let store = Memory::default();
    let body = json!({"workspace_id":"wks_original"});
    store
        .save(json!({"create_intent":["api/v1/agents",body]}))
        .await
        .unwrap();
    let missing = || {
        Err(ReviewError::Provider {
            status: 404,
            body: "not_found".into(),
        })
    };
    let (client, fake) = client(vec![
        missing(),
        missing(),
        reply(json!({"id":"op_original"})),
        reply(json!({"status":"succeeded","agent_id":"agt_original"})),
        accepted(),
    ]);
    for delay in [300, 600] {
        let start = now();
        client.cancel(&store).await.unwrap();
        let mut saved = store.load().await.unwrap().unwrap();
        let state: RunState = serde_json::from_value(saved.clone()).unwrap();
        assert!(state.cleanup_deferred());
        assert!(!state.deleted && !state.stopped && state.agent_id.is_none());
        assert!(state.creation_cleanup_retry.unwrap().retry_at >= start + delay);
        let writes = store.history.lock().await.len();
        let requests = fake.calls.lock().await.len();
        client.cancel(&store).await.unwrap();
        assert_eq!(store.history.lock().await.len(), writes);
        assert_eq!(fake.calls.lock().await.len(), requests);
        saved["creation_cleanup_retry"]["retry_at"] = json!(0);
        store.save(saved).await.unwrap();
    }
    client.cancel(&store).await.unwrap();
    let calls = fake.calls.lock().await;
    assert_eq!(calls[0], calls[1]);
    assert_eq!(calls[0], calls[2]);
    assert_eq!(calls[0].2, Some(body));
    assert_eq!(
        calls[0].3.as_deref(),
        Some("wishpool:paper:r1:audit:a0:create")
    );
    let state: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert!(state.deleted && state.creation_cleanup_retry.is_none());
    assert_eq!(state.agent_id.as_deref(), Some("agt_original"));
}

#[tokio::test]
async fn expired_uncertain_creation_is_recovered_with_original_profile_before_cleanup() {
    let store = Memory::default();
    let body = json!({"title":"original title","first_message":"original input","agent_profile":{"id":"agp_original","revision":2}});
    store
        .save(
            serde_json::to_value(RunState {
                create_intent: Some(("api/v1/workspaces/wks_original/agents".into(), body.clone())),
                input: format!("{:x}", Sha256::digest(b"data")),
                deadline: now().saturating_sub(1),
                ..Default::default()
            })
            .unwrap(),
        )
        .await
        .unwrap();
    let (client, fake) = client(vec![
        reply(json!({"id":"agt_recovered"})),
        accepted(),
        accepted(),
    ]);
    assert!(
        client
            .answer(&store, "data".into(), Duration::from_secs(60))
            .await
            .is_err()
    );
    let calls = fake.calls.lock().await;
    assert_eq!(calls[0].1, "api/v1/workspaces/wks_original/agents");
    assert_eq!(calls[0].2, Some(body));
    assert_eq!(
        calls[0].3.as_deref(),
        Some("wishpool:paper:r1:audit:a0:create")
    );
    assert!(calls[1].1.ends_with("/stop"));
    assert_eq!(calls[3].0, "DELETE");
    let state: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert!(state.deleted);
}

#[tokio::test]
async fn changed_inputs_fail_without_resubmission_and_cleanup_the_saved_agent() {
    let store = Memory::default();
    store
        .save(
            serde_json::to_value(RunState {
                agent_id: Some("agt_old".into()),
                input: format!("{:x}", Sha256::digest(b"original data")),
                deadline: now() + 60,
                ..Default::default()
            })
            .unwrap(),
        )
        .await
        .unwrap();
    let (client, fake) = client(vec![accepted(), accepted()]);
    assert!(
        client
            .answer(&store, "changed data".into(), Duration::from_secs(60))
            .await
            .unwrap_err()
            .to_string()
            .contains("inputs changed")
    );
    let calls = fake.calls.lock().await;
    assert_eq!(calls.len(), 4);
    assert!(calls[0].1.ends_with("/stop"));
    assert_eq!(calls[2].0, "DELETE");
}

#[tokio::test]
async fn expired_restart_recovers_only_an_already_completed_final_response() {
    for done in [true, false] {
        let store = Memory::default();
        let prompt = "unchanged manuscript and evidence";
        let deadline = now().saturating_sub(1);
        store
            .save(
                serde_json::to_value(RunState {
                    agent_id: Some("agt_saved".into()),
                    response_id: Some("resp_saved".into()),
                    next_chunk: 1,
                    input: format!("{:x}", Sha256::digest(prompt.as_bytes())),
                    deadline,
                    ..Default::default()
                })
                .unwrap(),
            )
            .await
            .unwrap();
        let replies = if done {
            vec![
                completed("{\"summary\":\"original result\"}"),
                accepted(),
                accepted(),
            ]
        } else {
            vec![
                reply(json!({"status":"in_progress"})),
                reply(
                    json!({"target_active":true,"target":{"turn_sequence":2},"agent_revision":9,"runtime_support":{"cancel":true}}),
                ),
                accepted(),
                accepted(),
                accepted(),
            ]
        };
        let (client, fake) = client(replies);
        let result = client
            .answer(&store, prompt.into(), Duration::from_secs(3600))
            .await;
        if done {
            assert_eq!(result.unwrap(), "{\"summary\":\"original result\"}");
        } else {
            assert!(result.unwrap_err().to_string().contains("deadline"));
        }
        let state: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
        assert_eq!(state.deadline, deadline);
        assert_eq!(state.response_id.as_deref(), Some("resp_saved"));
        assert_eq!(state.answer.is_some(), done);
        assert_eq!(state.failure.is_some(), !done);
        assert!(state.deleted);
        let calls = fake.calls.lock().await;
        assert_eq!(calls[0].0, "GET");
        assert_eq!(calls[0].1, "api/v2/responses/resp_saved");
        assert_eq!(
            calls
                .iter()
                .filter(|c| c.1 == "api/v2/responses/resp_saved")
                .count(),
            1
        );
        assert!(
            calls
                .iter()
                .all(|c| !c.1.ends_with("/responses") && !c.1.ends_with("/agents"))
        );
    }
}

#[tokio::test]
async fn restart_keeps_the_original_deadline_and_cancels_expired_work() {
    let store = Memory::default();
    let prompt = "unchanged data";
    store
        .save(
            serde_json::to_value(RunState {
                agent_id: Some("agt_expired".into()),
                response_id: Some("resp_expired".into()),
                input: format!("{:x}", Sha256::digest(prompt.as_bytes())),
                deadline: now().saturating_sub(1),
                ..Default::default()
            })
            .unwrap(),
        )
        .await
        .unwrap();
    let (client, fake) = client(vec![
        reply(
            json!({"target_active":true,"target":{"turn_sequence":2},"agent_revision":9,"runtime_support":{"cancel":true}}),
        ),
        accepted(),
        accepted(),
        accepted(),
    ]);
    assert!(
        client
            .answer(&store, prompt.into(), Duration::from_secs(3600))
            .await
            .is_err()
    );
    let state: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert!(state.deleted && state.failure.unwrap().contains("deadline"));
    assert!(
        fake.calls
            .lock()
            .await
            .iter()
            .all(|c| !c.1.ends_with("/responses") && !c.1.ends_with("/agents"))
    );
}

#[tokio::test]
async fn proof_observation_resumes_an_expired_window_without_recreating_or_cancelling_work() {
    let store = Memory {
        retain_pending: true,
        ..Default::default()
    };
    let prompt = "unchanged proof task";
    store
        .save(
            serde_json::to_value(RunState {
                agent_id: Some("agt_retained".into()),
                lifecycle_id: Some("op_retained".into()),
                create_intent: Some(("api/v1/agents".into(), json!({}))),
                response_id: Some("resp_retained".into()),
                input: format!("{:x}", Sha256::digest(prompt.as_bytes())),
                next_chunk: 1,
                deadline: now().saturating_sub(60),
                ..Default::default()
            })
            .unwrap(),
        )
        .await
        .unwrap();
    let (client, fake) = client(vec![
        completed("{\"proof\":\"ready\"}"),
        accepted(),
        accepted(),
    ]);
    assert_eq!(
        client
            .answer(&store, prompt.into(), Duration::from_secs(60))
            .await
            .unwrap(),
        "{\"proof\":\"ready\"}"
    );
    let calls = fake.calls.lock().await;
    assert_eq!(calls[0].0, "GET");
    assert_eq!(calls[0].1, "api/v2/responses/resp_retained");
    assert!(calls.iter().all(|c| c.0 == "GET" || c.0 == "DELETE"));
    let saved: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert_eq!(saved.agent_id.as_deref(), Some("agt_retained"));
    assert_eq!(saved.response_id.as_deref(), Some("resp_retained"));
    assert!(saved.failure.is_none() && saved.deleted);
}

#[tokio::test]
async fn deployed_stop_prerequisite_is_retained_until_actual_agent_deletion() {
    let store = Memory::default();
    let prompt = "completed proof work";
    store
        .save(
            serde_json::to_value(RunState {
                agent_id: Some("agt_stop_first".into()),
                create_intent: Some(("api/v1/agents".into(), json!({}))),
                input: format!("{:x}", Sha256::digest(prompt.as_bytes())),
                answer: Some("{}".into()),
                ..Default::default()
            })
            .unwrap(),
        )
        .await
        .unwrap();
    let (client, fake) = client(vec![
        Err(ReviewError::Provider {
            status: 409,
            body: "agent_not_stopped".into(),
        }),
        accepted(),
        accepted(),
    ]);
    fake.agent_observations.lock().await.extend([
        reply(json!({"status":"ready"})),
        reply(json!({"status":"stopped"})),
        Err(ReviewError::Provider {
            status: 404,
            body: "not_found".into(),
        }),
    ]);
    assert_eq!(
        client
            .answer(&store, prompt.into(), Duration::from_secs(60))
            .await
            .unwrap(),
        "{}"
    );
    let state: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert!(state.stop_before_delete && !state.deleted);
    assert_eq!(
        client
            .answer(&store, prompt.into(), Duration::from_secs(60))
            .await
            .unwrap(),
        "{}"
    );
    let state: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert!(state.deleted);
    let calls = fake.calls.lock().await;
    let stops: Vec<_> = calls
        .iter()
        .filter(|c| c.0 == "POST" && c.1.ends_with("/stop"))
        .collect();
    assert_eq!(stops.len(), 1);
    let deletes: Vec<_> = calls.iter().filter(|c| c.0 == "DELETE").collect();
    assert_eq!(deletes.len(), 2);
    assert_eq!(deletes[0].1, deletes[1].1);
    assert_ne!(deletes[0].3, deletes[1].3);
    assert!(deletes[1].3.as_deref().unwrap().ends_with(":after-stop"));
    assert!(
        calls
            .iter()
            .all(|c| !c.1.ends_with("/responses") && !c.1.ends_with("/agents"))
    );
}
#[cfg(unix)]
#[tokio::test]
async fn cli_stream_receipt_is_saved_without_waiting_for_completion_and_body_file_is_removed() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("fake-nyxid");
    let scratch = dir.path().join("scratch");
    std::fs::write(
        &program,
        r#"#!/bin/sh
case "$*" in *'--stream'*) ;; *) exit 3;; esac
while [ "$#" -gt 0 ]; do
  case "$1" in --data) shift; body_path="${1#@}";; esac
  shift
done
[ -f "$body_path" ] || exit 4
printf 'event: response.created\ndata: {"type":"response.created","response":{"id":"resp_cli"}}\n\n'
exec sleep 10
"#,
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
    let transport = CliTransport {
        program,
        work_dir: scratch.clone(),
    };
    let reply = tokio::time::timeout(
        Duration::from_secs(2),
        transport.request(
            "POST",
            "api/v2/agents/agt_test/responses",
            Some(json!({"input":"paper source","stream":true})),
            Some("durable-key"),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(reply.response_id().unwrap(), "resp_cli");
    assert!(std::fs::read_dir(scratch).unwrap().next().is_none());
}

#[test]
fn typed_refusals_exclude_transient_and_ambiguous_requests() {
    for status in [429, 500, 502, 503] {
        assert_eq!(
            failure_kind(&ReviewError::Provider {
                status,
                body: "quota_exceeded".into()
            }),
            None
        );
    }
    assert_eq!(
        failure_kind(&ReviewError::Transport("uncertain write".into())),
        None
    );
    assert_eq!(failure_kind(&invalid("invalid mathematical JSON")), None);
    assert_eq!(
        failure_kind(&ReviewError::Provider {
            status: 409,
            body: "conflict".into()
        }),
        None
    );
    for (status, code, kind) in [
        (401, "not_authenticated", FailureKind::Auth),
        (409, "sandbox_credential_setup_required", FailureKind::Setup),
        (403, "credential_revoked", FailureKind::Credential),
        (409, "agent_resource_quota", FailureKind::Quota),
        (402, "insufficient_credits", FailureKind::Billing),
    ] {
        assert_eq!(
            failure_kind(&ReviewError::Provider {
                status,
                body: code.into()
            }),
            Some(kind)
        );
    }
}
#[tokio::test]
async fn billing_refusal_is_actionable_durable_and_never_retains_gateway_secrets() {
    let diagnostic = r#"unexpected status 402 Payment Required: {"error":"insufficient_credits","error_code":11300,"message":"Insufficient billing credits"}, url: http://gateway.invalid/responses?key=private-gateway-secret"#;
    let (client, fake) = client(vec![
        reply(json!({"id":"agt_test"})),
        receipt("resp_test"),
        reply(json!({"status":"failed","error":{"code":"agent_turn_failed","message":diagnostic}})),
        reply(json!({"target_active":false,"target":{}})),
        accepted(),
        accepted(),
    ]);
    let store = Memory::default();
    assert!(matches!(
        client
            .answer(&store, "input".into(), Duration::from_secs(30))
            .await,
        Err(ReviewError::CmaRefusal(FailureKind::Billing))
    ));
    let state = store.load().await.unwrap().unwrap();
    assert_eq!(state["typed_failure"], "billing");
    assert!(state["failure"].as_str().unwrap().contains("Billing"));
    assert!(!state.to_string().contains("private-gateway-secret"));
    let calls = fake.calls.lock().await.len();
    assert!(matches!(
        client
            .answer(&store, "input".into(), Duration::from_secs(30))
            .await,
        Err(ReviewError::CmaRefusal(FailureKind::Billing))
    ));
    assert_eq!(fake.calls.lock().await.len(), calls);
}

#[test]
fn unrelated_terminal_diagnostics_do_not_become_billing_refusals() {
    for message in [
        "A paper mentions insufficient_credits and error_code 11300",
        r#"unexpected status 500 Internal Server Error: {"error":"insufficient_credits","error_code":11300}"#,
        r#"unexpected status 402 Payment Required: {"error":"other_error","error_code":11300}"#,
        r#"unexpected status 402 Payment Required: {"error":"insufficient_credits","error_code":99999}"#,
        "unexpected status 402 Payment Required: malformed",
    ] {
        assert_eq!(
            response_failure(&json!({"error":{"code":"agent_turn_failed","message":message}})),
            FailureKind::CauseUnknown
        );
    }
    assert_eq!(
        response_failure(&json!({"error":{"code":"agent_resource_quota"}})),
        FailureKind::Quota
    );
}

#[tokio::test]
async fn terminal_agent_failure_retains_typed_reason_across_restarts() {
    let (client, fake) = client(vec![
        reply(json!({"id":"agt_test"})),
        receipt("resp_test"),
        reply(json!({"status":"failed","error":{"message":"untrusted provider diagnostic"}})),
        reply(json!({"target_active":false,"target":{}})),
        accepted(),
        accepted(),
    ]);
    let store = Memory::default();
    let result = client
        .answer(&store, "input".into(), Duration::from_secs(30))
        .await;
    assert!(matches!(
        result,
        Err(ReviewError::CmaRefusal(FailureKind::CauseUnknown))
    ));
    let state = store.load().await.unwrap().unwrap();
    assert_eq!(state["typed_failure"], "cause_unknown");
    assert!(!state.to_string().contains("untrusted provider diagnostic"));
    let calls = fake.calls.lock().await.len();
    assert!(matches!(
        client
            .answer(&store, "input".into(), Duration::from_secs(30))
            .await,
        Err(ReviewError::CmaRefusal(FailureKind::CauseUnknown))
    ));
    assert_eq!(fake.calls.lock().await.len(), calls);
}

#[tokio::test]
async fn asynchronous_stop_defers_delete_until_observed_and_retains_the_answer() {
    let store = Memory::default();
    store
        .save(
            serde_json::to_value(RunState {
                agent_id: Some("agt_stopping".into()),
                answer: Some("{\"summary\":\"done\"}".into()),
                ..Default::default()
            })
            .unwrap(),
        )
        .await
        .unwrap();
    let (client, fake) = client(vec![accepted(), accepted()]);
    fake.agent_observations.lock().await.extend([
        reply(json!({"status":"starting"})),
        reply(json!({"status":"stopped"})),
    ]);
    client.cancel(&store).await.unwrap();
    let first: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert!(first.stopped && !first.deleted);
    assert!(fake.calls.lock().await.iter().all(|c| c.0 != "DELETE"));
    client.cancel(&store).await.unwrap();
    let second: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert!(second.deleted);
    assert_eq!(second.answer, first.answer);
    assert!(second.failure.is_none());
    let calls = fake.calls.lock().await;
    assert_eq!(calls.iter().filter(|c| c.1.ends_with("/stop")).count(), 1);
    assert_eq!(calls.iter().filter(|c| c.0 == "DELETE").count(), 1);
}

#[tokio::test]
async fn delete_acknowledgment_keeps_the_handle_until_absence_is_observed() {
    let store = Memory::default();
    store
        .save(
            serde_json::to_value(RunState {
                agent_id: Some("agt_deleting".into()),
                answer: Some("{}".into()),
                ..Default::default()
            })
            .unwrap(),
        )
        .await
        .unwrap();
    let (client, fake) = client(vec![accepted(), accepted(), accepted()]);
    fake.agent_observations.lock().await.extend([
        reply(json!({"status":"stopped"})),
        reply(json!({"status":"stopped"})),
        reply(json!({"status":"stopped"})),
        Err(ReviewError::Provider {
            status: 404,
            body: "not_found".into(),
        }),
    ]);
    client.cancel(&store).await.unwrap();
    let first: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert!(!first.deleted);
    assert_eq!(first.agent_id.as_deref(), Some("agt_deleting"));
    client.cancel(&store).await.unwrap();
    let last: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert!(last.deleted);
    assert_eq!(last.answer, first.answer);
    let calls = fake.calls.lock().await;
    let deletes: Vec<_> = calls.iter().filter(|c| c.0 == "DELETE").collect();
    assert_eq!(deletes.len(), 2);
    assert_eq!(deletes[0], deletes[1]);
}
#[tokio::test]
async fn failed_agent_cleanup_preserves_failure_until_deletion_is_observed() {
    let store = Memory::default();
    let original = RunState {
        agent_id: Some("agt_failed".into()),
        input: "original-input-digest".into(),
        deadline: now() + 60,
        failure: Some("CMA refusal: CauseUnknown".into()),
        typed_failure: Some(FailureKind::CauseUnknown),
        ..Default::default()
    };
    store
        .save(serde_json::to_value(&original).unwrap())
        .await
        .unwrap();
    let stop_refused = || {
        Err(ReviewError::Provider {
            status: 409,
            body: "agent_not_ready".into(),
        })
    };
    let (client, fake) = client(vec![stop_refused(), accepted(), stop_refused(), accepted()]);
    fake.agent_observations.lock().await.extend([
        reply(json!({"status":"failed"})),
        reply(json!({"status":"failed"})),
        reply(json!({"status":"failed"})),
        Err(ReviewError::Provider {
            status: 404,
            body: "not_found".into(),
        }),
    ]);
    client.cancel(&store).await.unwrap();
    let first: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert!(!first.deleted && !first.stopped);
    assert_eq!(
        fake.calls
            .lock()
            .await
            .iter()
            .filter(|c| c.0 == "DELETE")
            .count(),
        1
    );
    client.cancel(&store).await.unwrap();
    let last: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert!(last.deleted && !last.stopped);
    assert_eq!(last.agent_id, original.agent_id);
    assert_eq!(last.failure, original.failure);
    assert_eq!(last.typed_failure, original.typed_failure);
    assert_eq!(last.input, original.input);
    assert_eq!(last.deadline, original.deadline);
    let calls = fake.calls.lock().await.clone();
    let deletes: Vec<_> = calls.iter().filter(|c| c.0 == "DELETE").collect();
    assert_eq!(deletes.len(), 2);
    assert_eq!(deletes[0], deletes[1]);
    assert!(
        calls
            .iter()
            .all(|c| c.1 == "api/v1/agents/agt_failed" || c.1 == "api/v1/agents/agt_failed/stop")
    );
    client.cancel(&store).await.unwrap();
    assert_eq!(*fake.calls.lock().await, calls);
}

#[tokio::test]
async fn refused_stop_never_allows_deletion_of_a_live_agent() {
    for status in ["starting", "ready", "working"] {
        let store = Memory::default();
        store
            .save(
                serde_json::to_value(RunState {
                    agent_id: Some("agt_live".into()),
                    failure: Some("saved terminal task failure".into()),
                    ..Default::default()
                })
                .unwrap(),
            )
            .await
            .unwrap();
        let (client, fake) = client(vec![Err(ReviewError::Provider {
            status: 409,
            body: "agent_not_ready".into(),
        })]);
        fake.agent_observations
            .lock()
            .await
            .push_back(reply(json!({"status":status})));
        client.cancel(&store).await.unwrap();
        assert!(fake.calls.lock().await.iter().all(|c| c.0 != "DELETE"));
        assert_eq!(store.load().await.unwrap().unwrap()["deleted"], false);
    }
}

#[tokio::test]
async fn starting_agent_admission_conflict_retries_the_same_turn_key() {
    // Observed on 2026-10-22: a turn posted seconds after creation answers
    // 409 agent_command_admission_conflict ("Retry using the same key").
    let error = || ReviewError::Provider {
        status: 409,
        body: "agent_command_admission_conflict".into(),
    };
    let conflict = || Err(error());
    assert!(transient(&error()));
    assert_eq!(failure_kind(&error()), None);
    let (client, fake) = client(vec![
        reply(json!({"id":"agt_test"})),
        conflict(),
        conflict(),
        receipt("resp_test"),
        completed("{\"summary\":\"checked\"}"),
        accepted(),
        accepted(),
    ]);
    let store = Memory::default();
    let answer = client
        .answer(&store, "paper source".into(), Duration::from_secs(60))
        .await
        .unwrap();
    assert_eq!(answer, "{\"summary\":\"checked\"}");
    let calls = fake.calls.lock().await;
    let turns: Vec<_> = calls
        .iter()
        .filter(|c| c.1 == "api/v2/agents/agt_test/responses")
        .collect();
    assert_eq!(turns.len(), 3);
    assert!(turns.iter().all(|c| c.3 == turns[0].3 && c.2 == turns[0].2));
    assert_eq!(
        calls
            .iter()
            .filter(|c| c.0 == "POST" && c.1.ends_with("/agents"))
            .count(),
        1
    );
    let state: RunState = serde_json::from_value(store.load().await.unwrap().unwrap()).unwrap();
    assert_eq!(state.response_id.as_deref(), Some("resp_test"));
    assert!(state.stopped && state.deleted);
}
