//! Private, explicitly shared research materials. Membership never grants review access.
use crate::ids::PersonId;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResearchRole {
    Viewer,
    Contributor,
    Editor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResearchMember {
    pub person: PersonId,
    pub role: ResearchRole,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResearchSettings {
    pub repository: Option<String>,
    #[serde(default)]
    pub members: Vec<ResearchMember>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResearchResourceKind {
    Literature,
    Note,
    Formalization,
    Media,
    Data,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResearchResourceInput {
    /// A client-generated stable id makes exact retries idempotent.
    pub id: String,
    pub kind: ResearchResourceKind,
    pub title: String,
    pub body: String,
    pub url: Option<String>,
    /// Zero creates a resource; later writes must name its latest revision.
    pub expected_revision: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResearchResource {
    pub id: String,
    pub kind: ResearchResourceKind,
    pub title: String,
    pub body: String,
    pub url: Option<String>,
    pub revision: u32,
    pub creator: PersonId,
    pub updated_by: PersonId,
    pub version: u32,
    pub claims_revision: u64,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResearchWorkspace {
    #[serde(default)]
    pub settings: ResearchSettings,
    /// Append-only resource versions preserve attribution and source binding.
    #[serde(default)]
    pub resources: Vec<ResearchResource>,
}
