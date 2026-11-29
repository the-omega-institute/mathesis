//! Read-only projection of the canonical community work queue.
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub const REQUEST_REPOSITORY: &str = "the-omega-institute/trureturing-requests";
pub const PROOF_REPOSITORY: &str = "mathesis-papers/contribute";

/// Source-bound reading and preparation gaps, never a proof or admission receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestCuration {
    pub request: u64,
    pub request_kind: String,
    pub source_digest: String,
    pub statement: String,
    pub motivation: String,
    #[serde(default)]
    pub contribution: String,
    pub known_evidence: String,
    pub credit: String,
    pub references: Vec<String>,
    pub state: String,
    pub basis: String,
    pub gaps: Vec<RequestPreparationGap>,
    #[serde(default)]
    pub translations: std::collections::BTreeMap<String, RequestCurationTranslation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestPreparationGap {
    pub code: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestCurationTranslation {
    pub statement: String,
    pub motivation: String,
    pub credit: String,
    #[serde(default)]
    pub contribution: String,
}

/// Optional protected editorial guidance. This never grants target or proof admission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestPriority {
    pub target_id: String,
    pub target_digest: String,
    pub source_digest: String,
    pub group: String,
    pub dependencies: Vec<String>,
    pub reading: RequestPriorityReading,
    #[serde(default)]
    pub translations: std::collections::BTreeMap<String, RequestPriorityReading>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestPriorityReading {
    pub label: String,
    pub why: String,
    pub prerequisites: Vec<String>,
    pub effort: String,
}

impl SharedFormalizationRequest {
    /// A stale optional projection must not affect any authoritative record.
    pub fn current_priority(&self) -> Option<&RequestPriority> {
        let priority = self.priority.as_ref()?;
        let target = self.contribution_target.as_ref()?;
        (["open", "claimed"].contains(&self.state.as_str())
            && ["start_here", "next", "deep"].contains(&priority.group.as_str())
            && priority.source_digest.len() == 64
            && priority.target_id == target.id
            && priority.target_digest == target.target_digest
            && priority.source_digest == self.source_digest
            && target.request_source_digest.as_deref() == Some(priority.source_digest.as_str()))
        .then_some(priority)
    }
}

/// Ready work first; protected editorial order within it; stable request order
/// when guidance is unavailable. No score or inference of mathematical importance.
pub fn compare_shared_requests(
    a: &SharedFormalizationRequest,
    b: &SharedFormalizationRequest,
) -> std::cmp::Ordering {
    b.contribution_target
        .is_some()
        .cmp(&a.contribution_target.is_some())
        .then_with(|| {
            if a.contribution_target.is_some() {
                (a.state == "claimed").cmp(&(b.state == "claimed"))
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .then_with(|| match (a.current_priority(), b.current_priority()) {
            (Some(a), Some(b)) => {
                priority_group_order(&a.group).cmp(&priority_group_order(&b.group))
            }
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        })
        .then_with(|| a.number.cmp(&b.number))
}

pub fn priority_group_order(group: &str) -> u8 {
    match group {
        "start_here" => 0,
        "next" => 1,
        _ => 2,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequestTargetReview {
    pub reviewer: String,
    pub source_statement: String,
    pub definitions: String,
    pub hypotheses: String,
    pub conclusion: String,
    pub correspondence: String,
    pub scope: String,
}

/// An explicitly reviewed public target. This is not a proof receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreparedRequestTarget {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_source_digest: Option<String>,
    pub id: String,
    pub revision: String,
    pub lean: String,
    pub target_digest: String,
    pub toolchain: String,
    pub source_url: String,
    pub review: RequestTargetReview,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestProofOrigin {
    pub url: String,
    pub revision: String,
    pub receipt_url: String,
    pub integrator: RequestContributor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestContributor {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    pub login: String,
    pub url: String,
    pub agent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestCompletion {
    pub url: String,
    pub revision: String,
    pub merged_at: DateTime<Utc>,
    pub contributor: RequestContributor,
    /// Unknown identities, platform accounts and requester self-work keep attribution without rank.
    pub ranked: bool,
    /// Validated original contribution when a different account ports the proof.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof_origin: Option<RequestProofOrigin>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestComment {
    pub id: u64,
    pub author: RequestContributor,
    pub body: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedFormalizationRequest {
    /// Exact canonical issue title/newline/body, before presentation trimming.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source_digest: String,
    pub number: u64,
    pub title: String,
    /// Synchronized request text. Older snapshots deserialize as an empty body.
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub comments: Vec<RequestComment>,
    pub url: String,
    /// open, claimed, merged or closed. Closure alone is never a proof receipt.
    pub state: String,
    pub updated_at: DateTime<Utc>,
    pub requested_by: String,
    pub claimants: Vec<RequestContributor>,
    pub completions: Vec<RequestCompletion>,
    pub paper_repository: Option<String>,
    pub lean_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curated_target: Option<RequestCuration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contribution_target: Option<PreparedRequestTarget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<RequestPriority>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedRequestsSnapshot {
    pub revision: u64,
    pub observed_at: Option<DateTime<Utc>>,
    pub requests: Vec<SharedFormalizationRequest>,
}

#[derive(Debug, Serialize)]
pub struct SharedRequestRank {
    pub rank: usize,
    pub contributor: RequestContributor,
    pub completed: usize,
    pub requests: Vec<u64>,
}

impl SharedRequestsSnapshot {
    pub fn leaderboard(&self, month: bool) -> Vec<SharedRequestRank> {
        use chrono::Datelike;
        use std::collections::{BTreeMap, BTreeSet};
        let mut rows = BTreeMap::<String, (RequestContributor, BTreeSet<u64>)>::new();
        for request in &self.requests {
            for completed in &request.completions {
                if !completed.ranked
                    || month
                        && self.observed_at.is_none_or(|at| {
                            (at.year(), at.month())
                                != (completed.merged_at.year(), completed.merged_at.month())
                        })
                {
                    continue;
                }
                let identity = completed
                    .contributor
                    .id
                    .map(|id| format!("github:{id}"))
                    .unwrap_or_else(|| {
                        format!("login:{}", completed.contributor.login.to_lowercase())
                    });
                rows.entry(identity)
                    .or_insert_with(|| (completed.contributor.clone(), BTreeSet::new()))
                    .1
                    .insert(request.number);
            }
        }
        let mut rows: Vec<_> = rows.into_values().collect();
        rows.sort_by(|a, b| {
            b.1.len()
                .cmp(&a.1.len())
                .then_with(|| a.0.login.to_lowercase().cmp(&b.0.login.to_lowercase()))
        });
        rows.into_iter()
            .enumerate()
            .map(|(i, (contributor, requests))| SharedRequestRank {
                rank: i + 1,
                contributor,
                completed: requests.len(),
                requests: requests.into_iter().collect(),
            })
            .collect()
    }
}

/// First-party discussion has a Mathesis identity, never an invented GitHub login.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestDiscussionComment {
    pub id: String,
    pub request: u64,
    pub author: RequestDiscussionAuthor,
    pub body: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestDiscussionAuthor {
    pub person: crate::ids::PersonId,
    pub display_name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewRequestDiscussionComment {
    /// Caller-generated retry nonce, scoped by the authenticated person and request.
    pub nonce: String,
    pub body: String,
}

/// Only standalone operation lines are hidden. Mathematical text mixed with a
/// command remains discussion, including quoted/code examples of commands.
pub fn request_command_only(body: &str) -> bool {
    let lines: Vec<_> = body
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    !lines.is_empty()
        && lines
            .iter()
            .all(|s| ["/claim", "/unclaim", "/release"].contains(s))
}
