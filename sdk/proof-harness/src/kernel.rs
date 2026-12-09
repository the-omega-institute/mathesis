//! Native Lean Comparator: source compilation stays inside its sandbox;
//! exported proof terms are compared and replayed by Lean and NanoDa.
#[cfg(target_os = "linux")]
mod export_watch;
mod timing;

use crate::{Result, Shard};
use mathesis_verifier::{Environment, Request, Verdict, digest, solution_digest};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path, process::Stdio, time::Duration};
use tokio::io::{AsyncRead, AsyncReadExt};

const STREAM_LIMIT: usize = 1024 * 1024;
const LINE_LIMIT: usize = 2048;

#[derive(Default)]
struct Output {
    raw: Vec<u8>,
    truncated: bool,
    line: Vec<u8>,
    phase: Option<&'static str>,
    first_error: Option<String>,
    timing: Option<timing::Timing>,
}

impl Output {
    async fn read(
        &mut self,
        mut stream: impl AsyncRead + Unpin,
        comparison_started: impl Future<Output = bool>,
    ) -> Result<()> {
        let mut buffer = [0; 8192];
        let mut comparison_started = std::pin::pin!(comparison_started);
        let mut watching = true;
        loop {
            let count = tokio::select! {
                biased;
                observed = &mut comparison_started,
                    if watching && self.timing.as_ref().is_some_and(timing::Timing::exporting_solution) => {
                        if observed {
                            self.timing.as_mut().unwrap().start_comparison();
                            self.phase = Some("declaration comparison");
                        }
                        watching = false;
                        continue;
                    }
                read = stream.read(&mut buffer) => read.map_err(|e| e.to_string())?,
            };
            if count == 0 {
                break;
            }
            self.capture(&buffer[..count]);
        }
        self.finish_line();
        Ok(())
    }

    fn capture(&mut self, bytes: &[u8]) {
        let retained = bytes.len().min(STREAM_LIMIT - self.raw.len());
        self.raw.extend_from_slice(&bytes[..retained]);
        self.truncated |= retained < bytes.len();
        // Keep draining and looking for a diagnostic after the raw artifact fills.
        for chunk in bytes.split_inclusive(|&byte| byte == b'\n') {
            let end = chunk.ends_with(b"\n");
            let chunk = if end {
                &chunk[..chunk.len() - 1]
            } else {
                chunk
            };
            self.line
                .extend_from_slice(&chunk[..chunk.len().min(LINE_LIMIT - self.line.len())]);
            if end {
                self.finish_line();
            }
        }
    }

    fn finish_line(&mut self) {
        if let Some(timing) = &mut self.timing {
            timing.observe(&self.line);
        }
        let line = String::from_utf8_lossy(&self.line);
        let line = line.trim_end();
        self.phase = match line {
            "Resolving dependencies" => Some("dependency resolution"),
            "Building Challenge" => Some("challenge build"),
            "Building Solution" => Some("solution build"),
            "Running nanoda kernel on solution" => Some("NanoDa"),
            "Running Lean default kernel on solution" => Some("Lean kernel"),
            _ if line.starts_with("Exporting #[") && line.ends_with(" from Challenge") => {
                Some("challenge export")
            }
            // Declaration comparison follows the solution export without a marker of its own.
            _ if line.starts_with("Exporting #[") && line.ends_with(" from Solution") => {
                Some("solution export or declaration comparison")
            }
            _ => self.phase,
        };
        let lake_error = line.strip_prefix("error: ");
        if self.first_error.is_none()
            && let Some((path, location)) = lake_error.unwrap_or(line).split_once(".lean:")
            && !path.is_empty()
            && !path.contains(": ")
            && let Some((line_number, rest)) = location.split_once(':')
            && let Some((column, message)) = rest.split_once(':')
            && line_number.parse::<u64>().is_ok()
            && column.parse::<u64>().is_ok()
            && (lake_error.is_some()
                || message.starts_with(" error:")
                || message.starts_with(" error("))
        {
            self.first_error = Some(line.to_owned());
        }
        self.line.clear();
    }

    fn finish_timing(&mut self, outcome: &'static str) -> Option<String> {
        let timing = self.timing.take()?.finish(outcome);
        eprintln!("Comparator timing {timing}");
        Some(timing)
    }

    fn failed(mut self, mut stderr: Self, cause: &str) -> Failure {
        self.finish_line();
        stderr.finish_line();
        self.finish_timing("failed");
        let phase = self.phase.unwrap_or("Comparator startup");
        let mut reason = format!("{cause} (last reported phase: {phase}).");
        let truncated = self.truncated || stderr.truncated;
        if let Some(error) = self.first_error.or(stderr.first_error) {
            reason.push_str(&format!("\nFirst Lean error: {error}"));
        } else if !truncated {
            let last_line = if stderr.raw.is_empty() {
                &self.raw
            } else {
                &stderr.raw
            };
            let output = String::from_utf8_lossy(last_line);
            if let Some(line) = output.lines().rev().find(|line| !line.trim().is_empty()) {
                let excerpt: String = line.chars().take(512).collect();
                reason.push_str(&format!("\nFinal output: {excerpt}"));
            }
        }
        if truncated {
            reason.push_str("\nComparator log truncated at 1 MiB per stream.");
        }
        self.raw.extend(stderr.raw);
        Failure {
            reason,
            report: Some(self.raw),
        }
    }
}

pub(crate) struct Failure {
    pub reason: String,
    pub report: Option<Vec<u8>>,
}

impl From<String> for Failure {
    fn from(reason: String) -> Self {
        Self {
            reason,
            report: None,
        }
    }
}

impl From<&str> for Failure {
    fn from(reason: &str) -> Self {
        reason.to_owned().into()
    }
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
    check_project(&shard.verification, &shard.environment, workspace, scratch)
        .await
        .map_err(|failure| failure.reason)
}

pub(crate) async fn check_project(
    request: &Request,
    environment: &Environment,
    workspace: &Path,
    scratch: &Path,
) -> std::result::Result<KernelCheck, Failure> {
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
                    return Err(format!("missing prepared dependency: {module}").into());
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
    // Flush the pinned Lake's stdout phase markers while the pipe is open.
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
        // Lake parses both exports before spawning the kernels. Promptly
        // reclaim that freed memory under the shared container limit.
        .env("MIMALLOC_PURGE_DELAY", "0")
        .env("TMPDIR", temporary.path())
        .args(["comparator", "--config", "comparator.json"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(binary) = std::env::var_os("COMPARATOR_BWRAP") {
        command.env("COMPARATOR_BWRAP", binary);
    }
    let deadline = Duration::from_secs(1200);
    let mut stdout = Output {
        timing: Some(timing::Timing::new(deadline)),
        ..Output::default()
    };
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
    let mut stderr = Output::default();
    let stdout_pipe = child.stdout.take().unwrap();
    let stderr_pipe = child.stderr.take().unwrap();
    let task = async {
        let (_, _, status) = tokio::try_join!(
            stdout.read(stdout_pipe, comparison_started),
            stderr.read(stderr_pipe, std::future::pending()),
            async { child.wait().await.map_err(|e| e.to_string()) }
        )?;
        Ok::<_, String>(status)
    };
    let status = match tokio::time::timeout(deadline, task).await {
        Ok(Ok(status)) => status,
        incomplete => {
            let expired = incomplete.is_err();
            let timing = expired.then(|| stdout.finish_timing("deadline")).flatten();
            let cleanup = child.kill().await;
            let mut cause = match incomplete {
                Ok(Err(error)) => format!("Could not collect Comparator output: {error}"),
                _ => "Comparator deadline exceeded".into(),
            };
            if let Err(error) = cleanup {
                cause.push_str(&format!("; could not stop Comparator: {error}"));
            }
            let mut failure = stdout.failed(stderr, &cause);
            if let Some(timing) = timing {
                failure.reason.push_str(&format!(
                    "
Comparator timing {timing}"
                ));
            }
            return Err(failure);
        }
    };
    let cause = if !status.success() {
        Some(format!("Comparator did not accept this proof ({status})"))
    } else if stdout.truncated || stderr.truncated {
        Some("Comparator output exceeded its bound".into())
    } else {
        None
    };
    if let Some(cause) = cause {
        return Err(stdout.failed(stderr, &cause));
    }
    // Retain the existing stdout-then-stderr byte order for the proof digest.
    let mut bytes = stdout.raw.clone();
    bytes.extend_from_slice(&stderr.raw);
    let Ok(report) = String::from_utf8(bytes) else {
        return Err(stdout.failed(stderr, "Comparator output is not UTF-8"));
    };
    if !report.contains("Your solution is okay!")
        || !report.contains("nanoda kernel accepts the solution")
        || !report.contains("Lean default kernel accepts the solution")
    {
        return Err(stdout.failed(
            stderr,
            "Comparator returned no complete statement/Lean/NanoDa acceptance evidence",
        ));
    }
    stdout.finish_timing("accepted");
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_raw_failure_output_beyond_the_summary() {
        let mut stdout = Output::default();
        let mut stderr = Output::default();
        let mut output = b"Building Challenge\nBuilding Solution\n".to_vec();
        output.extend(b"warning: Dep.lean:9:2: unused variable\n".repeat(1000));
        output.extend(b"error: Solution.lean:4:2: Unknown identifier\n");
        output.extend(b"error: Other.lean:3:5: secondary error\n");
        let error_output = b"error: build failed\n";
        for chunk in output.chunks(31) {
            stdout.capture(chunk);
        }
        stderr.capture(error_output);
        let failure = stdout.failed(
            stderr,
            "Comparator did not accept this proof (exit status: 1)",
        );
        assert!(failure.reason.contains("solution build"));
        assert!(failure.reason.contains("exit status: 1"));
        assert!(
            failure
                .reason
                .contains("Solution.lean:4:2: Unknown identifier")
        );
        assert!(!failure.reason.contains("secondary error"));
        assert!(failure.reason.len() < 300);
        output.extend(error_output);
        assert_eq!(failure.report.unwrap(), output);
    }

    #[test]
    fn scans_for_a_diagnostic_beyond_the_artifact_bound() {
        let mut stdout = Output::default();
        let mut stderr = Output::default();
        let flood = vec![b'x'; STREAM_LIMIT + 19];
        stdout.capture(&flood);
        stdout.capture(b"\nBuilding Solution\n");
        stderr.capture(&flood);
        stderr.capture(b"\nModules/Proof.lean:12:5: error(lean.unknownIdentifier): unknown name");
        let failure = stdout.failed(stderr, "Comparator failed");
        assert!(failure.reason.contains("solution build"));
        assert!(failure.reason.contains("Modules/Proof.lean:12:5"));
        assert!(failure.reason.contains("log truncated"));
        assert_eq!(failure.report.unwrap(), vec![b'x'; 2 * STREAM_LIMIT]);
    }
}
