//! One read-only lookup before an opted-in topic builds the official checker.
mod policy;

use serde_json::Value;
use std::{collections::BTreeSet, env, error::Error, fs, io::Write, process::Command};

const WORKFLOW: &str = ".github/workflows/paper-proof.yml";
const FILENAME: &str = "paper-proof.yml";
const JOB: &str = "Fork proof precheck";
type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Decision {
    admitted: bool,
    existing: bool,
    noop: bool,
    upstream_binding: Option<String>,
    detail: String,
}

fn waiting(detail: String) -> Decision {
    Decision {
        admitted: false,
        existing: false,
        noop: false,
        upstream_binding: None,
        detail,
    }
}

fn ignored_edit() -> Decision {
    Decision {
        admitted: false,
        existing: false,
        noop: true,
        upstream_binding: None,
        detail: "PR edits only recheck a newly added Actions link for the current fork precheck."
            .into(),
    }
}

fn run_links(body: &str, prefix: &str) -> BTreeSet<String> {
    body.split(|ch: char| ch.is_whitespace() || "<>()[]\"`".contains(ch))
        .filter_map(|word| {
            let tail = word
                .trim_end_matches(['.', ',', ';', '!', '?'])
                .strip_prefix(prefix)?;
            let (id, attempt) = match tail.split_once("/attempts/") {
                Some((id, attempt)) => (id, Some(attempt)),
                None => (tail, None),
            };
            let numeric = |value: &str| {
                value
                    .parse::<u64>()
                    .is_ok_and(|n| n > 0 && n.to_string() == value)
            };
            (numeric(id) && attempt.is_none_or(numeric)).then(|| tail.to_owned())
        })
        .collect()
}

fn positive(field: &Value) -> Result<u64> {
    field
        .as_u64()
        .filter(|id| *id > 0)
        .ok_or_else(|| "missing GitHub identifier".into())
}

fn valid_sha(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn sha(field: &Value) -> Result<&str> {
    field
        .as_str()
        .filter(|s| valid_sha(s))
        .ok_or_else(|| "invalid GitHub commit SHA".into())
}

fn repo_name(field: &Value) -> Result<&str> {
    let slug = field.as_str().ok_or("missing GitHub repository name")?;
    let valid = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    if matches!(slug.split_once('/'), Some((owner, repo)) if valid(owner) && valid(repo)) {
        Ok(slug)
    } else {
        Err("invalid GitHub repository name".into())
    }
}

fn github(args: &[&str]) -> Result<Vec<u8>> {
    let result = Command::new("gh")
        .args(["api", "--hostname", "github.com", "--method", "GET"])
        .args(args)
        .output()?;
    if !result.status.success() {
        // Keep the original diagnostic in the run log, outside Actions outputs.
        eprintln!("{}", String::from_utf8_lossy(&result.stderr));
        return Err("GitHub read failed".into());
    }
    Ok(result.stdout)
}

fn existing_formal(
    event: &Value,
    commit: &str,
    baseline: &str,
    upstream_binding: &str,
    read: &mut impl FnMut(&[&str]) -> Result<Vec<u8>>,
) -> Result<Option<String>> {
    let pr = &event["pull_request"];
    let number = positive(&pr["number"])?;
    let topic = repo_name(&event["repository"]["full_name"])?;
    let api = format!("repos/{topic}");
    let prefix = format!("paper-proof:{number}:{baseline}:{commit}:");
    let checks_path = format!("{api}/commits/{commit}/check-runs");
    let response: Value = serde_json::from_slice(&read(&[
        &checks_path,
        "-f",
        "check_name=Fork proof precheck",
        "-f",
        "app_id=15368",
        "-f",
        "filter=all",
        "-f",
        "per_page=100",
        "--paginate",
        "--slurp",
    ])?)?;
    let pages = response.as_array().ok_or("invalid topic check pages")?;
    for page in pages {
        let checks = page["check_runs"]
            .as_array()
            .ok_or("invalid topic check list")?;
        for check in checks {
            if check["app"]["id"] != 15368
                || check["app"]["slug"] != "github-actions"
                || check["name"] != "Fork proof precheck"
                || check["head_sha"] != commit
                || !(check["status"] == "in_progress" || check["conclusion"] == "success")
            {
                continue;
            }
            let Some((run_id, attempt)) = check["external_id"]
                .as_str()
                .and_then(|s| s.strip_prefix(&prefix))
                .and_then(|s| {
                    let mut parts = s.split(':');
                    let run_id = parts.next()?.parse::<u64>().ok()?;
                    let attempt = parts.next()?.parse::<u64>().ok()?;
                    (parts.next() == Some(upstream_binding) && parts.next().is_none())
                        .then_some((run_id, attempt))
                })
                .filter(|(id, attempt)| *id > 0 && *attempt > 0)
            else {
                continue;
            };
            let path = format!("{api}/actions/runs/{run_id}/attempts/{attempt}");
            let run: Value = serde_json::from_slice(&read(&[&path])?)?;
            if run["id"] != run_id
                || run["run_attempt"] != attempt
                || run["event"] != "pull_request_target"
                || run["path"] != ".github/workflows/paper-proof.yml"
                || run["head_sha"] != commit
                || run["repository"]["id"] != event["repository"]["id"]
                || run["head_repository"]["id"] != pr["head"]["repo"]["id"]
            {
                continue;
            }
            let active = run["status"] == "in_progress";
            if policy::reusable_run(
                active,
                run["status"] == "completed",
                run["conclusion"] == "success",
                check["status"] == "completed",
                check["conclusion"] == "success",
            ) {
                let state = if active {
                    "is already running"
                } else {
                    "already passed"
                };
                return Ok(Some(format!(
                    "Formal verification {state} for this topic base and PR commit. https://github.com/{topic}/actions/runs/{run_id}/attempts/{attempt}"
                )));
            }
        }
    }
    Ok(None)
}

fn decide(
    event: &Value,
    expected_workflow: &[u8],
    mut read: impl FnMut(&[&str]) -> Result<Vec<u8>>,
) -> Result<Decision> {
    let pr = &event["pull_request"];
    let head = &pr["head"];
    let base = &pr["base"];
    let head_id = positive(&head["repo"]["id"])?;
    let base_id = positive(&base["repo"]["id"])?;
    let external_open_pr = policy::external_pr(
        pr["state"] == "open",
        positive(&event["repository"]["id"])?,
        base_id,
        head_id,
    );
    if !external_open_pr {
        return Err("this gate expects an open, cross-repository PR".into());
    }
    let fork = repo_name(&head["repo"]["full_name"])?;
    let commit = sha(&head["sha"])?;
    let baseline = sha(&base["sha"])?;
    let branch = head["ref"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("missing PR source branch")?;
    let api = format!("repos/{fork}");
    let actions = format!("https://github.com/{fork}/actions");
    let action = match event["action"].as_str() {
        Some("opened") => policy::PrAction::Opened,
        Some("reopened") => policy::PrAction::Reopened,
        Some("edited") => policy::PrAction::Edited,
        _ => policy::PrAction::Other,
    };
    let recovery_links = if matches!(action, policy::PrAction::Edited) {
        let Some(before) = event["changes"]["body"].get("from") else {
            return Ok(ignored_edit());
        };
        let prefix = format!("{actions}/runs/");
        let old = run_links(before.as_str().unwrap_or(""), &prefix);
        let added = run_links(pr["body"].as_str().unwrap_or(""), &prefix)
            .difference(&old)
            .cloned()
            .collect::<BTreeSet<_>>();
        if added.is_empty() {
            return Ok(ignored_edit());
        }
        Some(added)
    } else {
        None
    };
    let runs_path = format!("{api}/actions/workflows/{FILENAME}/runs");
    let list = match read(&[
        &runs_path,
        "-f",
        &format!("head_sha={commit}"),
        "-f",
        &format!("branch={branch}"),
        "-f",
        "per_page=100",
        "--paginate",
        "--slurp",
    ]) {
        Ok(bytes) => serde_json::from_slice::<Value>(&bytes)?,
        Err(_) => {
            return Ok(waiting(format!(
                "Could not read the fork precheck. Check Actions access, sync the workflow from the topic and retry. {actions}"
            )));
        }
    };
    // The combined workflow can also receive PR events in the fork. Select the
    // latest push/manual precheck for this branch independently of those events.
    let pages = list.as_array().ok_or("invalid workflow run pages")?;
    let mut selected = None;
    for page in pages {
        let runs = page["workflow_runs"]
            .as_array()
            .ok_or("invalid workflow run list")?;
        selected = runs.iter().find_map(|run| {
            let source = policy::SourceRun {
                fork: head_id,
                run_repo: run["repository"]["id"].as_u64()?,
                head_repo: run["head_repository"]["id"].as_u64()?,
                same_head: run["head_sha"] == commit,
                same_branch: run["head_branch"] == branch,
                same_workflow: run["path"] == WORKFLOW,
                push_or_dispatch: matches!(
                    run["event"].as_str(),
                    Some("push" | "workflow_dispatch")
                ),
            };
            source.matches().then_some((run, source))
        });
        if selected.is_some() {
            break;
        }
    }
    let Some((run, selected_source)) = selected else {
        if recovery_links.is_some() {
            return Ok(ignored_edit());
        }
        return Ok(waiting(format!(
            "Enable Actions and run the Paper target contribution workflow for {} in your fork. {actions}",
            &commit[..12]
        )));
    };
    let run_id = positive(&run["id"])?;
    let attempt = positive(&run["run_attempt"])?;
    let recovery_allowed = policy::recovery_allowed(
        &action,
        recovery_links.as_ref().is_some_and(|links| {
            links.contains(&run_id.to_string())
                || links.contains(&format!("{run_id}/attempts/{attempt}"))
        }),
    );
    if !recovery_allowed {
        return Ok(ignored_edit());
    }
    let url = format!("{actions}/runs/{run_id}/attempts/{attempt}");
    let run_completed = run["status"] == "completed";
    if !run_completed {
        return Ok(waiting(format!(
            "Fork proof precheck is still pending. Recheck this PR after it finishes. {url}"
        )));
    }
    let run_succeeded = run["conclusion"] == "success";
    if !run_succeeded {
        return Ok(waiting(format!(
            "Fork proof precheck did not pass. Open its log, fix the solution and push again, or rerun a cancelled check. {url}"
        )));
    }
    let file = format!("{api}/contents/{WORKFLOW}");
    let source = read(&[
        &file,
        "-f",
        &format!("ref={commit}"),
        "-H",
        "Accept: application/vnd.github.raw+json",
    ])?;
    let trusted_workflow_bytes = source == expected_workflow;
    if !trusted_workflow_bytes {
        return Ok(waiting(format!(
            "Sync the topic's paper-proof.yml workflow into your branch and run it again. {actions}"
        )));
    }
    let jobs_path = format!("{api}/actions/runs/{run_id}/attempts/{attempt}/jobs?per_page=100");
    let reply: Value = serde_json::from_slice(&read(&[&jobs_path])?)?;
    let jobs = reply["jobs"].as_array().ok_or("invalid workflow jobs")?;
    let mut candidates = jobs.iter().filter(|job| job["name"] == JOB);
    let verified = candidates.next().and_then(|job| {
        let mut markers = job["steps"].as_array()?.iter().filter_map(|step| {
            Some((
                step,
                step["name"].as_str()?.strip_prefix("Verified against ")?,
            ))
        });
        let (step, marker) = markers.next()?;
        let (base, binding) = if let Some(base) = marker.strip_suffix(" without trureturing") {
            (base, "disabled")
        } else {
            let (base, revision) = marker.split_once(" with trureturing ")?;
            if !valid_sha(revision) {
                return None;
            }
            (base, revision)
        };
        policy::Job {
            expected_run: run_id,
            actual_run: job["run_id"].as_u64().unwrap_or_default(),
            expected_attempt: attempt,
            actual_attempt: job["run_attempt"].as_u64().unwrap_or_default(),
            same_head: job["head_sha"] == commit,
            named_precheck: job["name"] == JOB,
            completed: job["status"] == "completed",
            success: job["conclusion"] == "success",
            current_base_step_passed: policy::base_step_passed(
                base == baseline && markers.next().is_none() && candidates.next().is_none(),
                step["status"] == "completed",
                step["conclusion"] == "success",
            ),
        }
        .matches()
        .then_some(binding)
    });
    let Some(upstream_binding) = verified else {
        return Ok(waiting(format!(
            "Run Fork proof precheck against current topic commit {} and recheck this PR. {url}",
            &baseline[..12]
        )));
    };
    let previous = existing_formal(event, commit, baseline, upstream_binding, &mut read)?;
    let dispatch = policy::Evidence {
        external_open_pr,
        recovery_allowed,
        selected_source_run: selected_source.matches(),
        run_completed,
        run_succeeded,
        trusted_workflow_bytes,
        matching_job: verified.is_some(),
    }
    .dispatch(previous.is_some());
    Ok(Decision {
        admitted: dispatch.start,
        existing: dispatch.reuse,
        noop: false,
        upstream_binding: Some(upstream_binding.to_owned()),
        detail: previous.unwrap_or_else(|| {
            format!(
                "Fork proof precheck verified {} against {}. {url}",
                &commit[..12],
                &baseline[..12]
            )
        }),
    })
}

fn main() -> Result<()> {
    let event = serde_json::from_slice(&fs::read(env::var("GITHUB_EVENT_PATH")?)?)?;
    // The caller supplies the protected base checkout as the working directory.
    let decision = match decide(&event, &fs::read(WORKFLOW)?, github) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("{error}");
            waiting("GitHub could not verify the fork precheck for this PR. Check the run log and retry on the same PR.".to_string())
        }
    };
    let mut outputs = fs::OpenOptions::new()
        .append(true)
        .open(env::var("GITHUB_OUTPUT")?)?;
    writeln!(
        outputs,
        "admitted={}\nexisting={}\nnoop={}\ndetail={}\nupstream_binding={}",
        decision.admitted,
        decision.existing,
        decision.noop,
        decision.detail,
        decision.upstream_binding.as_deref().unwrap_or("")
    )?;
    let mut summary = fs::OpenOptions::new()
        .append(true)
        .open(env::var("GITHUB_STEP_SUMMARY")?)?;
    writeln!(summary, "{}", decision.detail)?;
    Ok(())
}

#[cfg(test)]
mod tests;
