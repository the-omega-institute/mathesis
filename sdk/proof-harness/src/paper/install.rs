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
    for (path, content) in workflows(&registry.harness_revision) {
        if tree.source(path, 128 * 1024)? != content {
            return Err(format!(
                "protected workflow {path} differs from the pinned paper template"
            ));
        }
    }
    Ok(())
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
