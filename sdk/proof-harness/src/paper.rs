//! Paper-owned targets and their independent proof evidence.
use crate::{
    Identity, Result, Tree,
    kernel::{KernelCheck, Replay},
};
use mathesis_verifier::{Checker, Environment, Receipt, Request, Verdict, digest};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

// The trusted checker build selects the same kernels for every paper entry point.
const REPLAY: Replay = if cfg!(feature = "enable_nanoda") {
    Replay::LeanAndNanoda
} else if cfg!(feature = "enable_lean_replay") {
    Replay::Lean
} else {
    Replay::Compile
};

pub mod base_image;
pub mod fork;
pub mod install;
pub(crate) mod policy;
pub use policy::Outcome;
pub mod source_review;
pub mod upstream;
// One Core-owned wire validator, shared without coupling the independent SDK
// to the API workspace or introducing a second implementation of its policy.
#[path = "../../../api/crates/layer2-core/src/model/paper_origin.rs"]
pub mod origin;

pub const REGISTRY: &str = "lean/targets.json";
pub const REGISTRY_SCHEMA: &str = "mathesis.paper-targets.v1";
pub const SCHEMA: &str = "mathesis.paper-contribution.v1";
pub const RECORD_SCHEMA: &str = "mathesis.paper-accepted-proof.v1";
pub const PROOF_PREFIX: &str = "lean/proofs/";
pub(crate) const NOTE_PATH: &str = "paper/note.tex";
const NOTE_CAP: usize = 256 * 1024;
pub const PROOF_WORKFLOW: &str = ".github/workflows/paper-proof.yml";
pub const PUBLISH_WORKFLOW: &str = ".github/workflows/paper-publish.yml";
const ENVIRONMENT_DIR: &str = "lean/environment";
const SOURCE_CAP: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Registry {
    pub schema: String,
    pub repository: String,
    pub branch: String,
    pub harness_revision: String,
    pub auto_merge: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_solution_updates: bool,
    pub environment: Environment,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary: Option<String>,
    pub targets: BTreeMap<String, Target>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    WrittenResult,
    OpenQuestion,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Preparing,
    Ready,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub revision: String,
    pub path: String,
    pub sha256: String,
    pub locator: String,
    pub authors: Vec<String>,
    pub prior_credit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Reading {
    pub title: String,
    pub statement: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub source_sha256: String,
    pub target_digest: String,
    pub preparer: String,
    pub reviewer: String,
    pub correspondence: crate::FaithfulnessReview,
    pub domains: String,
    pub boundary_cases: String,
    pub nonvacuity: String,
    pub dependencies: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<source_review::Evidence>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RequestAlias {
    pub request: u64,
    pub request_source_digest: String,
    pub target_digest: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub kind: Kind,
    pub state: State,
    pub source: Source,
    pub target_digest: String,
    pub reading: BTreeMap<String, Reading>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_alias: Option<RequestAlias>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub schema: String,
    pub identity: Identity,
    pub branch: String,
    pub auto_merge: bool,
    pub maintenance: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository_continuity: Option<origin::PaperRepositoryContinuity>,
    pub shards: Vec<Shard>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpstreamMode {
    Disabled,
    Trureturing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shard {
    pub id: String,
    pub title: String,
    pub target: Target,
    pub environment: Environment,
    pub environment_files: BTreeMap<String, String>,
    pub input_digest: String,
    /// Absent only from archived plans created before per-proof selection existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_mode: Option<UpstreamMode>,
    /// The immutable upstream selection used by this proof and its fork precheck.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<upstream::Selection>,
    pub verification: Request,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContributionReceipt {
    pub schema: String,
    pub identity: Identity,
    pub target: String,
    pub kind: Kind,
    pub source: Source,
    pub input_digest: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_revision: Option<String>,
    pub receipt: Receipt,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comparison: Option<KernelCheck>,
    #[serde(skip)]
    pub failure_log: Option<Vec<u8>>,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Proved => "proved",
            Self::Disproved => "disproved",
            Self::SourceConflict => "source-conflict",
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcceptedProof {
    pub schema: String,
    pub contribution: ContributionReceipt,
    pub outcome: Outcome,
    pub execution: Execution,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Execution {
    pub run_id: u64,
    pub run_attempt: u64,
    pub run_url: String,
    pub workflow_id: u64,
    pub artifact_digest: String,
}

pub fn repository_name(name: &str) -> bool {
    name.split_once('/').is_some_and(|(owner, repo)| {
        crate::github_login(owner)
            && !owner.ends_with("[bot]")
            && !repo.is_empty()
            && repo.len() <= 100
            && !matches!(repo, "." | "..")
            && repo
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    })
}

pub(crate) fn branch_name(name: &str) -> bool {
    name.len() <= 100
        && !name.contains("..")
        && name.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with(['.', '-'])
                && !part.ends_with('.')
                && !part.ends_with(".lock")
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}

fn source_path(path: &str) -> bool {
    !path.starts_with("lean/")
        && !path.starts_with(".github/")
        && path.len() <= 512
        && path.split('/').all(|p| {
            !matches!(p, "" | "." | "..") && !p.chars().any(|c| c.is_control() || c == '\\')
        })
}

fn json<T: serde::de::DeserializeOwned>(source: &str) -> Result<T> {
    serde_json::from_str(source).map_err(|error| error.to_string())
}

impl Registry {
    fn execution_policy(&self) -> policy::BasePolicy<'_> {
        policy::BasePolicy {
            checker: &self.harness_revision,
            auto_merge: self.auto_merge,
            allow_updates: self.allow_solution_updates,
        }
    }

    /// Validate wire metadata. Owner admission also checks the original Git blobs and Lean.
    pub fn validate(&self) -> Result<()> {
        if self.schema != REGISTRY_SCHEMA
            || !repository_name(&self.repository)
            || !branch_name(&self.branch)
            || !crate::sha(&self.harness_revision)
            || self.targets.len() > 2000
            || self
                .primary
                .as_ref()
                .is_some_and(|id| !self.targets.contains_key(id))
        {
            return Err("invalid paper target registry".into());
        }
        install::profile_for(&self.environment)?;
        let mut names = BTreeSet::new();
        let mut aliases = BTreeSet::new();
        for (id, target) in &self.targets {
            if !crate::component(id) || !names.insert(id.to_ascii_lowercase()) {
                return Err("invalid or colliding paper target ID".into());
            }
            if target
                .request_alias
                .as_ref()
                .is_some_and(|alias| !aliases.insert(alias.request))
            {
                return Err("duplicate canonical request alias in paper registry".into());
            }
            target
                .validate()
                .map_err(|error| format!("{id}: {error}"))?;
        }
        Ok(())
    }
}

impl Target {
    /// Presentation and audit annotations do not change a checked proposition.
    pub fn same_statement(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.source == other.source
            && self.target_digest == other.target_digest
            && self.request_alias == other.request_alias
    }

    fn validate(&self) -> Result<()> {
        let source = &self.source;
        if !crate::sha(&source.revision)
            || !source_path(&source.path)
            || !policy::hex_digest(source.sha256.as_bytes())
            || !policy::hex_digest(self.target_digest.as_bytes())
            || !crate::reviewed_text(&source.locator)
            || !crate::reviewed_text(&source.prior_credit)
            || source.authors.is_empty()
            || source.authors.len() > 128
            || !source.authors.iter().all(|name| crate::reviewed_text(name))
            || self.reading.len() != 2
            || ["en", "zh"].iter().any(|locale| {
                self.reading.get(*locale).is_none_or(|r| {
                    [&r.title, &r.statement, &r.value]
                        .iter()
                        .any(|s| !crate::reviewed_text(s))
                })
            })
        {
            return Err(
                "incomplete source, statement identity or bilingual mathematical reading".into(),
            );
        }
        if self.request_alias.as_ref().is_some_and(|alias| {
            alias.request == 0
                || !policy::hex_digest(alias.request_source_digest.as_bytes())
                || alias.target_digest != self.target_digest
        }) {
            return Err("invalid exact shared request alias".into());
        }
        if self.state == State::Ready && self.review.is_none() {
            return Err("ready targets require an independent correspondence review".into());
        }
        if let Some(r) = &self.review {
            let c = &r.correspondence;
            if r.target_digest != self.target_digest
                || r.source_sha256 != source.sha256
                || !crate::reviewed_text(&r.preparer)
                || !crate::reviewed_text(&r.reviewer)
                || r.preparer.eq_ignore_ascii_case(&r.reviewer)
                || c.reviewer != r.reviewer
                || [
                    &r.domains,
                    &r.boundary_cases,
                    &r.nonvacuity,
                    &r.dependencies,
                    &c.source_statement,
                    &c.definitions,
                    &c.hypotheses,
                    &c.conclusion,
                    &c.correspondence,
                    &c.scope,
                ]
                .iter()
                .any(|s| !crate::reviewed_text(s))
            {
                return Err("stale or incomplete independent source correspondence review".into());
            }
        }
        Ok(())
    }

    fn check_lean(&self, source: &str) -> Result<()> {
        if digest(source) != self.target_digest {
            return Err("Lean target differs from its recorded digest".into());
        }
        let named_answer = crate::NamedAnswer::from_target(source)
            .map_err(|error| format!("invalid fixed Mathlib target: {error}"))?;
        if named_answer.is_some() && self.kind != Kind::OpenQuestion {
            return Err("named answers require an open-question target".into());
        }
        Ok(())
    }
}

fn read_registry(tree: &Tree<'_>) -> Result<Registry> {
    let registry: Registry = json(&tree.source(REGISTRY, 32 * 1024 * 1024)?)?;
    registry.validate()?;
    Ok(registry)
}

fn target_path(id: &str) -> String {
    format!("lean/targets/{id}/Target.lean")
}

fn check_source(repo: &Path, revision: &str, source: &Source) -> Result<()> {
    crate::git(
        repo,
        &["merge-base", "--is-ancestor", &source.revision, revision],
        1024,
    )
    .map_err(|_| "recorded paper source commit is unavailable or outside the checked history")?;
    let reference = format!("{}:{}", source.revision, source.path);
    // Resolve a single exact Git entry instead of re-reading the whole source tree.
    let entry = crate::git(
        repo,
        &[
            "ls-tree",
            "-z",
            &source.revision,
            "--",
            &format!(":(literal){}", source.path),
        ],
        4096,
    )?;
    let entry = std::str::from_utf8(&entry).map_err(|_| "invalid paper source entry")?;
    if !entry.starts_with("100644 blob ") || !entry.ends_with(&format!("\t{}\0", source.path)) {
        return Err("paper source must be an exact regular, non-executable Git blob".into());
    }
    let bytes = crate::git(repo, &["cat-file", "blob", &reference], SOURCE_CAP)?;
    let source_text = std::str::from_utf8(&bytes).map_err(|_| "UTF-8 paper source is required")?;
    if digest(source_text) != source.sha256 {
        return Err("paper source bytes differ from the recorded digest".into());
    }
    Ok(())
}

pub fn plan(repo: &Path, event: &Value, harness: &str) -> Result<Plan> {
    plan_with_precheck(repo, event, harness, None)
}

pub fn plan_with_precheck(
    repo: &Path,
    event: &Value,
    harness: &str,
    prechecked: Option<&str>,
) -> Result<Plan> {
    plan_with_resolver(repo, event, harness, prechecked, upstream::resolve)
}

type ResolveUpstream = fn(&str, Option<&str>, &[String]) -> Result<upstream::Selection>;

#[derive(Clone, Copy)]
enum Planning<'a> {
    Ordinary,
    Historical,
    RegisteredRecovery { proof_workflow_digest: &'a str },
}

fn plan_with_resolver(
    repo: &Path,
    event: &Value,
    harness: &str,
    prechecked: Option<&str>,
    resolve: ResolveUpstream,
) -> Result<Plan> {
    let mut plan = plan_inner(repo, event, harness, Planning::Ordinary)?;
    if let [shard] = plan.shards.as_mut_slice() {
        select_upstream(shard, prechecked, resolve)?;
        plan.shards[0].input_digest = input_digest(&plan, &plan.shards[0]);
    }
    Ok(plan)
}

/// Reconstruct an original v1 receipt input, including pre-artifact-admission
/// registries. This grants no new readiness or proof acceptance.
pub fn historical_plan(repo: &Path, event: &Value, harness: &str) -> Result<Plan> {
    let plan = plan_inner(repo, event, harness, Planning::Historical)?;
    if let [shard] = plan.shards.as_slice()
        && upstream_request(&shard.verification)?.is_some()
    {
        return Err(
            "provide the original plan to replay a proof with a run-specific upstream revision"
                .into(),
        );
    }
    Ok(plan)
}

/// Reconstruct the historical Git input using the exact archived library selection.
pub fn replay_plan(repo: &Path, event: &Value, harness: &str, original: &Plan) -> Result<Plan> {
    replay_plan_inner(repo, event, harness, original, Planning::Historical)
}

fn replay_plan_inner(
    repo: &Path,
    event: &Value,
    harness: &str,
    original: &Plan,
    planning: Planning<'_>,
) -> Result<Plan> {
    let mut plan = plan_inner(repo, event, harness, planning)?;
    if let ([candidate], [saved]) = (plan.shards.as_mut_slice(), original.shards.as_slice()) {
        let profile = proof_foundation(
            &candidate.verification,
            &saved.environment,
            saved.upstream_mode,
            saved.upstream.as_ref(),
        )?;
        candidate.upstream_mode = saved.upstream_mode;
        candidate.upstream = saved.upstream.clone();
        candidate.environment = profile.environment;
        candidate.environment_files = file_digests(&profile.files);
        plan.shards[0].input_digest = input_digest(&plan, &plan.shards[0]);
    }
    if serde_json::to_value(&plan).map_err(|e| e.to_string())?
        != serde_json::to_value(original).map_err(|e| e.to_string())?
    {
        return Err("archived plan does not match the historical proof input".into());
    }
    Ok(plan)
}

pub(crate) fn replay_recovery_plan(
    repo: &Path,
    event: &Value,
    checker: &str,
    workflow_digest: &str,
    merge: &str,
    original: &Plan,
) -> Result<()> {
    let planning = Planning::RegisteredRecovery {
        proof_workflow_digest: workflow_digest,
    };
    let plan = replay_plan_inner(repo, event, checker, original, planning)?;
    let [shard] = plan.shards.as_slice() else {
        return Err("registered recovery requires one original proof shard".into());
    };
    let base = Tree::read(repo, &plan.identity.base)?;
    let head = Tree::read(repo, &plan.identity.head)?;
    let landed = Tree::read(repo, merge)?;
    let base_registry = read_registry(&base)?;
    let landed_registry = read_registry(&landed)?;
    let prefix = format!("{PROOF_PREFIX}{}/", shard.id);
    if crate::changed_paths(&head, &landed)
        .iter()
        .any(|path| path.starts_with(&prefix))
    {
        return Err("landed proof project differs from the verified head".into());
    }
    let (proposal, audit) = source_review::paths(&shard.id);
    let protected = [
        target_path(&shard.id),
        proposal,
        audit,
        PROOF_WORKFLOW.into(),
        PUBLISH_WORKFLOW.into(),
    ];
    if landed_registry.repository != base_registry.repository
        || landed_registry.branch != base_registry.branch
        || !policy::compatible_base(
            base_registry.execution_policy(),
            landed_registry.execution_policy(),
            landed_registry.targets.get(&shard.id) == Some(&shard.target),
            base.entries.get(origin::PAPER_CONTINUITY_PATH)
                == landed.entries.get(origin::PAPER_CONTINUITY_PATH),
            base_registry.environment == landed_registry.environment,
        )
        || protected
            .iter()
            .any(|path| base.entries.get(path) != landed.entries.get(path))
        || foundation_files(&base, &base_registry.environment)?
            != foundation_files(&landed, &landed_registry.environment)?
    {
        return Err("landed protected inputs differ from the verified proof inputs".into());
    }
    check_source(repo, merge, &shard.target.source)
}

fn read_continuity(tree: &Tree<'_>) -> Result<Option<origin::PaperRepositoryContinuity>> {
    if !tree.entries.contains_key(origin::PAPER_CONTINUITY_PATH) {
        return Ok(None);
    }
    let record: origin::PaperRepositoryContinuity =
        json(&tree.source(origin::PAPER_CONTINUITY_PATH, 16 * 1024)?)?;
    record.validate()?;
    Ok(Some(record))
}

fn check_continuity_anchor(
    repo: &Path,
    revision: &str,
    registry: &Registry,
    record: &origin::PaperRepositoryContinuity,
) -> Result<()> {
    if record.origin_repository != registry.repository {
        return Err("continuity cannot reassign the immutable paper origin".into());
    }
    crate::git(
        repo,
        &[
            "merge-base",
            "--is-ancestor",
            &record.anchor_revision,
            revision,
        ],
        1024,
    )?;
    let anchor = Tree::read(repo, &record.anchor_revision)?;
    if digest(&anchor.source(REGISTRY, 32 * 1024 * 1024)?) != record.anchor_registry_sha256
        || read_registry(&anchor)?.repository != record.origin_repository
        || anchor.entries.contains_key(origin::PAPER_CONTINUITY_PATH)
    {
        return Err("continuity anchor differs from the original registry and history".into());
    }
    Ok(())
}

fn plan_inner(repo: &Path, event: &Value, harness: &str, planning: Planning<'_>) -> Result<Plan> {
    let identity = crate::event_identity(event, harness);
    let base = Tree::read(repo, &identity.base)?;
    let registry = read_registry(&base)?;
    let continuity = read_continuity(&base)?;
    if let Some(record) = &continuity {
        check_continuity_anchor(repo, &identity.base, &registry, record)?;
        if !record.contains(&identity.repository)
            || event["repository"]["id"].as_u64() != Some(record.repository_id)
            || event["pull_request"]["base"]["repo"]["id"].as_u64() != Some(record.repository_id)
        {
            return Err("paper event does not identify the admitted GitHub repository".into());
        }
    }
    if !valid_identity(&identity)
        || continuity.is_none() && identity.repository != registry.repository
        || registry.harness_revision != harness
        || event["pull_request"]["base"]["ref"] != registry.branch
        || event["repository"]["full_name"] != identity.repository
        || event["repository"]["default_branch"] != registry.branch
    {
        return Err(
            "paper PR must target the registered repository, default branch and checker".into(),
        );
    }
    let head = Tree::read(repo, &identity.head)?;
    let ancestor = crate::merge_base(repo, &identity.base, &identity.head)?;
    let original = Tree::read(repo, &ancestor)?;
    let changed = crate::changed_paths(&original, &head);
    let route = policy::contribution(
        changed.len(),
        changed.iter().any(|path| {
            path.starts_with(PROOF_PREFIX)
                || path.as_str() == NOTE_PATH
                || registry.allow_solution_updates
                    && registry.targets.len() == 1
                    && path
                        .split('/')
                        .next()
                        .is_some_and(|root| root.eq_ignore_ascii_case("paper"))
        }),
        ancestor == identity.base,
    );
    match route {
        policy::Contribution::Empty => return Err("empty contribution".into()),
        policy::Contribution::StaleMaintenance => {
            return Err(
                "update the maintenance branch to the trusted base before checking it".into(),
            );
        }
        _ => {}
    }
    let mut plan = Plan {
        schema: SCHEMA.into(),
        identity,
        branch: registry.branch.clone(),
        auto_merge: registry.auto_merge,
        maintenance: true,
        repository_continuity: continuity.clone(),
        shards: vec![],
    };
    if matches!(route, policy::Contribution::Maintenance) {
        let proposed = read_registry(&head)?;
        if proposed.repository != registry.repository || proposed.branch != registry.branch {
            return Err("paper origin cannot be reassigned in a maintenance PR".into());
        }
        let next_continuity = read_continuity(&head)?;
        if continuity.is_some() {
            if base.entries.get(origin::PAPER_CONTINUITY_PATH)
                != head.entries.get(origin::PAPER_CONTINUITY_PATH)
            {
                return Err("the admitted finite continuity record is immutable".into());
            }
        } else if let Some(record) = &next_continuity {
            // Enrol before the rename, through a separate owner maintenance PR.
            // A copied foreign registry cannot bootstrap its own compatibility.
            if changed.len() != 1
                || changed[0].as_str() != origin::PAPER_CONTINUITY_PATH
                || record.origin_repository != plan.identity.repository
                || record.anchor_revision != plan.identity.base
                || record.anchor_registry_sha256
                    != digest(&base.source(REGISTRY, 32 * 1024 * 1024)?)
                || record.owner_pull_request != plan.identity.pull_request
                || event["repository"]["id"].as_u64() != Some(record.repository_id)
                || event["pull_request"]["base"]["repo"]["id"].as_u64()
                    != Some(record.repository_id)
            {
                return Err("continuity enrollment requires the exact original provider repository and a separate owner PR".into());
            }
        }
        for (id, target) in &registry.targets {
            let proposed_target = proposed.targets.get(id);
            if !policy::keeps_statement(
                base.entries
                    .contains_key(&format!("{PROOF_PREFIX}{id}/Solution.lean")),
                proposed_target.is_some(),
                proposed_target.is_some_and(|next| target.same_statement(next)),
            ) {
                return Err(
                    "a preserved proof keeps its original target and source binding".into(),
                );
            }
            if let Some(next) = proposed.targets.get(id)
                && next.state == State::Ready
                && (next.source != target.source || next.target_digest != target.target_digest)
                && next.review.as_ref().map(|r| &r.correspondence)
                    == target.review.as_ref().map(|r| &r.correspondence)
            {
                return Err("a revised ready target needs a fresh correspondence review".into());
            }
        }
        return Ok(plan);
    }
    let mut shard = submission_shard(
        &base,
        &plan.identity.base,
        &original,
        &head,
        ancestor == plan.identity.base,
        registry,
        planning,
    )?;
    plan.maintenance = false;
    shard.input_digest = input_digest(&plan, &shard);
    plan.shards.push(shard);
    Ok(plan)
}

fn submission_shard(
    base: &Tree<'_>,
    base_revision: &str,
    original: &Tree<'_>,
    head: &Tree<'_>,
    based_on_current: bool,
    registry: Registry,
    planning: Planning<'_>,
) -> Result<Shard> {
    let mut changed = crate::changed_paths(original, head);
    let note = changed.iter().any(|path| path.as_str() == NOTE_PATH);
    let id = if note {
        // The protected registry chooses the sole target. Never read a target,
        // dependency or contributor identity from untrusted manuscript bytes.
        let id = registry
            .targets
            .keys()
            .next()
            .ok_or("a note needs one ready target")?;
        let solution = format!("{PROOF_PREFIX}{id}/Solution.lean");
        changed.retain(|path| path.as_str() != NOTE_PATH);
        if !policy::note_allowed(
            registry.targets.len(),
            registry.allow_solution_updates,
            based_on_current,
            !changed.is_empty(),
            base.entries.contains_key(&solution),
        ) {
            return Err("use the current base of one update-enabled target and submit paper/note.tex with the first solution or alone after it lands".into());
        }
        let manuscript = head.source(NOTE_PATH, NOTE_CAP)?;
        if manuscript.trim().is_empty() || manuscript.contains('\0') {
            return Err("paper/note.tex must contain nonblank UTF-8 text".into());
        }
        id.as_str()
    } else {
        changed
            .first()
            .ok_or("no solution changes against the upstream branch")?
            .strip_prefix(PROOF_PREFIX)
            .and_then(|p| p.split_once('/'))
            .map(|(id, _)| id)
            .ok_or("proof submissions may edit only their own solution and helpers")?
    };
    let target = registry
        .targets
        .get(id)
        .filter(|t| t.state == State::Ready)
        .ok_or("this paper target is not ready for contributions")?;
    if note && target.source.path == NOTE_PATH {
        return Err("a note cannot replace the registered mathematical source".into());
    }
    let prefix = format!("{PROOF_PREFIX}{id}/");
    match policy::solution_update(
        base.entries.contains_key(&format!("{prefix}Solution.lean")),
        registry.allow_solution_updates,
        based_on_current,
    ) {
        policy::SolutionUpdate::Preserved => {
            return Err("this paper target already has a preserved solution".into());
        }
        policy::SolutionUpdate::Stale => {
            return Err(
                "update the proof branch to the current protected base before checking it".into(),
            );
        }
        policy::SolutionUpdate::Verify => {}
    }
    let origin_registry = read_registry(original)?;
    let files = foundation_files(base, &registry.environment)?;
    if !policy::compatible_base(
        origin_registry.execution_policy(),
        registry.execution_policy(),
        origin_registry.targets.get(id) == Some(target),
        original.entries.get(origin::PAPER_CONTINUITY_PATH)
            == base.entries.get(origin::PAPER_CONTINUITY_PATH),
        origin_registry.environment == registry.environment,
    ) || foundation_files(original, &origin_registry.environment)? != files
        || [PROOF_WORKFLOW, PUBLISH_WORKFLOW]
            .iter()
            .any(|name| original.entries.get(*name) != base.entries.get(*name))
    {
        return Err(
            "paper target or trusted policy changed; update from the protected base".into(),
        );
    }
    match planning {
        Planning::RegisteredRecovery {
            proof_workflow_digest,
        } => {
            if digest(&base.source(PROOF_WORKFLOW, 128 * 1024)?) != proof_workflow_digest {
                return Err(
                    "original protected workflow differs from the registered digest".into(),
                );
            }
            base.source(PUBLISH_WORKFLOW, 128 * 1024)?;
        }
        _ => install::check_workflows(
            base,
            &registry,
            matches!(planning, Planning::Historical) && !note,
        )?,
    }
    check_source(base.repo, base_revision, &target.source)?;
    let lean = base.source(&target_path(id), 800_000)?;
    target.check_lean(&lean)?;
    let admission = target.review.as_ref().and_then(|r| r.evidence.as_ref());
    if matches!(planning, Planning::RegisteredRecovery { .. }) && admission.is_none() {
        return Err("registered recovery requires an original source-review admission".into());
    }
    if note || matches!(planning, Planning::Ordinary) || admission.is_some() {
        source_review::check(base, &registry, id, target, &lean)?;
    }
    let verification = crate::proof_project(
        head,
        &changed,
        &prefix,
        lean,
        target.target_digest.clone(),
        &registry.environment,
    )?;
    Ok(Shard {
        id: id.into(),
        title: target.reading["en"].title.clone(),
        target: target.clone(),
        environment: registry.environment,
        environment_files: file_digests(&files),
        upstream_mode: None,
        upstream: None,
        input_digest: String::new(),
        verification,
    })
}

/// The directive belongs to the immutable solution bytes. Helpers can contribute imports.
fn upstream_request(request: &Request) -> Result<Option<(&str, Vec<String>)>> {
    const DIRECTIVE: &str = "-- trureturing-ref:";
    let first = request.solution.lines().next().unwrap_or_default();
    let selector = first.trim_start().strip_prefix(DIRECTIVE).map(str::trim);
    if request
        .solution
        .lines()
        .skip(1)
        .any(|line| line.trim_start().starts_with(DIRECTIVE))
        || request.modules.values().any(|s| {
            s.lines()
                .any(|line| line.trim_start().starts_with(DIRECTIVE))
        })
    {
        return Err("put the trureturing-ref directive on the first line of Solution.lean".into());
    }
    let Some(selector) = selector else {
        return Ok(None);
    };
    if selector.is_empty() {
        return Err("trureturing-ref requires a ref".into());
    }
    let mut modules = BTreeSet::new();
    for source in std::iter::once(&request.solution).chain(request.modules.values()) {
        for line in source.lines() {
            let mut words = line.split_whitespace();
            if words.next() == Some("import")
                && let Some(module) = words.next()
                && !matches!(
                    module.split('.').next(),
                    Some("Mathlib" | "Init" | "Std" | "Lean" | "Lake")
                )
                && module != "Target"
                && !request.modules.contains_key(module)
            {
                if words.next().is_some() {
                    return Err("import one upstream module per line".into());
                }
                modules.insert(module.to_owned());
            }
        }
    }
    Ok(Some((selector, modules.into_iter().collect())))
}

fn select_upstream(
    shard: &mut Shard,
    prechecked: Option<&str>,
    resolve: ResolveUpstream,
) -> Result<()> {
    let selected = upstream_request(&shard.verification)?;
    let (mode, selection, profile) = if let Some((selector, modules)) = selected {
        if prechecked.is_some_and(|binding| !crate::sha(binding)) {
            return Err("enabled proof requires its verified fork revision".into());
        }
        let selection = resolve(selector, prechecked, &modules)?;
        let profile = selection.foundation()?;
        (UpstreamMode::Trureturing, Some(selection), profile)
    } else {
        if prechecked.is_some_and(|binding| binding != "disabled") {
            return Err("fork precheck did not verify disabled upstream mode".into());
        }
        (
            UpstreamMode::Disabled,
            None,
            install::profile(install::Profile::Mathlib)?,
        )
    };
    shard.upstream_mode = Some(mode);
    shard.upstream = selection;
    shard.environment = profile.environment;
    shard.environment_files = file_digests(&profile.files);
    Ok(())
}

fn proof_foundation(
    request: &Request,
    environment: &Environment,
    mode: Option<UpstreamMode>,
    selection: Option<&upstream::Selection>,
) -> Result<install::Foundation> {
    let expected = upstream_request(request)?;
    let (selection, modules) = match (mode, selection, expected) {
        (None, None, None) => return install::profile_for(environment),
        (Some(UpstreamMode::Disabled), None, None) if environment.libraries.is_empty() => {
            return install::profile_for(environment);
        }
        (Some(UpstreamMode::Trureturing), Some(selection), Some((_, modules))) => {
            (selection, modules)
        }
        _ => {
            return Err(
                "upstream mode, selected revision and solution directive must agree".into(),
            );
        }
    };
    if modules != selection.modules {
        return Err("the upstream build modules differ from the proof imports".into());
    }
    let foundation = selection.foundation()?;
    if foundation.environment != *environment {
        return Err("proof environment differs from the selected upstream revision".into());
    }
    Ok(foundation)
}

fn valid_identity(identity: &Identity) -> bool {
    repository_name(&identity.repository)
        && identity.pull_request > 0
        && identity.contributor_id > 0
        && crate::github_login(&identity.contributor)
        && [&identity.base, &identity.head, &identity.harness_revision]
            .iter()
            .all(|s| crate::sha(s))
}

fn input_digest(plan: &Plan, shard: &Shard) -> String {
    let original = crate::hash(&(
        SCHEMA,
        &plan.identity,
        &plan.branch,
        plan.auto_merge,
        &shard.id,
        &shard.target,
        &shard.environment,
        &shard.environment_files,
        &shard.verification,
    ));
    let original = match &shard.upstream {
        Some(selection) => crate::hash(&(original, selection)),
        None => original,
    };
    match &plan.repository_continuity {
        Some(record) => crate::hash(&(original, record)),
        None => original,
    }
}

fn proof_shard(plan: &Plan) -> Result<&Shard> {
    let [shard] = plan.shards.as_slice() else {
        return Err("one paper proof shard is required".into());
    };
    if plan.schema != SCHEMA
        || plan.maintenance
        || !valid_identity(&plan.identity)
        || !branch_name(&plan.branch)
        || !crate::component(&shard.id)
        || shard.target.state != State::Ready
        || shard.input_digest != input_digest(plan, shard)
        || shard.verification.target_digest != shard.target.target_digest
        || shard.verification.toolchain != shard.environment.label()
        || shard.verification.required_declaration.is_some()
        || !shard.verification.inspect_constants.is_empty()
    {
        return Err("invalid or mismatched paper proof input".into());
    }
    if let Some(record) = &plan.repository_continuity {
        record.validate()?;
        if !record.contains(&plan.identity.repository) {
            return Err("proof input is outside its admitted repository continuity".into());
        }
    }
    shard.target.validate()?;
    if shard.title != shard.target.reading["en"].title {
        return Err("proof shard title differs from the registered target".into());
    }
    if shard.verification.modules.keys().any(|name| {
        name.split('.')
            .next()
            .is_some_and(|root| root.eq_ignore_ascii_case("Challenge"))
    }) {
        return Err("supporting modules cannot shadow the Comparator challenge".into());
    }
    shard.target.check_lean(&shard.verification.target)?;
    let profile = proof_foundation(
        &shard.verification,
        &shard.environment,
        shard.upstream_mode,
        shard.upstream.as_ref(),
    )?;
    if shard.environment_files != file_digests(&profile.files) {
        return Err("invalid paper proof environment lock identity".into());
    }
    Ok(shard)
}

pub async fn verify(plan: &Plan, checker: &Checker) -> Result<ContributionReceipt> {
    let shard = proof_shard(plan)?;
    check_workspace_files(
        &checker.workspace,
        &shard.environment,
        &shard.environment_files,
    )?;
    let (receipt, comparison, failure_log) =
        crate::verify_project(&shard.verification, &shard.environment, checker, REPLAY).await;
    Ok(ContributionReceipt {
        schema: SCHEMA.into(),
        identity: plan.identity.clone(),
        target: shard.id.clone(),
        kind: shard.target.kind.clone(),
        source: shard.target.source.clone(),
        input_digest: shard.input_digest.clone(),
        upstream_revision: shard.upstream.as_ref().map(|u| u.revision.clone()),
        receipt,
        comparison,
        failure_log,
    })
}

pub fn aggregate(plan: &Plan, result: &ContributionReceipt) -> Result<Outcome> {
    const MISMATCH: &str = "missing, stale or mismatched paper proof receipt";
    let shard = proof_shard(plan)?;
    if result.upstream_revision.as_deref() != shard.upstream.as_ref().map(|u| u.revision.as_str()) {
        return Err("proof receipt differs from the selected upstream revision".into());
    }
    let verdict = mathesis_verifier::preflight_prepared_project(
        &shard.verification.solution,
        &shard.verification.modules,
        &shard.environment.libraries,
    )?;
    if !policy::same_contribution(
        policy::ReceiptOrigin {
            target: &shard.id,
            input_digest: &shard.input_digest,
            identity_digest: &crate::hash(&plan.identity),
        },
        policy::ReceiptOrigin {
            target: &result.target,
            input_digest: &result.input_digest,
            identity_digest: &crate::hash(&result.identity),
        },
        result.schema == SCHEMA,
        result.kind == shard.target.kind,
        result.source == shard.target.source,
    ) {
        return Err(MISMATCH.into());
    }
    let status = crate::proof_receipt_status(
        &shard.verification,
        &shard.environment,
        &result.receipt,
        result.comparison.as_ref(),
        REPLAY,
    );
    if status == policy::CompilerReceipt::Rejected {
        return Err("paper proof verification rejected this submission".into());
    }
    if crate::NamedAnswer::from_target(&shard.verification.target)?.is_some()
        && (verdict != Verdict::Proved || result.receipt.verdict != Verdict::Proved)
    {
        return Err("a named answer requires a proved correctness theorem".into());
    }
    if !policy::confirms_direction(status, result.receipt.verdict == verdict) {
        return Err(MISMATCH.into());
    }
    let imports: BTreeSet<_> = std::iter::once(&shard.verification.solution)
        .chain(shard.verification.modules.values())
        .flat_map(|source| {
            source.lines().filter_map(|line| {
                let mut words = line.split_whitespace();
                (words.next() == Some("import"))
                    .then(|| words.next())
                    .flatten()
            })
        })
        .map(|module| module.split('.').next().unwrap_or_default())
        .collect();
    let direct = shard
        .environment
        .libraries
        .iter()
        .filter(|lib| lib.roots.iter().any(|root| imports.contains(root.as_str())))
        .map(|lib| mathesis_verifier::LibraryPin {
            name: lib.name.clone(),
            revision: lib.revision.clone(),
            url: lib.url.clone(),
        })
        .collect::<Vec<_>>();
    let report = result.receipt.library_use.as_ref();
    let mut expected = direct;
    if let (Some(selection), Some(usage)) = (&shard.upstream, report) {
        if expected.is_empty()
            || usage.declarations.len() > mathesis_verifier::LIBRARY_DECLARATION_CAP
            || usage.declarations.len() as u64 > u64::from(usage.total)
        {
            return Err("unexpected or inconsistent proof library report".into());
        }
        extend_referenced_pins(&mut expected, usage, selection)?;
    }
    fn borrowed(lib: &mathesis_verifier::LibraryPin) -> policy::LibraryPin<'_> {
        policy::LibraryPin {
            name: &lib.name,
            revision: &lib.revision,
            url: &lib.url,
        }
    }
    let expected = expected.iter().map(borrowed).collect::<Vec<_>>();
    let reported = report.map(|usage| usage.libraries.iter().map(borrowed).collect::<Vec<_>>());
    if !policy::library_receipt(&expected, reported.as_deref()) {
        return Err("compiler receipt differs from the selected package revisions".into());
    }
    policy::outcome(
        verdict == Verdict::Proved,
        verdict == Verdict::Disproved,
        result.kind == Kind::OpenQuestion,
    )
    .ok_or_else(|| "the checker did not verify a proof or disproof".into())
}

/// Add an indirect pin only if the checker observed a declaration and the
/// selected manifest supplies that library's immutable identity.
fn extend_referenced_pins(
    expected: &mut Vec<mathesis_verifier::LibraryPin>,
    usage: &mathesis_verifier::LibraryUse,
    selected: &upstream::Selection,
) -> Result<()> {
    for declaration in &usage.declarations {
        let name = &declaration.library;
        if expected.iter().any(|p| &p.name == name) {
            continue;
        }
        let package = selected
            .packages
            .iter()
            .find(|p| &p.name == name && name != "mathlib")
            .ok_or("a referenced declaration belongs to an unlocked package")?;
        expected.push(mathesis_verifier::LibraryPin {
            name: name.clone(),
            revision: package.revision.clone(),
            url: Some(package.url.trim_end_matches(".git").into()),
        });
    }
    expected.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(())
}

fn file_digests(files: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    files
        .iter()
        .map(|(name, source)| (name.clone(), digest(source)))
        .collect()
}

fn foundation_files(
    tree: &Tree<'_>,
    environment: &Environment,
) -> Result<BTreeMap<String, String>> {
    let expected = install::profile_for(environment)?.files;
    for (name, content) in &expected {
        if tree.source(&format!("{ENVIRONMENT_DIR}/{name}"), 1_048_576)? != *content {
            return Err(format!(
                "paper environment {name} differs from the pinned profile"
            ));
        }
    }
    if tree
        .entries
        .keys()
        .filter(|path| path.starts_with(&format!("{ENVIRONMENT_DIR}/")))
        .count()
        != expected.len()
    {
        return Err("unexpected file in the paper environment profile".into());
    }
    Ok(expected)
}

pub(super) fn check_environment_files(
    workspace: &Path,
    environment: &Environment,
    expected: &BTreeMap<String, String>,
) -> Result<()> {
    if &file_digests(&install::profile_for(environment)?.files) != expected {
        return Err("invalid registered paper environment files".into());
    }
    check_workspace_files(workspace, environment, expected)
}

fn check_workspace_files(
    workspace: &Path,
    environment: &Environment,
    expected: &BTreeMap<String, String>,
) -> Result<()> {
    if &Environment::read(workspace)? != environment {
        return Err("prepared paper environment differs from the admitted profile".into());
    }
    for (name, identity) in expected {
        if digest(&fs::read_to_string(workspace.join(name)).map_err(|e| e.to_string())?)
            != *identity
        {
            return Err(format!(
                "prepared {name} differs from the pinned paper profile"
            ));
        }
    }
    Ok(())
}

pub fn foundation(repo: &Path, revision: &str, output: &Path) -> Result<()> {
    let tree = Tree::read(repo, revision)?;
    let registry = read_registry(&tree)?;
    let files = foundation_files(&tree, &registry.environment)?;
    write_foundation(output, files, !registry.environment.libraries.is_empty())
}

/// Render a run-specific proof image exclusively from the validated plan or fork input.
pub fn contribution_foundation(
    repo: &Path,
    revision: &str,
    output: &Path,
    data: &Value,
) -> Result<()> {
    let profile = if data.get("shards").is_some() {
        let plan: Plan = serde_json::from_value(data.clone()).map_err(|e| e.to_string())?;
        if plan.maintenance {
            return foundation(repo, revision, output);
        }
        let shard = proof_shard(&plan)?;
        proof_foundation(
            &shard.verification,
            &shard.environment,
            shard.upstream_mode,
            shard.upstream.as_ref(),
        )?
    } else {
        let input: fork::Input = serde_json::from_value(data.clone()).map_err(|e| e.to_string())?;
        input.foundation()?
    };
    write_foundation(
        output,
        profile.files,
        !profile.environment.libraries.is_empty(),
    )
}

fn write_foundation(
    output: &Path,
    files: BTreeMap<String, String>,
    with_library: bool,
) -> Result<()> {
    let directory = output.join("environment");
    fs::create_dir(output)
        .and_then(|()| fs::create_dir(&directory))
        .map_err(|e| e.to_string())?;
    if REPLAY != Replay::LeanAndNanoda {
        fs::write(output.join("Dockerfile"), base_image::lean_dockerfile())
            .map_err(|e| e.to_string())?;
    }
    for (name, content) in files {
        fs::write(directory.join(name), content).map_err(|e| e.to_string())?;
    }
    if with_library {
        let baseline = output.join("mathlib/environment");
        fs::create_dir_all(&baseline).map_err(|e| e.to_string())?;
        for (name, content) in install::profile(install::Profile::Mathlib)?.files {
            fs::write(baseline.join(name), content).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn targets(repo: &Path, revision: &str, output: &Path) -> Result<()> {
    let tree = Tree::read(repo, revision)?;
    let registry = read_registry(&tree)?;
    let files = file_digests(&foundation_files(&tree, &registry.environment)?);
    let mut sources = BTreeMap::new();
    for (id, target) in &registry.targets {
        check_source(repo, revision, &target.source)?;
        let lean = tree.source(&target_path(id), 800_000)?;
        target.check_lean(&lean)?;
        sources.insert(id, lean);
    }
    fs::create_dir(output).map_err(|e| e.to_string())?;
    for (id, source) in sources {
        fs::write(output.join(format!("{id}.lean")), source).map_err(|e| e.to_string())?;
    }
    for (name, value) in [
        (
            "environment.json",
            serde_json::to_value(&registry.environment),
        ),
        ("environment-files.json", serde_json::to_value(&files)),
    ] {
        fs::write(
            output.join(name),
            serde_json::to_vec_pretty(&value.map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn source_review(repo: &Path, revision: &str, id: &str) -> Result<()> {
    let tree = Tree::read(repo, revision)?;
    let registry = read_registry(&tree)?;
    let target = registry.targets.get(id).ok_or("unknown paper target")?;
    check_source(repo, revision, &target.source)?;
    let lean = tree.source(&target_path(id), 800_000)?;
    target.check_lean(&lean)?;
    source_review::check(&tree, &registry, id, target, &lean)
}

/// Replay the exact target-only record against a registry with the same pinned profile.
pub(crate) fn validate_elaboration(registry: &Registry, record: &Value) -> Result<()> {
    registry.validate()?;
    let profile = install::profile_for(&registry.environment)?;
    let targets: BTreeMap<_, _> = registry
        .targets
        .iter()
        .map(|(id, target)| (id, &target.target_digest))
        .collect();
    if record["schema"] != "mathesis.target-elaboration.v1"
        || record["closed_prop_guard"] != true
        || record["environment"]
            != serde_json::to_value(&registry.environment).map_err(|e| e.to_string())?
        || record["environment_files"]
            != serde_json::to_value(file_digests(&profile.files)).map_err(|e| e.to_string())?
        || record["targets"] != serde_json::to_value(targets).map_err(|e| e.to_string())?
        || record["checked_at"]
            .as_str()
            .is_none_or(|at| chrono::DateTime::parse_from_rfc3339(at).is_err())
    {
        return Err(
            "elaboration record does not bind exact closed propositions and pinned environment"
                .into(),
        );
    }
    Ok(())
}

pub async fn elaborate(directory: &Path, workspace: &Path) -> Result<Value> {
    elaborate_target_directory(directory, workspace, crate::TargetElaboration::Paper).await
}

pub async fn formulas(directory: &Path, workspace: &Path) -> Result<Value> {
    elaborate_target_directory(
        directory,
        workspace,
        crate::TargetElaboration::PaperFormulas,
    )
    .await
}

async fn elaborate_target_directory(
    directory: &Path,
    workspace: &Path,
    mode: crate::TargetElaboration,
) -> Result<Value> {
    let environment =
        json(&fs::read_to_string(directory.join("environment.json")).map_err(|e| e.to_string())?)?;
    let files = json(
        &fs::read_to_string(directory.join("environment-files.json")).map_err(|e| e.to_string())?,
    )?;
    crate::elaborate_project(directory, workspace, environment, files, mode).await
}

pub fn prepare(repo: &Path, id: &str) -> Result<PathBuf> {
    let repo = repo.canonicalize().map_err(|e| e.to_string())?;
    let registry: Registry =
        json(&fs::read_to_string(repo.join(REGISTRY)).map_err(|e| e.to_string())?)?;
    registry.validate()?;
    let target = registry
        .targets
        .get(id)
        .filter(|t| t.state == State::Ready)
        .ok_or("choose a ready target from lean/targets.json")?;
    let lean = fs::read_to_string(repo.join(target_path(id))).map_err(|e| e.to_string())?;
    target.check_lean(&lean)?;
    let environment = repo.join(ENVIRONMENT_DIR);
    check_environment_files(
        &environment,
        &registry.environment,
        &file_digests(&install::profile_for(&registry.environment)?.files),
    )?;
    let workspace = crate::workspace::prepare_project(&repo, Path::new("lean"), id, lean)?;
    install::prepare_guides(&workspace)?;
    Ok(workspace)
}

/// Run actual independent checks using purely synthetic inputs in hosted CI.
pub async fn self_test(workspace: &Path) -> Result<()> {
    mathesis_verifier::workspace_ready(workspace)?;
    let environment = Environment::read(workspace)?;
    let foundation = install::profile_for(&environment)?;
    check_environment_files(workspace, &environment, &file_digests(&foundation.files))?;
    let checker = crate::ci_checker(workspace);
    let target =
        "import Mathlib.Data.Nat.Basic\ndef wishpool_target_prop : Prop := ∀ n : Nat, n + 0 = n\n";
    let mut request = Request {
        required_declaration: None,
        inspect_constants: vec![],
        modules: BTreeMap::new(),
        target: target.into(),
        target_digest: digest(target),
        toolchain: environment.label(),
        solution: "import Target\ntheorem wishpool_solution : wishpool_target_prop := by intro n; exact Nat.add_zero n\n".into(),
    };
    let (receipt, comparison, _) =
        crate::verify_project(&request, &environment, &checker, REPLAY).await;
    if receipt.verdict != Verdict::Proved
        || !crate::proof_receipt_matches(
            &request,
            &environment,
            &receipt,
            comparison.as_ref(),
            REPLAY,
        )
    {
        return Err(format!(
            "paper sandbox rejected its exact proof: {}",
            receipt.reason
        ));
    }
    request.solution = "import Target\ntheorem wishpool_solution : True := by trivial\n".into();
    let (receipt, comparison, _) =
        crate::verify_project(&request, &environment, &checker, REPLAY).await;
    if receipt.verdict != Verdict::Rejected
        || comparison.is_some()
        || !receipt.reason.contains(if REPLAY == Replay::Compile {
            "Check.lean:"
        } else {
            "Comparator did not accept this proof"
        })
    {
        return Err(format!(
            "paper sandbox wrong-statement fixture failed: {}",
            receipt.reason
        ));
    }
    request.modules.insert(
        "WarningDependency".into(),
        "example (unused_dependency_hypothesis : Nat) : True := by trivial\n".repeat(100),
    );
    request.solution = "import Target\nimport WarningDependency\ntheorem wishpool_solution : wishpool_target_prop := by\n  exact missing_fixture_proof\n".into();
    let (receipt, comparison, log) =
        crate::verify_project(&request, &environment, &checker, REPLAY).await;
    let log = String::from_utf8_lossy(log.as_deref().unwrap_or_default());
    let expected_log = if REPLAY == Replay::Compile {
        log == receipt.reason
    } else {
        receipt.reason.contains("exit status: 1")
            && receipt.reason.contains("solution build")
            && receipt.reason.contains("First Lean error:")
            && log
                .find("missing_fixture_proof")
                .is_some_and(|offset| offset > 16_000)
            && log.contains("warning: WarningDependency.lean:")
    };
    if receipt.verdict != Verdict::Rejected
        || comparison.is_some()
        || !expected_log
        || !receipt.reason.contains("Solution.lean:4:")
        || !receipt.reason.contains("missing_fixture_proof")
    {
        return Err(format!(
            "paper sandbox diagnostic fixture failed: {}",
            receipt.reason
        ));
    }
    println!("Paper sandbox retained a source-located Lean error after dependency warnings.");
    request.modules.clear();
    if !environment.libraries.is_empty() {
        let fixture: Value = json(include_str!("../../../infra/verifier/library-proof.json"))?;
        let field = |key: &str| {
            fixture[key]
                .as_str()
                .ok_or("invalid prepared library fixture")
        };
        request.target = field("target")?.into();
        request.target_digest = digest(&request.target);
        let module = field("module")?;
        let direct = field("solution")?;
        let helper = format!(
            "import {module}\ntheorem paper_helper : ∀ y b : ℝ, -y ^ 2 / 2 + b * y = -(y - b) ^ 2 / 2 + b ^ 2 / 2 := {}\n",
            field("declaration")?
        );
        request.modules.insert("FixtureHelper".into(), helper);
        request.solution = direct
            .replace(&format!("import {module}"), "import FixtureHelper")
            .replace(field("declaration")?, "paper_helper");
        let (receipt, comparison, _) =
            crate::verify_project(&request, &environment, &checker, REPLAY).await;
        let library_used = receipt.library_use.as_ref().is_some_and(|evidence| {
            evidence.declarations.iter().any(|declaration| {
                declaration.library == "trureturing"
                    && Some(declaration.name.as_str()) == fixture["declaration"].as_str()
            })
        });
        if receipt.verdict != Verdict::Proved
            || !library_used
            || !crate::proof_receipt_matches(
                &request,
                &environment,
                &receipt,
                comparison.as_ref(),
                REPLAY,
            )
        {
            return Err(format!(
                "prepared library fixture failed in independent checks: {}",
                receipt.reason
            ));
        }
    }
    named_answer_self_test(&checker, &environment, &foundation.files).await?;
    println!("Paper proof sandbox fixtures passed. Fixtures carry no contribution credit.");
    Ok(())
}

async fn named_answer_self_test(
    checker: &Checker,
    environment: &Environment,
    files: &BTreeMap<String, String>,
) -> Result<()> {
    let target = r#"import Mathlib.Data.Nat.Basic
-- mathesis-named-answer-v1: originals
def originals (n : Nat) : Prop := n = 0
def wishpool_answer_type : Type := Nat → Prop
def wishpool_answer_spec : wishpool_answer_type → Prop :=
  fun criterion => ∀ n : Nat, criterion n ↔ originals n
"#;
    let statements = tempfile::tempdir_in(&checker.scratch).map_err(|e| e.to_string())?;
    fs::write(statements.path().join("criterion.lean"), target).map_err(|e| e.to_string())?;
    let elaboration = crate::elaborate_project(
        statements.path(),
        &checker.workspace,
        environment.clone(),
        file_digests(files),
        crate::TargetElaboration::Paper,
    )
    .await?;
    if elaboration["targets"]["criterion"] != digest(target) {
        return Err("named answer elaboration did not bind the exact specification".into());
    }

    let mut request = Request {
        required_declaration: None,
        inspect_constants: vec![],
        modules: BTreeMap::new(),
        target: target.into(),
        target_digest: digest(target),
        toolchain: environment.label(),
        solution: r#"import Target
def wishpool_answer : wishpool_answer_type := fun n => n = 0
theorem wishpool_solution : wishpool_answer_spec wishpool_answer := fun _ => Iff.rfl
"#
        .into(),
    };
    let (receipt, comparison, _) =
        crate::verify_project(&request, environment, checker, REPLAY).await;
    if receipt.verdict != Verdict::Proved
        || !crate::proof_receipt_matches(
            &request,
            environment,
            &receipt,
            comparison.as_ref(),
            REPLAY,
        )
    {
        return Err(format!(
            "paper sandbox rejected a named answer: {}",
            receipt.reason
        ));
    }
    request.solution = request.solution.replace("fun n => n = 0", "originals");
    let (receipt, comparison, _) =
        crate::verify_project(&request, environment, checker, REPLAY).await;
    if receipt.verdict != Verdict::Rejected
        || comparison.is_some()
        || !receipt
            .reason
            .contains("forbidden answer dependency originals")
    {
        return Err(format!(
            "paper sandbox circular answer fixture failed: {}",
            receipt.reason
        ));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;
