use super::{
    Github, Route, api, authenticate_paper_source, call, evidence, hash, list,
    next_activity_cursor, publish_route, require, trusted_producer,
};
use crate::{Result, paper};
use chrono::{DateTime, FixedOffset};
use serde_json::Value;

// Registered topic checker and exact workflow rendered for it. New historical
// pairs require review here, independently of the publisher's own checkout.
const CHECKER: &str = "7c4d354f939d2feac97eac7fb0ee0a1ef09fe091";
const PROOF_WORKFLOW_DIGEST: &str =
    "90fb6b04df6ae16ee8554f6d35319c5fb869efab04eca52453c410ec059a2684";
const PROOF_STEP: &str = "Check the exact proof in the offline sandbox";
const UPLOAD_STEP: &str = "Preserve actual inputs and receipts";
const RELEASE_ASSETS: [&str; 4] = ["record.json", "plan.json", "receipt.json", "kernel.log"];

fn read(g: &mut impl Github, path: &str) -> Result<Value> {
    api(g, path).map_err(|error| format!("{path}: {error}"))
}

fn git_file(g: &mut impl Github, repo: &str, path: &str, root: &str) -> Result<Vec<u8>> {
    let mut tree = root.to_owned();
    let mut components = path.split('/').peekable();
    while let Some(component) = components.next() {
        let response = read(g, &format!("repos/{repo}/git/trees/{tree}"))?;
        require(
            response["sha"] == tree && response["truncated"] == false,
            "incomplete original base Git tree",
        )?;
        let (kind, mode) = if components.peek().is_some() {
            ("tree", "040000")
        } else {
            ("blob", "100644")
        };
        let entry = list(&response, "tree")?.iter().find(|entry| {
            entry["path"] == component && entry["type"] == kind && entry["mode"] == mode
        });
        tree = entry
            .and_then(|entry| revision(&entry["sha"]))
            .ok_or_else(|| format!("original base is missing a regular Git file at {path}"))?
            .to_owned();
    }
    call(
        g,
        &[
            "api",
            &format!("repos/{repo}/git/blobs/{tree}"),
            "-H",
            "Accept: application/vnd.github.raw+json",
        ],
    )
    .map_err(|error| format!("original base Git blob {path}: {error}"))
}

fn positive(value: &Value) -> bool {
    value.as_u64().is_some_and(|number| number > 0)
}

fn revision(value: &Value) -> Option<&str> {
    value.as_str().filter(|sha| crate::sha(sha))
}

fn timestamp(value: &Value) -> Result<DateTime<FixedOffset>> {
    value
        .as_str()
        .and_then(|stamp| DateTime::parse_from_rfc3339(stamp).ok())
        .ok_or_else(|| "missing or invalid GitHub timestamp".into())
}

fn complete_list<'a>(response: &'a Value, key: &str) -> Result<&'a [Value]> {
    let rows = list(response, key)?;
    require(
        response["total_count"].as_u64() == Some(rows.len() as u64),
        "incomplete original GitHub inventory",
    )?;
    Ok(rows)
}

fn only_named<'a>(rows: &'a [Value], name: &str) -> Result<&'a Value> {
    let mut matching = rows.iter().filter(|row| row["name"] == name);
    match (matching.next(), matching.next()) {
        (Some(row), None) => Ok(row),
        _ => Err(format!("expected exactly one original {name}")),
    }
}

/// Archive an exact historical execution selected by the protected publisher.
/// The recovery inputs select evidence, while the producer pin comes from the
/// registered original base and the compiled checker/workflow pair.
pub fn run_paper_recovery(
    g: &mut impl Github,
    event: &Value,
    repo: &str,
    publisher_revision: &str,
    event_name: &str,
    workflow_ref: &str,
) -> Result<()> {
    require(
        paper::repository_name(repo)
            && crate::sha(publisher_revision)
            && event["repository"]["full_name"] == repo,
        "invalid historical proof publisher identity",
    )?;
    let branch = event["repository"]["default_branch"]
        .as_str()
        .filter(|branch| paper::branch_name(branch))
        .ok_or("invalid recovery default branch")?;
    let reference = format!("refs/heads/{branch}");
    require(
        event_name == "workflow_dispatch"
            && workflow_ref == format!("{repo}/{}@{reference}", paper::PUBLISH_WORKFLOW)
            && (event["ref"] == reference || event["ref"] == branch)
            && event["workflow_run"].is_null()
            && event["pull_request"].is_null()
            && ["elaboration_run", "elaboration_attempt"]
                .iter()
                .all(|key| {
                    let input = &event["inputs"][*key];
                    input.is_null() || input == ""
                }),
        "historical recovery requires a protected default-branch paper publisher dispatch",
    )?;
    let input = |key| {
        event["inputs"][key]
            .as_str()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|number| *number > 0)
            .ok_or_else(|| format!("historical proof recovery requires a positive {key}"))
    };
    let (number, run_id, attempt) = (
        input("pull_request")?,
        input("proof_run")?,
        input("proof_attempt")?,
    );
    recover(g, event, repo, branch, [number, run_id, attempt]).map_err(|error| {
        format!("historical proof {repo} PR #{number} run {run_id} attempt {attempt}: {error}")
    })
}

fn recover(
    g: &mut impl Github,
    event: &Value,
    repo: &str,
    branch: &str,
    [number, run_id, attempt]: [u64; 3],
) -> Result<()> {
    let repository = read(g, &format!("repos/{repo}"))?;
    let repo_id = &repository["id"];
    require(
        positive(repo_id)
            && *repo_id == event["repository"]["id"]
            && repository["full_name"] == repo
            && repository["default_branch"] == branch,
        "recovery repository differs from the authenticated default repository",
    )?;
    let branch_ref = read(
        g,
        &format!("repos/{repo}/branches/{}", branch.replace('/', "%2F")),
    )?;
    let tip = revision(&branch_ref["commit"]["sha"])
        .filter(|_| branch_ref["protected"] == true)
        .ok_or("default branch is not provider-confirmed as protected")?;
    let pr = read(g, &format!("repos/{repo}/pulls/{number}"))?;
    let head = revision(&pr["head"]["sha"]).ok_or("missing checked PR head")?;
    let merge = revision(&pr["merge_commit_sha"]).ok_or("missing actual PR merge commit")?;
    let head_repo = &pr["head"]["repo"]["id"];
    require(
        pr["number"] == number
            && positive(&pr["id"])
            && positive(&pr["user"]["id"])
            && pr["merged"] == true
            && pr["state"] == "closed"
            && pr["draft"] == false
            && pr["base"]["repo"]["id"] == *repo_id
            && pr["base"]["repo"]["full_name"] == repo
            && pr["base"]["ref"] == branch
            && positive(head_repo),
        "original PR must already be merged into this protected default branch",
    )?;
    require_ancestor(g, repo, merge, tip)?;

    let workflow = read(
        g,
        &format!("repos/{repo}/actions/workflows/paper-proof.yml"),
    )?;
    let run_path = format!("repos/{repo}/actions/runs/{run_id}");
    let attempt_path = format!("{run_path}/attempts/{attempt}");
    let run = read(g, &attempt_path)?;
    let route = Route {
        repo,
        paper_revision: Some(CHECKER),
        historical: true,
    };
    require(
        trusted_producer(route, &run, &workflow["id"])
            && workflow["path"] == paper::PROOF_WORKFLOW
            && run["id"] == run_id
            && run["run_attempt"] == attempt
            && run["repository"]["id"] == *repo_id
            && run["head_repository"]["id"] == *head_repo
            && run["head_sha"] == head
            && pr["head"]["ref"].as_str().is_some()
            && run["head_branch"] == pr["head"]["ref"]
            && positive(&run["check_suite_id"]),
        "requested attempt is not a successful original paper proof for this PR head",
    )?;
    // GitHub can omit the PR association for a fork. In that case the plan,
    // artifact name, contributor and canonical PR bind the proof to its PR.
    require(
        match list(&run, "pull_requests")?.as_slice() {
            [] => true,
            [original] => {
                original["id"] == pr["id"]
                    && original["number"] == number
                    && original["base"]["repo"]["id"] == *repo_id
                    && original["base"]["ref"] == branch
                    && original["head"]["repo"]["id"] == *head_repo
                    && original["head"]["ref"] == pr["head"]["ref"]
                    && original["head"]["sha"] == head
            }
            _ => false,
        },
        "original attempt is associated with a different PR",
    )?;
    let base = original_base(g, repo, branch, timestamp(&run["created_at"])?)?;
    require(base != merge, "proof base equals the reported merge")?;
    require_ancestor(g, repo, &base, merge)?;
    let base_commit = read(g, &format!("repos/{repo}/git/commits/{base}"))?;
    let base_tree = revision(&base_commit["tree"]["sha"])
        .filter(|_| base_commit["sha"] == base)
        .ok_or("missing original protected base Git tree")?;
    let registry: paper::Registry =
        serde_json::from_slice(&git_file(g, repo, paper::REGISTRY, base_tree)?)
            .map_err(|error| format!("original base {base} registry: {error}"))?;
    require(
        registry.schema == paper::REGISTRY_SCHEMA
            && registry.repository == repo
            && registry.branch == branch
            && registry.harness_revision == CHECKER,
        "original protected base has no registered historical checker",
    )?;
    require(
        hash(&git_file(g, repo, paper::PROOF_WORKFLOW, base_tree)?) == PROOF_WORKFLOW_DIGEST,
        "original protected base workflow differs from the registered historical workflow",
    )?;

    let (started, completed) = upload_window(g, repo, &attempt_path, &run)?;
    require(
        completed <= timestamp(&pr["merged_at"])?,
        "original proof upload did not finish before the PR merged",
    )?;
    let artifacts = read(g, &format!("{run_path}/artifacts?per_page=100"))?;
    let artifact = only_named(
        complete_list(&artifacts, "artifacts")?,
        &format!("paper-proof-{number}-{attempt}"),
    )?;
    let created = timestamp(&artifact["created_at"])?;
    let bound = &artifact["workflow_run"];
    require(
        artifact["expired"] == false
            && bound["id"] == run_id
            && bound["repository_id"] == *repo_id
            && bound["head_repository_id"] == *head_repo
            && bound["head_sha"] == head
            && (started..=completed).contains(&created),
        "original artifact is expired or does not match the attempt upload",
    )?;
    let checked = evidence(g, route, artifact, &run, number, &pr)
        .map_err(|error| format!("original proof artifact {}: {error}", artifact["id"]))?
        .ok_or("original artifact is unavailable or has different proof evidence")?;
    let shard = &checked.plan["shards"][0];
    let target: paper::Target =
        serde_json::from_value(shard["target"].clone()).map_err(|error| error.to_string())?;
    require(
        checked.plan["identity"]["base"] == base
            && checked.plan["auto_merge"] == registry.auto_merge
            && shard["id"].as_str().and_then(|id| registry.targets.get(id)) == Some(&target)
            && target
                .review
                .as_ref()
                .is_some_and(|review| review.evidence.is_some()),
        "original plan differs from the protected base target or source-review admission",
    )?;
    require_landed_tree(g, repo, head, merge)?;
    authenticate_paper_source(g, route, &checked.plan)
        .map_err(|error| format!("original source admission: {error}"))?;
    publish_route(g, route, number, &pr, &checked)
}

fn require_ancestor(g: &mut impl Github, repo: &str, older: &str, newer: &str) -> Result<()> {
    if older == newer {
        return Ok(());
    }
    let comparison = read(
        g,
        &format!("repos/{repo}/compare/{older}...{newer}?per_page=1"),
    )?;
    require(
        comparison["base_commit"]["sha"] == older
            && comparison["merge_base_commit"]["sha"] == older,
        "original base or merge is outside the protected default-branch history",
    )
}

fn require_landed_tree(g: &mut impl Github, repo: &str, head: &str, merge: &str) -> Result<()> {
    let checked = read(g, &format!("repos/{repo}/git/commits/{head}"))?;
    let landed = read(g, &format!("repos/{repo}/git/commits/{merge}"))?;
    require(
        checked["sha"] == head
            && landed["sha"] == merge
            && revision(&checked["tree"]["sha"]).is_some()
            && checked["tree"]["sha"] == landed["tree"]["sha"],
        "landed Git tree differs from the exact checked proof head",
    )
}

// A PR's live base can advance. Read the provider's default-branch tip at the
// original run event, which GitHub retains when the workflow is rerun.
fn original_base(
    g: &mut impl Github,
    repo: &str,
    branch: &str,
    created: DateTime<FixedOffset>,
) -> Result<String> {
    let reference = format!("refs/heads/{branch}");
    let path = format!("repos/{repo}/activity?ref={reference}&direction=desc&per_page=100");
    let mut page = path.clone();
    for _ in 0..30 {
        let raw = call(g, &["api", &page, "--include"])
            .map_err(|error| format!("original default-branch activity: {error}"))?;
        let response = std::str::from_utf8(&raw).map_err(|error| error.to_string())?;
        let (headers, body) = response
            .split_once("\r\n\r\n")
            .or_else(|| response.split_once("\n\n"))
            .ok_or("missing original default-branch activity headers")?;
        let rows: Vec<Value> = serde_json::from_str(body).map_err(|error| error.to_string())?;
        for row in rows {
            let after = revision(&row["after"]).ok_or("invalid default-branch activity SHA")?;
            let time = timestamp(&row["timestamp"])?;
            require(
                row["ref"] == reference && time != created,
                "cannot establish the protected base at the original proof event",
            )?;
            if time < created {
                return Ok(after.into());
            }
        }
        let cursor = next_activity_cursor(headers)
            .ok_or("missing default-branch activity for the original proof event")?;
        let next = format!("{path}&after={cursor}");
        require(next != page, "repeated default-branch activity cursor")?;
        page = next;
    }
    Err("original proof base exceeds bounded default-branch activity".into())
}

fn upload_window(
    g: &mut impl Github,
    repo: &str,
    attempt_path: &str,
    run: &Value,
) -> Result<(DateTime<FixedOffset>, DateTime<FixedOffset>)> {
    let jobs = read(g, &format!("{attempt_path}/jobs?per_page=100"))?;
    let job = only_named(complete_list(&jobs, "jobs")?, "Paper contribution checks")?;
    let job_id = job["id"]
        .as_u64()
        .filter(|id| *id > 0)
        .ok_or("missing original proof job ID")?;
    require(
        job["run_id"] == run["id"]
            && job["run_attempt"] == run["run_attempt"]
            && job["head_sha"] == run["head_sha"]
            && job["status"] == "completed"
            && job["conclusion"] == "success",
        "original proof job does not match the successful run attempt",
    )?;
    let check = read(g, &format!("repos/{repo}/check-runs/{job_id}"))?;
    require(
        check["id"] == job_id
            && check["head_sha"] == run["head_sha"]
            && check["check_suite"]["id"] == run["check_suite_id"]
            && check["app"]["id"] == 15368,
        "original proof job lacks the GitHub Actions check suite binding",
    )?;
    let steps = list(job, "steps")?;
    for (name, number) in [(PROOF_STEP, 16), (UPLOAD_STEP, 18)] {
        let step = only_named(steps, name)?;
        require(
            step["number"] == number
                && step["status"] == "completed"
                && step["conclusion"] == "success",
            "registered offline proof or receipt upload step did not succeed",
        )?;
    }
    let upload = only_named(steps, UPLOAD_STEP)?;
    let started = timestamp(&upload["started_at"])?;
    let completed = timestamp(&upload["completed_at"])?;
    require(started <= completed, "invalid original upload window")?;
    Ok((started, completed))
}

pub(super) fn check_release(
    g: &mut impl Github,
    repo: &str,
    tag: &str,
    anchor: &str,
    saved: Option<&Value>,
) -> Result<()> {
    let mut published = false;
    if let Some(saved) = saved {
        published = saved["draft"] == false;
        let assets = list(saved, "assets")?;
        require(
            saved["author"]["login"] == "github-actions[bot]"
                && saved["tag_name"] == tag
                && saved["target_commitish"] == anchor
                && saved["draft"].is_boolean()
                && assets.iter().all(|asset| {
                    asset["name"]
                        .as_str()
                        .is_some_and(|name| RELEASE_ASSETS.contains(&name))
                })
                && (!published || assets.len() == RELEASE_ASSETS.len()),
            "historical proof tag has a conflicting release or incomplete public assets",
        )?;
    }
    let reference = format!("refs/tags/{tag}");
    let tag_path = format!("repos/{repo}/git/ref/tags/{tag}");
    let Some(bytes) = g.call(&["api".into(), tag_path])? else {
        return require(
            !published,
            "historical proof release is missing its Git tag",
        );
    };
    let tag: Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    require(
        tag["ref"] == reference
            && tag["object"]["type"] == "commit"
            && tag["object"]["sha"] == anchor,
        "historical proof tag differs from its original protected base",
    )
}
