use crate::Result;
use serde::Serialize;
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};
use tokio::io::{AsyncRead, AsyncReadExt};

const OUTPUT_LIMIT: usize = 1_048_576;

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

/// Retain progress while the process runs. Timing markers are advisory and
/// never used to decide whether the proof is accepted.
pub(super) async fn read_stdout(
    mut stream: impl AsyncRead + Unpin,
    timing: &mut Timing,
    comparison_started: impl Future<Output = bool>,
) -> Result<Vec<u8>> {
    let mut report = Vec::new();
    let mut line_start = 0;
    let mut buffer = [0; 8192];
    let mut comparison_started = std::pin::pin!(comparison_started);
    let mut watching = true;
    loop {
        let size = tokio::select! {
            biased;
            observed = &mut comparison_started, if watching && timing.last_stage == Stage::ExportSolution => {
                if observed {
                    timing.advance(Stage::CompareDeclarations);
                }
                watching = false;
                continue;
            }
            result = stream.read(&mut buffer) => result.map_err(|e| e.to_string())?,
        };
        if size == 0 {
            return Ok(report);
        }
        if report.len() + size > OUTPUT_LIMIT {
            return Err("Comparator output exceeded its bound".into());
        }
        let offset = report.len();
        report.extend_from_slice(&buffer[..size]);
        for (index, _) in buffer[..size]
            .iter()
            .enumerate()
            .filter(|&(_, byte)| *byte == b'\n')
        {
            let end = offset + index;
            if let Some(stage) = Stage::marker(&report[line_start..end]) {
                timing.advance(stage);
            }
            line_start = end + 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;

    #[tokio::test]
    async fn timeout_preserves_progress_without_waiting_for_eof() {
        let (mut writer, reader) = tokio::io::duplex(128);
        writer
            .write_all(
                b"Resolving dependencies\nBuilding Challenge\nExporting #[] from Challenge\n",
            )
            .await
            .unwrap();
        let mut timing = Timing::new(Duration::from_millis(10));
        assert!(
            tokio::time::timeout(
                Duration::from_millis(10),
                read_stdout(reader, &mut timing, std::future::pending())
            )
            .await
            .is_err()
        );
        let report = timing.finish("deadline");
        let parsed: serde_json::Value = serde_json::from_str(&report).unwrap();
        assert_eq!(parsed["last_stage"], "export_challenge");
        assert_eq!(parsed["outcome"], "deadline");
        assert_eq!(parsed["stages"].as_array().unwrap().len(), 4);
    }

    #[tokio::test]
    async fn splits_solution_export_when_lake_reopens_the_export_for_comparison() {
        let (mut writer, reader) = tokio::io::duplex(128);
        writer
            .write_all(b"Building Solution\nExporting #[wishpool_solution] from Solution\n")
            .await
            .unwrap();
        let mut timing = Timing::new(Duration::from_millis(10));
        let _ = tokio::time::timeout(
            Duration::from_millis(10),
            read_stdout(reader, &mut timing, std::future::ready(true)),
        )
        .await;
        assert_eq!(timing.last_stage, Stage::CompareDeclarations);
        assert_eq!(timing.stages.last().unwrap().stage, Stage::ExportSolution);
    }
}
