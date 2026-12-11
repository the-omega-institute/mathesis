//! A trusted Git-tree adapter for the existing independent Lean verifier.
//! Candidate files are data: no checkout, filters, Lake scripts or candidate CI.
use mathesis_verifier::{Checker, Environment, Receipt, Request, Verdict, digest, solution_digest};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

pub type Result<T> = std::result::Result<T, String>;
const CI_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(6 * 60 * 60);

/// Checker used in the disposable proof CI job.
pub fn ci_checker(workspace: &Path) -> Checker {
    Checker {
        workspace: workspace.to_owned(),
        scratch: std::env::temp_dir(),
        timeout: CI_TIMEOUT,
    }
}

const ANSWER_TYPE_GUARD: &str = r#"
open Lean Meta Elab Command in
run_cmd liftTermElabM do
  let env ← getEnv
  if env.contains `wishpool_target_prop then throwError "freeze one paper target interface"
  let some targetModule := env.getModuleIdx? `Target | throwError "missing Target module"
  unless env.getModuleIdxFor? `wishpool_answer_type == some targetModule &&
      env.getModuleIdxFor? `wishpool_answer_spec == some targetModule do
    throwError "the answer type and correctness predicate must be defined in Target.lean"
  let t ← getConstInfo `wishpool_answer_type
  let p ← getConstInfo `wishpool_answer_spec
  unless t.levelParams.isEmpty && t.type == mkSort (.succ .zero) do
    throwError "wishpool_answer_type must be a closed Type"
  let expected := mkForall .anonymous .default (mkConst `wishpool_answer_type) (mkSort .zero)
  unless p.levelParams.isEmpty && (← isDefEq p.type expected) do
    throwError "wishpool_answer_spec must be a closed predicate on the frozen answer type"
"#;

fn target_guard(form: mathesis_verifier::PaperTargetForm) -> &'static str {
    match form {
        mathesis_verifier::PaperTargetForm::Proposition => TARGET_TYPE_GUARD,
        mathesis_verifier::PaperTargetForm::Answer => ANSWER_TYPE_GUARD,
    }
}

const CAP: usize = 12 * 1024 * 1024;
pub const SCHEMA: &str = "mathesis.proof-contribution.v1";
pub const QUEUE: &str = "the-omega-institute/trureturing-requests";
pub mod kernel;
pub mod maintenance;
pub mod paper;
pub mod preparation;
pub mod priority;
pub mod publisher;
pub mod scaffold;
#[path = "../../../api/crates/layer2-core/src/model/shared_proof_origin.rs"]
mod shared_proof_origin;
pub mod workspace;

// Inspect the actual elaborated declaration: a textual `: Prop` can still
// acquire hidden value or type parameters through section variables.
const TARGET_TYPE_GUARD: &str = r#"
open Lean Elab Command in
run_cmd do
  let info ← getConstInfo (Name.mkSimple "wishpool_target_prop")
  unless info.type == mkSort Level.zero do
    throwError "wishpool_target_prop must be a closed proposition with type Prop; bind all statement variables inside the proposition"
"#;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Registry {
    pub schema: String,
    pub environment: Environment,
    pub targets: BTreeMap<String, Target>,
}

/// Semantic review is a maintainer judgment, distinct from elaboration.
/// Each part must explicitly describe the original mathematics, including
/// absent hypotheses and definitions. The digest binds it to the actual file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct FaithfulnessReview {
    pub reviewer: String,
    pub source_statement: String,
    pub definitions: String,
    pub hypotheses: String,
    pub conclusion: String,
    pub correspondence: String,
    pub scope: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub request: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_source_digest: Option<String>,
    pub title: String,
    pub source_url: String,
    /// preparing, ready or integrated. Only ready targets accept proofs.
    pub state: String,
    pub target_digest: String,
    /// Exact public text, also materialized as targets/<id>/Target.lean.
    pub lean: String,
    pub review: FaithfulnessReview,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    pub repository: String,
    pub pull_request: u64,
    pub contributor: String,
    pub contributor_id: u64,
    pub base: String,
    pub head: String,
    pub harness_revision: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shard {
    pub id: String,
    pub request: u64,
    pub title: String,
    pub source_url: String,
    pub environment: Environment,
    pub environment_files: BTreeMap<String, String>,
    pub input_digest: String,
    pub verification: Request,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub schema: String,
    pub identity: Identity,
    /// Maintenance changes require CODEOWNER review, never a proof receipt.
    pub maintenance: bool,
    pub shards: Vec<Shard>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContributionReceipt {
    pub schema: String,
    pub identity: Identity,
    pub target: String,
    pub request: u64,
    pub input_digest: String,
    pub receipt: Receipt,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comparison: Option<kernel::KernelCheck>,
    #[serde(skip)]
    pub failure_log: Option<Vec<u8>>,
}

fn sha(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn component(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}
fn github_login(s: &str) -> bool {
    let base = s.strip_suffix("[bot]").unwrap_or(s);
    !base.is_empty()
        && s.len() <= 100
        && base.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
fn text(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 30_000 && !s.contains('\0')
}
fn reviewed_text(s: &str) -> bool {
    text(s)
        && !matches!(
            s.trim().to_ascii_lowercase().as_str(),
            "todo"
                | "tbd"
                | "pending"
                | "unknown"
                | "n/a"
                | "..."
                | "…"
                | "not reviewed"
                | "to be determined"
                | "see above"
                | "see paper"
                | "see source"
                | "same as source"
        )
}
fn https(s: &str) -> bool {
    s.starts_with("https://")
        && s.len() <= 2048
        && !s.chars().any(|c| c.is_whitespace() || c.is_control())
}
fn hash<T: Serialize>(value: &T) -> String {
    digest(&serde_json::to_string(value).expect("serializable contribution"))
}

fn git(repo: &Path, args: &[&str], limit: usize) -> Result<Vec<u8>> {
    let mut child = Command::new("git")
        .args(["--no-pager", "-c", "core.fsmonitor=false", "-C"])
        .arg(repo)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut bytes = vec![];
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes);
    if read.is_err() || bytes.len() > limit {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Git input exceeds its bound or could not be read".into());
    }
    if !child.wait().map_err(|e| e.to_string())?.success() {
        return Err("Git object read failed".into());
    }
    Ok(bytes)
}

#[derive(Clone, PartialEq, Eq)]
struct Entry {
    mode: String,
    object: String,
}
struct Tree<'a> {
    repo: &'a Path,
    entries: BTreeMap<String, Entry>,
}
impl<'a> Tree<'a> {
    fn read(repo: &'a Path, revision: &str) -> Result<Self> {
        if !sha(revision) {
            return Err("a full Git revision is required".into());
        }
        let data = git(repo, &["ls-tree", "-r", "-z", revision], CAP)?;
        let mut entries = BTreeMap::new();
        for row in data.split(|b| *b == 0).filter(|row| !row.is_empty()) {
            let row = std::str::from_utf8(row).map_err(|_| "non-UTF-8 Git path")?;
            let (header, path) = row.split_once('\t').ok_or("invalid Git tree")?;
            let parts: Vec<_> = header.split_whitespace().collect();
            if parts.len() != 3 || !sha(parts[2]) || entries.len() >= 50_000 {
                return Err("invalid or oversized Git tree".into());
            }
            entries.insert(
                path.into(),
                Entry {
                    mode: parts[0].into(),
                    object: parts[2].into(),
                },
            );
        }
        Ok(Self { repo, entries })
    }
    fn source(&self, path: &str, cap: usize) -> Result<String> {
        let entry = self
            .entries
            .get(path)
            .ok_or_else(|| format!("missing {path}"))?;
        if entry.mode != "100644" {
            return Err(format!(
                "{path}: only regular non-executable files are accepted"
            ));
        }
        let bytes = git(self.repo, &["cat-file", "blob", &entry.object], cap)?;
        String::from_utf8(bytes).map_err(|_| format!("{path}: UTF-8 source is required"))
    }
    fn registry(&self) -> Result<Registry> {
        let r: Registry = serde_json::from_str(&self.source("targets.json", 32 * 1024 * 1024)?)
            .map_err(|e| format!("invalid target registry: {e}"))?;
        if r.schema != "mathesis.proof-targets.v1" || r.targets.len() > 2000 {
            return Err("unsupported target registry".into());
        }
        Environment::parse(&r.environment.label())?;
        // The initial public harness uses the small Mathlib environment. A new
        // prepared-library profile must be implemented and validated explicitly.
        if !r.environment.libraries.is_empty() {
            return Err("this contribution environment supports Mathlib only".into());
        }
        for (id, target) in &r.targets {
            let review = &target.review;
            if !component(id)
                || target.request == 0
                || !text(&target.title)
                || !https(&target.source_url)
                || !["preparing", "ready", "integrated"].contains(&target.state.as_str())
                || !component(&review.reviewer)
                || [
                    &review.source_statement,
                    &review.definitions,
                    &review.hypotheses,
                    &review.conclusion,
                    &review.correspondence,
                    &review.scope,
                ]
                .iter()
                .any(|s| !text(s) || target.state == "ready" && !reviewed_text(s))
            {
                return Err(format!(
                    "{id}: incomplete target or mathematical correspondence review"
                ));
            }
            let source = self.source(&format!("targets/{id}/Target.lean"), 800_000)?;
            if digest(&source) != target.target_digest || source != target.lean {
                return Err(format!("{id}: target changed after its recorded review"));
            }
            mathesis_verifier::validate_target(&source)?;
        }
        Ok(r)
    }
}

fn event_identity(event: &serde_json::Value, harness_revision: &str) -> Identity {
    let pr = &event["pull_request"];
    Identity {
        repository: pr["base"]["repo"]["full_name"]
            .as_str()
            .unwrap_or_default()
            .into(),
        pull_request: event["number"].as_u64().unwrap_or_default(),
        contributor: pr["user"]["login"].as_str().unwrap_or_default().into(),
        contributor_id: pr["user"]["id"].as_u64().unwrap_or_default(),
        base: pr["base"]["sha"].as_str().unwrap_or_default().into(),
        head: pr["head"]["sha"].as_str().unwrap_or_default().into(),
        harness_revision: harness_revision.into(),
    }
}

pub fn identity(event: &serde_json::Value, harness_revision: &str) -> Result<Identity> {
    let value = event_identity(event, harness_revision);
    if !shared_proof_origin::shared_proof_provider(&event["repository"])
        || !shared_proof_origin::shared_proof_provider(&event["pull_request"]["base"]["repo"])
        || event["repository"]["full_name"] != value.repository
        || event["pull_request"]["base"]["ref"] != "main"
        || value.pull_request == 0
        || !github_login(&value.contributor)
        || value.contributor_id == 0
        || ![&value.base, &value.head, &value.harness_revision]
            .iter()
            .all(|s| sha(s))
    {
        return Err("invalid GitHub pull request identity".into());
    }
    Ok(value)
}

pub fn plan(repo: &Path, identity: Identity) -> Result<Plan> {
    let base = Tree::read(repo, &identity.base)?;
    let head = Tree::read(repo, &identity.head)?;
    let original = Tree::read(repo, &merge_base(repo, &identity.base, &identity.head)?)?;
    let registry = base.registry()?;
    let environment_files = environment_files(&base)?;
    let changed = changed_paths(&original, &head);
    if changed.is_empty() {
        return Err("empty contribution".into());
    }
    let proof_paths: Vec<_> = changed
        .iter()
        .filter(|p| p.starts_with("proofs/"))
        .collect();
    if proof_paths.is_empty() {
        // This is not a proof success. The workflow labels this as maintenance
        // and branch protection requires a maintainer's review.
        let proposed = head.registry()?;
        // Later association reviews are append-only evidence. They do not
        // rewrite an admitted target, original review, Solution or environment.
        let binding_file = mathesis_verifier::source_binding::FILE;
        let binding_evidence = |tree: &Tree<'_>| -> Result<Option<serde_json::Value>> {
            if !tree.entries.contains_key(binding_file) {
                return Ok(None);
            }
            let value = serde_json::from_str(&tree.source(binding_file, 8 * 1024 * 1024)?)
                .map_err(|_| "invalid source binding evidence")?;
            Ok(Some(value))
        };
        let before = binding_evidence(&base)?;
        let after = binding_evidence(&head)?;
        mathesis_verifier::source_binding::validate_extension(
            &serde_json::to_value(&proposed).map_err(|e| e.to_string())?,
            before.as_ref(),
            after.as_ref(),
        )?;
        if head.entries.contains_key(priority::FILE) {
            let value = serde_json::from_str(&head.source(priority::FILE, 4 * 1024 * 1024)?)
                .map_err(|_| "invalid priority sidecar")?;
            priority::validate(
                &serde_json::to_value(&proposed).map_err(|e| e.to_string())?,
                after.as_ref(),
                &value,
            )?;
        }
        for (id, target) in &registry.targets {
            if let Some(next) = proposed.targets.get(id)
                && next.target_digest != target.target_digest
                && next.state == "ready"
                && !base
                    .entries
                    .contains_key(&format!("proofs/{id}/Solution.lean"))
                && next.review.correspondence == target.review.correspondence
            {
                return Err(
                    "a changed ready statement needs a fresh mathematical correspondence review"
                        .into(),
                );
            }
            if base
                .entries
                .contains_key(&format!("proofs/{id}/Solution.lean"))
                && proposed
                    .targets
                    .get(id)
                    .is_none_or(|next| next.target_digest != target.target_digest)
            {
                return Err("an accepted proof keeps its original target; register a new target for a revised statement".into());
            }
        }
        for (id, target) in &proposed.targets {
            if target.state == "ready"
                && registry
                    .targets
                    .get(id)
                    .is_none_or(|old| old.target_digest != target.target_digest)
            {
                preparation_review(&head, id, target)?;
            }
        }
        return Ok(Plan {
            schema: SCHEMA.into(),
            identity,
            maintenance: true,
            shards: vec![],
        });
    }
    if proof_paths.len() != changed.len() {
        return Err(
            "proof submissions cannot change targets, dependencies or checking rules".into(),
        );
    }
    let ids: BTreeSet<_> = changed.iter().filter_map(|p| p.split('/').nth(1)).collect();
    if ids.len() != 1 {
        return Err("one pull request must address exactly one target".into());
    }
    let id = *ids.first().unwrap();
    let target = registry
        .targets
        .get(id)
        .filter(|t| t.state == "ready")
        .ok_or("this target is not ready for proof contributions")?;
    let prefix = format!("proofs/{id}/");
    let solution_path = format!("{prefix}Solution.lean");
    if base.entries.contains_key(&solution_path) {
        return Err("this target already has an accepted proof; follow its shared-library integration instead of replacing the contribution".into());
    }
    let verification = proof_project(
        &head,
        &changed,
        &prefix,
        base.source(&format!("targets/{id}/Target.lean"), 800_000)?,
        target.target_digest.clone(),
        &registry.environment,
    )?;
    let input_digest = hash(&(
        SCHEMA,
        &identity.harness_revision,
        &registry.environment,
        &environment_files,
        target,
        &verification,
    ));
    let shard = Shard {
        id: id.into(),
        request: target.request,
        title: target.title.clone(),
        source_url: target.source_url.clone(),
        environment: registry.environment,
        environment_files,
        input_digest,
        verification,
    };
    Ok(Plan {
        schema: SCHEMA.into(),
        identity,
        maintenance: false,
        shards: vec![shard],
    })
}

fn merge_base(repo: &Path, base: &str, head: &str) -> Result<String> {
    let ancestor = String::from_utf8(git(repo, &["merge-base", base, head], 1024)?)
        .map_err(|_| "invalid merge base")?;
    Ok(ancestor.trim().into())
}

fn changed_paths<'a>(original: &'a Tree<'_>, head: &'a Tree<'_>) -> Vec<&'a String> {
    let paths: BTreeSet<_> = original.entries.keys().chain(head.entries.keys()).collect();
    paths
        .into_iter()
        .filter(|p| original.entries.get(*p) != head.entries.get(*p))
        .collect()
}

fn proof_project(
    head: &Tree<'_>,
    changed: &[&String],
    prefix: &str,
    target: String,
    target_digest: String,
    environment: &Environment,
) -> Result<Request> {
    let solution_path = format!("{prefix}Solution.lean");
    let mut modules = BTreeMap::new();
    // Check the entire target project, not just its changed files. Thus an
    // unchanged malicious helper or a removed Solution cannot escape admission.
    for path in head.entries.keys().filter(|p| p.starts_with(prefix)) {
        if path == &solution_path {
            continue;
        }
        let module = path
            .strip_prefix(&format!("{prefix}Modules/"))
            .and_then(|p| p.strip_suffix(".lean"))
            .ok_or("only Solution.lean and supporting Modules/*.lean may be submitted")?;
        if !module.split('/').all(|p| {
            !p.is_empty()
                && p.len() <= 64
                && p.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        }) {
            return Err("invalid supporting module path".into());
        }
        let name = module.replace('/', ".");
        if modules.len() >= 512
            || modules
                .keys()
                .any(|n: &String| n.eq_ignore_ascii_case(&name))
        {
            return Err("too many or colliding supporting modules".into());
        }
        modules.insert(name, head.source(path, 1_048_576)?);
        if modules.values().map(String::len).sum::<usize>() > 8 * 1_048_576 {
            return Err("supporting source exceeds 8 MiB".into());
        }
    }
    // Reject deletion/rename of an unrelated or forbidden file too.
    for path in changed {
        if *path != &solution_path
            && !(path.starts_with(&format!("{prefix}Modules/")) && path.ends_with(".lean"))
        {
            return Err("proof changes are outside the allowed project".into());
        }
    }
    let solution = head.source(&solution_path, 1_048_576)?;
    if solution.len() + modules.values().map(String::len).sum::<usize>() > 8 * 1_048_576 {
        return Err("proof source exceeds 8 MiB".into());
    }
    Ok(Request {
        required_declaration: None,
        inspect_constants: vec![],
        modules,
        target,
        target_digest,
        toolchain: environment.label(),
        solution,
    })
}

/// Mechanical fencing of a separately authored semantic review. The owner
/// reviews the actual argument in protected maintenance; this is no oracle for
/// mathematical equivalence, nonvacuity, completeness, or proof correctness.
fn preparation_review(tree: &Tree<'_>, id: &str, target: &Target) -> Result<()> {
    let prefix = format!("preparation/{id}");
    let proposal: serde_json::Value =
        serde_json::from_str(&tree.source(&format!("{prefix}/proposal.json"), 512 * 1024)?)
            .map_err(|_| "invalid target proposal")?;
    let audit: serde_json::Value =
        serde_json::from_str(&tree.source(&format!("{prefix}/audit.json"), 512 * 1024)?)
            .map_err(|_| "invalid target audit")?;
    let mut expected = serde_json::to_value(target).map_err(|e| e.to_string())?;
    expected["state"] = "preparing".into();
    if proposal["target"] != expected
        || proposal["target_id"] != id
        || audit["disposition"] != "supported"
    {
        return Err(
            "new ready targets require exact proposal and separate supported source audit".into(),
        );
    }
    let sources = preparation::source_names(&proposal)?;
    let opened = sources
        .into_iter()
        .map(|name| {
            let data = tree.source(&format!("{prefix}/sources/{name}"), 2 * 1024 * 1024)?;
            Ok((name, data))
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    preparation::validate(&proposal, &audit, &opened)?;
    Ok(())
}

pub async fn verify(plan: &Plan, checker: &Checker) -> Result<ContributionReceipt> {
    if plan.schema != SCHEMA || plan.maintenance || plan.shards.len() != 1 {
        return Err("expected exactly one proof shard".into());
    }
    let shard = &plan.shards[0];
    if Environment::read(&checker.workspace)? != shard.environment {
        return Err("prepared environment differs from the admitted target environment".into());
    }
    check_environment_files(&checker.workspace, &shard.environment_files)?;
    let (receipt, comparison, failure_log) =
        verify_project(&shard.verification, &shard.environment, checker).await;
    Ok(ContributionReceipt {
        schema: SCHEMA.into(),
        identity: plan.identity.clone(),
        target: shard.id.clone(),
        request: shard.request,
        input_digest: shard.input_digest.clone(),
        receipt,
        comparison,
        failure_log,
    })
}

async fn verify_project(
    verification: &Request,
    environment: &Environment,
    checker: &Checker,
) -> (Receipt, Option<kernel::KernelCheck>, Option<Vec<u8>>) {
    let start = std::time::Instant::now();
    match kernel::check_project(
        verification,
        environment,
        &checker.workspace,
        &checker.scratch,
        checker.timeout.min(CI_TIMEOUT),
    )
    .await
    {
        Ok((comparison, form)) => (
            checker.verify_form(verification, CI_TIMEOUT, form).await,
            Some(comparison),
            None,
        ),
        Err(failure) => (
            Receipt {
                verdict: Verdict::Rejected,
                reason: failure.reason,
                target_digest: verification.target_digest.clone(),
                solution_digest: solution_digest(&verification.solution, &verification.modules),
                toolchain: environment.label(),
                axioms: vec![],
                checked_at: chrono::Utc::now(),
                duration: start.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
                used_constants: vec![],
                library_use: None,
            },
            None,
            failure.report,
        ),
    }
}

pub fn aggregate(plan: &Plan, receipts: &[ContributionReceipt]) -> Result<()> {
    if plan.schema != SCHEMA
        || plan.maintenance
        || plan.shards.len() != 1
        || receipts.len() != plan.shards.len()
    {
        return Err("a proof needs every expected shard receipt exactly once".into());
    }
    for (shard, result) in plan.shards.iter().zip(receipts) {
        if result.schema != SCHEMA
            || hash(&result.identity) != hash(&plan.identity)
            || result.target != shard.id
            || result.request != shard.request
            || result.input_digest != shard.input_digest
            || !proof_receipt_matches(
                &shard.verification,
                &shard.environment,
                &result.receipt,
                result.comparison.as_ref(),
            )
        {
            return Err("missing, failed, stale or mismatched independent proof receipt".into());
        }
    }
    Ok(())
}

fn proof_receipt_matches(
    request: &Request,
    environment: &Environment,
    receipt: &Receipt,
    comparison: Option<&kernel::KernelCheck>,
) -> bool {
    use paper::policy::{ProofInputs, compiler_receipt};
    compiler_receipt(
        ProofInputs {
            target: &request.target_digest,
            solution: &solution_digest(&request.solution, &request.modules),
            toolchain: &environment.label(),
        },
        ProofInputs {
            target: &receipt.target_digest,
            solution: &receipt.solution_digest,
            toolchain: &receipt.toolchain,
        },
        matches!(receipt.verdict, Verdict::Proved | Verdict::Disproved),
        receipt
            .axioms
            .iter()
            .all(|a| mathesis_verifier::STANDARD_AXIOMS.contains(&a.as_str())),
        comparison.is_some_and(|check| check.matches_project(request, environment)),
    )
}

pub fn request_backlink(plan: &Plan, body: &str) -> Result<()> {
    if plan.maintenance {
        return Ok(());
    }
    let number = plan.shards.first().ok_or("missing proof target")?.request;
    let reference = format!("https://github.com/{QUEUE}/issues/{number}");
    if !body.match_indices(&reference).any(|(at, _)| {
        !body[at + reference.len()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit())
    }) {
        return Err(format!(
            "include the exact shared request in the PR body: {reference}"
        ));
    }
    Ok(())
}

/// Sources for maintenance elaboration, never proof receipts or open-target admission.
pub type TargetSources = (
    Environment,
    BTreeMap<String, String>,
    BTreeMap<String, String>,
);
pub fn targets(repo: &Path, revision: &str) -> Result<TargetSources> {
    let tree = Tree::read(repo, revision)?;
    let registry = tree.registry()?;
    let sources = registry
        .targets
        .keys()
        .map(|id| {
            Ok((
                id.clone(),
                tree.source(&format!("targets/{id}/Target.lean"), 800_000)?,
            ))
        })
        .collect::<Result<_>>()?;
    Ok((registry.environment, environment_files(&tree)?, sources))
}

const ENVIRONMENT_FILES: [&str; 3] = ["lean-toolchain", "lakefile.toml", "lake-manifest.json"];
fn environment_files(tree: &Tree<'_>) -> Result<BTreeMap<String, String>> {
    ENVIRONMENT_FILES
        .iter()
        .map(|name| {
            Ok((
                (*name).into(),
                digest(&tree.source(&format!("environment/{name}"), 1_048_576)?),
            ))
        })
        .collect()
}
fn check_environment_files(workspace: &Path, expected: &BTreeMap<String, String>) -> Result<()> {
    if expected.len() != ENVIRONMENT_FILES.len() {
        return Err("missing dependency lock identity".into());
    }
    for name in ENVIRONMENT_FILES {
        let source = std::fs::read_to_string(workspace.join(name)).map_err(|e| e.to_string())?;
        if expected.get(name) != Some(&digest(&source)) {
            return Err(format!(
                "prepared {name} differs from the admitted environment"
            ));
        }
    }
    Ok(())
}

/// Elaborate maintained statements in the prepared environment. This produces
/// no proof receipt, no admission judgment and no leaderboard points.
pub async fn elaborate(directory: &Path, workspace: &Path) -> Result<serde_json::Value> {
    let environment: Environment = serde_json::from_slice(
        &std::fs::read(directory.join("environment.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let files: BTreeMap<String, String> = serde_json::from_slice(
        &std::fs::read(directory.join("environment-files.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    elaborate_project(
        directory,
        workspace,
        environment,
        files,
        TargetElaboration::Shared,
    )
    .await
}

#[derive(Clone, Copy)]
enum TargetElaboration {
    Shared,
    Paper,
    PaperFormulas,
}

async fn elaborate_project(
    directory: &Path,
    workspace: &Path,
    environment: Environment,
    files: BTreeMap<String, String>,
    mode: TargetElaboration,
) -> Result<serde_json::Value> {
    if Environment::read(workspace)? != environment {
        return Err("target elaboration environment mismatch".into());
    }
    if matches!(
        mode,
        TargetElaboration::Paper | TargetElaboration::PaperFormulas
    ) {
        paper::check_environment_files(workspace, &environment, &files)?;
    } else {
        check_environment_files(workspace, &files)?;
    }
    let home = std::env::var_os("HOME").ok_or("missing Lean installation")?;
    let bin = std::path::PathBuf::from(&home)
        .join(".elan/toolchains")
        .join(
            environment
                .lean_toolchain
                .replace('/', "--")
                .replace(':', "---"),
        )
        .join("bin");
    let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut import_paths = vec![scratch.path().to_path_buf()];
    for package in std::fs::read_dir(workspace.join(".lake/packages")).map_err(|e| e.to_string())? {
        let path = package
            .map_err(|e| e.to_string())?
            .path()
            .join(".lake/build/lib/lean");
        if path.is_dir() {
            import_paths.push(path);
        }
    }
    let lean_path = std::env::join_paths(import_paths).map_err(|e| e.to_string())?;
    let guard_file = scratch.path().join("CheckTarget.lean");
    let mut all_propositions = true;
    let formula_file = scratch.path().join("Formula.lean");
    let formula_output = scratch.path().join("formula.txt");
    if matches!(mode, TargetElaboration::PaperFormulas) {
        std::fs::write(&formula_file, include_str!("Formula.lean")).map_err(|e| e.to_string())?;
    }
    let mut formulas = BTreeMap::new();
    let mut count = 0;
    let mut target_digests = BTreeMap::new();
    for entry in std::fs::read_dir(directory).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.extension().is_none_or(|s| s != "lean") {
            continue;
        }
        if !entry.file_type().map_err(|e| e.to_string())?.is_file() || count >= 2000 {
            return Err("invalid target package".into());
        }
        let source = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let form = if matches!(mode, TargetElaboration::Shared) {
            mathesis_verifier::validate_target(&source)?;
            mathesis_verifier::PaperTargetForm::Proposition
        } else {
            mathesis_verifier::validate_paper_target(&source)?
        };
        let is_answer = form == mathesis_verifier::PaperTargetForm::Answer;
        all_propositions &= !is_answer;
        std::fs::write(
            &guard_file,
            format!("import Lean\nimport Target\n{}", target_guard(form)),
        )
        .map_err(|e| e.to_string())?;
        let target_id = path
            .file_stem()
            .ok_or("invalid target name")?
            .to_string_lossy()
            .into_owned();
        let target_sha256 = digest(&source);
        let target_file = scratch.path().join("Target.lean");
        std::fs::write(&target_file, &source).map_err(|e| e.to_string())?;
        let mut inputs = vec![&target_file, &guard_file];
        if matches!(mode, TargetElaboration::PaperFormulas) {
            if is_answer {
                // The formula view renders closed propositions. It has no formula for a predicate.
                std::fs::write(&formula_output, "").map_err(|e| e.to_string())?;
            } else {
                inputs.push(&formula_file);
            }
        }
        for input in inputs {
            let mut command = tokio::process::Command::new(bin.join("lean"));
            command
                .current_dir(scratch.path())
                .env_clear()
                .env("HOME", scratch.path())
                .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
                .env("LEAN_PATH", &lean_path)
                .args(["-j", "2", "-o"])
                .arg(input.with_extension("olean"))
                .arg(input)
                .kill_on_drop(true);
            let output = tokio::time::timeout(CI_TIMEOUT, command.output())
                .await
                .map_err(|_| "target elaboration deadline exceeded")?
                .map_err(|e| e.to_string())?;
            if !output.status.success() {
                let mut log = output.stdout;
                log.extend(output.stderr);
                log.truncate(64 * 1024);
                return Err(format!(
                    "{} failed elaboration: {}",
                    path.display(),
                    String::from_utf8_lossy(&log)
                ));
            }
        }
        if matches!(mode, TargetElaboration::PaperFormulas) {
            let mut latex = String::new();
            // A fresh render always writes a file, including an empty result.
            std::fs::File::open(&formula_output)
                .and_then(|file| file.take(8193).read_to_string(&mut latex))
                .map_err(|e| e.to_string())?;
            std::fs::remove_file(&formula_output).map_err(|e| e.to_string())?;
            let latex = (!latex.is_empty() && latex.len() <= 8192).then_some(latex);
            formulas.insert(
                target_id,
                serde_json::json!({ "target_sha256": target_sha256, "latex": latex }),
            );
        } else {
            target_digests.insert(target_id, target_sha256);
        }
        count += 1;
    }
    if matches!(mode, TargetElaboration::PaperFormulas) {
        return Ok(serde_json::json!({
            "schema": "mathesis.target-formulas.v1",
            "environment": environment,
            "environment_files": files,
            "targets": formulas,
        }));
    }
    if count == 0 && matches!(mode, TargetElaboration::Shared) {
        return Err("no targets were elaborated".into());
    }
    let mut receipt = serde_json::json!({"schema":"mathesis.target-elaboration.v1", "environment":environment,
        "environment_files":files, "targets":target_digests, "closed_prop_guard":all_propositions,
        "checked_at":chrono::Utc::now(), "scope":"target elaboration only; no semantic admission, proof receipt or credit"});
    if !all_propositions {
        receipt["paper_interface_guard"] = serde_json::json!(true);
    }
    println!("Elaborated {count} target statements; no proofs or credit were issued.");
    Ok(receipt)
}

/// Actual compiler smoke checks in the production sandbox, with no public
/// problem identity or contribution record. A missing compiler is a failure.
pub async fn self_test(workspace: &Path) -> Result<()> {
    mathesis_verifier::workspace_ready(workspace)?;
    let checker = ci_checker(workspace);
    let environment = Environment::read(workspace)?;
    let statements = tempfile::tempdir_in(&checker.scratch).map_err(|e| e.to_string())?;
    let locks: BTreeMap<String, String> = ENVIRONMENT_FILES
        .iter()
        .map(|name| {
            std::fs::read_to_string(workspace.join(name))
                .map(|source| ((*name).into(), digest(&source)))
                .map_err(|e| e.to_string())
        })
        .collect::<Result<_>>()?;
    std::fs::write(
        statements.path().join("environment.json"),
        serde_json::to_vec(&environment).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        statements.path().join("environment-files.json"),
        serde_json::to_vec(&locks).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    for declaration in [
        "variable (n : Nat)\ndef wishpool_target_prop : Prop := n = n",
        "variable {α : Type}\ndef wishpool_target_prop : Prop := ∀ x : α, x = x",
    ] {
        let target = format!("import Mathlib.Data.Nat.Basic\n{declaration}\n");
        std::fs::write(statements.path().join("parameterized.lean"), &target)
            .map_err(|e| e.to_string())?;
        let error = elaborate(statements.path(), workspace)
            .await
            .err()
            .ok_or("maintenance accepted a target with hidden parameters")?;
        if !error.contains("closed proposition") {
            return Err(format!(
                "target shape fixture failed for another reason: {error}"
            ));
        }
        let shard = sandbox_fixture(
            &environment,
            target,
            "theorem wishpool_solution : wishpool_target_prop := by intros; rfl\n",
        );
        let error = kernel::check(&shard, workspace, &checker.scratch)
            .await
            .err()
            .ok_or("Comparator accepted a target with hidden parameters")?;
        if !error.contains("closed proposition") {
            return Err(format!(
                "Comparator target fixture failed for another reason: {error}"
            ));
        }
    }
    println!("Hidden value and type parameters were rejected by maintenance and Comparator.");
    for (statement, solution, expected) in [
        (
            "∀ n : Nat, n + 0 = n",
            "theorem wishpool_solution : wishpool_target_prop := by intro n; exact Nat.add_zero n\n",
            Verdict::Proved,
        ),
        (
            "∀ (α : Type) (x : α), x = x",
            "theorem wishpool_solution : wishpool_target_prop := by intro α x; rfl\n",
            Verdict::Proved,
        ),
        (
            "∀ n : Nat, n + 0 = n",
            "theorem wishpool_solution : True := by trivial\n",
            Verdict::Rejected,
        ),
        (
            "(0 : Nat) = 1",
            "theorem wishpool_disproof : ¬ wishpool_target_prop := by simp [wishpool_target_prop]\n",
            Verdict::Disproved,
        ),
    ] {
        println!("Checking internal sandbox fixture: {expected:?}; statement: {statement}");
        let target = format!(
            "import Mathlib.Data.Nat.Basic\ndef wishpool_target_prop : Prop := {statement}\n"
        );
        let shard = sandbox_fixture(&environment, target, solution);
        let checked = kernel::check(&shard, workspace, &checker.scratch).await;
        if expected == Verdict::Rejected {
            if checked.is_ok() {
                return Err("Comparator accepted the wrong theorem type".into());
            }
            continue;
        }
        checked?;
        let receipt = checker
            .verify_with_limit(&shard.verification, CI_TIMEOUT)
            .await;
        if receipt.verdict != expected {
            return Err(format!(
                "real Lean sandbox self-check failed: {}",
                receipt.reason
            ));
        }
    }
    println!(
        "Real Lean proof, disproof and wrong-type rejection passed. Test fixtures issued no community credit."
    );
    Ok(())
}

fn sandbox_fixture(environment: &Environment, target: String, solution: &str) -> Shard {
    Shard {
        id: "sandbox-fixture".into(),
        request: 0,
        title: "Internal sandbox fixture, no public credit".into(),
        source_url: "https://example.invalid/internal-test".into(),
        environment: environment.clone(),
        environment_files: Default::default(),
        input_digest: digest("internal-fixture"),
        verification: Request {
            required_declaration: None,
            inspect_constants: vec![],
            modules: Default::default(),
            target_digest: digest(&target),
            target,
            toolchain: environment.label(),
            solution: format!("import Target\n{solution}"),
        },
    }
}

#[cfg(test)]
mod tests;
