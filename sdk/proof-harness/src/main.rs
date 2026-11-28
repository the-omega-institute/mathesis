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
#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("mathesis-proof-harness: {error}");
        std::process::exit(1);
    }
}
async fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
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
            mathesis_proof_harness::aggregate(&plan, &[receipt])?;
        }
        ["aggregate", plan, receipt] => {
            mathesis_proof_harness::aggregate(&read(plan)?, &[read::<ContributionReceipt>(receipt)?])?;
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
        ["elaborate", directory, workspace] => mathesis_proof_harness::elaborate(Path::new(directory),Path::new(workspace)).await?,
        ["self-test", workspace] => mathesis_proof_harness::self_test(Path::new(workspace)).await?,
        _ => return Err("usage: mathesis-proof-harness plan <git-repo> <GitHub-event.json> <harness-sha> <plan.json> | verify <plan.json> <prepared-workspace> <receipt.json> | aggregate <plan.json> <receipt.json> | targets <git-repo> <revision> <output-directory>".into()),
    }
    Ok(())
}
