use serde::Serialize;
use std::{
    fs,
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
                b"Resolving dependencies\nBuilding Challenge\nExporting #[] from Challenge\n",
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
