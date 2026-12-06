//! Authenticate a maintainer-dispatched check of an intake CI migration.
use crate::publisher::{Github, api};
use crate::shared_proof_origin::{PROOF_REPOSITORY, PROOF_REPOSITORY_ID};
use crate::{Identity, Plan, Result, Tree, changed_paths, identity, merge_base, sha};
use serde_json::{Value, json};
use std::path::Path;

pub struct Selection<'a> {
    pub pull_request: &'a str,
    pub base: &'a str,
    pub head: &'a str,
    pub branch: &'a str,
    pub workflow: &'a str,
    pub harness: &'a str,
}

fn current_repository(repository: &Value) -> bool {
    repository["id"] == PROOF_REPOSITORY_ID && repository["full_name"] == PROOF_REPOSITORY
}

pub fn validate_dispatch(
    selection: &Selection<'_>,
    event: &Value,
    runtime: impl Fn(&str) -> Option<String>,
) -> Result<()> {
    let variables = [
        ("GITHUB_EVENT_NAME", "workflow_dispatch"),
        ("GITHUB_REPOSITORY", PROOF_REPOSITORY),
        ("GITHUB_REPOSITORY_ID", &PROOF_REPOSITORY_ID.to_string()),
        ("GITHUB_SHA", selection.head),
        ("GITHUB_WORKFLOW_SHA", selection.workflow),
        (
            "GITHUB_WORKFLOW_REF",
            &format!(
                "{PROOF_REPOSITORY}/.github/workflows/proof.yml@refs/heads/{}",
                selection.branch
            ),
        ),
    ];
    if !variables
        .iter()
        .all(|(name, expected)| runtime(name).as_deref() == Some(expected))
        || !current_repository(&event["repository"])
        || event["inputs"]["maintenance_pr"] != selection.pull_request
        || event["inputs"]["expected_base"] != selection.base
        || event["inputs"]["expected_head"] != selection.head
        || (event["ref"] != selection.branch
            && event["ref"] != format!("refs/heads/{}", selection.branch))
    {
        return Err(
            "maintenance requires the exact same-repository proof workflow dispatch".into(),
        );
    }
    Ok(())
}

fn live_identity(selection: &Selection<'_>, github: &mut impl Github) -> Result<Identity> {
    let number = selection
        .pull_request
        .parse::<u64>()
        .ok()
        .filter(|number| *number > 0 && number.to_string() == selection.pull_request)
        .ok_or("maintenance requires an exact pull request number")?;
    if ![
        selection.base,
        selection.head,
        selection.workflow,
        selection.harness,
    ]
    .into_iter()
    .all(sha)
        || selection.workflow != selection.head
    {
        return Err("maintenance requires the exact PR head as workflow revision".into());
    }
    let repository = api(github, &format!("repos/{PROOF_REPOSITORY}"))?;
    if !current_repository(&repository) || repository["default_branch"] != "main" {
        return Err("maintenance source is not the current contribution repository".into());
    }
    let base = api(
        github,
        &format!("repos/{PROOF_REPOSITORY}/git/ref/heads/main"),
    )?;
    let pr = api(github, &format!("repos/{PROOF_REPOSITORY}/pulls/{number}"))?;
    if base["ref"] != "refs/heads/main"
        || base["object"]["type"] != "commit"
        || base["object"]["sha"] != selection.base
        || pr["number"] != number
        || pr["state"] != "open"
        || pr["draft"] != false
        || pr["base"]["ref"] != "main"
        || pr["base"]["sha"] != selection.base
        || pr["head"]["sha"] != selection.head
        || pr["head"]["ref"] != selection.branch
        || !current_repository(&pr["base"]["repo"])
        || !current_repository(&pr["head"]["repo"])
    {
        return Err("maintenance pull request is stale, closed, draft or outside the contribution repository".into());
    }
    let event = json!({"repository":repository,"number":number,"pull_request":pr});
    identity(&event, selection.harness)
}

fn migration_plan(repo: &Path, identity: Identity) -> Result<Plan> {
    if merge_base(repo, &identity.base, &identity.head)? != identity.base {
        return Err("maintenance PR must include the exact current main revision".into());
    }
    let base = Tree::read(repo, &identity.base)?;
    let head = Tree::read(repo, &identity.head)?;
    for path in changed_paths(&base, &head) {
        let permitted = matches!(
            path.as_str(),
            ".github/workflows/proof.yml"
                | ".github/workflows/publish-receipt.yml"
                | ".github/PULL_REQUEST_TEMPLATE.md"
                | "AGENTS.md"
                | "CONTRIBUTING.md"
                | "README.md"
        );
        let regular = head
            .entries
            .get(path)
            .is_some_and(|entry| entry.mode == "100644");
        if !permitted || !regular {
            return Err("maintenance bootstrap only accepts regular edits to the intake workflows and their documentation".into());
        }
    }
    let plan = crate::plan(repo, identity)?;
    if !plan.maintenance || !plan.shards.is_empty() {
        return Err(
            "maintenance bootstrap requires a maintenance plan without proof shards".into(),
        );
    }
    Ok(plan)
}

pub fn plan(repo: &Path, selection: &Selection<'_>, github: &mut impl Github) -> Result<Plan> {
    migration_plan(repo, live_identity(selection, github)?)
}

pub fn confirm(
    repo: &Path,
    selection: &Selection<'_>,
    original: &Plan,
    github: &mut impl Github,
) -> Result<Plan> {
    let current = migration_plan(repo, original.identity.clone())?;
    if crate::hash(&current) != crate::hash(original)
        || crate::hash(&live_identity(selection, github)?) != crate::hash(&current.identity)
    {
        return Err("maintenance plan differs from current GitHub evidence".into());
    }
    Ok(current)
}
