use crate::Result;
use std::path::Path;

/// A new consumer repository uses one exact published checker revision. Never
/// execute a moving checker branch or candidate-controlled build scripts.
pub fn scaffold(destination: &Path, revision: &str, maintainer: &str) -> Result<()> {
    if !super::sha(revision) || !super::component(maintainer) || destination.exists() {
        return Err(
            "provide a full checker revision, maintainer login and absent destination".into(),
        );
    }
    let pins: serde_json::Value =
        serde_json::from_str(include_str!("../../catalog/verifier-pins.json"))
            .map_err(|e| e.to_string())?;
    let env = mathesis_verifier::Environment::parse(
        pins["toolchain"].as_str().ok_or("missing verifier pins")?,
    )?;
    let registry = crate::Registry {
        schema: "mathesis.proof-targets.v1".into(),
        environment: env.clone(),
        targets: Default::default(),
    };
    let files = [
        ("README.md",include_str!("../templates/README.md").replace("__HARNESS_REVISION__",revision)),
        ("CONTRIBUTING.md", include_str!("../templates/CONTRIBUTING.md").to_string()),
        (".github/workflows/proof.yml",include_str!("../templates/proof.yml").replace("__HARNESS_REVISION__",revision)),
        (".github/workflows/publish-receipt.yml",include_str!("../templates/publish-receipt.yml").replace("__HARNESS_REVISION__",revision)),
        ("tools/prepare-proof.sh",include_str!("../templates/prepare-proof.sh").into()),
        ("target-priorities.json",format!("{{\"schema\":\"{}\",\"targets\":{{}}}}\n",crate::priority::SCHEMA)),
        ("LICENSE",include_str!("../templates/LICENSE").into()),
        (".github/PULL_REQUEST_TEMPLATE.md","Shared request: https://github.com/the-omega-institute/trureturing-requests/issues/NUMBER\n\nTarget: TARGET_ID\n\nDescribe the proof and helper lemmas. Keep the target, definitions, environment and checks unchanged. Preserve original authorship, citations and licenses.\n".into()),
        (".github/CODEOWNERS",format!("# Proof submissions use the fixed target and checker.\n/.github/ @{maintainer}\n/environment/ @{maintainer}\n/targets/ @{maintainer}\n/targets.json @{maintainer}\n/target-priorities.json @{maintainer}\n/curation/ @{maintainer}\n/preparation/ @{maintainer}\n/tools/ @{maintainer}\n/.gitignore @{maintainer}\n/LICENSE @{maintainer}\n/README.md @{maintainer}\n/CONTRIBUTING.md @{maintainer}\n/AGENTS.md @{maintainer}\n")),
        ("AGENTS.md","Work on one ready target from targets.json. Read its mathematical review and original source. Change only proofs/<id>/Solution.lean and proofs/<id>/Modules/**/*.lean. Do not change the problem, environment or checks to make a proof pass. Never claim success without the independent checker receipt. Keep original authorship, licenses and citations. Claim and discuss the existing shared request; do not create duplicate tasks.\n".into()),
        ("environment/lean-toolchain",format!("{}\n",env.lean_toolchain)),
        ("environment/lakefile.toml",pins["mathlib_lakefile"].as_str().ok_or("missing Lake config")?.into()),
        ("environment/lake-manifest.json",format!("{}\n",serde_json::to_string_pretty(&pins["mathlib_manifest"]).map_err(|e|e.to_string())?)),
        ("targets.json",format!("{}\n",serde_json::to_string_pretty(&registry).map_err(|e|e.to_string())?)),
        (".gitignore",".proof-work/\n.lake/\n*.olean\n*.ilean\n*.setup.json\n*.log\n.DS_Store\n".into()),
    ];
    for (path, text) in files {
        let path = destination.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())?;
    }
    Ok(())
}
