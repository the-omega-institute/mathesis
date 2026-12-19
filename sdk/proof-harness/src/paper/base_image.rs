use super::{Result, file_digests, install, write_foundation};
use mathesis_verifier::digest;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

const PLATFORM: &str = "linux/amd64";
const PACKAGE: &str = "ghcr.io/the-omega-institute/mathesis-paper-base@sha256:";
const DOCKERFILE: &str = include_str!("../../templates/Dockerfile");
const LOCK: &str = include_str!("../../paper-base-images.json");

// Keep the shared image pin and its exact build recipe. On a cold build the
// Lean-only profile skips just the executable check for the unused kernel.
pub(super) fn lean_dockerfile() -> String {
    DOCKERFILE
        .split_inclusive('\n')
        .filter(|line| {
            !line.trim_start().starts_with("&& test -x ") || !line.contains("/bin/nanoda_bin\"")
        })
        .collect()
}

#[derive(Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Inputs {
    platform: String,
    dockerfile_sha256: String,
    lean_toolchain: String,
    mathlib_revision: String,
    environment_files: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PublishedImage {
    inputs: Inputs,
    image: String,
}

fn registered_inputs(profile: &install::Foundation) -> Inputs {
    Inputs {
        platform: PLATFORM.into(),
        dockerfile_sha256: digest(DOCKERFILE),
        lean_toolchain: profile.environment.lean_toolchain.clone(),
        mathlib_revision: profile.environment.mathlib_revision.clone(),
        environment_files: file_digests(&profile.files),
    }
}

pub fn context(output: &Path) -> Result<Inputs> {
    let profile = install::profile(install::Profile::Mathlib)?;
    let inputs = registered_inputs(&profile);
    write_foundation(output, profile.files, false)?;
    Ok(inputs)
}

fn select_from(context: &Path, lock: &str) -> Result<Option<String>> {
    let profile = install::profile(install::Profile::Mathlib)?;
    let environment = context.join("environment");
    for (path, expected) in &profile.files {
        if fs::read(environment.join(path)).as_deref().ok() != Some(expected.as_bytes()) {
            return Ok(None);
        }
    }
    if fs::read_dir(&environment)
        .map_err(|error| error.to_string())?
        .count()
        != profile.files.len()
    {
        return Ok(None);
    }
    let inputs = registered_inputs(&profile);
    let images: Vec<PublishedImage> = serde_json::from_str(lock).map_err(|e| e.to_string())?;
    let mut matching = images.into_iter().filter(|entry| entry.inputs == inputs);
    let Some(entry) = matching.next() else {
        return Ok(None);
    };
    let suffix = entry.image.strip_prefix(PACKAGE).map(str::as_bytes);
    if !super::policy::base_image_pin(matching.next().is_some(), suffix) {
        return Err("invalid or ambiguous published paper base image pin".into());
    }
    Ok(Some(entry.image))
}

pub fn select(context: &Path) -> Result<Option<String>> {
    select_from(context, LOCK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lean_foundation_preserves_the_shared_build_except_for_the_nanoda_check() {
        let lean = lean_dockerfile();
        assert!(!lean.contains("nanoda_bin"));
        assert!(lean.contains("/bin/leanexport"));
        assert_eq!(lean.lines().count() + 1, DOCKERFILE.lines().count());
    }

    #[test]
    fn requires_locked_bytes_and_one_immutable_publisher_image() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("proof");
        let inputs = context(&dir).unwrap();
        let image = format!("{PACKAGE}{}", "a".repeat(64));
        let entry = serde_json::json!({"inputs": inputs, "image": image});
        let select = |lock: serde_json::Value| select_from(&dir, &lock.to_string());
        assert_eq!(select(serde_json::json!([entry])).unwrap(), Some(image));
        assert!(select(serde_json::json!([entry, entry])).is_err());
        let mut wrong_pin = entry.clone();
        wrong_pin["image"] = "ghcr.io/the-omega-institute/mathesis-paper-base:develop".into();
        assert!(select(serde_json::json!([wrong_pin])).is_err());
        let mut wrong_dockerfile = entry.clone();
        wrong_dockerfile["inputs"]["dockerfile_sha256"] = "0".repeat(64).into();
        assert_eq!(select(serde_json::json!([wrong_dockerfile])).unwrap(), None);
        fs::write(dir.join("environment/lake-manifest.json"), "{}").unwrap();
        assert_eq!(select(serde_json::json!([entry])).unwrap(), None);
    }
}
