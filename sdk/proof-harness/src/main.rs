use mathesis_proof_harness::{ContributionReceipt, Plan, Result, kernel::KernelCheck, paper};
use std::path::Path;

fn read<T: serde::de::DeserializeOwned>(path: &str) -> Result<T> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() > 64 * 1024 * 1024 {
        return Err("input exceeds 64 MiB".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}
fn write<T: serde::Serialize>(path: &str, value: &T) -> Result<()> {
    std::fs::write(
        path,
        serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

fn write_kernel_log(
    output: &str,
    comparison: Option<&KernelCheck>,
    failure_log: Option<&[u8]>,
) -> Result<()> {
    if let Some(log) = comparison
        .map(|check| check.report.as_bytes())
        .or(failure_log)
    {
        std::fs::write(Path::new(output).with_file_name("kernel.log"), log)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn proof_check_failure(error: &str, reason: &str) -> String {
    if reason.trim().is_empty() {
        return error.into();
    }
    // Prefix each untrusted line so it cannot become a GitHub workflow command.
    let tail: String = reason.chars().rev().take(6000).collect();
    let tail: String = tail.chars().rev().collect();
    let feedback = tail
        .lines()
        .map(|line| {
            format!(
                "  | {}",
                line.chars()
                    .filter(|c| !c.is_control() || *c == '\t')
                    .collect::<String>()
                    .replace("##[", "# #[")
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!("{error}\n\nProof checker feedback:\n{feedback}")
}

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("mathesis-proof-harness: {error}");
        std::process::exit(1);
    }
}
async fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["preparation-check"] {
        use std::io::Read;
        let mut bytes = Vec::new();
        std::io::stdin()
            .take(40 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() > 40 * 1024 * 1024 {
            return Err("preparation check exceeds 40 MiB".into());
        }
        let value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        println!("{}", mathesis_proof_harness::preparation::decide(&value)?);
        return Ok(());
    }
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["paper-source-review", repo, revision, id] => {
            paper::source_review(Path::new(repo), revision, id)?;
        },
        ["paper-history-plan", repo, event, harness, output, original] => {
            write(output, &paper::replay_plan(Path::new(repo), &read(event)?, harness, &read(original)?)?)?;
        },
        ["paper-history-plan", repo, event, harness, output] => {
            write(output, &paper::historical_plan(Path::new(repo), &read(event)?, harness)?)?;
        },
        ["prepare-candidate", packet, audit, canonical, environment, output] => {
            mathesis_proof_harness::preparation::stage_candidate(Path::new(packet), Path::new(audit), Path::new(canonical), Path::new(environment), Path::new(output))?;
        },
        ["prepare", repo, id] => { mathesis_proof_harness::workspace::prepare(Path::new(repo), id)?; },
        ["publish-receipt", event] => {
            let event = read(event)?;
            mathesis_proof_harness::publisher::run(&mut mathesis_proof_harness::publisher::Gh, &event)?;
        },
        ["scaffold", destination, revision, maintainer] => mathesis_proof_harness::scaffold::scaffold(Path::new(destination),revision,maintainer)?,
        ["plan", repo, event, harness, output] => {
            let event:serde_json::Value=read(event)?;
            let identity = mathesis_proof_harness::identity(&event, harness)?;
            let plan = mathesis_proof_harness::plan(Path::new(repo), identity)?;
            mathesis_proof_harness::request_backlink(&plan,event["pull_request"]["body"].as_str().unwrap_or_default())?;
            write(output, &plan)?;
            println!("{}", serde_json::json!({"maintenance":plan.maintenance,"targets":plan.shards.iter().map(|s| &s.id).collect::<Vec<_>>()}));
        }
        [verb @ ("maintenance-plan" | "maintenance-confirm"), repo, pull_request, base, head, workflow, harness, path] => {
            use mathesis_proof_harness::{maintenance, publisher::Gh};
            let repo = Path::new(repo);
            let reference = std::env::var("GITHUB_REF").map_err(|_| "missing maintenance dispatch ref")?;
            let branch = reference.strip_prefix("refs/heads/").filter(|name| !name.is_empty()).ok_or("maintenance dispatch requires a branch ref")?;
            let event = std::env::var("GITHUB_EVENT_PATH").map_err(|_| "missing maintenance dispatch event")?;
            let selection = maintenance::Selection { pull_request, base, head, branch, workflow, harness };
            maintenance::validate_dispatch(&selection, &read(&event)?, |name| std::env::var(name).ok())?;
            let plan = if *verb == "maintenance-plan" {
                let plan = maintenance::plan(repo, &selection, &mut Gh)?;
                write(path, &plan)?;
                plan
            } else {
                maintenance::confirm(repo, &selection, &read(path)?, &mut Gh)?
            };
            println!("{}", serde_json::json!({"maintenance":plan.maintenance,"head_sha":plan.identity.head,"base_sha":plan.identity.base,"pull_request":plan.identity.pull_request}));
        }
        ["verify", plan, workspace, output] => {
            let plan: Plan = read(plan)?;
            let checker = mathesis_proof_harness::ci_checker(Path::new(workspace));
            let receipt = mathesis_proof_harness::verify(&plan, &checker).await?;
            write(output, &receipt)?;
            write_kernel_log(output, receipt.comparison.as_ref(), receipt.failure_log.as_deref())?;
            mathesis_proof_harness::aggregate(&plan, std::slice::from_ref(&receipt))
                .map_err(|error| proof_check_failure(&error, &receipt.receipt.reason))?;
        }
        ["aggregate", plan, receipt] => {
            let receipt: ContributionReceipt = read(receipt)?;
            mathesis_proof_harness::aggregate(&read(plan)?, std::slice::from_ref(&receipt))
                .map_err(|error| proof_check_failure(&error, &receipt.receipt.reason))?;
            println!("Independent proof check passed; shared-library integration is separate.");
        }
        ["targets", repo, revision, output] => {
            let (environment, files, sources) = mathesis_proof_harness::targets(Path::new(repo), revision)?;
            std::fs::create_dir_all(output).map_err(|e| e.to_string())?;
            for (id, source) in sources {
                std::fs::write(Path::new(output).join(format!("{id}.lean")), source).map_err(|e| e.to_string())?;
            }
            write(&Path::new(output).join("environment.json").to_string_lossy(), &environment)?;
            write(&Path::new(output).join("environment-files.json").to_string_lossy(), &files)?;
        }
        ["elaborate", directory, workspace] => { mathesis_proof_harness::elaborate(Path::new(directory),Path::new(workspace)).await?; },
        ["elaborate", directory, workspace, output] => {
            let receipt = mathesis_proof_harness::elaborate(Path::new(directory),Path::new(workspace)).await?;
            write(output, &receipt)?;
        },
        ["self-test", workspace] => mathesis_proof_harness::self_test(Path::new(workspace)).await?,
        ["paper-init", destination, repository, branch, revision] => paper::install::init(
            Path::new(destination), repository, branch, revision, paper::install::Profile::Mathlib,
        )?,
        ["paper-init", destination, repository, branch, revision, profile] => paper::install::init(
            Path::new(destination), repository, branch, revision, profile.parse()?,
        )?,
        ["paper-init", destination, repository, branch, revision, profile, "--fork-precheck"] => paper::install::init_with_fork(
            Path::new(destination), repository, branch, revision, profile.parse()?, true,
        )?,
        ["paper-fork-input", repo, base, head, revision, output] => {
            write(output, &paper::fork::input(Path::new(repo), base, head, revision)?)?;
        },
        ["paper-fork-verify", input, workspace] => {
            let checker = mathesis_proof_harness::ci_checker(Path::new(workspace));
            paper::fork::verify(&read(input)?, &checker).await
                .map_err(|reason| proof_check_failure("fork proof precheck failed", &reason))?;
        },
        ["paper-prepare", repo, id] => { paper::prepare(Path::new(repo), id)?; },
        ["paper-init-at-location", destination, location, branch, revision, profile] => {
            paper::install::init_at_location(Path::new(destination), &read(location)?, branch, revision, profile.parse()?)?;
        },
        ["paper-plan", repo, event, revision, output] => {
            let plan = paper::plan(Path::new(repo), &read(event)?, revision)?;
            write(output, &plan)?;
        },
        ["paper-plan", repo, event, revision, output, upstream] => {
            let plan = paper::plan_with_precheck(Path::new(repo), &read(event)?, revision, Some(upstream))?;
            write(output, &plan)?;
        },
        ["paper-base-context", output] => {
            println!("{}", serde_json::to_string(&paper::base_image::context(Path::new(output))?).map_err(|e| e.to_string())?);
        }
        ["paper-base-image", context] => {
            if let Some(image) = paper::base_image::select(Path::new(context))? {
                println!("{image}");
            }
        }
        ["paper-foundation", repo, revision, output, input] => {
            paper::contribution_foundation(Path::new(repo), revision, Path::new(output), &read(input)?)?;
        },
        ["paper-foundation", repo, revision, output] => {
            paper::foundation(Path::new(repo), revision, Path::new(output))?;
        },
        ["paper-targets", repo, revision, output] => {
            paper::targets(Path::new(repo), revision, Path::new(output))?;
        },
        ["paper-elaborate", directory, workspace, output] => {
            write(output, &paper::elaborate(Path::new(directory), Path::new(workspace)).await?)?;
        },
        ["paper-formulas", directory, workspace, output] => {
            write(output, &paper::formulas(Path::new(directory), Path::new(workspace)).await?)?;
        },
        ["paper-verify", plan, workspace, output] => {
            let plan: paper::Plan = read(plan)?;
            let checker = mathesis_proof_harness::ci_checker(Path::new(workspace));
            let receipt = paper::verify(&plan, &checker).await?;
            write(output, &receipt)?;
            write_kernel_log(output, receipt.comparison.as_ref(), receipt.failure_log.as_deref())?;
            paper::aggregate(&plan, &receipt)
                .map_err(|error| proof_check_failure(&error, &receipt.receipt.reason))?;
        },
        ["paper-aggregate", plan, receipt] => {
            let receipt: paper::ContributionReceipt = read(receipt)?;
            let outcome = paper::aggregate(&read(plan)?, &receipt)
                .map_err(|error| proof_check_failure(&error, &receipt.receipt.reason))?;
            println!("{}", outcome.as_str());
        },
        ["paper-publish", event, repository, revision] => {
            mathesis_proof_harness::publisher::run_paper(
                &mut mathesis_proof_harness::publisher::Gh, &read(event)?, repository, revision,
            )?;
        },
        ["paper-recovery-workflow", publisher_revision] => {
            print!("{}", paper::install::recovery_workflow(publisher_revision)?);
        },
        ["paper-recovery-inspect", git_repo, repository, run] => {
            let record = mathesis_proof_harness::publisher::inspect_paper_recovery(
                &mut mathesis_proof_harness::publisher::Gh, Path::new(git_repo), repository, run,
            )?;
            println!("{record}");
        },
        ["paper-publish", event, repository, "--recover-proof", git_repo] => {
            let event_name = std::env::var("GITHUB_EVENT_NAME").unwrap_or_default();
            let workflow_ref = std::env::var("GITHUB_WORKFLOW_REF").unwrap_or_default();
            mathesis_proof_harness::publisher::run_paper_recovery(
                &mut mathesis_proof_harness::publisher::Gh, &read(event)?, repository, Path::new(git_repo),
                &event_name, &workflow_ref,
            )?;
        },
        ["paper-location", repository, revision, output] => {
            let location = mathesis_proof_harness::publisher::authenticate_paper_location(
                &mut mathesis_proof_harness::publisher::Gh, repository, revision)?;
            write(output, &location)?;
        },
        ["paper-self-test", workspace] => paper::self_test(Path::new(workspace)).await?,
        _ => return Err("usage: mathesis-proof-harness <command> …\nPaper repositories: paper-init <destination> <owner/repo> <default-branch> <harness-sha> [mathlib|trureturing] [--fork-precheck], paper-fork-input, paper-fork-verify, paper-prepare <repo> <target-id>, paper-plan, paper-foundation, paper-targets, paper-elaborate, paper-formulas, paper-verify, paper-aggregate, paper-publish, paper-recovery-workflow, paper-recovery-inspect, paper-self-test\nShared requests: prepare, publish-receipt, prepare-candidate, plan, verify, aggregate, targets, elaborate, self-test".into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::proof_check_failure;

    #[test]
    fn rejected_proof_feedback_keeps_the_real_error_without_workflow_commands() {
        let reason = format!(
            "{}\n::error::untrusted annotation\n##[error]legacy annotation\nerror: theorem statement does not match: α\n",
            "dependency output\n".repeat(2000)
        );
        let message = proof_check_failure("Independent proof check failed", &reason);
        assert!(message.contains("theorem statement does not match: α"));
        assert!(
            !message
                .lines()
                .any(|line| line.trim_start().starts_with("::"))
        );
        assert!(!message.contains("##["));
        assert!(message.chars().count() < 30_000);
        assert_eq!(proof_check_failure("failure", "  \n"), "failure");
    }
}
