use super::{PROOF_WORKFLOW, PUBLISH_WORKFLOW, REGISTRY, REGISTRY_SCHEMA, Registry};
use crate::{Result, Tree};
use mathesis_verifier::Environment;
use serde_json::Value;
use std::{collections::BTreeMap, fs, io::Write, path::Path, str::FromStr};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Mathlib,
    Trureturing,
}

impl FromStr for Profile {
    type Err = String;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "mathlib" => Ok(Self::Mathlib),
            "trureturing" => Ok(Self::Trureturing),
            _ => Err("choose the mathlib or trureturing paper profile".into()),
        }
    }
}

pub(super) struct Foundation {
    pub environment: Environment,
    pub files: BTreeMap<String, String>,
}

/// Take pins and the existing library declaration from the same source used
/// by the independent verifier. The proof image needs just the selected smoke
/// module and its imports, so the initial profile does not build all of D5.
pub(super) fn profile(profile: Profile) -> Result<Foundation> {
    let pins: Value = super::json(include_str!("../../../catalog/verifier-pins.json"))?;
    let label = pins["toolchain"].as_str().ok_or("missing verifier pins")?;
    let mut environment = Environment::parse(label)?;
    let (lakefile, manifest) = match profile {
        Profile::Mathlib => (&pins["mathlib_lakefile"], &pins["mathlib_manifest"]),
        Profile::Trureturing => (&pins["inputs"]["lakefile.toml"], &pins["lake_manifest"]),
    };
    let mut files = BTreeMap::from([
        (
            "lean-toolchain".into(),
            format!("{}\n", environment.lean_toolchain),
        ),
        (
            "lakefile.toml".into(),
            lakefile
                .as_str()
                .ok_or("missing pinned Lake configuration")?
                .into(),
        ),
        (
            "lake-manifest.json".into(),
            format!(
                "{}\n",
                serde_json::to_string_pretty(manifest).map_err(|e| e.to_string())?
            ),
        ),
    ]);
    if profile == Profile::Trureturing {
        let declaration = pins["inputs"][mathesis_verifier::LIBRARIES_FILE]
            .as_str()
            .ok_or("missing pinned library declaration")?;
        let fixture: Value = super::json(include_str!(
            "../../../../infra/verifier/library-proof.json"
        ))?;
        files.insert(mathesis_verifier::LIBRARIES_FILE.into(), declaration.into());
        files.insert(
            "library-module.txt".into(),
            format!(
                "{}\n",
                fixture["module"]
                    .as_str()
                    .ok_or("missing library smoke module")?
            ),
        );
        // Reuse the verifier's manifest/declaration resolver on the pinned data.
        environment.libraries =
            mathesis_verifier::parse_libraries(declaration.as_bytes(), manifest)?;
    }
    Ok(Foundation { environment, files })
}

pub(super) fn profile_for(environment: &Environment) -> Result<Foundation> {
    let name = if environment.libraries.is_empty() {
        Profile::Mathlib
    } else {
        Profile::Trureturing
    };
    let foundation = profile(name)?;
    if foundation.environment != *environment {
        return Err("paper environment differs from the checker-pinned Mathlib or prepared Trureturing profile".into());
    }
    Ok(foundation)
}

// Reproduce the installer's paper kernel selection in every trusted checker build.
fn checker_build(workflow: String) -> String {
    use crate::kernel::Replay;
    let feature = match super::REPLAY {
        Replay::Compile => return workflow.replace("__REPLAY_ENABLED__", "false"),
        Replay::Lean => "enable_lean_replay",
        Replay::LeanAndNanoda => "enable_nanoda",
    };
    workflow.replace("__REPLAY_ENABLED__", "true").replace(
        "cargo build --locked --release",
        &format!("cargo build --locked --release --features {feature}"),
    )
}

pub(crate) fn workflows(revision: &str) -> [(&'static str, String); 2] {
    [
        (
            PROOF_WORKFLOW,
            checker_build(
                include_str!("../../templates/paper/proof.yml")
                    .replace("__HARNESS_REVISION__", revision),
            ),
        ),
        (
            PUBLISH_WORKFLOW,
            checker_build(
                include_str!("../../templates/paper/publish.yml")
                    .replace("__HARNESS_REVISION__", revision),
            ),
        ),
    ]
}

pub const RECOVERY_WORKFLOW: &str = ".github/workflows/paper-proof-recovery.yml";

/// Render the opt-in owner workflow without replacing either checker-pinned file.
pub fn recovery_workflow(publisher_revision: &str) -> Result<String> {
    if !crate::sha(publisher_revision) {
        return Err("paper recovery requires a full Mathesis publisher commit".into());
    }
    Ok(checker_build(
        include_str!("../../templates/paper/recovery.yml")
            .replace("__PUBLISHER_REVISION__", publisher_revision),
    ))
}

/// Opted-in papers share the formal job steps with ordinary paper installations.
pub(crate) fn gated_workflow(revision: &str) -> String {
    const RUNNER: &str = "    runs-on: ubuntu-24.04\n";
    let (_, steps) = include_str!("../../templates/paper/proof.yml")
        .split_once(RUNNER)
        .expect("the canonical paper workflow contains its formal job");
    checker_build(
        format!(
            "{}{RUNNER}{steps}{}",
            include_str!("../../templates/paper/fork-admission.yml").replace(
                "__PUBLICATION_FILTER__",
                &include_str!("../../templates/paper/publication.jq")
                    .trim_end()
                    .replace('\n', "\n              "),
            ),
            include_str!("../../templates/paper/fork-precheck.yml")
        )
        .replace("__HARNESS_REVISION__", revision),
    )
}

fn gated_publisher(revision: &str) -> String {
    const STEPS: &str = "    steps:\n";
    const GUARDED_STEP: &str = "      - if: github.event_name == 'workflow_dispatch' || steps.origin.outputs.produced == 'true'\n        ";
    let (publisher, steps) = include_str!("../../templates/paper/publish.yml")
        .split_once(STEPS)
        .expect("the paper publisher contains its steps");
    checker_build(
        format!(
            "{publisher}{STEPS}{}{}",
            include_str!("../../templates/paper/fork-publish-step.yml").replace(
                "__RECEIPT_FILTER__",
                &include_str!("../../templates/paper/receipt.jq")
                    .trim_end()
                    .replace('\n', "\n              "),
            ),
            steps.replace("      - ", GUARDED_STEP)
        )
        .replace("__HARNESS_REVISION__", revision),
    )
}

/// Both files come from the same installation option and checker revision.
pub(crate) fn check_pair(revision: &str, proof: &[u8], publisher: &[u8]) -> Result<()> {
    let [(_, standard_proof), (_, standard_publisher)] = workflows(revision);
    if (proof == standard_proof.as_bytes() && publisher == standard_publisher.as_bytes())
        || (proof == gated_workflow(revision).as_bytes()
            && publisher == gated_publisher(revision).as_bytes())
    {
        Ok(())
    } else {
        Err("protected workflow pair differs from the pinned paper template".into())
    }
}

pub(super) fn guides() -> [(&'static str, &'static str); 3] {
    [
        ("README.md", include_str!("../../templates/paper/README.md")),
        (
            "PROPOSITION.md",
            include_str!("../../templates/paper/PROPOSITION.md"),
        ),
        (
            "PROOF_SUBMISSION.md",
            include_str!("../../templates/paper/PROOF_SUBMISSION.md"),
        ),
    ]
}

/// Add local instructions without overwriting a contributor's own notes.
pub(super) fn prepare_guides(workspace: &Path) -> Result<()> {
    for (name, content) in guides() {
        let path = workspace.join(name);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => file
                .write_all(content.as_bytes())
                .map_err(|e| e.to_string())?,
            Err(error)
                if error.kind() == std::io::ErrorKind::AlreadyExists
                    && fs::symlink_metadata(&path).is_ok_and(|m| m.is_file()) => {}
            Err(error) => return Err(format!("{name}: {error}")),
        }
    }
    Ok(())
}

/// Reconstruct the previous fork pair for archived Lean-only submissions.
/// Never accept these bytes for admission, publication or a note.
pub(super) fn previous_fork_pair(revision: &str) -> (String, String) {
    // The archived installer emitted the ignored Rust input after any step guard.
    const RUST: &str = "uses: dtolnay/rust-toolchain@1961bfc0c4a8bf07e0a0c98e1e2459c642ea70a0";
    const GUARD: &str = "\n        if: steps.base.outputs.proof == 'true'";
    const INPUT: &str = "\n        with:\n          toolchain: 1.95.0";
    let step = format!("{RUST} # Rust 1.95.0");
    let archived = |workflow: String| {
        workflow
            .replace(&format!("{step}{GUARD}"), &format!("{RUST}{GUARD}{INPUT}"))
            .replace(&step, &format!("{RUST}{INPUT}"))
    };
    (
        archived(gated_workflow(revision))
            .replace(" -- lean/proofs/ paper/note.tex;", " -- lean/proofs/;"),
        archived(gated_publisher(revision)).replace(" or . == \"paper/note.tex\"", ""),
    )
}

pub(super) fn check_workflows(
    tree: &Tree<'_>,
    registry: &Registry,
    historical_proof: bool,
) -> Result<()> {
    let revision = &registry.harness_revision;
    let proof = tree.source(PROOF_WORKFLOW, 128 * 1024)?;
    let publish = tree.source(PUBLISH_WORKFLOW, 128 * 1024)?;
    let checked = check_pair(revision, proof.as_bytes(), publish.as_bytes());
    if historical_proof && checked.is_err() && (proof, publish) == previous_fork_pair(revision) {
        return Ok(());
    }
    checked
}

/// Install into an existing paper repository or render a small overlay for an
/// owned template. Repeated installation preserves user-authored files.
pub fn init(
    destination: &Path,
    repository: &str,
    branch: &str,
    revision: &str,
    profile_name: Profile,
) -> Result<()> {
    init_with_fork(
        destination,
        repository,
        branch,
        revision,
        profile_name,
        false,
    )
}

pub fn init_with_fork(
    destination: &Path,
    repository: &str,
    branch: &str,
    revision: &str,
    profile_name: Profile,
    fork_precheck: bool,
) -> Result<()> {
    let foundation = profile(profile_name)?;
    let registry = Registry {
        schema: REGISTRY_SCHEMA.into(),
        repository: repository.into(),
        branch: branch.into(),
        harness_revision: revision.into(),
        environment: foundation.environment,
        primary: None,
        auto_merge: false,
        allow_solution_updates: false,
        targets: BTreeMap::new(),
    };
    registry.validate()?;
    if fs::symlink_metadata(destination).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
        fs::create_dir(destination).map_err(|e| e.to_string())?;
    }
    if !fs::symlink_metadata(destination)
        .map_err(|e| e.to_string())?
        .is_dir()
    {
        return Err("paper installation root must be an ordinary directory".into());
    }
    let mut files = workflows(revision)
        .into_iter()
        .map(|(name, data)| (name.into(), data))
        .collect::<BTreeMap<String, String>>();
    if fork_precheck {
        files.insert(PROOF_WORKFLOW.into(), gated_workflow(revision));
        files.insert(PUBLISH_WORKFLOW.into(), gated_publisher(revision));
    }
    files.insert(
        REGISTRY.into(),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&registry).map_err(|e| e.to_string())?
        ),
    );
    for (name, content) in guides() {
        files.insert(format!("lean/{name}"), content.into());
    }
    files.insert("lean/.gitignore".into(), "/.proof-work/\n".into());
    for (name, data) in foundation.files {
        files.insert(format!("{}/{name}", super::ENVIRONMENT_DIR), data);
    }
    for (path, content) in files {
        let relative = Path::new(&path);
        let parent = crate::workspace::ensure_directory(
            destination,
            relative.parent().ok_or("missing parent")?,
        )?;
        let file = parent.join(relative.file_name().ok_or("missing filename")?);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file)
        {
            Ok(mut output) => output
                .write_all(content.as_bytes())
                .map_err(|e| e.to_string())?,
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists
                    && fs::symlink_metadata(&file).is_ok_and(|m| m.is_file()) =>
            {
                if path == REGISTRY {
                    let existing: Registry =
                        super::json(&fs::read_to_string(&file).map_err(|e| e.to_string())?)?;
                    existing.validate()?;
                    if existing.repository != repository
                        || existing.branch != branch
                        || existing.harness_revision != revision
                        || existing.environment != registry.environment
                    {
                        return Err(
                            "existing paper registry uses a different identity or profile".into(),
                        );
                    }
                } else if fs::read_to_string(&file).map_err(|e| e.to_string())? != content {
                    return Err(format!(
                        "preserving existing {path}; apply the owner-reviewed update explicitly"
                    ));
                }
            }
            Err(e) => return Err(format!("{path}: {e}")),
        }
    }
    Ok(())
}

/// Reinstall at an authenticated navigation location while retaining every
/// original registry/source/proof byte. The ordinary installer remains strict.
pub fn init_at_location(
    destination: &Path,
    location: &super::origin::PaperRepositoryLocation,
    branch: &str,
    revision: &str,
    profile_name: Profile,
) -> Result<()> {
    location.validate(
        &location.continuity.current_repository,
        &location.checked_revision,
    )?;
    let existing = fs::read_to_string(destination.join(REGISTRY)).map_err(|e| e.to_string())?;
    let registry: Registry = super::json(&existing)?;
    registry.validate()?;
    if registry.repository != location.continuity.origin_repository {
        return Err("authenticated location cannot replace a paper registry origin".into());
    }
    let installed = fs::read_to_string(destination.join(super::origin::PAPER_CONTINUITY_PATH))
        .map_err(|e| e.to_string())?;
    if installed != location.merged_continuity {
        return Err("installed continuity differs from the authenticated owner admission".into());
    }
    init(
        destination,
        &registry.repository,
        branch,
        revision,
        profile_name,
    )
}

#[cfg(test)]
mod fork_tests {
    use super::*;

    #[test]
    fn every_paper_build_preserves_the_selected_kernel_policy() {
        let revision = "a".repeat(40);
        let [(_, proof), (_, publisher)] = workflows(&revision);
        let fork = gated_workflow(&revision);
        let publish = gated_publisher(&revision);
        let flag = if cfg!(feature = "enable_lean_replay") {
            "true"
        } else {
            "false"
        };
        for workflow in [&proof, &fork] {
            assert!(!workflow.contains("__REPLAY_ENABLED__"));
            assert!(workflow.contains(&format!("if: fromJSON('{flag}')")));
        }
        assert!(fork.contains(&format!("if [[ '{flag}' == 'true' ]]")));
        for (workflow, builds) in [
            (&proof, 1),
            (&publisher, 1),
            (&fork, 2),
            (&publish, 1),
            (&recovery_workflow(&revision).unwrap(), 1),
        ] {
            let commands: Vec<_> = workflow
                .lines()
                .filter(|s| s.contains("cargo build "))
                .collect();
            assert_eq!(commands.len(), builds);
            for command in commands {
                assert_eq!(
                    command.contains("--features enable_nanoda"),
                    cfg!(feature = "enable_nanoda")
                );
                assert_eq!(
                    command.contains("--features enable_lean_replay"),
                    cfg!(feature = "enable_lean_replay") && !cfg!(feature = "enable_nanoda")
                );
            }
        }
        let toggle = |source: &str| {
            if cfg!(feature = "enable_nanoda") {
                source.replace(" --features enable_nanoda", "")
            } else {
                source.replace("cargo build", "cargo build --features enable_nanoda")
            }
        };
        assert!(check_pair(&revision, toggle(&fork).as_bytes(), publish.as_bytes()).is_err());
        assert!(check_pair(&revision, proof.as_bytes(), toggle(&publisher).as_bytes()).is_err());
    }

    #[test]
    fn installation_enables_fork_admission_only_with_the_owner_option() {
        let root = tempfile::tempdir().unwrap();
        let ordinary = root.path().join("ordinary");
        let opted = root.path().join("opted");
        let revision = "a".repeat(40);
        let install = |path: &Path, enabled| {
            init_with_fork(
                path,
                "example/paper",
                "main",
                &revision,
                Profile::Mathlib,
                enabled,
            )
        };
        install(&ordinary, false).unwrap();
        let old = fs::read(ordinary.join(PROOF_WORKFLOW)).unwrap();
        assert!(install(&ordinary, true).is_err());
        assert_eq!(fs::read(ordinary.join(PROOF_WORKFLOW)).unwrap(), old);

        install(&opted, true).unwrap();
        let workflow = opted.join(PROOF_WORKFLOW);
        assert_eq!(
            fs::read_to_string(&workflow).unwrap(),
            gated_workflow(&revision)
        );
        assert_ne!(fs::read(&workflow).unwrap(), old);
        let plain_publish = fs::read(ordinary.join(PUBLISH_WORKFLOW)).unwrap();
        let opted_publish = fs::read(opted.join(PUBLISH_WORKFLOW)).unwrap();
        let opted_proof = fs::read(&workflow).unwrap();
        assert!(check_pair(&revision, &old, &plain_publish).is_ok());
        assert!(check_pair(&revision, &opted_proof, &opted_publish).is_ok());
        assert!(check_pair(&revision, &old, &opted_publish).is_err());
        assert!(check_pair(&revision, &opted_proof, &plain_publish).is_err());
        assert_eq!(
            fs::read_dir(opted.join(".github/workflows"))
                .unwrap()
                .count(),
            2
        );
        install(&opted, true).unwrap();
        fs::write(&workflow, "owned workflow edits").unwrap();
        assert!(install(&opted, true).is_err());
        assert_eq!(
            fs::read_to_string(workflow).unwrap(),
            "owned workflow edits"
        );
    }
}
