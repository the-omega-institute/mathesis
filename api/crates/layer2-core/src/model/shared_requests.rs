//! Read-only projection of the canonical community work queue.
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use super::PaperProofTarget;

pub const REQUEST_REPOSITORY: &str = "the-omega-institute/trureturing-requests";
use super::shared_proof_origin::{shared_proof_name, shared_proof_url};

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
    /// The protected shared-request target remains identifiable after proof
    /// intake closes. Each source has its own admitted correspondence review;
    /// the explicit alias joins the current canonical scope and exact pinned target.
    pub fn matches_paper_alias(&self, paper: &PaperProofTarget) -> bool {
        let Some(alias) = &paper.request_alias else {
            return false;
        };
        let binding = self.admitted_target.clone().or_else(|| {
            self.contribution_target
                .as_ref()
                .and_then(|target| target.current_binding(&self.source_digest))
        });
        let Some(binding) = binding else {
            return false;
        };
        alias.request == self.number
            && alias.request_source_digest == self.source_digest
            && alias.request_source_digest == binding.request_source_digest
            && alias.target_digest == binding.target_digest
            && paper.target_sha256.as_deref() == Some(alias.target_digest.as_str())
            && binding.matches_target_environment(&paper.environment)
    }

    /// The importer retains only independently validated fixed-target proofs at
    /// this immutable source path. Library completion remains a separate event.
    pub fn has_submitted_proof(&self) -> bool {
        self.contribution_target.is_none()
            && self.lean_source.as_deref().is_some_and(|source| {
                shared_proof_url(source).is_some_and(|(_, path)| path.starts_with("blob/"))
            })
    }

    /// Explicit export references identify the checked paper proof. Where the
    /// shared registry supplies an exact target binding, the export must also
    /// match that binding. An independent paper may have no request alias.
    pub fn matches_paper_export(&self, paper: &PaperProofTarget) -> bool {
        if paper.request_alias.is_some() {
            return self.matches_paper_alias(paper);
        }
        let binding = self.admitted_target.clone().or_else(|| {
            self.contribution_target
                .as_ref()
                .and_then(|target| target.current_binding(&self.source_digest))
        });
        binding.as_ref().is_none_or(|binding| {
            binding.request_source_digest == self.source_digest
                && paper.target_sha256.as_deref() == Some(binding.target_digest.as_str())
                && binding.source_url.split('#').next() == Some(paper.source_url.as_str())
        })
    }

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

/// Source-bound identity from the existing protected contribution registry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequestTargetBinding {
    pub request_source_digest: String,
    pub target_digest: String,
    pub source_url: String,
    /// Existing verifier Environment::label(), retained after proof intake closes.
    /// Historical snapshots without this pin remain readable but cannot alias.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toolchain: Option<String>,
}

impl RequestTargetBinding {
    fn matches_target_environment(&self, environment: &serde_json::Value) -> bool {
        let Some(toolchain) = &self.toolchain else {
            return false;
        };
        let (Some(lean), Some(mathlib)) = (
            environment["lean_toolchain"].as_str(),
            environment["mathlib_revision"].as_str(),
        ) else {
            return false;
        };
        // Only the existing default Mathlib Environment is joined here. A
        // prepared proof-helper profile needs its own precise meaning check.
        environment.as_object().is_some_and(|fields| {
            fields.keys().all(|key| {
                ["lean_toolchain", "mathlib_revision", "libraries"].contains(&key.as_str())
            })
        }) && environment
            .get("libraries")
            .is_none_or(|libraries| libraries.as_array().is_some_and(Vec::is_empty))
            && *toolchain == format!("{lean}, Mathlib {mathlib}")
    }
}

impl PreparedRequestTarget {
    pub fn current_binding(&self, source_digest: &str) -> Option<RequestTargetBinding> {
        (self.request_source_digest.as_deref() == Some(source_digest)).then(|| {
            RequestTargetBinding {
                request_source_digest: source_digest.into(),
                target_digest: self.target_digest.clone(),
                source_url: self.source_url.clone(),
                toolchain: Some(self.toolchain.clone()),
            }
        })
    }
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

/// An explicit paper proof export reference in an admitted library PR.
/// Competitive attribution needs the matching validated paper receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaperExportReference {
    pub repository: String,
    pub pull_request: u64,
    pub revision: String,
    pub receipt_sha256: String,
}

impl PaperExportReference {
    pub fn valid(&self) -> bool {
        let segment = |value: &str| {
            !matches!(value, "" | "." | "..")
                && value.len() <= 100
                && value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        };
        let hex = |value: &str, len: usize| {
            value.len() == len && value.bytes().all(|b| b.is_ascii_hexdigit())
        };
        self.repository
            .split_once('/')
            .is_some_and(|(owner, repo)| segment(owner) && segment(repo))
            && !shared_proof_name(&self.repository)
            && self.pull_request > 0
            && hex(&self.revision, 40)
            && hex(&self.receipt_sha256, 64)
    }

    pub fn matches(&self, proof: &super::PaperTargetProof) -> bool {
        self.valid()
            && proof.original_receipt["identity"]["repository"] == self.repository
            && proof.original_receipt["identity"]["pull_request"] == self.pull_request
            && proof.original_receipt["identity"]["head"] == self.revision
            && proof.pull_url
                == format!(
                    "https://github.com/{}/pull/{}",
                    self.repository, self.pull_request
                )
            && proof.receipt_url
                == format!(
                    "https://github.com/{}/releases/tag/paper-proof-pr-{}-{}",
                    self.repository, self.pull_request, self.revision
                )
            && proof.receipt_sha256 == self.receipt_sha256
    }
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
    /// Explicit reviewed provenance, resolved against the original catalog proof.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paper_export: Option<PaperExportReference>,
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
    pub admitted_target: Option<RequestTargetBinding>,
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub paper_targets: Vec<RankedPaperTarget>,
}

#[derive(Debug, Serialize)]
pub struct RankedPaperTarget {
    pub identity: String,
    pub title: String,
}

fn contributor_identity(contributor: &RequestContributor) -> String {
    contributor
        .id
        .map(|id| format!("github:{id}"))
        .unwrap_or_else(|| format!("login:{}", contributor.login.to_lowercase()))
}

#[derive(Default)]
struct RankedTargets {
    requests: BTreeSet<u64>,
    paper: BTreeMap<String, String>,
}

impl RankedTargets {
    fn len(&self) -> usize {
        self.requests.len() + self.paper.len()
    }
}

impl SharedRequestsSnapshot {
    pub fn leaderboard(&self, month: bool) -> Vec<SharedRequestRank> {
        self.contribution_leaderboard(&[], month, self.observed_at)
    }

    pub fn contribution_leaderboard(
        &self,
        paper_targets: &[PaperProofTarget],
        month: bool,
        observed_at: Option<DateTime<Utc>>,
    ) -> Vec<SharedRequestRank> {
        use chrono::Datelike;
        let in_period = |at: DateTime<Utc>| {
            !month
                || observed_at.is_some_and(|current| {
                    (current.year(), current.month()) == (at.year(), at.month())
                })
        };
        let mut rows = BTreeMap::<String, (RequestContributor, RankedTargets)>::new();
        let mut credited_urls = BTreeSet::new();
        let mut credited_requests = BTreeSet::new();
        // A port of an already validated submitted proof earns no new point,
        // including while the canonical issue is still open. Reserve before
        // period and ranking filters, just as for canonical completions below.
        for request in &self.requests {
            if request.has_submitted_proof() {
                credited_requests.insert(request.number);
            }
        }
        let mut paper_targets: Vec<_> = paper_targets.iter().collect();
        paper_targets.sort_by(|a, b| {
            a.proofs
                .first()
                .map(|proof| proof.checked_at)
                .cmp(&b.proofs.first().map(|proof| proof.checked_at))
                .then_with(|| a.identity.cmp(&b.identity))
        });
        // Reserve canonical completions independently of ranking or period.
        // Preserve legacy per-contributor/request credit and original records.
        let mut used_paper_proofs = BTreeSet::new();
        let mut completions: Vec<_> = self
            .requests
            .iter()
            .flat_map(|request| request.completions.iter().map(move |done| (request, done)))
            .collect();
        completions.sort_by(|(a, x), (b, y)| {
            x.merged_at
                .cmp(&y.merged_at)
                .then_with(|| a.number.cmp(&b.number))
                .then_with(|| x.url.cmp(&y.url))
        });
        for (request, completed) in completions {
            let first_request = credited_requests.insert(request.number);
            // A canonical merge and its original contribution are reserved even
            // when the contributor is excluded or outside the selected month.
            credited_urls.insert(completed.url.as_str());
            if let Some(origin) = &completed.proof_origin {
                credited_urls.insert(origin.url.as_str());
            }

            let (contributor, checked_at, ranked) = if let Some(export) = &completed.paper_export {
                // An export cannot replace an earlier canonical winner (or a
                // submitted original), even when that winner earns no ranking
                // point. Non-export legacy completions retain their semantics.
                if !first_request {
                    continue;
                }
                let Some((paper, proof)) = paper_targets
                    .iter()
                    .filter(|paper| request.matches_paper_export(paper))
                    .filter_map(|paper| paper.proofs.first().map(|proof| (*paper, proof)))
                    .find(|(_, proof)| {
                        export.matches(proof) && proof.checked_at <= completed.merged_at
                    })
                else {
                    // The original receipt is unavailable or did not win.
                    continue;
                };
                if !used_paper_proofs.insert(proof.pull_url.as_str()) {
                    continue;
                }
                credited_urls.insert(proof.pull_url.as_str());
                (
                    &proof.contributor,
                    proof.checked_at,
                    proof.ranked
                        && (paper.request_alias.is_none()
                            || !proof
                                .contributor
                                .login
                                .eq_ignore_ascii_case(&request.requested_by)),
                )
            } else {
                (
                    &completed.contributor,
                    completed.merged_at,
                    completed.ranked,
                )
            };
            if !ranked || !in_period(checked_at) {
                continue;
            }
            rows.entry(contributor_identity(contributor))
                .or_insert_with(|| (contributor.clone(), RankedTargets::default()))
                .1
                .requests
                .insert(request.number);
        }
        for target in paper_targets {
            let Some(proof) = target.proofs.first() else {
                continue;
            };
            let alias_request = match &target.request_alias {
                Some(alias) => {
                    let Some(request) = self.requests.iter().find(|request| {
                        request.number == alias.request && request.matches_paper_alias(target)
                    }) else {
                        continue;
                    };
                    if !credited_requests.insert(request.number) {
                        continue;
                    }
                    Some(request)
                }
                None => None,
            };
            if !credited_urls.insert(proof.pull_url.as_str()) {
                continue;
            }
            if !proof.ranked
                || !in_period(proof.checked_at)
                || alias_request.is_some_and(|request| {
                    proof
                        .contributor
                        .login
                        .eq_ignore_ascii_case(&request.requested_by)
                })
            {
                continue;
            }
            let targets = &mut rows
                .entry(contributor_identity(&proof.contributor))
                .or_insert_with(|| (proof.contributor.clone(), RankedTargets::default()))
                .1;
            if let Some(request) = alias_request {
                targets.requests.insert(request.number);
            } else {
                targets
                    .paper
                    .insert(target.identity.clone(), target.reading.title.clone());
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
            .map(|(i, (contributor, targets))| SharedRequestRank {
                rank: i + 1,
                contributor,
                completed: targets.len(),
                requests: targets.requests.into_iter().collect(),
                paper_targets: targets
                    .paper
                    .into_iter()
                    .map(|(identity, title)| RankedPaperTarget { identity, title })
                    .collect(),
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
