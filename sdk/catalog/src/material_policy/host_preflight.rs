//! One explicit migration of a consumed restore's legacy host-preflight failure.
//! This does not renew source restoration or certify a build. The owning caller
//! must replay the original archive and all current stage/tree checks before CAS.
use super::*;
use source_restore::{hash_field, inventory, validate_handoff, validate_stage};

const HISTORY: &str = "host_preflight_recovery_history";

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HostPreflightRecovery {
    pub id: String,
    pub key: String,
    pub source_archive_sha256: String,
    pub toolchain_image: String,
    /// SHA-256 of recursively key-sorted compact UTF-8 JSON. No trailing newline.
    pub source_restore_recovery_sha256: String,
    pub source_template_adaptation_sha256: String,
    pub failure_sha256: String,
    pub failure_observed_at: String,
    pub previous_build_recovery_id: String,
}

/// Existing restore bindings use spaced sorted JSON; new intent pins explicitly
/// use compact sorted JSON. Keep both spellings distinct and deterministic.
fn json_bytes(value: &Value, spaced: bool) -> Vec<u8> {
    fn encode(value: &Value, spaced: bool) -> String {
        let separator = if spaced { ", " } else { "," };
        match value {
            Value::Object(object) => {
                let mut entries: Vec<_> = object.iter().collect();
                entries.sort_by_key(|(key, _)| *key);
                format!(
                    "{{{}}}",
                    entries
                        .into_iter()
                        .map(|(key, value)| format!(
                            "{}{}{}",
                            serde_json::to_string(key).unwrap(),
                            if spaced { ": " } else { ":" },
                            encode(value, spaced)
                        ))
                        .collect::<Vec<_>>()
                        .join(separator)
                )
            }
            Value::Array(values) => format!(
                "[{}]",
                values
                    .iter()
                    .map(|v| encode(v, spaced))
                    .collect::<Vec<_>>()
                    .join(separator)
            ),
            _ => serde_json::to_string(value).unwrap(),
        }
    }
    encode(value, spaced).into_bytes()
}

fn digest(value: &Value, spaced: bool) -> String {
    format!("{:x}", Sha256::digest(json_bytes(value, spaced)))
}

// Retained Git inventories use the original caller packed() contract:
// recursively sorted pretty JSON followed by exactly one LF.
fn retained_digest(value: &Value) -> String {
    let sorted: Value = serde_json::from_slice(&json_bytes(value, false)).expect("JSON Value");
    let mut bytes = serde_json::to_vec_pretty(&sorted).expect("JSON Value");
    bytes.push(b'\n');
    format!("{:x}", Sha256::digest(bytes))
}

fn date(value: &str) -> Result<time::OffsetDateTime> {
    time::OffsetDateTime::parse(value, &time::format_description::well_known::Rfc3339)
        .map_err(|_| msg("invalid host preflight observation time"))
}

pub(super) fn resume(
    mut state: Value,
    recovery: Option<HostPreflightRecovery>,
    handoff_json: Option<String>,
    toolchain_image: String,
    observed_at: String,
) -> Result<Value> {
    let current = phase(&state)?;
    let Some(recovery) = recovery else {
        return Ok(transition(state, false));
    };
    // One capability for the entire original operation. A renamed ID, changed
    // error or malformed historical field cannot manufacture another attempt.
    if current != Phase::NeedsAttention || state.get(HISTORY).is_some() {
        return Ok(transition(state, false));
    }
    require(
        state["schema"] == "mathesis.cma-content.v1"
            && state["kind"].is_null()
            && state["blocked_stage"] == "source_restore"
            && state["waiting_stage"] == "source_restore"
            && hash_field(&state, "key", 64)
            && state["key"] == recovery.key
            && hash_field(&state, "source_archive_sha256", 64)
            && state["source_archive_sha256"] == recovery.source_archive_sha256
            && state["identity"].is_object()
            && nonempty(&state["identity"]["paper"], "id")
            && nonempty(&state["identity"]["paper"], "repository")
            && state["identity"]["paper"]["version"]
                .as_u64()
                .is_some_and(|v| v > 0)
            && nonempty(&state, "agent_id")
            && nonempty(&state, "idempotency_key")
            && state["validated_handoff"].is_null()
            && !recovery.id.trim().is_empty()
            && recovery.id.len() <= 200,
        "host preflight recovery requires the exact original saved material operation",
    )?;
    let marker = &state["source_restore_recovery"];
    validate_stage(&state, &marker["publisher_stage"])?;
    let handoff_json = handoff_json.ok_or_else(|| msg("original saved handoff required"))?;
    validate_handoff(&state, &handoff_json)?;
    require(
        marker["schema"] == "mathesis.saved-source-restore-recovery.v1"
            && marker["previous_stage"] == "source_restore"
            && ["checked_remote_revision", "checked_remote_tree"]
                .iter()
                .all(|key| hash_field(marker, key, 40))
            && [
                "handoff_sha256",
                "retained_originals_sha256",
                "restored_source_inventory_sha256",
            ]
            .iter()
            .all(|key| hash_field(marker, key, 64))
            && marker["handoff_sha256"] == format!("{:x}", Sha256::digest(handoff_json.as_bytes()))
            && recovery.source_restore_recovery_sha256 == digest(marker, false)
            && marker["publisher_stage"]["toolchain_image"] == toolchain_image
            && recovery.toolchain_image == toolchain_image,
        "host preflight recovery differs from the consumed restore, handoff or environment",
    )?;
    let adaptation = &state["source_template_adaptation"];
    let binding = &adaptation["publisher_stage"];
    validate_stage(&state, binding)?;
    require(
        adaptation["schema"] == "mathesis.saved-source-template-adaptation.v1"
            && adaptation["key"] == state["key"]
            && adaptation["identity"] == state["identity"]
            && adaptation["original_source_archive_sha256"] == state["source_archive_sha256"]
            && adaptation["consumed_source_archive_sha256"] == state["source_archive_sha256"]
            && adaptation["validated_handoff"].is_null()
            && adaptation["handoff_prefix"] == format!("sources/{}/", recovery.key)
            && adaptation["retained_source_revision"] == binding["source_revision"]
            && adaptation["template_commit"] == binding["template_commit"]
            && adaptation["template_manifest_sha256"] == binding["template_manifest_sha256"]
            && adaptation["retained_originals_scope"] == "original_git_source_at_import"
            && inventory(&adaptation["retained_originals"])
            && adaptation["retained_originals_sha256"] == marker["retained_originals_sha256"]
            && retained_digest(&adaptation["retained_originals"])
                == marker["retained_originals_sha256"]
            && adaptation["source_inventory_sha256"] == marker["restored_source_inventory_sha256"]
            && adaptation["checked_remote_revision"] == marker["checked_remote_revision"]
            && adaptation["checked_remote_tree"] == marker["checked_remote_tree"]
            && binding["source_restore_recovery_sha256"] == digest(marker, true)
            && recovery.source_template_adaptation_sha256 == digest(adaptation, false)
            && [
                "schema",
                "key",
                "identity",
                "source_archive_sha256",
                "source_revision",
                "template_commit",
                "template_manifest_sha256",
                "production_template_commit",
                "toolchain_image",
                "renderer_inputs",
            ]
            .iter()
            .all(|key| binding[*key] == marker["publisher_stage"][*key]),
        "host preflight recovery changed the original source adaptation or native scope",
    )?;
    let failure = &state["last_error"];
    let builds = state["build_recovery_history"]
        .as_array()
        .ok_or_else(|| msg("host preflight recovery requires a previously consumed build grant"))?;
    let build = builds
        .last()
        .ok_or_else(|| msg("host preflight recovery requires a previously consumed build grant"))?;
    require(
        failure.as_object().is_some_and(|object| object.len() == 2)
            && failure["reason"] == "citation immutable history differs"
            && failure["observed_at"] == recovery.failure_observed_at
            && recovery.failure_sha256 == digest(failure, false)
            && !recovery.previous_build_recovery_id.is_empty()
            && build["id"] == recovery.previous_build_recovery_id
            && builds.iter().all(|entry| entry["id"] != recovery.id)
            && build["previous_stage"] == "host_build_or_publication"
            && build["source_archive_sha256"] == state["source_archive_sha256"]
            && build["toolchain_image"] == toolchain_image,
        "host preflight recovery requires the exact legacy citation failure after its consumed build grant",
    )?;
    let time = |value: &Value| date(value.as_str().unwrap_or(""));
    require(
        time(&marker["resumed_at"])? < time(&build["resumed_at"])?
            && time(&build["resumed_at"])? < time(&failure["observed_at"])?
            && time(&failure["observed_at"])? <= date(&observed_at)?,
        "host preflight recovery observations are out of order",
    )?;
    let mut entry = serde_json::to_value(recovery)?;
    entry["schema"] = json!("mathesis.saved-host-preflight-recovery.v1");
    entry["original_failure"] = failure.clone();
    entry["previous_stage"] = state["blocked_stage"].clone();
    entry["resumed_at"] = json!(observed_at);
    append(&mut state, HISTORY, entry)?;
    state["phase"] = json!("sources_saved");
    state
        .as_object_mut()
        .expect("phase checked an object")
        .remove("blocked_stage");
    Ok(transition(state, true))
}

#[cfg(test)]
mod tests;
