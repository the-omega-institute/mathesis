//! Native Lean Comparator: source compilation stays inside its sandbox;
//! exported proof terms are compared and replayed by Lean and NanoDa.
#[cfg(target_os = "linux")]
mod export_watch;
mod timing;

use crate::{Result, Shard};
use mathesis_verifier::{Environment, Request, Verdict, digest, solution_digest};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path, process::Stdio, time::Duration};
use tokio::io::AsyncReadExt;

async fn read_output(stream: impl tokio::io::AsyncRead + Unpin) -> Result<Vec<u8>> {
    let mut bytes = vec![];
    stream
        .take(1_048_577)
        .read_to_end(&mut bytes)
        .await
        .map_err(|e| e.to_string())?;
    if bytes.len() > 1_048_576 {
        return Err("Comparator output exceeded its bound".into());
    }
    Ok(bytes)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KernelCheck {
    pub backend: String,
    pub sandboxed: bool,
    pub lean_kernel: bool,
    pub nanoda: bool,
    pub target_digest: String,
    pub solution_digest: String,
    pub toolchain: String,
    pub permitted_axioms: Vec<String>,
    pub report_digest: String,
    #[serde(skip)]
    pub report: String,
}
impl KernelCheck {
    pub fn matches(&self, shard: &Shard) -> bool {
        self.matches_project(&shard.verification, &shard.environment)
    }

    pub(crate) fn matches_project(&self, request: &Request, environment: &Environment) -> bool {
        self.backend == "lean-lake-comparator.v1"
            && self.sandboxed
            && self.lean_kernel
            && self.nanoda
            && self.target_digest == request.target_digest
            && self.solution_digest == solution_digest(&request.solution, &request.modules)
            && self.toolchain == environment.label()
            && self.permitted_axioms == mathesis_verifier::STANDARD_AXIOMS.map(str::to_owned)
            && self.report_digest.len() == 64
            && self.report_digest.bytes().all(|b| b.is_ascii_hexdigit())
    }
}

pub async fn check(shard: &Shard, workspace: &Path, scratch: &Path) -> Result<KernelCheck> {
    check_project(&shard.verification, &shard.environment, workspace, scratch).await
}

pub(crate) async fn check_project(
    request: &Request,
    environment: &Environment,
    workspace: &Path,
    scratch: &Path,
) -> Result<KernelCheck> {
    if !cfg!(target_os = "linux") {
        return Err("public proof verification requires the Linux Comparator sandbox; local target elaboration remains available".into());
    }
    mathesis_verifier::validate_target(&request.target)?;
    let verdict = if environment.libraries.is_empty() {
        mathesis_verifier::preflight_project(&request.solution, &request.modules)?
    } else {
        let verdict = mathesis_verifier::preflight_prepared_project(
            &request.solution,
            &request.modules,
            &environment.libraries,
        )?;
        for source in std::iter::once(&request.solution).chain(request.modules.values()) {
            for module in source
                .lines()
                .filter_map(|line| line.trim_start().strip_prefix("import "))
            {
                let module = module.trim();
                let root = module.split('.').next().unwrap_or_default();
                if let Some(library) = environment
                    .libraries
                    .iter()
                    .find(|lib| lib.roots.iter().any(|r| r == root))
                    && !workspace
                        .join(".lake/packages")
                        .join(&library.name)
                        .join(".lake/build/lib/lean")
                        .join(format!("{}.olean", module.replace('.', "/")))
                        .is_file()
                {
                    return Err(format!("missing prepared dependency: {module}"));
                }
            }
        }
        verdict
    };
    if digest(&request.target) != request.target_digest {
        return Err("target digest mismatch".into());
    }
    let home = std::env::var_os("HOME").ok_or("missing pinned Lean installation")?;
    let sysroot = std::path::PathBuf::from(home)
        .join(".elan/toolchains")
        .join(
            environment
                .lean_toolchain
                .replace('/', "--")
                .replace(':', "---"),
        );
    let bin = sysroot.join("bin");
    if !bin.join("nanoda_bin").is_file() || !bin.join("leanexport").is_file() {
        return Err("the pinned toolchain must include leanexport and NanoDa".into());
    }
    let temporary = tempfile::Builder::new()
        .prefix("proof-kernel-")
        .tempdir_in(scratch)
        .map_err(|e| e.to_string())?;
    let project = temporary.path().join("project");
    let copied = tokio::process::Command::new("/bin/cp")
        .arg("-R")
        .arg(workspace)
        .arg(&project)
        .status()
        .await
        .map_err(|e| e.to_string())?;
    if !copied.success() {
        return Err("could not prepare the isolated comparator workspace".into());
    }
    let mut lakefile =
        std::fs::read_to_string(project.join("lakefile.toml")).map_err(|e| e.to_string())?;
    let mut roots = BTreeSet::from(["Target", "Challenge", "Solution"]);
    for module in request.modules.keys() {
        roots.insert(module.split('.').next().ok_or("invalid helper root")?);
    }
    for root in roots {
        lakefile.push_str(&format!("\n[[lean_lib]]\nname = \"{root}\"\n"));
    }
    std::fs::write(project.join("lakefile.toml"), lakefile).map_err(|e| e.to_string())?;
    std::fs::write(project.join("Target.lean"), &request.target).map_err(|e| e.to_string())?;
    std::fs::write(project.join("Solution.lean"), &request.solution).map_err(|e| e.to_string())?;
    for (module, source) in &request.modules {
        let path = project.join(format!("{}.lean", module.replace('.', "/")));
        std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(path, source).map_err(|e| e.to_string())?;
    }
    let (name, ty) = if verdict == Verdict::Proved {
        ("wishpool_solution", "wishpool_target_prop")
    } else {
        ("wishpool_disproof", "¬ wishpool_target_prop")
    };
    std::fs::write(
        project.join("Challenge.lean"),
        format!(
            "import Lean\nimport Target\n{}\ntheorem {name} : {ty} := by sorry\n",
            crate::TARGET_TYPE_GUARD
        ),
    )
    .map_err(|e| e.to_string())?;
    let configuration = serde_json::json!({"challenge_module":"Challenge","solution_module":"Solution",
        "theorem_names":[name],"permitted_axioms":mathesis_verifier::STANDARD_AXIOMS,
        "enable_nanoda":false,"external_kernels":{"nanoda":[bin.join("nanoda_bin")]}});
    std::fs::write(
        project.join("comparator.json"),
        serde_json::to_vec(&configuration).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    // Lake writes its native phase markers to stdout. Keep them visible
    // before EOF when the supervisor receives stdout through a pipe.
    let mut command = if Path::new("/usr/bin/stdbuf").is_file() {
        let mut line_buffered = tokio::process::Command::new("/usr/bin/stdbuf");
        line_buffered.arg("-oL").arg(bin.join("lake"));
        line_buffered
    } else {
        tokio::process::Command::new(bin.join("lake"))
    };
    command
        .current_dir(&project)
        .env_clear()
        .env("HOME", std::env::var_os("HOME").unwrap())
        .env(
            "PATH",
            format!("{}:/usr/local/bin:/usr/bin:/bin", bin.display()),
        )
        .env("LEAN_SYSROOT", &sysroot)
        .env("TMPDIR", temporary.path())
        .args(["comparator", "--config", "comparator.json"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(binary) = std::env::var_os("COMPARATOR_BWRAP") {
        command.env("COMPARATOR_BWRAP", binary);
    }
    let deadline = Duration::from_secs(1200);
    let mut timing = timing::Timing::new(deadline);
    #[cfg(target_os = "linux")]
    let watch = export_watch::ExportWatch::new(temporary.path()).ok();
    let comparison_started = async {
        #[cfg(target_os = "linux")]
        if let Some(watch) = watch {
            return watch.comparison_started().await.is_ok();
        }
        std::future::pending().await
    };
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let task = async {
        let (mut out, err, status) = tokio::try_join!(
            timing::read_stdout(stdout, &mut timing, comparison_started),
            read_output(stderr),
            async { child.wait().await.map_err(|e| e.to_string()) }
        )?;
        out.extend(err);
        let report = String::from_utf8(out).map_err(|_| "Comparator output is not UTF-8")?;
        if !status.success() {
            return Err(format!(
                "Comparator did not accept this proof: {}",
                report.chars().take(16000).collect::<String>()
            ));
        }
        if !report.contains("Your solution is okay!")
            || !report.contains("nanoda kernel accepts the solution")
            || !report.contains("Lean default kernel accepts the solution")
        {
            return Err(
                "Comparator returned no complete statement/Lean/NanoDa acceptance evidence".into(),
            );
        }
        Ok(report)
    };
    let result = tokio::time::timeout(deadline, task).await;
    let outcome = match &result {
        Ok(Ok(_)) => "accepted",
        Ok(Err(_)) => "failed",
        Err(_) => "deadline",
    };
    let timing = timing.finish(outcome);
    eprintln!("Comparator timing {timing}");
    let report = match result {
        Ok(result) => result?,
        Err(_) => {
            // Reap the supervisor. Bubblewrap also ties its sandbox to its parent.
            child.kill().await.map_err(|error| error.to_string())?;
            return Err(format!(
                "Comparator deadline exceeded
Comparator timing {timing}"
            ));
        }
    };
    Ok(KernelCheck {
        backend: "lean-lake-comparator.v1".into(),
        sandboxed: true,
        lean_kernel: true,
        nanoda: true,
        target_digest: request.target_digest.clone(),
        solution_digest: solution_digest(&request.solution, &request.modules),
        toolchain: environment.label(),
        permitted_axioms: mathesis_verifier::STANDARD_AXIOMS
            .map(str::to_owned)
            .to_vec(),
        report_digest: digest(&report),
        report,
    })
}
