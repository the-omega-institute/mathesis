use super::*;

fn original() -> Value {
    json!({"schema":"mathesis.cma-content.v1","key":"a".repeat(64),
        "phase":"needs_attention","blocked_stage":"source_restore",
        "identity":{"paper":{"id":"paper","version":3,"repository":"mathesis-papers/paper"},"template_commit":"b".repeat(40)},
        "source_archive_sha256":"c".repeat(64),"publication_base":"d".repeat(40),"paper_commit":"e".repeat(40),
        "request":{"workspace_id":"original-workspace","prompt":"original prompt"},
        "request_serialized":"{\n  \"workspace_id\":\"original-workspace\", \"prompt\":\"original prompt\"\n}\n",
        "agent_id":"original-agent","cma_origin":"https://original.example/proxy",
        "last_failure":{"stage":"publication","type":"PermissionError","reason":"original historical failure"},
        "last_error":{"reason":"paper advanced outside exact publisher book deployment"},
        "build_recovery_history":[{"id":"already-spent","source_archive_sha256":"c".repeat(64)}],
        "build_receipt":{"original":true},"publication_intent":{"original":true},
        "credit":{"contributor":"original-author","ranked":false,"receipt":"original-proof"},
        "provider_receipts":{"creation_wire":"original opaque bytes","startup":"old-lifecycle"},
        "opaque":{"keep":[1,2,3]}})
}

fn request(state: Value) -> Value {
    let renderer_inputs: BTreeMap<_, _> = RENDERER_INPUTS_V1
        .iter()
        .map(|path| (*path, "6".repeat(64)))
        .collect();
    let handoff = json!({"schema":"mathesis.cma-content-handoff.v1","identity":state["identity"],
        "archive_sha256":state["source_archive_sha256"],"inventory":{"book/note.md":{"sha256":"f".repeat(64),"mode":"100644"}}});
    let stage = json!({"schema":"mathesis.saved-source-publisher-stage.v1","key":state["key"],"identity":state["identity"],
        "source_archive_sha256":state["source_archive_sha256"],"source_revision":state["publication_base"],
        "stage_seal_sha256":"1".repeat(64),"stage_plan_sha256":"2".repeat(64),
        "template_commit":"3".repeat(40),"production_template_commit":"4".repeat(40),
        "template_manifest_sha256":"5".repeat(64),"toolchain_image":format!("ghcr.io/example/renderer@sha256:{}","6".repeat(64)),
        "renderer_inputs":renderer_inputs});
    json!({"schema":SCHEMA,"action":"resume_source_restore","state":state,"observed_at":"2026-12-02T00:00:00Z",
        "recovery":{"publisher_stage":stage,"handoff_json":format!("{}\n",serde_json::to_string_pretty(&handoff).unwrap()),
            "checked_remote_revision":"7".repeat(40),"checked_remote_tree":"8".repeat(40),
            "retained_originals_sha256":"9".repeat(64),"restored_source_inventory_sha256":"0".repeat(64)}})
}

fn run(input: Value) -> Result<Value> {
    decide(serde_json::from_value(input)?)
}

#[test]
fn one_source_restore_keeps_all_original_state_and_hashes_exact_handoff_bytes() {
    let original = original();
    let input = request(original.clone());
    let result = run(input.clone()).unwrap();
    assert_eq!(result["changed"], true);
    let mut expected = original;
    expected["phase"] = json!("sources_saved");
    expected.as_object_mut().unwrap().remove("blocked_stage");
    let mut resumed = result["state"].clone();
    let evidence = resumed
        .as_object_mut()
        .unwrap()
        .remove("source_restore_recovery")
        .unwrap();
    assert_eq!(resumed, expected);
    assert_eq!(
        evidence["handoff_sha256"],
        format!(
            "{:x}",
            Sha256::digest(
                input["recovery"]["handoff_json"]
                    .as_str()
                    .unwrap()
                    .as_bytes()
            )
        )
    );
    assert_eq!(
        evidence["publisher_stage"],
        input["recovery"]["publisher_stage"]
    );
    assert!(evidence.get("handoff_json").is_none());
    assert_eq!(evidence["previous_stage"], "source_restore");
}

#[test]
fn capability_is_single_use_even_when_stage_source_or_remote_evidence_changes() {
    let resumed = run(request(original())).unwrap()["state"].clone();
    for marker in [
        resumed["source_restore_recovery"].clone(),
        Value::Null,
        json!({"malformed":"retained"}),
    ] {
        let mut parked = resumed.clone();
        parked["phase"] = json!("needs_attention");
        parked["blocked_stage"] = json!("source_restore");
        parked["source_restore_recovery"] = marker;
        let mut input = request(parked.clone());
        input["recovery"]["publisher_stage"]["stage_seal_sha256"] = json!("f".repeat(64));
        input["recovery"]["publisher_stage"]["template_commit"] = json!("e".repeat(40));
        input["recovery"]["checked_remote_revision"] = json!("b".repeat(40));
        input["recovery"]["restored_source_inventory_sha256"] = json!("a".repeat(64));
        assert_eq!(run(input).unwrap(), transition(parked, false));
    }
    let mut input = request(original());
    input["recovery"]["id"] = json!("new-random-id");
    assert!(run(input).is_err());
}

#[test]
fn host_qa_provider_and_other_failures_cannot_use_the_source_restore_capability() {
    for stage in [
        "host_build_or_publication",
        "restore_checked_inputs",
        "provisioning",
        "provider",
        "publication_fence",
    ] {
        let mut state = original();
        state["blocked_stage"] = json!(stage);
        assert!(run(request(state)).is_err(), "{stage}");
    }
    for phase in [
        "intent",
        "provisioning",
        "authoring",
        "sources_ready",
        "sources_saved",
        "publication_pending",
        "published",
    ] {
        let mut state = original();
        state["phase"] = json!(phase);
        assert_eq!(
            run(request(state.clone())).unwrap(),
            transition(state, false),
            "{phase}"
        );
    }
    let mut input = request(original());
    input["recovery"] = Value::Null;
    assert_eq!(run(input).unwrap(), transition(original(), false));
    let mut input = request(original());
    input.as_object_mut().unwrap().remove("recovery");
    assert_eq!(run(input).unwrap(), transition(original(), false));
}

#[test]
fn original_identity_archive_revision_and_checked_stage_are_mandatory() {
    for path in [
        "/state/schema",
        "/state/kind",
        "/state/key",
        "/state/source_archive_sha256",
        "/state/identity/paper/id",
        "/recovery/publisher_stage/schema",
        "/recovery/publisher_stage/key",
        "/recovery/publisher_stage/identity/paper/version",
        "/recovery/publisher_stage/source_archive_sha256",
        "/recovery/publisher_stage/source_revision",
        "/recovery/publisher_stage/stage_seal_sha256",
        "/recovery/publisher_stage/stage_plan_sha256",
        "/recovery/publisher_stage/template_commit",
        "/recovery/publisher_stage/template_manifest_sha256",
        "/recovery/publisher_stage/production_template_commit",
        "/recovery/publisher_stage/toolchain_image",
        "/recovery/publisher_stage/renderer_inputs",
        "/recovery/checked_remote_revision",
        "/recovery/checked_remote_tree",
        "/recovery/retained_originals_sha256",
        "/recovery/restored_source_inventory_sha256",
        "/observed_at",
    ] {
        let mut input = request(original());
        if path == "/state/kind" {
            input["state"]["kind"] = json!("mathesis.target-preparation.v1");
        } else {
            *input.pointer_mut(path).unwrap() = json!("");
        }
        assert!(run(input).is_err(), "{path}");
    }
    for field in [
        "source_revision",
        "template_commit",
        "stage_seal_sha256",
        "stage_plan_sha256",
        "template_manifest_sha256",
        "production_template_commit",
        "renderer_inputs",
    ] {
        let mut input = request(original());
        input["recovery"]["publisher_stage"]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(run(input).is_err(), "missing {field}");
    }
    let mut input = request(original());
    input["recovery"]["publisher_stage"]["toolchain_image"] = json!("renderer:latest");
    assert!(run(input).is_err());
}

#[test]
fn publication_base_remains_primary_with_legacy_paper_commit_fallback() {
    let mut input = request(original());
    input["recovery"]["publisher_stage"]["source_revision"] =
        input["state"]["paper_commit"].clone();
    assert!(run(input).is_err());
    let mut input = request(original());
    input["state"]
        .as_object_mut()
        .unwrap()
        .remove("publication_base");
    input["recovery"]["publisher_stage"]["source_revision"] =
        input["state"]["paper_commit"].clone();
    assert_eq!(run(input).unwrap()["changed"], true);
}

#[test]
fn malformed_foreign_or_incomplete_original_handoffs_are_rejected() {
    for (path, changed) in [
        ("/schema", json!("foreign.v1")),
        ("/identity/paper/version", json!(4)),
        ("/archive_sha256", json!("b".repeat(64))),
        ("/inventory", json!({})),
        ("/inventory/book~1note.md/sha256", json!("invalid")),
        ("/inventory/book~1note.md/mode", json!("040000")),
    ] {
        let mut input = request(original());
        let mut handoff: Value =
            serde_json::from_str(input["recovery"]["handoff_json"].as_str().unwrap()).unwrap();
        *handoff.pointer_mut(path).unwrap() = changed;
        input["recovery"]["handoff_json"] = json!(handoff.to_string());
        assert!(run(input).is_err(), "{path}");
    }
    for path in [
        "../escape",
        "/absolute",
        "a/../escape",
        "a//empty",
        "a\\escape",
    ] {
        let mut input = request(original());
        let mut handoff: Value =
            serde_json::from_str(input["recovery"]["handoff_json"].as_str().unwrap()).unwrap();
        handoff["inventory"] = json!({path:{"sha256":"f".repeat(64),"mode":"100644"}});
        input["recovery"]["handoff_json"] = json!(handoff.to_string());
        assert!(run(input).is_err(), "{path}");
    }
    let mut input = request(original());
    input["recovery"]["handoff_json"] = json!("not JSON");
    assert!(run(input).is_err());
}

#[test]
fn renderer_binding_requires_every_supported_v1_input_and_no_others() {
    for path in RENDERER_INPUTS_V1 {
        let mut input = request(original());
        input["recovery"]["publisher_stage"]["renderer_inputs"]
            .as_object_mut()
            .unwrap()
            .remove(path);
        assert!(run(input).is_err(), "missing {path}");
        let mut input = request(original());
        input["recovery"]["publisher_stage"]["renderer_inputs"][path] = json!("bad digest");
        assert!(run(input).is_err(), "invalid {path}");
    }
    let mut input = request(original());
    input["recovery"]["publisher_stage"]["renderer_inputs"] =
        json!({"requirements.txt":"6".repeat(64)});
    assert!(run(input).is_err(), "single-key packet");
    let mut input = request(original());
    input["recovery"]["publisher_stage"]["renderer_inputs"]["unsupported-extra.txt"] =
        json!("6".repeat(64));
    assert!(run(input.clone()).is_err(), "unsupported additional input");
    input["recovery"]["publisher_stage"]["renderer_inputs"]
        .as_object_mut()
        .unwrap()
        .remove("requirements.txt");
    assert!(
        run(input).is_err(),
        "unsupported replacement with the correct entry count"
    );
}

#[test]
#[ignore = "requires the original request produced by a caller-checked real saved-source/stage preflight; read-only, no Lean/provider calls"]
fn caller_checked_original_source_packet_preserves_all_state_and_raw_handoff_evidence() {
    let path = std::env::var_os("MATHESIS_SOURCE_RESTORE_REQUEST")
        .expect("caller-selected original source-restore request");
    let mut bytes = Vec::new();
    fs::File::open(path)
        .unwrap()
        .take(8 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .unwrap();
    assert!(bytes.len() <= 8 * 1024 * 1024);
    let input: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(input["action"], "resume_source_restore");
    let original = input["state"].clone();
    let raw = input["recovery"]["handoff_json"].as_str().unwrap();
    let original_handoff_sha256 = format!("{:x}", Sha256::digest(raw.as_bytes()));
    let stage = input["recovery"]["publisher_stage"].clone();
    assert_eq!(stage["renderer_inputs"].as_object().unwrap().len(), 8);
    let result = run(input).unwrap();
    assert_eq!(result["changed"], true);
    let mut resumed = result["state"].clone();
    let record = resumed
        .as_object_mut()
        .unwrap()
        .remove("source_restore_recovery")
        .unwrap();
    assert!(
        record["publisher_stage"] == stage,
        "checked stage binding changed"
    );
    assert!(
        record["handoff_sha256"] == original_handoff_sha256,
        "raw handoff bytes changed"
    );
    resumed["phase"] = original["phase"].clone();
    resumed["blocked_stage"] = original["blocked_stage"].clone();
    assert!(
        resumed == original,
        "original state changed outside the permitted transition"
    );
}
