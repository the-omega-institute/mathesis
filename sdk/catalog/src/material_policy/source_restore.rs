//! One host recovery of an original saved source pack after caller-side checks.
//!
//! The caller verifies the original archive, sealed publisher stage, native
//! template adaptation and exact remote tree before requesting this decision.
//! This pure gate binds that evidence to the saved operation; it performs no
//! transport, import, rendering, QA, publication or provider work.
use super::*;

// This is the complete renderer-input set of the consumed v1 publisher-stage
// contract. A different set requires an explicit protocol change in the caller
// and this gate; a partial packet cannot authorize source restoration.
const RENDERER_INPUTS_V1: [&str; 8] = [
    "requirements.txt",
    "package.json",
    "package-lock.json",
    "theme/film/requirements.txt",
    "theme/film/setup.sh",
    "tools/fetch-fonts.sh",
    "theme/typst/fonts.sha256",
    "tools/install-tectonic.sh",
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceRestoreRecovery {
    pub publisher_stage: Value,
    /// Exact saved UTF-8 bytes; never reserialize before hashing.
    pub handoff_json: String,
    pub checked_remote_revision: String,
    pub checked_remote_tree: String,
    pub retained_originals_sha256: String,
    pub restored_source_inventory_sha256: String,
}

pub(super) fn hash_field(value: &Value, field: &str, length: usize) -> bool {
    value[field].as_str().is_some_and(|s| hex(s, length))
}

fn pinned_image(value: &Value) -> bool {
    value.as_str().is_some_and(|image| {
        image.rsplit_once("@sha256:").is_some_and(|(name, hash)| {
            !name.is_empty() && !name.chars().any(char::is_whitespace) && hex(hash, 64)
        })
    })
}

fn relative_file(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 4096
        && !path.contains('\\')
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
        && Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

pub(super) fn inventory(value: &Value) -> bool {
    value.as_object().is_some_and(|files| {
        !files.is_empty()
            && files.len() <= MAX_ARCHIVE_ENTRIES
            && files.iter().all(|(path, file)| {
                relative_file(path)
                    && hash_field(file, "sha256", 64)
                    && matches!(file["mode"].as_str(), Some("100644" | "100755" | "120000"))
            })
    })
}

pub(super) fn validate_stage(state: &Value, stage: &Value) -> Result<()> {
    let source_revision = state["publication_base"]
        .as_str()
        .or_else(|| state["paper_commit"].as_str());
    require(
        stage["schema"] == "mathesis.saved-source-publisher-stage.v1"
            && stage["key"] == state["key"]
            && stage["identity"] == state["identity"]
            && stage["source_archive_sha256"] == state["source_archive_sha256"]
            && stage["source_revision"].as_str() == source_revision
            && [
                "source_revision",
                "template_commit",
                "production_template_commit",
            ]
            .iter()
            .all(|field| hash_field(stage, field, 40))
            && [
                "stage_seal_sha256",
                "stage_plan_sha256",
                "template_manifest_sha256",
            ]
            .iter()
            .all(|field| hash_field(stage, field, 64))
            && pinned_image(&stage["toolchain_image"])
            && stage["renderer_inputs"].as_object().is_some_and(|inputs| {
                inputs.len() == RENDERER_INPUTS_V1.len()
                    && RENDERER_INPUTS_V1.iter().all(|path| {
                        inputs
                            .get(*path)
                            .and_then(Value::as_str)
                            .is_some_and(|hash| hex(hash, 64))
                    })
            }),
        "source restore recovery differs from the original source or checked publisher stage",
    )
}

pub(super) fn validate_handoff(state: &Value, handoff_json: &str) -> Result<()> {
    let handoff: Value = serde_json::from_str(handoff_json)?;
    require(
        handoff["schema"] == "mathesis.cma-content-handoff.v1"
            && handoff["identity"] == state["identity"]
            && handoff["archive_sha256"] == state["source_archive_sha256"]
            && inventory(&handoff["inventory"]),
        "source restore recovery requires the complete original handoff",
    )
}

pub(super) fn resume(
    mut state: Value,
    recovery: Option<SourceRestoreRecovery>,
    observed_at: String,
) -> Result<Value> {
    let current = phase(&state)?;
    let Some(recovery) = recovery else {
        return Ok(transition(state, false));
    };
    // Presence consumes the capability for this entire original operation.
    // A new stage, source digest, remote revision or caller-selected ID cannot
    // grant another attempt, including after host QA or an interrupted build.
    if current != Phase::NeedsAttention || state.get("source_restore_recovery").is_some() {
        return Ok(transition(state, false));
    }
    require(
        state["schema"] == "mathesis.cma-content.v1"
            && state["kind"].is_null()
            && state["blocked_stage"] == "source_restore"
            && hash_field(&state, "key", 64)
            && hash_field(&state, "source_archive_sha256", 64)
            && state["identity"].is_object()
            && nonempty(&state["identity"]["paper"], "id")
            && nonempty(&state["identity"]["paper"], "repository")
            && state["identity"]["paper"]["version"]
                .as_u64()
                .is_some_and(|version| version > 0),
        "source restore recovery requires the original saved material operation and source-restore failure",
    )?;
    validate_stage(&state, &recovery.publisher_stage)?;
    validate_handoff(&state, &recovery.handoff_json)?;
    require(
        hex(&recovery.checked_remote_revision, 40)
            && hex(&recovery.checked_remote_tree, 40)
            && hex(&recovery.retained_originals_sha256, 64)
            && hex(&recovery.restored_source_inventory_sha256, 64),
        "source restore recovery requires the complete original handoff and checked source/remote inventories",
    )?;
    time::OffsetDateTime::parse(&observed_at, &time::format_description::well_known::Rfc3339)
        .map_err(|_| msg("invalid material observation time"))?;
    let handoff_sha256 = format!("{:x}", Sha256::digest(recovery.handoff_json.as_bytes()));
    state["source_restore_recovery"] = json!({
        "schema":"mathesis.saved-source-restore-recovery.v1",
        "publisher_stage":recovery.publisher_stage,
        "handoff_sha256":handoff_sha256,
        "checked_remote_revision":recovery.checked_remote_revision,
        "checked_remote_tree":recovery.checked_remote_tree,
        "retained_originals_sha256":recovery.retained_originals_sha256,
        "restored_source_inventory_sha256":recovery.restored_source_inventory_sha256,
        "previous_stage":state["blocked_stage"],"resumed_at":observed_at,
    });
    state["phase"] = json!("sources_saved");
    state
        .as_object_mut()
        .expect("phase checked an object")
        .remove("blocked_stage");
    Ok(transition(state, true))
}

#[cfg(test)]
mod tests;
