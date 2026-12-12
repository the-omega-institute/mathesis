//! Finite archival admission for the two original executions in Mathesis #306.
use super::{
    Github, Route, api, authenticate_paper_source, call, list, publish_route, read_original_paper,
    require,
};
use crate::{Result, paper};
use chrono::{DateTime, FixedOffset};
use serde_json::{Value, json};
use std::path::Path;

const PROOF_STEP: &str = "Check the exact proof in the offline sandbox";
const UPLOAD_STEP: &str = "Preserve actual inputs and receipts";

pub(super) struct Registration {
    repo: &'static str,
    repo_id: u64,
    number: u64,
    pr_id: u64,
    contributor_id: u64,
    run: u64,
    attempt: u64,
    workflow: u64,
    suite: u64,
    job: u64,
    base: &'static str,
    head: &'static str,
    merge: &'static str,
    checker: &'static str,
    workflow_digest: &'static str,
    artifact: u64,
    zip_digest: &'static str,
}

// Reviewed PR, exact attempt, original protected Git inputs and provider ZIP.
// GitHub's exact-attempt response for these runs has an empty PR association.
const REGISTERED: [Registration; 2] = [
    Registration {
        repo: "lean4human/L4H-20261209-181838-768B-ZhangQubitIncompatibilityProbability",
        repo_id: 1490286082,
        number: 2,
        pr_id: 5793976464,
        contributor_id: 1593871,
        run: 48995649662,
        attempt: 1,
        workflow: 447320115,
        suite: 132456624189,
        job: 150700076666,
        base: "d830658596c3c79959aad3a3813730b87cf3d823",
        head: "b8dd30d459bbc421ce09ad64ff57e4a9fb8f756b",
        merge: "b1ee45d43505759c1f39535599ea7571e402cad1",
        checker: "7c4d354f939d2feac97eac7fb0ee0a1ef09fe091",
        workflow_digest: "90fb6b04df6ae16ee8554f6d35319c5fb869efab04eca52453c410ec059a2684",
        artifact: 16626032815,
        zip_digest: "sha256:ee751209578a0f8f59f189bbb34677ccd57edae408e60899484934d1cec2b0b3",
    },
    Registration {
        repo: "lean4human/L4H-20261209-130900-16B6-TaHoangNguyenFerrersStability",
        repo_id: 1489909462,
        number: 4,
        pr_id: 5794057137,
        contributor_id: 1593871,
        run: 48999178651,
        attempt: 1,
        workflow: 446937806,
        suite: 132466227956,
        job: 150711517013,
        base: "ba412b3e45c1d2ad8cdbb5c6505dd2ce27828a56",
        head: "dc254640d1d7985e58db3afcf2b8e1be89df3bc7",
        merge: "b8055628fe67b645a262595f353565d67fd97cba",
        checker: "3c7feca4c5b3db77c2eb837228d8c3240ce17095",
        workflow_digest: "b14459da9c624ced2050ad14952691796278f0a12eb041455c8d86a3e4e7af2f",
        artifact: 16627852254,
        zip_digest: "sha256:f3f37e2b8bccf984a2789215cebc9d4a1c34248c12dbaf643d419a69b9cdf710",
    },
];

pub fn run_paper_recovery(
    g: &mut impl Github,
    event: &Value,
    repo: &str,
    git_repo: &Path,
    event_name: &str,
    workflow_ref: &str,
) -> Result<()> {
    require(
        event_name == "workflow_dispatch"
            && workflow_ref
                == format!(
                    "{repo}/{}@refs/heads/main",
                    paper::install::RECOVERY_WORKFLOW
                )
            && event["repository"]["full_name"] == repo
            && event["repository"]["default_branch"] == "main"
            && (event["ref"] == "refs/heads/main" || event["ref"] == "main")
            && event["workflow_run"].is_null()
            && event["pull_request"].is_null()
            && ["elaboration_run", "elaboration_attempt"].iter().all(|key| {
                let input = &event["inputs"][*key];
                input.is_null() || input == ""
            }),
        "historical recovery requires its protected default-branch workflow dispatch",
    )?;
    let input = |key| {
        event["inputs"][key]
            .as_str()
            .and_then(|value| {
                value
                    .parse::<u64>()
                    .ok()
                    .filter(|number| value == number.to_string())
            })
            .filter(|number| *number > 0)
            .ok_or_else(|| format!("historical proof recovery requires a positive {key}"))
    };
    let (number, run, attempt) = (
        input("pull_request")?,
        input("proof_run")?,
        input("proof_attempt")?,
    );
    let pin = REGISTERED
        .iter()
        .find(|pin| {
            pin.repo == repo
                && event["repository"]["id"] == pin.repo_id
                && (pin.number, pin.run, pin.attempt) == (number, run, attempt)
        })
        .ok_or("original execution lacks a reviewed recovery registration")?;
    recover(g, git_repo, pin).map_err(|error| {
        format!("historical proof {repo} PR #{number} run {run} attempt {attempt}: {error}")
    })
}

fn recover(g: &mut impl Github, git_repo: &Path, pin: &Registration) -> Result<()> {
    let repo = pin.repo;
    let repository = api(g, &format!("repos/{repo}"))?;
    require(
        repository["id"] == pin.repo_id
            && repository["full_name"] == repo
            && repository["default_branch"] == "main",
        "recovery repository differs from the registered default repository",
    )?;
    let branch = api(g, &format!("repos/{repo}/branches/main"))?;
    let tip = branch["commit"]["sha"]
        .as_str()
        .filter(|sha| crate::sha(sha) && branch["protected"] == true)
        .ok_or("default branch is not provider-confirmed as protected")?;
    let mut pr = api(g, &format!("repos/{repo}/pulls/{}", pin.number))?;
    require(
        pr["number"] == pin.number
            && pr["id"] == pin.pr_id
            && pr["user"]["id"] == pin.contributor_id
            && pr["merged"] == true
            && pr["state"] == "closed"
            && pr["draft"] == false
            && pr["base"]["repo"]["id"] == pin.repo_id
            && pr["base"]["repo"]["full_name"] == repo
            && pr["base"]["ref"] == "main"
            && pr["head"]["repo"]["id"] == pin.repo_id
            && pr["head"]["repo"]["full_name"] == repo
            && pr["head"]["sha"] == pin.head
            && pr["merge_commit_sha"] == pin.merge,
        "original PR, its checked head or its actual protected merge differs from registration",
    )?;
    require_ancestor(g, repo, pin.merge, tip)?;
    require_ancestor(g, repo, pin.base, pin.merge)?;

    let route = Route {
        repo,
        paper_revision: Some(pin.checker),
        historical: true,
    };
    let execution = paper::Execution {
        run_id: pin.run,
        run_attempt: pin.attempt,
        workflow_id: pin.workflow,
        artifact_digest: pin.zip_digest.into(),
        run_url: format!("https://github.com/{repo}/actions/runs/{}", pin.run),
    };
    let checked = read_original_paper(g, route, pin.number, &pr, &execution, Some(pin))?;
    let original: paper::Plan =
        serde_json::from_value(checked.plan.clone()).map_err(|error| error.to_string())?;
    require(
        original.identity.base == pin.base,
        "original plan base differs from its registered Git input",
    )?;
    // Use the registered event base and preserved author login for reconstruction.
    // The live PR author was authenticated above by its stable numeric ID.
    pr["base"]["sha"] = json!(pin.base);
    pr["user"]["login"] = json!(original.identity.contributor);
    let event = json!({"number":pin.number,"repository":repository,"pull_request":pr});
    paper::replay_recovery_plan(
        git_repo,
        &event,
        pin.checker,
        pin.workflow_digest,
        pin.merge,
        &original,
    )
    .map_err(|error| format!("original and landed proof Git inputs: {error}"))?;
    authenticate_paper_source(g, route, &checked.plan)
        .map_err(|error| format!("original source admission: {error}"))?;
    publish_route(g, route, pin.number, &event["pull_request"], &checked)
}

fn require_ancestor(g: &mut impl Github, repo: &str, older: &str, newer: &str) -> Result<()> {
    if older != newer {
        let comparison = api(
            g,
            &format!("repos/{repo}/compare/{older}...{newer}?per_page=1"),
        )?;
        require(
            comparison["base_commit"]["sha"] == older
                && comparison["merge_base_commit"]["sha"] == older,
            "original base or merge is outside the protected default-branch history",
        )?;
    }
    Ok(())
}

pub(super) fn require_ordinary_publisher_quiescent(g: &mut impl Github, repo: &str) -> Result<()> {
    let path = format!("repos/{repo}/actions/workflows/paper-publish.yml");
    let workflow = api(g, &path)?;
    require(
        workflow["path"] == paper::PUBLISH_WORKFLOW && workflow["state"] == "disabled_manually",
        "disable the ordinary paper publisher for the recovery window",
    )?;
    for status in ["requested", "waiting", "pending", "queued", "in_progress"] {
        let runs = api(g, &format!("{path}/runs?status={status}&per_page=1"))?;
        require(
            runs["total_count"] == 0 && list(&runs, "workflow_runs")?.is_empty(),
            "ordinary paper publisher still has active executions",
        )?;
    }
    Ok(())
}

impl Registration {
    pub(super) fn check_artifact(
        &self,
        g: &mut impl Github,
        run: &Value,
        pr: &Value,
        artifact: &Value,
    ) -> Result<()> {
        let associated = match list(run, "pull_requests")?.as_slice() {
            [] => true,
            [original] => {
                original["id"] == self.pr_id
                    && original["number"] == self.number
                    && original["base"]["repo"]["id"] == self.repo_id
                    && original["base"]["ref"] == "main"
                    && original["base"]["sha"] == self.base
                    && original["head"]["repo"]["id"] == self.repo_id
                    && original["head"]["ref"] == pr["head"]["ref"]
                    && original["head"]["sha"] == self.head
            }
            _ => false,
        };
        require(
            run["check_suite_id"] == self.suite
                && run["repository"]["id"] == self.repo_id
                && run["head_repository"]["id"] == self.repo_id
                && run["head_sha"] == self.head
                && pr["head"]["ref"].as_str().is_some()
                && run["head_branch"] == pr["head"]["ref"]
                && associated,
            "original attempt differs from the registered PR, head or check suite",
        )?;

        let jobs = api(
            g,
            &format!(
                "repos/{}/actions/runs/{}/attempts/{}/jobs?per_page=100",
                self.repo, self.run, self.attempt
            ),
        )?;
        let rows = list(&jobs, "jobs")?;
        require(
            jobs["total_count"].as_u64() == Some(rows.len() as u64),
            "incomplete original job inventory",
        )?;
        let job = only_named(rows, "Paper contribution checks")?;
        require(
            job["id"] == self.job
                && job["run_id"] == self.run
                && job["run_attempt"] == self.attempt
                && job["head_sha"] == self.head
                && job["status"] == "completed"
                && job["conclusion"] == "success",
            "original proof job differs from the registered successful job",
        )?;
        let check = api(g, &format!("repos/{}/check-runs/{}", self.repo, self.job))?;
        require(
            check["id"] == self.job
                && check["head_sha"] == self.head
                && check["check_suite"]["id"] == self.suite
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
        let created = timestamp(&artifact["created_at"])?;
        let bound = &artifact["workflow_run"];
        require(
            artifact["id"] == self.artifact
                && artifact["expired"] == false
                && bound["id"] == self.run
                && bound["repository_id"] == self.repo_id
                && bound["head_repository_id"] == self.repo_id
                && bound["head_branch"] == run["head_branch"]
                && bound["head_sha"] == self.head
                && (started..=completed).contains(&created)
                && completed <= timestamp(&pr["merged_at"])?,
            "original artifact or upload window differs from the registered execution",
        )
    }
}

fn timestamp(value: &Value) -> Result<DateTime<FixedOffset>> {
    value
        .as_str()
        .and_then(|stamp| DateTime::parse_from_rfc3339(stamp).ok())
        .ok_or_else(|| "missing or invalid GitHub timestamp".into())
}

fn only_named<'a>(rows: &'a [Value], name: &str) -> Result<&'a Value> {
    let mut matching = rows.iter().filter(|row| row["name"] == name);
    match (matching.next(), matching.next()) {
        (Some(row), None) => Ok(row),
        _ => Err(format!("expected exactly one original {name}")),
    }
}

pub(super) fn check_release(
    g: &mut impl Github,
    repo: &str,
    tag: &str,
    anchor: &str,
    saved: Option<&Value>,
) -> Result<()> {
    let published = saved.is_some_and(|release| release["draft"] == false);
    if let Some(saved) = saved {
        require(
            saved["author"]["login"] == "github-actions[bot]"
                && saved["tag_name"] == tag
                && saved["target_commitish"] == anchor
                && saved["draft"].is_boolean(),
            "historical proof tag has a conflicting release",
        )?;
    }
    let reference = format!("refs/tags/{tag}");
    let tag_path = format!("repos/{repo}/git/ref/tags/{tag}");
    let Some(bytes) = g.call(&["api".into(), tag_path])? else {
        return require(!published, "historical proof release is missing its Git tag");
    };
    let tag: Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    require(
        tag["ref"] == reference
            && tag["object"]["type"] == "commit"
            && tag["object"]["sha"] == anchor,
        "historical proof tag differs from its original protected base",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    struct OrdinaryPublisher {
        state: &'static str,
        active: bool,
    }

    impl Github for OrdinaryPublisher {
        fn call(&mut self, args: &[String]) -> Result<Option<Vec<u8>>> {
            assert_eq!(args[0], "api");
            let path = "repos/fixture/paper/actions/workflows/paper-publish.yml";
            let response = if args[1] == path {
                json!({"path":paper::PUBLISH_WORKFLOW,"state":self.state})
            } else {
                let runs = args[1].strip_prefix(path).unwrap();
                if self.active && runs == "/runs?status=in_progress&per_page=1" {
                    json!({"total_count":1,"workflow_runs":[{"id":1}]})
                } else {
                    json!({"total_count":0,"workflow_runs":[]})
                }
            };
            Ok(Some(serde_json::to_vec(&response).unwrap()))
        }
    }

    #[test]
    fn historical_writes_require_disabled_and_drained_ordinary_publisher() {
        let mut provider = OrdinaryPublisher {
            state: "active",
            active: false,
        };
        assert!(
            require_ordinary_publisher_quiescent(&mut provider, "fixture/paper")
                .unwrap_err()
                .contains("disable the ordinary paper publisher")
        );
        provider.state = "disabled_manually";
        provider.active = true;
        assert!(
            require_ordinary_publisher_quiescent(&mut provider, "fixture/paper")
                .unwrap_err()
                .contains("still has active executions")
        );
        provider.active = false;
        require_ordinary_publisher_quiescent(&mut provider, "fixture/paper").unwrap();
    }
}
