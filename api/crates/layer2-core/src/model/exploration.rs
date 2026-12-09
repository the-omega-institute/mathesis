//! Independent research, without a manuscript, publication decision or proof claim.
use super::{BlobRef, Caller};
use crate::ids::PersonId;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectRole {
    Viewer,
    Contributor,
    Editor,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResearchProject {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub create_digest: Option<String>,
    pub id: String,
    pub owner: PersonId,
    pub revision: u64,
    pub title: String,
    pub seed: String,
    pub seed_revision: u64,
    pub seed_history: Vec<ProjectSeedVersion>,
    pub members: BTreeMap<PersonId, ProjectRole>,
    pub resources: Vec<ProjectResource>,
    pub processing_allowed: bool,
    pub authorization_generation: u64,
    pub active_run: Option<String>,
    pub repository_maintainers: Vec<PersonId>,
    pub repository_bindings: BTreeMap<PersonId, super::GithubIdentity>,
    pub repository_grant_history: Vec<super::GithubIdentity>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectSeedVersion {
    pub version: u64,
    pub title: String,
    pub seed: String,
    pub editor: PersonId,
    pub created_at: DateTime<Utc>,
}
impl ResearchProject {
    pub fn can_read(&self, caller: &Caller) -> bool {
        self.owner == caller.person || self.members.contains_key(&caller.person)
    }
    pub fn can_edit(&self, caller: &Caller) -> bool {
        self.owner == caller.person
            || self.members.get(&caller.person) == Some(&ProjectRole::Editor)
    }
}

/// A revision is immutable; later revisions retain the original contributor.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectResource {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<PublishedWorkspaceVersion>,
    pub id: String,
    pub version: u32,
    pub title: String,
    pub kind: String,
    pub text: String,
    pub url: Option<String>,
    pub rights: ResourceRights,
    pub media: Option<ProjectMedia>,
    pub creator: PersonId,
    pub editor: PersonId,
    pub created_at: DateTime<Utc>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceRights {
    Owned,
    Permitted,
    ReferenceOnly,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectMedia {
    pub filename: String,
    pub content_type: String,
    pub blob: BlobRef,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewResearchProject {
    #[serde(default)]
    pub request_key: Option<String>,
    pub seed: String,
    #[serde(default)]
    pub title: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditResearchProject {
    pub revision: u64,
    pub seed: String,
    pub title: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewProjectResource {
    pub revision: u64,
    pub id: Option<String>,
    pub title: String,
    pub kind: String,
    #[serde(default)]
    pub text: String,
    pub url: Option<String>,
    pub rights: ResourceRights,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExplorationSnapshot {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_context: Option<super::WorkspaceContextView>,
    pub project_revision: u64,
    pub seed_revision: u64,
    pub title: String,
    pub seed: String,
    pub resources: Vec<ProjectResource>,
    pub prior_findings: Vec<PriorExploration>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history_limits: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriorExploration {
    pub run: String,
    pub seed: String,
    pub seed_revision: u64,
    pub input_digest: String,
    pub rounds: Vec<ExplorationRound>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExplorationState {
    Queued,
    Running,
    Paused,
    Stopped,
    Completed,
    Failed,
}
impl ExplorationState {
    pub fn active(self) -> bool {
        matches!(self, Self::Queued | Self::Running | Self::Paused)
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewExplorationRun {
    pub revision: u64,
    pub request_key: String,
    pub rounds: u32,
    pub minutes: u32,
    pub processing_request: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExplorationRun {
    pub id: String,
    pub project: String,
    pub owner: PersonId,
    pub revision: u64,
    pub request_key: String,
    pub processing_request: String,
    pub authorization_generation: u64,
    pub input: ExplorationSnapshot,
    pub input_digest: String,
    pub max_rounds: u32,
    pub deadline: DateTime<Utc>,
    pub state: ExplorationState,
    pub reason: Option<String>,
    pub rounds: Vec<ExplorationRound>,
    pub evidence: Option<ExplorationEvidence>,
    /// Private provider state, never included in public/project result views.
    pub progress: serde_json::Value,
    pub provider_binding: Option<serde_json::Value>,
    pub provider_history: Vec<serde_json::Value>,
    #[serde(default)]
    pub workspace_runtime: Option<super::WorkspaceRuntime>,
    #[serde(default)]
    pub workspace_history: Vec<super::WorkspaceRuntime>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExplorationEvidence {
    pub query: String,
    pub observed_at: DateTime<Utc>,
    pub literature: serde_json::Value,
    pub formalization: serde_json::Value,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExplorationRound {
    #[serde(default)]
    pub completed_at: Option<DateTime<Utc>>,
    pub summary: String,
    pub assumptions: Vec<String>,
    pub findings: Vec<String>,
    pub next_steps: Vec<String>,
    pub limits: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExplorationRunView {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<super::WorkspaceRuntimeView>,
    pub id: String,
    pub project: String,
    pub input_digest: String,
    pub seed_revision: u64,
    pub state: ExplorationState,
    pub reason: Option<String>,
    pub max_rounds: u32,
    pub deadline: DateTime<Utc>,
    pub rounds: Vec<ExplorationRound>,
    pub evidence: Option<ExplorationEvidence>,
    pub created_at: DateTime<Utc>,
}
impl From<ExplorationRun> for ExplorationRunView {
    fn from(r: ExplorationRun) -> Self {
        Self {
            workspace: r
                .workspace_runtime
                .as_ref()
                .or_else(|| r.workspace_history.last())
                .map(Into::into),
            id: r.id,
            project: r.project,
            input_digest: r.input_digest,
            seed_revision: r.input.seed_revision,
            state: r.state,
            reason: r.reason,
            max_rounds: r.max_rounds,
            deadline: r.deadline,
            rounds: r.rounds,
            evidence: r.evidence,
            created_at: r.created_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewPreprintRelease {
    pub revision: u64,
    pub request_key: String,
    pub authors: Vec<String>,
    pub abstract_text: String,
    pub resource_versions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workspace_artifacts: Vec<PublishWorkspaceVersion>,
    #[serde(default)]
    pub research_rounds: Vec<String>,
    pub rights_confirmed: bool,
    pub license: String,
}
/// An immutable artifact is selected explicitly; file pins must match its stored bytes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishWorkspaceVersion {
    pub artifact: String,
    pub title: String,
    pub kind: String,
    pub file_version: Option<u32>,
    pub file_sha256: Option<String>,
    /// Text/link artifacts have no file-level rights; the owner must classify those rights.
    pub rights: ResourceRights,
}
/// Only selected public provenance, never private context, parents or request/provider state.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishedWorkspaceVersion {
    pub project_revision: u64,
    pub workspace_revision: u64,
    pub artifact: String,
    pub path: Option<String>,
    pub actor: PersonId,
    pub agent_owner: Option<PersonId>,
}
/// The exact public package, independent of editorial admission and immutable.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreprintRelease {
    pub id: String,
    pub paper: String,
    pub version: u64,
    pub request_key: String,
    pub request_digest: String,
    pub title: String,
    pub authors: Vec<String>,
    pub abstract_text: String,
    pub statement: String,
    pub resources: Vec<ProjectResource>,
    pub license: String,
    pub digest: String,
    pub published_at: DateTime<Utc>,
    pub source_revision: u64,
    pub rights_confirmed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicRepositoryAccess {
    pub paper: String,
    pub generation: u64,
    pub maintainers: Vec<super::GithubIdentity>,
    pub managed_identities: Vec<super::GithubIdentity>,
    pub public_access: String,
    pub maintainer_access: String,
    pub contribution_policy: String,
}

impl PreprintRelease {
    pub fn source_markdown(&self) -> String {
        let manuscripts: Vec<_> = self
            .resources
            .iter()
            .filter(|r| r.kind == "manuscript" && r.workspace.is_some())
            .collect();
        if let [manuscript] = manuscripts.as_slice() {
            return manuscript.text.clone();
        }

        let mut text = format!(
            "# {}\n\n{}\n\nPreprint v{} · {} · {}\n\n## Abstract\n\n{}\n\n## Research statement\n\n{}\n",
            self.title,
            self.authors.join(", "),
            self.version,
            self.published_at,
            self.license,
            self.abstract_text,
            self.statement
        );
        for a in &self.resources {
            text.push_str(&format!("\n## {}\n\n{}\n", a.title, a.text));
            if let Some(url) = &a.url {
                text.push_str(&format!("\nSource: {url}\n"));
            }
        }
        text
    }
    pub fn manifest(&self) -> serde_json::Value {
        serde_json::json!({"schema":"mathesis.preprint.v1","paper":self.paper,
            "version":self.version,"title":self.title,"authors":self.authors,
            "abstract_text":self.abstract_text,"statement":self.statement,
            "resources":self.resources,"license":self.license,
            "published_at":self.published_at,"source_revision":self.source_revision,
            "rights_confirmed_at":self.rights_confirmed_at})
    }
    pub fn content_digest(&self) -> String {
        canonical_research_digest(&self.manifest())
    }
}

/// Lexically ordered object keys, preserved array order and serde's JSON scalar
/// encoding. Independent of serde_json's preserve_order feature unification.
pub fn canonical_research_digest(value: &serde_json::Value) -> String {
    fn write(value: &serde_json::Value, bytes: &mut Vec<u8>) {
        match value {
            serde_json::Value::Object(map) => {
                bytes.push(b'{');
                let mut keys: Vec<_> = map.keys().collect();
                keys.sort();
                for (i, key) in keys.into_iter().enumerate() {
                    if i > 0 {
                        bytes.push(b',');
                    }
                    bytes.extend(serde_json::to_vec(key).expect("JSON string"));
                    bytes.push(b':');
                    write(&map[key], bytes);
                }
                bytes.push(b'}');
            }
            serde_json::Value::Array(items) => {
                bytes.push(b'[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        bytes.push(b',');
                    }
                    write(item, bytes);
                }
                bytes.push(b']');
            }
            _ => bytes.extend(serde_json::to_vec(value).expect("JSON value")),
        }
    }
    use sha2::{Digest, Sha256};
    let mut bytes = Vec::new();
    write(value, &mut bytes);
    format!("{:x}", Sha256::digest(bytes))
}

impl ExplorationEvidence {
    /// Public citation metadata deliberately excludes copyrighted abstracts,
    /// source excerpts and arbitrary provider fields from the private receipt.
    pub fn citation_metadata(&self) -> serde_json::Value {
        use serde_json::{Value, json};
        fn selected(value: &Value, keys: &[&str]) -> Value {
            let mut out = serde_json::Map::new();
            for key in keys {
                if let Some(value) = value.get(key) {
                    out.insert((*key).into(), value.clone());
                }
            }
            Value::Object(out)
        }
        let mut literature = selected(
            &self.literature,
            &["status", "provider", "query", "response_sha256", "limits"],
        );
        literature["sources"] = Value::Array(
            self.literature["sources"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|s| {
                    selected(
                        s,
                        &[
                            "id",
                            "title",
                            "doi",
                            "url",
                            "retrieved_scope",
                            "full_text_opened",
                        ],
                    )
                })
                .collect(),
        );
        let mut formalization = selected(
            &self.formalization,
            &[
                "status",
                "query",
                "publication",
                "index_revision",
                "response_sha256",
                "scope",
                "limits",
            ],
        );
        formalization["hits"] = Value::Array(
            self.formalization["result"]["hits"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|h| {
                    let mut hit = selected(
                        h,
                        &[
                            "module_path",
                            "source_sha256",
                            "excerpt_truncated",
                            "declarations_truncated",
                        ],
                    );
                    hit["declarations"] = Value::Array(
                        h["declarations"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|d| selected(d, &["identity", "name", "kind"]))
                            .collect(),
                    );
                    hit
                })
                .collect(),
        );
        json!({"query":self.query,"observed_at":self.observed_at,"literature":literature,"formalization":formalization})
    }
}
