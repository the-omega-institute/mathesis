//! Native Lean Comparator: source compilation stays inside its sandbox;
//! exported proof terms are compared and replayed by Lean and NanoDa.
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
    check_project(
        &shard.verification,
        &shard.environment,
        workspace,
        scratch,
        crate::CI_TIMEOUT,
    )
    .await
    .map(|(check, _)| check)
    .map_err(|failure| failure.reason)
}

pub(crate) async fn check_project(
    request: &Request,
    environment: &Environment,
    workspace: &Path,
    scratch: &Path,
    deadline: Duration,
) -> std::result::Result<(KernelCheck, mathesis_verifier::PaperTargetForm), Failure> {
    if !cfg!(target_os = "linux") {
        return Err("public proof verification requires the Linux Comparator sandbox; local target elaboration remains available".into());
    }
    use mathesis_verifier::PaperTargetForm;
    let form = mathesis_verifier::validate_paper_target(&request.target)?;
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
    if !crate::paper::policy::answer_direction_allowed(
        form == PaperTargetForm::Answer,
        verdict == Verdict::Proved,
    ) {
        return Err(
            "an answer target requires its value and a positive proof of the frozen predicate"
                .into(),
        );
    }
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
    if form == PaperTargetForm::Answer {
        roots.insert("Check");
    }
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
    let (name, ty, challenge_import, solution_module) = if form == PaperTargetForm::Answer {
        // Both declarations refer to the concrete value in the digest-bound submission.
        // The trusted Check module independently ascribes the exact type to its proof.
        let ty = "_root_.wishpool_answer_spec _root_.wishpool_answer";
        let name = "mathesis_verified_answer";
        let value_guard = mathesis_verifier::ANSWER_VALUE_GUARD;
        std::fs::write(project.join("Check.lean"), format!(
            "import Lean\nimport Target\nimport Solution\n{value_guard}\ntheorem {name} : {ty} := _root_.wishpool_solution\n"
        )).map_err(|e| e.to_string())?;
        (name, ty, "import Solution", "Check")
    } else if verdict == Verdict::Proved {
        ("wishpool_solution", "wishpool_target_prop", "", "Solution")
    } else {
        (
            "wishpool_disproof",
            "¬ wishpool_target_prop",
            "",
            "Solution",
        )
    };
    std::fs::write(
        project.join("Challenge.lean"),
        format!(
            "import Lean\nimport Target\n{challenge_import}\n{}\ntheorem {name} : {ty} := by sorry\n",
            crate::target_guard(form)
        ),
    )
    .map_err(|e| e.to_string())?;
    let configuration = serde_json::json!({"challenge_module":"Challenge","solution_module":solution_module,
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
        .env("TMPDIR", temporary.path())
        .args(["comparator", "--config", "comparator.json"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(binary) = std::env::var_os("COMPARATOR_BWRAP") {
        command.env("COMPARATOR_BWRAP", binary);
    }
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
    Ok((
        KernelCheck {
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
        },
        form,
    ))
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

mod timing {
    use serde::Serialize;
    use std::{
        fs,
        io::Write,
        path::Path,
        time::{Duration, Instant},
    };

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
    #[serde(rename_all = "snake_case")]
    enum Stage {
        Startup,
        Resolve,
        BuildChallenge,
        ExportChallenge,
        BuildSolution,
        ExportSolution,
        ExportAndCompareSolution,
        CompareDeclarations,
        Nanoda,
        LeanKernel,
        Complete,
    }

    impl Stage {
        fn marker(line: &[u8]) -> Option<Self> {
            match line {
                b"Resolving dependencies" => Some(Self::Resolve),
                b"Building Challenge" => Some(Self::BuildChallenge),
                b"Building Solution" => Some(Self::BuildSolution),
                b"Running nanoda kernel on solution" => Some(Self::Nanoda),
                b"Running Lean default kernel on solution" => Some(Self::LeanKernel),
                b"Your solution is okay!" => Some(Self::Complete),
                line if line.starts_with(b"Exporting #[") && line.ends_with(b" from Challenge") => {
                    Some(Self::ExportChallenge)
                }
                line if line.starts_with(b"Exporting #[") && line.ends_with(b" from Solution") => {
                    Some(Self::ExportSolution)
                }
                _ => None,
            }
        }
    }

    #[derive(Serialize)]
    struct Measurement {
        stage: Stage,
        elapsed_ms: u128,
    }

    #[derive(Serialize)]
    pub(super) struct Timing {
        #[serde(skip)]
        start: Instant,
        stages: Vec<Measurement>,
        last_stage: Stage,
        elapsed_ms: u128,
        deadline_ms: u128,
        outcome: &'static str,
        resources: Resources,
    }

    impl Timing {
        pub(super) fn new(deadline: Duration) -> Self {
            Self {
                start: Instant::now(),
                stages: Vec::new(),
                last_stage: Stage::Startup,
                elapsed_ms: 0,
                deadline_ms: deadline.as_millis(),
                outcome: "running",
                resources: Resources::default(),
            }
        }

        fn advance(&mut self, next: Stage) {
            if next <= self.last_stage {
                return;
            }
            let elapsed = self.start.elapsed().as_millis();
            // Without the filesystem event, Lake reports the solution export
            // and comparison as one interval.
            let stage = match (self.last_stage, next) {
                (Stage::ExportSolution, Stage::CompareDeclarations) => Stage::ExportSolution,
                (Stage::ExportSolution, _) => Stage::ExportAndCompareSolution,
                (stage, _) => stage,
            };
            self.stages.push(Measurement {
                stage,
                elapsed_ms: elapsed - self.elapsed_ms,
            });
            self.last_stage = next;
            self.elapsed_ms = elapsed;
            // The host can stop the job before the final timing report is written.
            let progress = serde_json::json!({ "stage": next, "elapsed_ms": elapsed });
            let _ = writeln!(std::io::stderr().lock(), "Comparator progress {progress}");
        }

        pub(super) fn observe(&mut self, line: &[u8]) {
            if let Some(stage) = Stage::marker(line) {
                self.advance(stage);
            }
        }

        pub(super) fn exporting_solution(&self) -> bool {
            self.last_stage == Stage::ExportSolution
        }

        pub(super) fn start_comparison(&mut self) {
            self.advance(Stage::CompareDeclarations);
        }

        pub(super) fn finish(mut self, outcome: &'static str) -> String {
            let elapsed = self.start.elapsed().as_millis();
            if self.last_stage == Stage::ExportSolution {
                self.last_stage = Stage::ExportAndCompareSolution;
            }
            if self.last_stage != Stage::Complete {
                self.stages.push(Measurement {
                    stage: self.last_stage,
                    elapsed_ms: elapsed - self.elapsed_ms,
                });
            }
            self.elapsed_ms = elapsed;
            self.outcome = outcome;
            self.resources = Resources::read();
            serde_json::to_string(&self).expect("Comparator timing is serializable")
        }
    }

    #[derive(Default, Serialize)]
    struct Resources {
        cpu_max: Option<String>,
        memory_max: Option<String>,
        memory_peak_bytes: Option<u64>,
        pids_max: Option<String>,
        oom_kills: Option<u64>,
    }

    impl Resources {
        fn read() -> Self {
            let Ok(membership) = fs::read_to_string("/proc/self/cgroup") else {
                return Self::default();
            };
            let Some(relative) = membership
                .lines()
                .find_map(|line| line.strip_prefix("0::/"))
            else {
                return Self::default();
            };
            let group = Path::new("/sys/fs/cgroup").join(relative);
            let read = |name| {
                fs::read_to_string(group.join(name))
                    .ok()
                    .map(|s| s.trim().to_owned())
            };
            Self {
                cpu_max: read("cpu.max"),
                memory_max: read("memory.max"),
                memory_peak_bytes: read("memory.peak").and_then(|s| s.parse().ok()),
                pids_max: read("pids.max"),
                oom_kills: read("memory.events").and_then(|events| {
                    events
                        .lines()
                        .find_map(|line| line.strip_prefix("oom_kill ")?.parse().ok())
                }),
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::kernel::Output;
        use tokio::io::AsyncWriteExt;

        #[tokio::test]
        async fn timeout_preserves_progress_without_waiting_for_eof() {
            let (mut writer, reader) = tokio::io::duplex(128);
            writer
                .write_all(
                    b"Resolving dependencies\nBuilding Challenge\nBuilding Challenge\nunknown\nExporting #[] from Challenge\n",
                )
                .await
                .unwrap();
            let deadline = Duration::from_millis(10);
            let mut output = Output {
                timing: Some(Timing::new(deadline)),
                ..Output::default()
            };
            assert!(
                tokio::time::timeout(deadline, output.read(reader, std::future::pending()))
                    .await
                    .is_err()
            );
            let timing = output.timing.unwrap().finish("deadline");
            let parsed: serde_json::Value = serde_json::from_str(&timing).unwrap();
            assert_eq!(parsed["last_stage"], "export_challenge");
            assert_eq!(parsed["outcome"], "deadline");
            assert_eq!(parsed["stages"].as_array().unwrap().len(), 4);
        }

        #[test]
        fn records_the_separate_solution_export_when_comparison_start_is_observable() {
            let mut timing = Timing::new(Duration::from_millis(10));
            timing.observe(b"Exporting #[wishpool_solution] from Solution");
            timing.start_comparison();
            assert_eq!(timing.last_stage, Stage::CompareDeclarations);
            assert_eq!(timing.stages.last().unwrap().stage, Stage::ExportSolution);
        }
    }
}

#[cfg(target_os = "linux")]
mod export_watch {
    //! Observe when Lake's v4.35 Comparator reopens the challenge export to
    //! parse it. Both exports are already written at this point. The sandbox
    //! and Comparator commands run as usual, and no export content is read here.
    use rustix::fs::inotify::{self, CreateFlags, ReadFlags, WatchFlags};
    use std::{ffi::CString, io, mem::MaybeUninit, os::fd::OwnedFd, path::Path};
    use tokio::io::{Interest, unix::AsyncFd};

    pub(super) struct ExportWatch(AsyncFd<OwnedFd>);

    impl ExportWatch {
        pub(super) fn new(path: &Path) -> io::Result<Self> {
            let fd = inotify::init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK)?;
            inotify::add_watch(&fd, path, WatchFlags::CREATE | WatchFlags::OPEN)?;
            // SAFETY: The unique OwnedFd stays open and keeps the same identity
            // for the lifetime of the registration.
            let fd = unsafe { AsyncFd::register_with_interest(fd, Interest::READABLE) }
                .map_err(|failure| failure.into_parts().1)?;
            Ok(Self(fd))
        }

        pub(super) async fn comparison_started(self) -> io::Result<()> {
            let mut challenge: Option<CString> = None;
            let mut solution_created = false;
            let mut buffer = [MaybeUninit::uninit(); 4096];
            loop {
                let mut ready = self.0.readable().await?;
                let result = ready.try_io(|fd| {
                    let mut reader = inotify::Reader::new(fd.get_ref(), &mut buffer);
                    loop {
                        let event = reader.next()?;
                        let Some(name) = event.file_name() else {
                            continue;
                        };
                        if !name.to_bytes().starts_with(b"tmp.") {
                            continue;
                        }
                        if event.events().contains(ReadFlags::CREATE) {
                            if challenge.is_none() {
                                challenge = Some(name.to_owned());
                            } else {
                                solution_created = true;
                            }
                        } else if solution_created
                            && challenge.as_deref() == Some(name)
                            && event.events().contains(ReadFlags::OPEN)
                        {
                            return Ok(());
                        }
                    }
                });
                if let Ok(result) = result {
                    return result;
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::fs::File;
        use std::time::Duration;

        #[tokio::test]
        async fn observes_challenge_reopen_after_both_exports_exist() {
            let dir = tempfile::tempdir().unwrap();
            let watch = ExportWatch::new(dir.path()).unwrap();
            let challenge = dir.path().join("tmp.challenge");
            let _challenge = File::create(&challenge).unwrap();
            let _solution = File::create(dir.path().join("tmp.solution")).unwrap();
            let _compare = File::open(challenge).unwrap();
            tokio::time::timeout(Duration::from_secs(1), watch.comparison_started())
                .await
                .unwrap()
                .unwrap();
        }
    }
}
