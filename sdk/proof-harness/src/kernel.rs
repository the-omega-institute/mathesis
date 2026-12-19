//! Native Lean Comparator: source compilation stays inside its sandbox;
//! exported proof terms are compared and replayed by the required kernels.
use crate::{Result, Shard};
use mathesis_verifier::named_answer::{CHECKED_THEOREM, CHECKED_TYPE, NamedAnswer};
use mathesis_verifier::{Environment, Request, Verdict, digest, solution_digest};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path, process::Stdio, time::Duration};
use tokio::io::{AsyncRead, AsyncReadExt};

const STREAM_LIMIT: usize = 1024 * 1024;
const LINE_LIMIT: usize = 2048;
const TAIL_LINES_PER_STREAM: usize = 20;
const TAIL_LINE_CHARS: usize = 240;
const TAIL_BYTES: usize = 4 * 1024;

// Some callers print the reason directly, without the CLI's feedback quoting.
fn feedback_line(line: &str) -> String {
    let mut chars = line.chars().peekable();
    let mut clean = String::new();
    while let Some(c) = chars.next() {
        if c == '\u{9b}' || (c == '\x1b' && chars.next_if_eq(&'[').is_some()) {
            // Drop ANSI CSI sequences, including color and cursor controls.
            chars.find(|c| ('@'..='~').contains(c));
        } else if c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
            clean.push(' ');
        } else {
            clean.push(c);
        }
    }
    clean.trim_end().replace("##[", "# #[")
}

fn append_tail(reason: &mut String, stream: &str, raw: &[u8], mut budget: usize) {
    let mut tail = Vec::new();
    for line in String::from_utf8_lossy(raw).lines().rev() {
        let line = feedback_line(line);
        if line.is_empty() {
            continue;
        }
        let excerpt: String = line.chars().take(TAIL_LINE_CHARS).collect();
        let entry = format!("\n{stream}: {excerpt}");
        if entry.len() > budget {
            break;
        }
        budget -= entry.len();
        tail.push(entry);
        if tail.len() == TAIL_LINES_PER_STREAM {
            break;
        }
    }
    reason.extend(tail.into_iter().rev());
}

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
            "Building Solution" | "Building Check" => Some("solution build"),
            "Running nanoda kernel on solution" => Some("NanoDa"),
            "Running Lean default kernel on solution" => Some("Lean kernel"),
            _ if line.starts_with("Exporting #[") && line.ends_with(" from Challenge") => {
                Some("challenge export")
            }
            // Declaration comparison follows the solution export without a marker of its own.
            _ if line.starts_with("Exporting #[")
                && (line.ends_with(" from Solution") || line.ends_with(" from Check")) =>
            {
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
        if let Some(error) = self.first_error.or(stderr.first_error) {
            reason.push_str(&format!("\nFirst Lean error: {}", feedback_line(&error)));
        }
        if self.truncated || stderr.truncated {
            reason.push_str(
                "\nComparator log truncated at 1 MiB per stream. Excerpt from retained output:",
            );
        }
        // Share space equally and leave room for the first error and deadline timing
        // in the CLI's last 6000 characters, even for lossy UTF-8.
        let budget = (TAIL_BYTES - reason.len().min(LINE_LIMIT)) / 2;
        append_tail(&mut reason, "stdout", &self.raw, budget);
        append_tail(&mut reason, "stderr", &stderr.raw, budget);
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Replay {
    Compile,
    Lean,
    LeanAndNanoda,
}

impl Replay {
    fn configuration(self, bin: &Path, module: &str, name: &str) -> serde_json::Value {
        let mut config = serde_json::json!({
            "challenge_module":"Challenge", "solution_module":module,
            "theorem_names":[name], "permitted_axioms":mathesis_verifier::STANDARD_AXIOMS,
            "enable_nanoda":false, "external_kernels":{}
        });
        if self == Self::LeanAndNanoda {
            config["external_kernels"]["nanoda"] = serde_json::json!([bin.join("nanoda_bin")]);
        }
        config
    }

    fn accepts(self, report: &str) -> bool {
        report.contains("Your solution is okay!")
            && report.contains("Lean default kernel accepts the solution")
            && (self == Self::Lean || report.contains("nanoda kernel accepts the solution"))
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

fn backend(named_answer: bool, replayed: bool) -> &'static str {
    match (named_answer, replayed) {
        (false, false) => "lean-compiler.v1",
        (true, false) => "lean-compiler.named-answer.v1",
        (false, true) => "lean-lake-comparator.v1",
        (true, true) => "lean-lake-comparator.named-answer.v1",
    }
}

impl KernelCheck {
    pub(crate) fn from_report(
        request: &Request,
        environment: &Environment,
        named_answer: bool,
        replay: Replay,
        report: String,
    ) -> Self {
        let replayed = replay != Replay::Compile;
        Self {
            backend: backend(named_answer, replayed).into(),
            sandboxed: replayed,
            lean_kernel: replayed,
            nanoda: replay == Replay::LeanAndNanoda,
            target_digest: request.target_digest.clone(),
            solution_digest: solution_digest(&request.solution, &request.modules),
            toolchain: environment.label(),
            permitted_axioms: mathesis_verifier::STANDARD_AXIOMS
                .map(str::to_owned)
                .to_vec(),
            report_digest: digest(&report),
            report,
        }
    }

    pub fn matches(&self, shard: &Shard) -> bool {
        mathesis_verifier::validate_target(&shard.verification.target).is_ok()
            && self.matches_project(
                &shard.verification,
                &shard.environment,
                Replay::LeanAndNanoda,
            )
    }

    pub(crate) fn matches_project(
        &self,
        request: &Request,
        environment: &Environment,
        replay: Replay,
    ) -> bool {
        let Ok(named_answer) = NamedAnswer::from_target(&request.target) else {
            return false;
        };
        let evidence = if self.lean_kernel {
            self.sandboxed && (replay != Replay::LeanAndNanoda || self.nanoda)
        } else {
            replay == Replay::Compile && !self.sandboxed && !self.nanoda
        };
        evidence
            && self.backend == backend(named_answer.is_some(), self.lean_kernel)
            && self.target_digest == request.target_digest
            && self.solution_digest == solution_digest(&request.solution, &request.modules)
            && self.toolchain == environment.label()
            && self.permitted_axioms == mathesis_verifier::STANDARD_AXIOMS.map(str::to_owned)
            && self.report_digest.len() == 64
            && self.report_digest != digest("")
            && self.report_digest.bytes().all(|b| b.is_ascii_hexdigit())
    }
}

pub async fn check(shard: &Shard, workspace: &Path, scratch: &Path) -> Result<KernelCheck> {
    mathesis_verifier::validate_target(&shard.verification.target)?;
    check_project(
        &shard.verification,
        &shard.environment,
        workspace,
        scratch,
        crate::CI_TIMEOUT,
        Replay::LeanAndNanoda,
    )
    .await
    .map_err(|failure| failure.reason)
}

pub(crate) async fn check_project(
    request: &Request,
    environment: &Environment,
    workspace: &Path,
    scratch: &Path,
    deadline: Duration,
    replay: Replay,
) -> std::result::Result<KernelCheck, Failure> {
    if !cfg!(target_os = "linux") {
        return Err("public proof verification requires the Linux Comparator sandbox; local target elaboration remains available".into());
    }
    let named_answer = NamedAnswer::from_target(&request.target)?;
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
    if named_answer.is_some() && verdict != Verdict::Proved {
        return Err("a named answer requires a correctness theorem".into());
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
    if !bin.join("leanexport").is_file() {
        return Err("the pinned toolchain must include leanexport".into());
    }
    if replay == Replay::LeanAndNanoda && !bin.join("nanoda_bin").is_file() {
        return Err("the pinned toolchain must include NanoDa".into());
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
    if named_answer.is_some() {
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
    let (name, ty, solution_module, target_guard) = if let Some(named) = &named_answer {
        std::fs::write(project.join("Check.lean"), named.solution_check())
            .map_err(|e| e.to_string())?;
        (CHECKED_THEOREM, CHECKED_TYPE, "Check", named.target_guard())
    } else if verdict == Verdict::Proved {
        (
            "wishpool_solution",
            "wishpool_target_prop",
            "Solution",
            crate::TARGET_TYPE_GUARD.to_owned(),
        )
    } else {
        (
            "wishpool_disproof",
            "¬ wishpool_target_prop",
            "Solution",
            crate::TARGET_TYPE_GUARD.to_owned(),
        )
    };
    std::fs::write(
        project.join("Challenge.lean"),
        format!("import Lean\nimport Target\n{target_guard}\ntheorem {name} : {ty} := by sorry\n"),
    )
    .map_err(|e| e.to_string())?;
    let configuration = replay.configuration(&bin, solution_module, name);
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
    if !replay.accepts(&report) {
        let reason = match replay {
            Replay::Compile | Replay::Lean => {
                "Comparator returned no complete statement/Lean acceptance evidence"
            }
            Replay::LeanAndNanoda => {
                "Comparator returned no complete statement/Lean/NanoDa acceptance evidence"
            }
        };
        return Err(stdout.failed(stderr, reason));
    }
    stdout.finish_timing("accepted");
    Ok(KernelCheck::from_report(
        request,
        environment,
        named_answer.is_some(),
        replay,
        report,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparator_runs_and_requires_only_the_selected_external_kernel() {
        let lean = "Lean default kernel accepts the solution\nYour solution is okay!";
        let both = format!("nanoda kernel accepts the solution\n{lean}");
        for replay in [Replay::Lean, Replay::LeanAndNanoda] {
            let config = replay.configuration(Path::new("/bin"), "Check", CHECKED_THEOREM);
            assert_eq!(config["enable_nanoda"], false);
            assert_eq!(config["solution_module"], "Check");
            let expected = match replay {
                Replay::Compile | Replay::Lean => serde_json::json!({}),
                Replay::LeanAndNanoda => serde_json::json!({"nanoda":["/bin/nanoda_bin"]}),
            };
            assert_eq!(config["external_kernels"], expected);
            assert_eq!(replay.accepts(lean), replay == Replay::Lean);
            assert!(replay.accepts(&both));
            assert!(!replay.accepts("nanoda kernel accepts the solution\nYour solution is okay!"));
            assert!(!replay.accepts("Lean default kernel accepts the solution"));
        }
    }

    #[test]
    fn shows_both_streams_without_a_located_error() {
        let mut stdout = Output::default();
        let mut stderr = Output::default();
        stdout.capture(b"Building Solution\n\nStack overflow\n  in elaboration\n \t\n");
        stderr.capture(b"error: build failed\r\nerror: Child exited with 1");
        assert_eq!(
            stdout.failed(stderr, "Comparator failed").reason,
            "Comparator failed (last reported phase: solution build).\n\
             stdout: Building Solution\nstdout: Stack overflow\nstdout:   in elaboration\n\
             stderr: error: build failed\nstderr: error: Child exited with 1"
        );
    }

    #[test]
    fn preserves_raw_failure_output_beyond_the_summary() {
        let mut stdout = Output::default();
        let mut stderr = Output::default();
        let mut output = b"Building Challenge\nBuilding Solution\n".to_vec();
        output.extend(b"warning: Dep.lean:9:2: unused variable\n".repeat(1000));
        output.extend(b"error: Solution.lean:4:2: Unknown identifier\n");
        output.extend(b"  missing_name\n");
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
                .contains("\nFirst Lean error: error: Solution.lean:4:2: Unknown identifier\n")
        );
        assert!(failure.reason.ends_with(
            "stdout:   missing_name\nstdout: error: Other.lean:3:5: secondary error\nstderr: error: build failed"
        ));
        assert!(!failure.reason.contains("Building Challenge"));
        output.extend(error_output);
        assert_eq!(failure.report.unwrap(), output);
    }

    #[test]
    fn quotes_commands_and_cleans_controls_only_in_feedback() {
        let mut stdout = Output::default();
        let raw = b"Solution.lean:3:1: error: \x1b[31mred\x1b[0m\r##[error]test\n\
                    ::warning::test\x00\t\x7f\xe2\x80\xa8::notice::test\xff";
        stdout.capture(raw);
        let failure = stdout.failed(Output::default(), "Comparator failed");
        assert!(
            failure
                .reason
                .contains("First Lean error: Solution.lean:3:1: error: red")
        );
        assert!(failure.reason.contains("\nstdout: ::warning::test"));
        assert!(!failure.reason.contains("##["));
        for line in failure.reason.lines() {
            assert!(!line.trim_start().starts_with("::"));
            assert!(!line.chars().any(|c| c.is_control() || c == '\u{2028}'));
        }
        assert_eq!(failure.report.unwrap(), raw);
    }

    #[test]
    fn bounds_tail_lines_characters_and_bytes_while_keeping_each_end() {
        let mut stdout = Output::default();
        let mut stderr = Output::default();
        stdout.capture(b"old\n");
        stdout.capture(&b"short\n\n".repeat(TAIL_LINES_PER_STREAM - 1));
        stdout.capture(b"last\n");
        let long = "\u{1d4ab}".repeat(TAIL_LINE_CHARS + 1);
        stderr.capture(format!("{long}\n").repeat(TAIL_LINES_PER_STREAM).as_bytes());
        stderr.capture(b"end\n");
        let reason = stdout.failed(stderr, "Comparator failed").reason;
        let (_, tail) = reason.split_once('\n').unwrap();
        assert!(tail.len() < TAIL_BYTES);
        assert!(tail.starts_with("stdout: short"));
        assert!(tail.contains("stdout: last\nstderr: "));
        assert!(tail.ends_with("stderr: end"));
        assert_eq!(tail.matches("stdout: ").count(), TAIL_LINES_PER_STREAM);
        let wide = tail
            .lines()
            .find_map(|s| s.strip_prefix("stderr: "))
            .unwrap();
        assert_eq!(wide.chars().count(), TAIL_LINE_CHARS);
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
        assert!(failure.reason.contains("retained output"));
        assert!(failure.reason.contains("\nstdout: xxx"));
        assert!(failure.reason.contains("\nstderr: xxx"));
        assert!(!failure.reason.contains("stdout: Building Solution"));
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
                b"Building Solution" | b"Building Check" => Some(Self::BuildSolution),
                b"Running nanoda kernel on solution" => Some(Self::Nanoda),
                b"Running Lean default kernel on solution" => Some(Self::LeanKernel),
                b"Your solution is okay!" => Some(Self::Complete),
                line if line.starts_with(b"Exporting #[") && line.ends_with(b" from Challenge") => {
                    Some(Self::ExportChallenge)
                }
                line if line.starts_with(b"Exporting #[")
                    && (line.ends_with(b" from Solution") || line.ends_with(b" from Check")) =>
                {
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
