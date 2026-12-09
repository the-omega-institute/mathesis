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
    /// Zero creates a path; subsequent versions require the exact previous version.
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
    if valid {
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
