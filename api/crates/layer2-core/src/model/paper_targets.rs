//! Public presentation of paper-owned targets and their original CI evidence.
use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::RequestContributor;
use crate::ids::PersonId;

/// Operator-verified identity data. Neither contributor PRs nor manuscript
/// bibliography can establish a Mathesis person or agent ownership binding.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaperCreditIdentities {
    #[serde(default)]
    pub contributors: BTreeMap<u64, String>,
    #[serde(default)]
    pub collected_authors: Vec<CollectedPaperCreditAuthors>,
}

/// A complete operator-verified authorship scope for one immutable collected
/// edition. This is private ranking input, separate from published metadata.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollectedPaperCreditAuthors {
    pub work: String,
    pub version: u32,
    pub source_sha256: String,
    pub people: BTreeSet<PersonId>,
}

impl PaperCreditIdentities {
    pub fn valid(&self) -> bool {
        let mut editions = BTreeSet::new();
        self.contributors
            .iter()
            .all(|(id, entrant)| *id > 0 && !entrant.is_empty() && entrant.trim() == entrant)
            && self.collected_authors.iter().all(|scope| {
                !scope.work.is_empty()
                    && scope.version > 0
                    && scope.source_sha256.len() == 64
                    && scope.source_sha256.bytes().all(|b| b.is_ascii_hexdigit())
                    && !scope.people.is_empty()
                    && scope
                        .people
                        .iter()
                        .all(|person| !person.as_str().is_empty())
                    && editions.insert((&scope.work, scope.version, &scope.source_sha256))
            })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaperTargetsSnapshot {
    pub revision: u64,
    pub observed_at: Option<DateTime<Utc>>,
    pub targets: Vec<PaperProofTarget>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperTargetKind {
    WrittenResult,
    OpenQuestion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperTargetState {
    Preparing,
    Ready,
    Verified,
    Disproved,
    SourceConflict,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaperTargetReading {
    pub title: String,
    pub statement: String,
    pub value: String,
}

/// Explicit identity migration from one already admitted shared-request target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaperRequestAlias {
    pub request: u64,
    pub request_source_digest: String,
    pub target_digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaperProofTarget {
    pub identity: String,
    pub id: String,
    pub work: String,
    pub version: u32,
    pub paper_title: String,
    pub authors: Vec<String>,
    pub source_authors: Vec<String>,
    pub prior_credit: String,
    pub primary: bool,
    pub kind: PaperTargetKind,
    pub state: PaperTargetState,
    pub reading: PaperTargetReading,
    pub translations: BTreeMap<String, PaperTargetReading>,
    pub source_url: String,
    pub source_location: String,
    pub source_sha256: String,
    pub source_blob_sha256: String,
    pub repository_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository_location: Option<super::PaperRepositoryLocation>,
    pub registry_revision: String,
    pub registry_sha256: String,
    pub harness_revision: String,
    pub environment: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_alias: Option<PaperRequestAlias>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admission: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elaboration: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub solution_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contribution_url: Option<String>,
    pub proofs: Vec<PaperTargetProof>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperProofOutcome {
    Proved,
    Disproved,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperProofEligibility {
    #[default]
    Unknown,
    Excluded,
    Eligible,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaperTargetProof {
    pub contributor: RequestContributor,
    pub pull_url: String,
    pub proof_url: String,
    pub receipt_url: String,
    pub receipt_sha256: String,
    pub run_url: String,
    pub checked_at: DateTime<Utc>,
    pub outcome: PaperProofOutcome,
    #[serde(default)]
    pub ranked: bool,
    #[serde(default)]
    pub ranking_eligibility: PaperProofEligibility,
    pub original_receipt: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github_user: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_registry_revision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_harness_revision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_environment: Option<serde_json::Value>,
    pub original_plan_sha256: String,
    pub original_record_sha256: String,
    pub original_kernel_sha256: String,
    pub execution: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub library_url: Option<String>,
}
