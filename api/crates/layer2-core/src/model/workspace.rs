//! Private committed artifacts. Provider homes are caches, never the authority.
use super::{BlobRef, ProjectRole, ResearchProject, ResourceRights};
use crate::ids::PersonId;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkspaceContext {
    Project,
    Question {
        version: u64,
    },
    Artifact {
        id: String,
        #[serde(default)]
        selection: Option<String>,
    },
    Resource {
        id: String,
        version: u32,
    },
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceContribution {
    pub request_key: String,
    pub text: String,
    pub context: WorkspaceContext,
    #[serde(default)]
    pub file: Option<WorkspaceFileInput>,
    #[serde(default)]
    pub url: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceFileInput {
    pub path: String,
    /// Zero creates a path; saves require the latest visible version. Reserved
    /// versions may commit later, so assigned numbers can have gaps.
    pub base_version: u32,
    pub content_base64: String,
    pub rights: ResourceRights,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceFile {
    pub path: String,
    pub version: u32,
    pub blob: BlobRef,
    pub rights: ResourceRights,
    pub creator: PersonId,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceArtifact {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<WorkspaceProvenance>,
    pub id: String,
    pub project: String,
    pub request_key: String,
    pub request_digest: String,
    pub text: String,
    pub context: WorkspaceContext,
    pub file: Option<WorkspaceFile>,
    pub url: Option<String>,
    /// Actual authenticated principal; never supplied by the request body.
    pub actor: PersonId,
    /// Verified Mathesis agent registration, if present. Grants no owner authority.
    pub agent_owner: Option<PersonId>,
    pub created_at: DateTime<Utc>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewWorkspaceSnapshot {
    pub request_key: String,
    pub project_revision: u64,
    /// Exact immutable artifact ids. An empty selection commits an empty file tree.
    pub artifacts: Vec<String>,
    pub parent: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceSnapshot {
    pub id: String,
    pub project: String,
    pub project_revision: u64,
    pub question_revision: u64,
    pub request_key: String,
    pub request_digest: String,
    pub artifacts: Vec<String>,
    pub files: Vec<WorkspaceFile>,
    pub parent: Option<String>,
    pub digest: String,
    pub actor: PersonId,
    pub created_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<WorkspaceProvenance>,
}
/// A bounded Mongo header references immutable metadata; file bytes reside in GridFS.
/// Separate from legacy projects: no legacy resource, release or input digest is rewritten.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceHistory {
    pub id: String,
    pub revision: u64,
    pub artifacts: Vec<WorkspaceArtifact>,
    pub snapshots: Vec<WorkspaceSnapshot>,
}
impl WorkspaceHistory {
    pub fn empty(id: &str) -> Self {
        Self {
            id: id.into(),
            revision: 0,
            artifacts: vec![],
            snapshots: vec![],
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceContextView {
    pub artifacts: Vec<WorkspaceArtifact>,
    pub omitted_artifacts: usize,
    pub limits: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewWorkspaceExecution {
    pub snapshot: String,
    pub exploration: super::NewExplorationRun,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceExecutionView {
    pub run: super::ExplorationRunView,
    pub snapshot: String,
    pub status: String,
    pub prerequisite: String,
}
impl ResearchProject {
    pub fn can_contribute(&self, caller: &super::Caller) -> bool {
        self.can_edit(caller) || self.members.get(&caller.person) == Some(&ProjectRole::Contributor)
    }
}
/// Deliberately narrow selected-file namespace, without secrets, symlinks or home traversal.
pub fn workspace_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 512
        && path.split('/').all(|p| {
            !p.is_empty()
                && p != "."
                && p != ".."
                && !p.starts_with('.')
                && p.len() <= 128
                && p.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
                && !matches!(
                    p.to_ascii_lowercase().as_str(),
                    "credentials" | "id_rsa" | "id_ed25519" | "token" | "secrets"
                )
        })
}

/// Store-level immutability contract, shared by persistent and memory adapters.
pub fn validate_workspace_append(
    old: &WorkspaceHistory,
    new: &WorkspaceHistory,
) -> crate::CoreResult<()> {
    let valid = new.id == old.id
        && new.revision == old.revision + 1
        && new.artifacts.len() >= old.artifacts.len()
        && new.snapshots.len() >= old.snapshots.len()
        && (new.artifacts.len() - old.artifacts.len())
            + (new.snapshots.len() - old.snapshots.len())
            == 1
        && serde_json::to_value(&new.artifacts[..old.artifacts.len()]).ok()
            == serde_json::to_value(&old.artifacts).ok()
        && serde_json::to_value(&new.snapshots[..old.snapshots.len()]).ok()
            == serde_json::to_value(&old.snapshots).ok();
    let unique_file_version = new
        .artifacts
        .get(old.artifacts.len())
        .is_none_or(|candidate| {
            !old.artifacts.iter().any(|a| a.id == candidate.id)
                && candidate.file.as_ref().is_none_or(|f| {
                    f.version > 0
                        && !old.artifacts.iter().any(|a| {
                            a.file
                                .as_ref()
                                .is_some_and(|old| old.path == f.path && old.version == f.version)
                        })
                })
        });
    if valid && unique_file_version {
        Ok(())
    } else {
        Err(crate::CoreError::conflict(
            "workspace append cannot rewrite committed history",
        ))
    }
}

pub fn workspace_page<T: Clone>(
    items: &[T],
    limit: u32,
    before: Option<String>,
    id: impl Fn(&T) -> &str,
) -> crate::ports::Listing<T> {
    let mut items: Vec<_> = items
        .iter()
        .filter(|a| before.as_ref().is_none_or(|b| id(a) < b.as_str()))
        .cloned()
        .collect();
    items.sort_by(|a, b| id(b).cmp(id(a)));
    let more = items.len() > limit as usize;
    items.truncate(limit as usize);
    let next_before = if more {
        items.last().map(|a| id(a).to_owned())
    } else {
        None
    };
    crate::ports::Listing { items, next_before }
}

/// Private execution receipts. No provider identity is accepted from an API caller.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceEnvironment {
    pub namespace: String,
    pub owner: String,
    pub sandbox: String,
    pub workspace: String,
    pub agent: String,
    pub lifecycle: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceProvenance {
    pub run: String,
    pub round: usize,
    pub authorization_generation: u64,
    pub source_snapshot: String,
    pub source_digest: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceSelection {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceRuntime {
    pub round: usize,
    pub namespace: String,
    pub profile: serde_json::Value,
    #[serde(default)]
    pub profile_source: serde_json::Value,
    pub root: String,
    pub source_snapshot: String,
    pub source_digest: String,
    pub environment: Option<WorkspaceEnvironment>,
    pub restore_intent: Option<serde_json::Value>,
    pub restored: bool,
    #[serde(default)]
    pub retired: bool,
    pub capture_intent: Option<serde_json::Value>,
    /// Internal, immutable metadata admitted before the first candidate insert.
    /// Not part of WorkspaceRuntimeView or any publication/SDK payload.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture_commit: Option<WorkspaceCaptureCommit>,
    pub captured: Vec<WorkspaceFile>,
    pub checkpoint: Option<String>,
    pub status: String,
    pub gap: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceCaptureCommit {
    pub artifacts: Vec<WorkspaceArtifact>,
    pub snapshot: WorkspaceSnapshot,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceRuntimeView {
    pub status: String,
    pub checkpoint: Option<String>,
    pub source_snapshot: String,
    pub gap: Option<String>,
}
impl From<&WorkspaceRuntime> for WorkspaceRuntimeView {
    fn from(r: &WorkspaceRuntime) -> Self {
        Self {
            status: r.status.clone(),
            checkpoint: r.checkpoint.clone(),
            source_snapshot: r.source_snapshot.clone(),
            gap: r.gap.clone(),
        }
    }
}
pub const WORKSPACE_TRANSFER_FILE: u64 = 1024 * 1024;
pub const WORKSPACE_TRANSFER_TOTAL: u64 = 16 * 1024 * 1024;
pub fn workspace_transfer_bounds(files: &[WorkspaceFile]) -> crate::CoreResult<()> {
    if files.len() > 100
        || files
            .iter()
            .any(|f| !workspace_path(&f.path) || f.blob.bytes > WORKSPACE_TRANSFER_FILE)
        || files.iter().map(|f| f.blob.bytes).sum::<u64>() > WORKSPACE_TRANSFER_TOTAL
    {
        return Err(crate::CoreError::invalid(
            "CMA execution selects at most 100 files, 1 MiB per file and 16 MiB total; larger files remain privately stored",
        ));
    }
    Ok(())
}
