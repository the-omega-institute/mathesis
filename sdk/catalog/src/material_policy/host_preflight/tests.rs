use super::*;

fn original() -> Value {
    let renderer_inputs: std::collections::BTreeMap<_, _> = [
        "requirements.txt",
        "package.json",
        "package-lock.json",
        "theme/film/requirements.txt",
        "theme/film/setup.sh",
        "tools/fetch-fonts.sh",
        "theme/typst/fonts.sha256",
        "tools/install-tectonic.sh",
    ]
    .into_iter()
    .map(|path| (path, "6".repeat(64)))
    .collect();
    let mut state = json!({"schema":"mathesis.cma-content.v1","key":"a".repeat(64),
        "phase":"needs_attention","blocked_stage":"source_restore","waiting_stage":"source_restore",
        "identity":{"paper":{"id":"original","repository":"mathesis-papers/original","version":3}},
        "source_archive_sha256":"b".repeat(64),"publication_base":"c".repeat(40),
        "agent_id":"original-agent","idempotency_key":"original-provider-operation",
        "request_serialized":"original opaque provider bytes",
        "cleanup_complete":true,"cma_origin":"https://api.nyxid.ai/api/v1/proxy/s/cma",
        "provider_receipts":{"original":"preserved"},
        "last_error":{"reason":"citation immutable history differs","observed_at":"2026-12-03T02:24:49.171327Z"},
        "opaque":{"receipt":"keep"},"credit":{"original":true}});
    let stage = json!({"schema":"mathesis.saved-source-publisher-stage.v1","key":state["key"],"identity":state["identity"],
        "source_archive_sha256":state["source_archive_sha256"],"source_revision":state["publication_base"],
        "stage_seal_sha256":"1".repeat(64),"stage_plan_sha256":"2".repeat(64),
        "template_commit":"3".repeat(40),"production_template_commit":"4".repeat(40),
        "template_manifest_sha256":"5".repeat(64),"toolchain_image":format!("ghcr.io/example/renderer@sha256:{}","6".repeat(64)),
        "renderer_inputs":renderer_inputs});
    let retained = json!({"paper.tex":{"sha256":"7".repeat(64),"mode":"100644"}});
    let handoff = handoff(&state);
    let marker = json!({"schema":"mathesis.saved-source-restore-recovery.v1","publisher_stage":stage,
        "handoff_sha256":format!("{:x}",Sha256::digest(handoff.as_bytes())),
        "checked_remote_revision":"8".repeat(40),"checked_remote_tree":"9".repeat(40),
        "retained_originals_sha256":retained_digest(&retained),"restored_source_inventory_sha256":"d".repeat(64),
        "previous_stage":"source_restore","resumed_at":"2026-12-02T01:53:17.901831Z"});
    let mut binding = stage.clone();
    binding["source_restore_recovery_sha256"] = json!(digest(&marker, true));
    binding["stage_seal_sha256"] = json!("e".repeat(64));
    state["source_template_adaptation"] = json!({"schema":"mathesis.saved-source-template-adaptation.v1",
        "key":state["key"],"identity":state["identity"],"original_source_archive_sha256":state["source_archive_sha256"],
        "consumed_source_archive_sha256":state["source_archive_sha256"],"handoff_prefix":format!("sources/{}/",state["key"].as_str().unwrap()),
        "template_commit":stage["template_commit"],"template_manifest_sha256":stage["template_manifest_sha256"],
        "publisher_stage":binding,"retained_source_revision":stage["source_revision"],"retained_originals":retained,
        "checked_remote_revision":marker["checked_remote_revision"],"checked_remote_tree":marker["checked_remote_tree"],
        "retained_originals_scope":"original_git_source_at_import","retained_originals_sha256":marker["retained_originals_sha256"],
        "source_inventory_sha256":marker["restored_source_inventory_sha256"]});
    state["source_restore_recovery"] = marker;
    state["build_recovery_history"] = json!([{"id":"consumed-build-grant","previous_stage":"host_build_or_publication",
        "source_archive_sha256":state["source_archive_sha256"],"toolchain_image":stage["toolchain_image"],
        "resumed_at":"2026-12-03T02:23:17.157291Z"}]);
    state
}

fn handoff(state: &Value) -> String {
    format!("{}\n",serde_json::to_string_pretty(&json!({"schema":"mathesis.cma-content-handoff.v1", "identity":state["identity"],
        "archive_sha256":state["source_archive_sha256"],"inventory":{"book/note.md":{"sha256":"f".repeat(64),"mode":"100644"}}})).unwrap())
}

fn request(state: Value) -> Value {
    json!({"schema":SCHEMA,"action":"resume_host_preflight","handoff_json":handoff(&state),
        "toolchain_image":state["source_restore_recovery"]["publisher_stage"]["toolchain_image"],
        "observed_at":"2026-12-03T06:00:00Z",
        "recovery":{"id":"explicit-host-preflight-repair","key":state["key"],"source_archive_sha256":state["source_archive_sha256"],
            "toolchain_image":state["source_restore_recovery"]["publisher_stage"]["toolchain_image"],
            "source_restore_recovery_sha256":digest(&state["source_restore_recovery"],false),
            "source_template_adaptation_sha256":digest(&state["source_template_adaptation"],false),
            "failure_sha256":digest(&state["last_error"],false),"failure_observed_at":state["last_error"]["observed_at"],
            "previous_build_recovery_id":"consumed-build-grant"},"state":state})
}

fn run(value: Value) -> Result<Value> {
    decide(serde_json::from_value(value)?)
}

#[test]
fn migration_preserves_every_original_field_and_appends_the_exact_failure() {
    let original = original();
    let result = run(request(original.clone())).unwrap();
    assert_eq!(result["changed"], true);
    let mut state = result["state"].clone();
    let history = state.as_object_mut().unwrap().remove(HISTORY).unwrap();
    assert_eq!(history.as_array().unwrap().len(), 1);
    assert_eq!(history[0]["original_failure"], original["last_error"]);
    assert_eq!(history[0]["previous_stage"], "source_restore");
    assert_eq!(state["phase"], "sources_saved");
    assert!(state.get("blocked_stage").is_none());
    state["phase"] = original["phase"].clone();
    state["blocked_stage"] = original["blocked_stage"].clone();
    assert_eq!(state, original);
}

#[test]
fn migration_cannot_repeat_with_another_id_failure_or_malformed_history() {
    let resumed = run(request(original())).unwrap()["state"].clone();
    for history in [
        resumed[HISTORY].clone(),
        Value::Null,
        json!([]),
        json!({"old":"format"}),
    ] {
        let mut state = original();
        state[HISTORY] = history;
        for id in ["explicit-host-preflight-repair", "changed-operation-id"] {
            let mut input = request(state.clone());
            input["recovery"]["id"] = json!(id);
            assert_eq!(run(input).unwrap(), transition(state.clone(), false));
        }
    }
}

#[test]
fn frozen_intent_refuses_source_identity_environment_adaptation_and_error_drift() {
    for path in [
        "/state/key",
        "/state/source_archive_sha256",
        "/state/publication_base",
        "/state/identity/paper/version",
        "/state/source_restore_recovery/handoff_sha256",
        "/state/source_restore_recovery/publisher_stage/template_commit",
        "/state/source_restore_recovery/publisher_stage/production_template_commit",
        "/state/source_restore_recovery/publisher_stage/toolchain_image",
        "/state/source_restore_recovery/publisher_stage/renderer_inputs/package.json",
        "/state/source_template_adaptation/source_inventory_sha256",
        "/state/source_template_adaptation/retained_originals/paper.tex/sha256",
        "/state/source_template_adaptation/publisher_stage/source_restore_recovery_sha256",
        "/state/last_error/reason",
        "/state/last_error/observed_at",
        "/state/build_recovery_history/0/id",
        "/state/build_recovery_history/0/toolchain_image",
        "/toolchain_image",
        "/recovery/key",
        "/recovery/id",
        "/recovery/failure_sha256",
        "/recovery/source_restore_recovery_sha256",
        "/recovery/source_template_adaptation_sha256",
    ] {
        let mut input = request(original());
        *input.pointer_mut(path).unwrap() = json!("");
        assert!(run(input).is_err(), "{path}");
    }
    let mut input = request(original());
    input["handoff_json"] = json!(format!("{} ", input["handoff_json"].as_str().unwrap()));
    assert!(run(input).is_err(), "raw handoff bytes are immutable");
}

#[test]
fn complete_marker_and_native_scope_are_required_even_if_the_intent_is_rehashed() {
    for path in [
        "/source_restore_recovery/schema",
        "/source_restore_recovery/previous_stage",
        "/source_restore_recovery/checked_remote_revision",
        "/source_restore_recovery/checked_remote_tree",
        "/source_restore_recovery/retained_originals_sha256",
        "/source_restore_recovery/resumed_at",
        "/source_template_adaptation/schema",
        "/source_template_adaptation/handoff_prefix",
        "/source_template_adaptation/publisher_stage/template_commit",
        "/source_template_adaptation/publisher_stage/renderer_inputs/package.json",
        "/source_template_adaptation/retained_originals_scope",
        "/source_template_adaptation/retained_source_revision",
        "/source_template_adaptation/checked_remote_revision",
        "/source_template_adaptation/checked_remote_tree",
        "/source_template_adaptation/retained_originals_sha256",
        "/source_template_adaptation/consumed_source_archive_sha256",
        "/build_recovery_history/0/previous_stage",
        "/build_recovery_history/0/resumed_at",
        "/last_error/reason",
    ] {
        let mut state = original();
        *state.pointer_mut(path).unwrap() = json!("changed");
        assert!(run(request(state)).is_err(), "{path}");
    }
    for field in [
        "source_restore_recovery",
        "source_template_adaptation",
        "build_recovery_history",
    ] {
        for value in [Value::Null, json!({}), json!([])] {
            let mut state = original();
            state[field] = value;
            assert!(run(request(state)).is_err(), "{field}");
        }
    }
}

#[test]
fn other_stages_old_formats_and_out_of_order_observations_do_not_gain_a_retry() {
    for stage in [
        "provider",
        "host_build_or_publication",
        "publication_fence",
        "restore_checked_inputs",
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
            transition(state, false)
        );
    }
    let mut input = request(original());
    input["observed_at"] = json!("2026-12-01T00:00:00Z");
    assert!(run(input).is_err());
    let mut state = original();
    state["validated_handoff"] = json!({"different":"source"});
    assert!(run(request(state)).is_err());
    let mut input = request(original());
    input["recovery"]["caller_checked"] = json!(true);
    assert!(run(input).is_err());
    let mut input = request(original());
    input["recovery"] = Value::Null;
    assert_eq!(run(input).unwrap(), transition(original(), false));
    let mut legacy = request(original());
    legacy["action"] = json!("resume_build");
    assert!(serde_json::from_value::<Request>(legacy).is_err());
}

#[test]
fn compact_intent_and_existing_spaced_binding_are_distinct_stable_encodings() {
    let value = json!({"z":["Möbius",{}],"a":[]});
    assert_eq!(
        json_bytes(&value, false),
        "{\"a\":[],\"z\":[\"Möbius\",{}]}".as_bytes()
    );
    assert_eq!(
        json_bytes(&value, true),
        "{\"a\": [], \"z\": [\"Möbius\", {}]}".as_bytes()
    );
    assert_ne!(digest(&value, false), digest(&value, true));
}

#[test]
fn retained_inventory_matches_original_caller_pretty_lf_vectors() {
    let small = json!({"paper.tex":{"mode":"100644","sha256":"7".repeat(64)}});
    assert_eq!(
        retained_digest(&small),
        "2a42096100c1777450338bff88213d98af3f13336c8356e827bf0a76b191d73e"
    );
    assert_eq!(
        digest(&small, true),
        "efcf62fbfb269ec2155b3b1a33a8aa98ad807c9d5d2484731ff2ee962f051c15"
    );
    let bytes = include_bytes!("../../../tests/fixtures/bala-retained-originals.json");
    let original: Value = serde_json::from_slice(bytes).unwrap();
    assert_eq!(
        format!("{:x}", Sha256::digest(bytes)),
        "a60599bccf1eec40cf516a17bd998c1c790541ebbbf6e5fa2940996ccd84e3fc"
    );
    assert_eq!(
        retained_digest(&original),
        "a60599bccf1eec40cf516a17bd998c1c790541ebbbf6e5fa2940996ccd84e3fc"
    );
    assert_ne!(retained_digest(&original), digest(&original, true));
}

#[test]
fn the_consumed_build_must_strictly_follow_the_original_restore() {
    let mut state = original();
    state["build_recovery_history"][0]["resumed_at"] =
        state["source_restore_recovery"]["resumed_at"].clone();
    assert!(run(request(state)).is_err());
}
