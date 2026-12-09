//! Locate requested Lean source modules in one immutable Lake package.
use crate::{CAP, Result, git, sha};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

#[derive(Default, Deserialize)]
struct LakeConfig {
    #[serde(default, rename = "srcDir")]
    src_dir: String,
    #[serde(default)]
    lean_lib: Vec<LeanLib>,
}

#[derive(Deserialize)]
struct LeanLib {
    #[serde(default, rename = "srcDir")]
    src_dir: String,
}

fn join_dir(base: &Path, relative: &str) -> Result<PathBuf> {
    let mut result = base.to_path_buf();
    for component in Path::new(relative).components() {
        match component {
            Component::CurDir => {}
            Component::Normal(name) => result.push(name),
            Component::ParentDir if result.pop() => {}
            _ => {
                return Err(format!(
                    "source directory outside the package tree: {relative}"
                ));
            }
        }
    }
    Ok(result)
}

fn source_dirs(package: &Path, toml: &str) -> Result<BTreeSet<PathBuf>> {
    let config: LakeConfig = toml::from_str(toml).map_err(|e| format!("invalid Lake TOML: {e}"))?;
    let package_src = join_dir(package, &config.src_dir)?;
    if config.lean_lib.is_empty() {
        return Ok(BTreeSet::from([package_src]));
    }
    config
        .lean_lib
        .iter()
        .map(|lib| join_dir(&package_src, &lib.src_dir))
        .collect()
}

fn regular_paths(bytes: &[u8]) -> impl Iterator<Item = &Path> {
    bytes.split(|&b| b == 0).filter_map(|row| {
        let (mode, path) = std::str::from_utf8(row).ok()?.split_once('\t')?;
        matches!(mode, "100644" | "100755").then(|| Path::new(path))
    })
}

pub(super) fn module_sources(
    repo: &Path,
    revision: &str,
    package_dir: &str,
    config_file: &str,
    excluded_dirs: &[String],
    modules: &[String],
) -> Result<Vec<String>> {
    locate(
        revision,
        package_dir,
        config_file,
        excluded_dirs,
        modules,
        |args, limit| git(repo, args, limit),
    )
}

fn locate(
    revision: &str,
    package_dir: &str,
    config_file: &str,
    excluded_dirs: &[String],
    modules: &[String],
    run: impl Fn(&[&str], usize) -> Result<Vec<u8>>,
) -> Result<Vec<String>> {
    if !sha(revision) {
        return Err("module discovery requires a fixed Git revision".into());
    }
    if modules.is_empty() {
        return Ok(Vec::new());
    }
    let package = join_dir(Path::new(""), package_dir)?;
    let config = package.join(join_dir(Path::new(""), config_file)?);
    let config_path = config.to_str().ok_or("invalid Lake config path")?;
    let list = [
        "--literal-pathspecs",
        "ls-tree",
        "-r",
        "-z",
        "--format=%(objectmode)%x09%(path)",
        revision,
        "--",
    ];
    let mut command = list.to_vec();
    command.push(config_path);
    let metadata = run(&command, 8192)?;
    if !regular_paths(&metadata).any(|p| p == config) {
        return Err(format!(
            "expected a regular {config_path} in the package tree"
        ));
    }
    let dirs = if config.extension().is_some_and(|ext| ext == "lean") {
        // Lean configuration is evaluated only by Lake in the build sandbox.
        None
    } else if config.extension().is_some_and(|ext| ext == "toml") {
        let object = format!("{revision}:{config_path}");
        let contents = run(&["cat-file", "blob", &object], 1_048_576)?;
        Some(source_dirs(
            &package,
            std::str::from_utf8(&contents).map_err(|_| "Lake config is not UTF-8")?,
        )?)
    } else {
        return Err(format!("unsupported Lake configuration file {config_path}"));
    };
    let requested: Vec<_> = modules
        .iter()
        .map(|name| {
            (
                name,
                PathBuf::from(format!("{}.lean", name.replace('.', "/"))),
            )
        })
        .collect();
    let mut paths = Vec::new();
    if let Some(dirs) = &dirs {
        for dir in dirs {
            for (_, module) in &requested {
                paths.push(dir.join(module));
            }
        }
    } else if !package.as_os_str().is_empty() {
        paths.push(package.clone());
    }
    let excluded = excluded_dirs
        .iter()
        .map(|dir| join_dir(Path::new(""), dir))
        .collect::<Result<Vec<_>>>()?;
    let mut command = list.to_vec();
    for path in &paths {
        command.push(path.to_str().ok_or("invalid Lean source path")?);
    }
    let tree = run(&command, CAP)?;
    let mut found = BTreeSet::new();
    for path in regular_paths(&tree) {
        if excluded.iter().any(|child| path.starts_with(child)) {
            continue;
        }
        for (module, suffix) in &requested {
            let matched = match &dirs {
                Some(dirs) => dirs.iter().any(|dir| path == dir.join(suffix)),
                None => path
                    .strip_prefix(&package)
                    .is_ok_and(|relative| relative.ends_with(suffix)),
            };
            if matched {
                found.insert((*module).clone());
            }
        }
    }
    Ok(found.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    const REV: &str = "1111111111111111111111111111111111111111";

    #[test]
    fn lake_sources_use_package_and_library_dirs_and_regular_blobs() {
        let requested = ["Algebra.Basic".into(), "Other".into()];
        let found = locate(REV, "nested", "package.toml", &[], &requested, |args, _| {
            if args[0] == "cat-file" {
                assert_eq!(args[2], format!("{REV}:nested/package.toml"));
                Ok(b"srcDir = 'src'\n[[lean_lib]]\nname = 'Algebra'\nsrcDir = 'lean'".to_vec())
            } else if args.last() == Some(&"nested/package.toml") {
                Ok(b"100644\tnested/package.toml\0".to_vec())
            } else {
                assert_eq!(
                    &args[7..],
                    [
                        "nested/src/lean/Algebra/Basic.lean",
                        "nested/src/lean/Other.lean"
                    ]
                );
                Ok(b"100644\tnested/src/lean/Algebra/Basic.lean\0\
                    120000\tnested/src/lean/Other.lean\0"
                    .to_vec())
            }
        })
        .unwrap();
        assert_eq!(found, ["Algebra.Basic"]);
    }

    #[test]
    fn subpackage_source_directories_are_relative_to_the_pinned_repository() {
        assert_eq!(
            source_dirs(Path::new("components/alpha"), "srcDir='../shared'").unwrap(),
            BTreeSet::from([PathBuf::from("components/shared")]),
        );
        assert!(source_dirs(Path::new("components/alpha"), "srcDir='../../../elsewhere'").is_err());
    }

    #[test]
    fn lean_config_tree_fallback_excludes_nested_packages_and_deduplicates_sources() {
        let requested = [
            "Imported.Basic".into(),
            "Dependency.Only".into(),
            "Missing".into(),
        ];
        let found = locate(
            REV,
            "pkg",
            "lakefile.lean",
            &["pkg/vendor".into()],
            &requested,
            |args, _| {
                if args.last() == Some(&"pkg/lakefile.lean") {
                    Ok(b"100644\tpkg/lakefile.lean\0".to_vec())
                } else {
                    assert_eq!(args.last(), Some(&"pkg"));
                    Ok(b"100755\tpkg/src/Imported/Basic.lean\0\
                    100644\tpkg/doc/Imported/Basic.lean\0\
                    100644\tpkg/vendor/src/Dependency/Only.lean\0\
                    100644\tpkg/src/Missing.olean\0"
                        .to_vec())
                }
            },
        )
        .unwrap();
        assert_eq!(found, ["Imported.Basic"]);
    }
}
