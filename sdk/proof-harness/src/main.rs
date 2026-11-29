use mathesis_proof_harness::{ContributionReceipt, Plan, Result};
use std::{path::Path, time::Duration};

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

fn proof_check_failure(error: &str, reason: &str) -> String {
    if reason.trim().is_empty() {
        return error.into();
    }
    // Keep the final Lean error even when dependency output is long. Prefix
    // every untrusted line so it cannot become a GitHub workflow command.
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
        ["verify", plan, workspace, output] => {
            let plan: Plan = read(plan)?;
            let checker = mathesis_verifier::Checker { workspace: workspace.into(),
                scratch: std::env::temp_dir(), timeout: Duration::from_secs(1200) };
            let receipt = mathesis_proof_harness::verify(&plan, &checker).await?;
            if let Some(check)=&receipt.comparison {
                let path=Path::new(output).parent().ok_or("missing receipt directory")?.join("kernel.log");
                std::fs::write(path,&check.report).map_err(|e|e.to_string())?;
            }
            write(output, &receipt)?;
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
        _ => return Err("usage: mathesis-proof-harness prepare <contribute-repo> <target-id> | publish-receipt <GitHub-event.json> | prepare-candidate <packet-dir> <audit.json> <canonical-issue.json> <environment-dir> <output-dir> | plan <git-repo> <GitHub-event.json> <harness-sha> <plan.json> | verify <plan.json> <prepared-workspace> <receipt.json> | aggregate <plan.json> <receipt.json> | targets <git-repo> <revision> <output-directory>".into()),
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
