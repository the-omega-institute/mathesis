use super::{PROOF_WORKFLOW, PUBLISH_WORKFLOW, REGISTRY, REGISTRY_SCHEMA, Registry};
use crate::{Result, Tree};
use mathesis_verifier::Environment;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, io::Write, path::Path, str::FromStr};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Mathlib,
    Trureturing,
    TrureturingDdmog,
}

impl FromStr for Profile {
    type Err = String;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "mathlib" => Ok(Self::Mathlib),
            "trureturing" => Ok(Self::Trureturing),
            "trureturing-ddmog" => Ok(Self::TrureturingDdmog),
            _ => Err("choose the mathlib, trureturing or trureturing-ddmog paper profile".into()),
        }
    }
}

pub(super) struct Foundation {
    pub environment: Environment,
    pub files: BTreeMap<String, String>,
}

const TRURETURING_DDMOG_REVISION: &str = "2669ea7fe350f815b9d84bfff3eb4e33f3a22f6a";
const DDMOG_OMEGAMATH_REVISION: &str = "c64650600c048fead65474535c97ea3586d63c28";
const DDMOG_MODULES: [&str; 2] = [
    "D5.S3.Combinatorics.EdgeLabeling.DDMOGWeightedThreeSites.Scaled",
    "D5.S3.Combinatorics.EdgeLabeling.DDMOGFiveNodeTwoCycles",
];

/// Take the Mathlib pin and the library declaration from the independent
/// verifier. Each library profile builds its selected module and its imports.
pub(super) fn profile(profile: Profile) -> Result<Foundation> {
    let pins: Value = super::json(include_str!("../../../catalog/verifier-pins.json"))?;
    let label = pins["toolchain"].as_str().ok_or("missing verifier pins")?;
    let mut environment = Environment::parse(label)?;
    let (lakefile, manifest) = match profile {
        Profile::Mathlib => (&pins["mathlib_lakefile"], &pins["mathlib_manifest"]),
        Profile::Trureturing | Profile::TrureturingDdmog => {
            (&pins["inputs"]["lakefile.toml"], &pins["lake_manifest"])
        }
    };
    let mut lakefile = lakefile
        .as_str()
        .ok_or("missing pinned Lake configuration")?
        .to_owned();
    let mut manifest = manifest.clone();
    if profile == Profile::TrureturingDdmog {
        let packages = manifest["packages"]
            .as_array_mut()
            .ok_or("missing pinned Lake packages")?;
        let trureturing = packages
            .iter_mut()
            .find(|package| package["name"] == "trureturing")
            .ok_or("missing pinned trureturing package")?;
        let original = trureturing["rev"]
            .as_str()
            .ok_or("missing trureturing revision")?;
        lakefile = lakefile.replace(original, TRURETURING_DDMOG_REVISION);
        trureturing["rev"] = json!(TRURETURING_DDMOG_REVISION);
        trureturing["inputRev"] = json!(TRURETURING_DDMOG_REVISION);
        // Lake loads trureturing's declared dependency even when the selected
        // DDMOG modules only import Mathlib and other D5 modules.
        packages.push(json!({
            "url": "https://github.com/the-omega-institute/omegamath",
            "type": "git",
            "subDir": null,
            "scope": "",
            "rev": DDMOG_OMEGAMATH_REVISION,
            "name": "omegamath",
            "manifestFile": "lake-manifest.json",
            "inputRev": DDMOG_OMEGAMATH_REVISION,
            "inherited": true,
            "configFile": "lakefile.toml"
        }));
    }
    let mut files = BTreeMap::from([
        (
            "lean-toolchain".into(),
            format!("{}\n", environment.lean_toolchain),
        ),
        ("lakefile.toml".into(), lakefile),
        (
            "lake-manifest.json".into(),
            format!(
                "{}\n",
                serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?
            ),
        ),
    ]);
    if profile != Profile::Mathlib {
        let declaration = pins["inputs"][mathesis_verifier::LIBRARIES_FILE]
            .as_str()
            .ok_or("missing pinned library declaration")?;
        let fixture: Value = super::json(include_str!(
            "../../../../infra/verifier/library-proof.json"
        ))?;
        // Every library-enabled proof image runs the checker-owned helper/Comparator smoke proof.
        let smoke = fixture["module"]
            .as_str()
            .ok_or("missing library smoke module")?;
        let modules = if profile == Profile::TrureturingDdmog {
            format!("{}\n{smoke}", DDMOG_MODULES.join("\n"))
        } else {
            smoke.to_owned()
        };
        files.insert(mathesis_verifier::LIBRARIES_FILE.into(), declaration.into());
        files.insert("library-module.txt".into(), format!("{modules}\n"));
        // Reuse the verifier's manifest/declaration resolver on the pinned data.
        environment.libraries =
            mathesis_verifier::parse_libraries(declaration.as_bytes(), &manifest)?;
    }
    Ok(Foundation { environment, files })
}

pub(super) fn profile_for(environment: &Environment) -> Result<Foundation> {
    let profile_name = match environment.libraries.as_slice() {
        [] => Profile::Mathlib,
        [library] if library.revision == TRURETURING_DDMOG_REVISION => Profile::TrureturingDdmog,
        _ => Profile::Trureturing,
    };
    let foundation = profile(profile_name)?;
    if foundation.environment != *environment {
        return Err("paper environment differs from the checker-pinned profile".into());
    }
    Ok(foundation)
}

pub(crate) fn workflows(revision: &str) -> [(&'static str, String); 2] {
    [
        (
            PROOF_WORKFLOW,
            include_str!("../../templates/paper/proof.yml")
                .replace("__HARNESS_REVISION__", revision),
        ),
        (
            PUBLISH_WORKFLOW,
            include_str!("../../templates/paper/publish.yml")
                .replace("__HARNESS_REVISION__", revision),
        ),
    ]
}

/// Opted-in papers share the formal job steps with ordinary paper installations.
pub(crate) fn gated_workflow(revision: &str) -> String {
    const RUNNER: &str = "    runs-on: ubuntu-24.04\n";
    let (_, steps) = include_str!("../../templates/paper/proof.yml")
        .split_once(RUNNER)
        .expect("the canonical paper workflow contains its formal job");
    format!(
        "{}{RUNNER}{steps}{}",
        include_str!("../../templates/paper/fork-admission.yml"),
        include_str!("../../templates/paper/fork-precheck.yml")
    )
    .replace("__HARNESS_REVISION__", revision)
}

fn gated_publisher(revision: &str) -> String {
    const STEPS: &str = "    steps:\n";
    const GUARDED_STEP: &str = "      - if: github.event_name != 'workflow_run' || steps.origin.outputs.produced == 'true'\n        ";
    let (publisher, steps) = include_str!("../../templates/paper/publish.yml")
        .split_once(STEPS)
        .expect("the paper publisher contains its steps");
    format!(
        "{publisher}{STEPS}{}{}",
        include_str!("../../templates/paper/fork-publish-step.yml"),
        steps.replace("      - ", GUARDED_STEP)
    )
    .replace("__HARNESS_REVISION__", revision)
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

pub(super) fn check_workflows(tree: &Tree<'_>, registry: &Registry) -> Result<()> {
    check_pair(
        &registry.harness_revision,
        tree.source(PROOF_WORKFLOW, 128 * 1024)?.as_bytes(),
        tree.source(PUBLISH_WORKFLOW, 128 * 1024)?.as_bytes(),
    )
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
