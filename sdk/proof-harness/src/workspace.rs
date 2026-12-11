//! Editable local workspaces; local compilation never issues a proof receipt.
use crate::{Registry, Result};
use mathesis_verifier::digest;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
fn regular(path: &Path) -> Result<()> {
    if fs::symlink_metadata(path)
        .map_err(|e| e.to_string())?
        .file_type()
        .is_symlink()
    {
        return Err("workspace source must not be a symlink".into());
    }
    Ok(())
}
pub(super) fn ensure_directory(root: &Path, relative: &Path) -> Result<PathBuf> {
    let mut path = root.to_path_buf();
    for part in relative.components() {
        if !matches!(part, std::path::Component::Normal(_)) {
            return Err("unsafe workspace directory".into());
        }
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
            Ok(_) => return Err("workspace parent must be an ordinary directory".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                fs::create_dir(&path).map_err(|e| e.to_string())?
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(path)
}
fn module(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .enumerate()
            .all(|(i, b)| b.is_ascii_alphabetic() || b == b'_' || i > 0 && b.is_ascii_digit())
        && !["Target", "Solution", "Challenge"].contains(&s)
}
pub fn prepare(root: &Path, id: &str) -> Result<PathBuf> {
    if !crate::component(id) {
        return Err("choose a target ID from targets.json".into());
    }
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let registry: Registry =
        serde_json::from_slice(&fs::read(root.join("targets.json")).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    if registry.schema != "mathesis.proof-targets.v1" {
        return Err("unsupported target registry".into());
    }
    let target = registry
        .targets
        .get(id)
        .filter(|t| t.state == "ready")
        .ok_or("this target is not ready for contributions")?;
    let target_path = root.join("targets").join(id).join("Target.lean");
    regular(&target_path)?;
    let source = fs::read_to_string(&target_path).map_err(|e| e.to_string())?;
    if source != target.lean || digest(&source) != target.target_digest {
        return Err("the registered target and source disagree".into());
    }
    prepare_project(&root, Path::new(""), id, source)
}

pub(super) fn prepare_project(
    root: &Path,
    namespace: &Path,
    id: &str,
    source: String,
) -> Result<PathBuf> {
    let proof_relative = namespace.join("proofs").join(id);
    let workspace_relative = namespace.join(".proof-work").join(id);
    let environment = root.join(namespace).join("environment");
    let proof = ensure_directory(root, &proof_relative)?;
    let workspace = ensure_directory(root, &workspace_relative)?;
    let solution = proof.join("Solution.lean");
    if !solution.exists() {
        use std::io::Write;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&solution)
            .map_err(|e| e.to_string())?;
        let stub = match mathesis_verifier::validate_paper_target(&source)? {
            mathesis_verifier::PaperTargetForm::Proposition => {
                "import Target\n\ntheorem wishpool_solution : wishpool_target_prop := by\n  sorry\n"
            }
            mathesis_verifier::PaperTargetForm::Answer => {
                "import Target\n\ndef wishpool_answer : wishpool_answer_type := by\n  sorry\n\ntheorem wishpool_solution : wishpool_answer_spec wishpool_answer := by\n  sorry\n"
            }
        };
        f.write_all(stub.as_bytes()).map_err(|e| e.to_string())?;
    }
    regular(&solution)?;
    if !solution.is_file() {
        return Err("Solution must be an ordinary file".into());
    }
    let mut modules = BTreeMap::from([("Solution".to_string(), solution)]);
    let helpers = proof.join("Modules");
    if helpers.exists() {
        regular(&helpers)?;
        for row in fs::read_dir(&helpers).map_err(|e| e.to_string())? {
            let row = row.map_err(|e| e.to_string())?;
            let path = row.path();
            regular(&path)?;
            if !path.is_file() && !path.is_dir() {
                return Err("helper must be a regular file or directory".into());
            }
            let name = if path.is_dir() {
                path.file_name()
            } else {
                path.file_stem()
            }
            .and_then(|n| n.to_str())
            .ok_or("invalid helper name")?;
            if !module(name)
                || !path.is_dir() && path.extension().and_then(|x| x.to_str()) != Some("lean")
                || modules.contains_key(name)
            {
                return Err("use ordinary noncolliding Lean helper module names".into());
            }
            modules.insert(name.into(), path);
        }
    }
    let mut lakefile =
        fs::read_to_string(environment.join("lakefile.toml")).map_err(|e| e.to_string())?;
    for (name, path) in modules {
        let link = workspace.join(path.file_name().ok_or("missing module filename")?);
        match fs::symlink_metadata(&link) {
            Ok(meta)
                if meta.file_type().is_symlink()
                    && link.canonicalize().ok() == path.canonicalize().ok() => {}
            Ok(_) => {
                return Err(
                    "workspace module exists elsewhere; preserve edits before preparing again"
                        .into(),
                );
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                #[cfg(unix)]
                std::os::unix::fs::symlink(&path, &link).map_err(|e| e.to_string())?;
                #[cfg(not(unix))]
                return Err("this workspace requires symlink support".into());
            }
            Err(e) => return Err(e.to_string()),
        }
        lakefile.push_str(&format!("\n[[lean_lib]]\nname = \"{name}\"\n"));
    }
    lakefile.push_str("\n[[lean_lib]]\nname = \"Target\"\n");
    for name in ["lean-toolchain", "lake-manifest.json"] {
        let destination = workspace.join(name);
        if destination.symlink_metadata().is_ok() {
            regular(&destination)?;
        }
        fs::copy(environment.join(name), destination).map_err(|e| e.to_string())?;
    }
    for (name, text) in [("Target.lean", source), ("lakefile.toml", lakefile)] {
        let p = workspace.join(name);
        if p.symlink_metadata().is_ok() {
            regular(&p)?;
        }
        fs::write(p, text).map_err(|e| e.to_string())?;
    }
    println!(
        "Edit {}/Solution.lean; workspace links preserve the same file.\ncd {}\nlake exe cache get\nlake build Solution\nOpen this workspace in the Lean 4 editor. Rerun prepare after adding helper roots.\nCommit only Solution.lean and Modules helpers. Local compilation is not an independent CI receipt.",
        proof_relative.display(),
        workspace_relative.display()
    );
    Ok(workspace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn fixture() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        let source = "import Mathlib\ndef wishpool_target_prop : Prop := True\n";
        let r = json!({"schema":"mathesis.proof-targets.v1","environment":{"lean_toolchain":"leanprover/lean4:v4.35.0","mathlib_revision":"56a005855ea17e0b0958f73ec801ae140b0a1679"},"targets":{"request-1":{"request":1,"title":"Synthetic workspace fixture","source_url":"https://example.invalid","state":"ready","lean":source,"target_digest":digest(source),"review":{"reviewer":"fixture","source_statement":"fixture","definitions":"fixture","hypotheses":"fixture","conclusion":"fixture","correspondence":"fixture","scope":"fixture"}}}});
        fs::create_dir_all(t.path().join("targets/request-1")).unwrap();
        fs::write(t.path().join("targets/request-1/Target.lean"), source).unwrap();
        fs::write(t.path().join("targets.json"), r.to_string()).unwrap();
        fs::create_dir(t.path().join("environment")).unwrap();
        for name in ["lean-toolchain", "lakefile.toml", "lake-manifest.json"] {
            fs::write(t.path().join("environment").join(name), "fixture\n").unwrap();
        }
        t
    }
    #[test]
    fn repeated_preparation_preserves_authored_solution_and_direct_links() {
        let t = fixture();
        let w = prepare(t.path(), "request-1").unwrap();
        let solution = t.path().join("proofs/request-1/Solution.lean");
        fs::write(&solution, "my unsaved mathematical work\n").unwrap();
        prepare(t.path(), "request-1").unwrap();
        assert_eq!(
            fs::read_to_string(w.join("Solution.lean")).unwrap(),
            "my unsaved mathematical work\n"
        );
        assert_eq!(
            fs::read_to_string(solution).unwrap(),
            "my unsaved mathematical work\n"
        );
    }
    #[test]
    fn changed_target_or_regular_workspace_module_refuses_overwrite() {
        let t = fixture();
        let w = prepare(t.path(), "request-1").unwrap();
        fs::remove_file(w.join("Solution.lean")).unwrap();
        fs::write(w.join("Solution.lean"), "preserve edited workspace file").unwrap();
        assert!(prepare(t.path(), "request-1").is_err());
        assert_eq!(
            fs::read_to_string(w.join("Solution.lean")).unwrap(),
            "preserve edited workspace file"
        );
        fs::write(t.path().join("targets/request-1/Target.lean"), "changed").unwrap();
        assert!(prepare(t.path(), "request-1").is_err());
        assert!(prepare(t.path(), "../escape").is_err());
    }
}
