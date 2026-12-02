//! Offline public projection checks and bounded, separate Lean build units.
//! This performs no semantic admission, independent verification or credit.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path, PathBuf},
    process::Command,
};
pub type Result<T> = std::result::Result<T, String>;
fn require(b: bool, m: &str) -> Result<()> {
    if b { Ok(()) } else { Err(m.into()) }
}
fn hash(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
fn read(p: &Path) -> Result<Value> {
    serde_json::from_slice(&fs::read(p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}
fn string(v: &Value) -> Result<&str> {
    v.as_str().ok_or_else(|| "expected string".into())
}
fn array(v: &Value) -> Result<&Vec<Value>> {
    v.as_array().ok_or_else(|| "expected array".into())
}
fn source(root: &Path, name: &str) -> Result<String> {
    let relative = Path::new(name);
    require(
        !relative.as_os_str().is_empty()
            && relative
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
            && !name.contains('\\'),
        "unsafe projection path",
    )?;
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let mut p = root.clone();
    for c in relative.components() {
        p.push(c);
        require(
            !fs::symlink_metadata(&p)
                .map_err(|e| e.to_string())?
                .file_type()
                .is_symlink(),
            "projection path contains symlink",
        )?;
    }
    require(
        p.canonicalize()
            .map_err(|e| e.to_string())?
            .starts_with(root),
        "projection path escapes root",
    )?;
    fs::read_to_string(p).map_err(|e| e.to_string())
}
fn json_source(root: &Path, name: &str) -> Result<Value> {
    serde_json::from_str(&source(root, name)?).map_err(|e| e.to_string())
}
/// The catalog producer and generated consumer share this exact bundle validator.
pub fn validate_bundle(bundle: &Value) -> Result<()> {
    require(
        [Some(1), Some(2)].contains(&bundle["schema_version"].as_u64()),
        "unknown verification bundle schema",
    )?;
    let request = &bundle["verification_request"];
    let attempt = &bundle["attempt"];
    let receipt = &attempt["receipt"];
    let target = string(&request["target"])?;
    require(
        hash(target) == string(&request["target_digest"])?,
        "bundle target SHA-256 differs",
    )?;
    require(
        matches!(receipt["verdict"].as_str(), Some("proved" | "disproved"))
            && receipt["target_digest"] == request["target_digest"]
            && receipt["toolchain"] == request["toolchain"]
            && attempt["solution"] == request["solution"],
        "bundle does not bind a public checked solution to target",
    )?;
    let modules: BTreeMap<String, String> =
        serde_json::from_value(request.get("modules").cloned().unwrap_or_else(|| json!({})))
            .map_err(|e| e.to_string())?;
    require(
        serde_json::to_value(&modules).map_err(|e| e.to_string())?
            == attempt.get("modules").cloned().unwrap_or_else(|| json!({})),
        "bundle supporting modules differ",
    )?;
    let solution = string(&request["solution"])?;
    let bytes = if modules.is_empty() {
        solution.to_owned()
    } else {
        serde_json::to_string(&("mathesis-project-v1", solution, &modules))
            .map_err(|e| e.to_string())?
    };
    require(
        receipt["solution_digest"] == hash(&bytes),
        "bundle solution SHA-256 differs",
    )?;
    let mut paths = BTreeSet::new();
    for name in modules.keys() {
        let root = name
            .split('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        require(
            name.len() <= 240
                && ![
                    "target", "solution", "check", "mathlib", "init", "lean", "std", "lake",
                ]
                .contains(&root.as_str())
                && module_name(name)
                && name.split('.').all(|s| s.len() <= 64)
                && paths.insert(name.to_ascii_lowercase()),
            "unsafe or colliding supporting module name",
        )?;
    }
    Ok(())
}

pub fn check(root: &Path) -> Result<()> {
    let manifest = json_source(root, ".mathesis/generated.json")?;
    require(
        manifest["schema"] == "mathesis.formalization-generated.v1",
        "unknown projection manifest",
    )?;
    for (p, expected) in manifest["sha256"]
        .as_object()
        .ok_or("missing generated hashes")?
    {
        require(
            hash(&source(root, p)?) == string(expected)?,
            &format!("generated hash mismatch: {p}"),
        )?;
    }
    let pins = json_source(root, "environment/verifier-pins.json")?;
    require(
        json_source(root, "lake-manifest.json")? == pins["lake_manifest"],
        "root Lake manifest differs",
    )?;
    require(
        json_source(root, "ci/mathlib/lake-manifest.json")? == pins["mathlib_manifest"],
        "Mathlib lock differs",
    )?;
    require(
        source(root, "lakefile.toml")? == string(&pins["inputs"]["lakefile.toml"])?
            && source(root, "lean-toolchain")? == string(&pins["inputs"]["lean-toolchain"])?,
        "Lake/toolchain inputs differ",
    )?;
    let index = json_source(root, "index/modules.json")?;
    let units = array(&index["modules"])?;
    let paths = units
        .iter()
        .map(|u| string(&u["path"]))
        .collect::<Result<Vec<_>>>()?;
    require(
        paths
            .iter()
            .map(|s| s.to_lowercase())
            .collect::<BTreeSet<_>>()
            .len()
            == paths.len(),
        "duplicate build path",
    )?;
    let meta = json_source(root, "snapshot.json")?;
    let mut counts: BTreeMap<String, u64> = meta["counts"]
        .as_object()
        .ok_or("missing counts")?
        .keys()
        .map(|k| (k.clone(), 0))
        .collect();
    for unit in units {
        require(
            unit["compatible"].as_bool() == Some(unit["toolchain"] == pins["toolchain"]),
            "incorrect compatibility",
        )?;
        let path = string(&unit["path"])?;
        if unit["kind"] != "bundle" {
            require(
                hash(&source(root, path)?) == string(&unit["digest"])?,
                "target digest differs",
            )?;
            continue;
        }
        let bundle = json_source(root, &format!("{path}/bundle.json"))?;
        validate_bundle(&bundle)?;
        let request = &bundle["verification_request"];
        let attempt = &bundle["attempt"];
        let receipt = &attempt["receipt"];
        require(
            json_source(root, &format!("{path}/receipt.json"))? == *receipt,
            "receipt differs from bundle",
        )?;
        require(
            source(root, &format!("{path}/Target.lean"))? == string(&request["target"])?,
            "target differs from bundle",
        )?;
        require(
            source(root, &format!("{path}/Solution.lean"))? == string(&request["solution"])?
                && request["solution"] == attempt["solution"],
            "solution differs",
        )?;
        require(
            hash(string(&request["target"])?) == string(&receipt["target_digest"])?
                && request["target_digest"] == receipt["target_digest"],
            "bundle target digest differs",
        )?;
        let modules = request.get("modules").cloned().unwrap_or_else(|| json!({}));
        require(
            modules == attempt.get("modules").cloned().unwrap_or_else(|| json!({})),
            "bundle modules differ",
        )?;
        let modules: BTreeMap<String, String> =
            serde_json::from_value(modules).map_err(|e| e.to_string())?;
        for (name, text) in &modules {
            require(module_name(name), "invalid module identity")?;
            require(
                source(
                    root,
                    &format!("{path}/{}.lean", name.replace('.', "/").as_str()),
                )? == *text,
                "supporting source differs",
            )?;
        }
        let solution = string(&request["solution"])?;
        let hashed = if modules.is_empty() {
            solution.to_owned()
        } else {
            serde_json::to_string(&("mathesis-project-v1", solution, &modules))
                .map_err(|e| e.to_string())?
        };
        require(
            hash(&hashed) == string(&receipt["solution_digest"])?,
            "solution digest differs",
        )?;
        require(
            unit["toolchain"] == request["toolchain"]
                && request["toolchain"] == receipt["toolchain"],
            "bundle toolchain differs",
        )?;
        let area = match receipt["verdict"].as_str() {
            Some("proved") => "proofs",
            Some("disproved") => "disproofs",
            _ => return Err("unverified bundle".into()),
        };
        require(
            path.starts_with(&format!("{area}/")),
            "proof/disproof area mismatch",
        )?;
        *counts
            .get_mut(if area == "proofs" {
                "proof_bundles"
            } else {
                "disproof_bundles"
            })
            .ok_or("missing bundle count")? += 1;
    }
    let index = json_source(root, "index/nodes.json")?;
    let nodes = array(&index["nodes"])?;
    require(
        nodes
            .iter()
            .map(|n| n["identity"].to_string())
            .collect::<BTreeSet<_>>()
            .len()
            == nodes.len(),
        "duplicate nodes",
    )?;
    for n in nodes {
        *counts
            .get_mut(string(&n["classification"])?)
            .ok_or("unsupported node classification")? += 1;
        require(
            n["scope"] == "in_scope"
                && n["trureturing_write_back"]
                    == json!({"request_url":null,"state":null,"revision":null}),
            "unsupported scope/write-back inference",
        )?;
        if n["classification"] == "no_target_yet" {
            require(
                n["target_path"].is_null() && n["reason"] == n["next_step"],
                "missing API reason",
            )?;
        } else {
            require(
                paths.contains(&string(&n["target_path"])?),
                "node target omitted",
            )?;
        }
        for result in array(&n["results"])? {
            let b = json_source(root, &format!("{}/bundle.json", string(&result["path"])?))?;
            require(
                ["record", "claim", "version"].iter().all(|k| b[k] == n[k])
                    && b["attempt"]["id"] == result["attempt"],
                "bundle node/attempt identity differs",
            )?;
        }
    }
    let curated = json_source(root, "index/curated.json")?;
    let curated = array(&curated["targets"])?;
    for target in curated {
        require(
            target["open_for_submission"] == false && paths.contains(&string(&target["path"])?),
            "curated target scope differs",
        )?;
    }
    counts.insert("curated_targets".into(), curated.len() as u64);
    require(
        meta["nodes"] == nodes.len() as u64
            && serde_json::to_value(counts).map_err(|e| e.to_string())? == meta["counts"],
        "counts differ from indexes",
    )?;
    let mut papers = 0u64;
    for entry in fs::read_dir(root.join("index/papers")).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.path().extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let p = json_source(
            root,
            &format!(
                "index/papers/{}",
                entry.file_name().to_str().ok_or("non UTF-8 paper path")?
            ),
        )?;
        papers += 1;
        let mut expected = nodes
            .iter()
            .filter(|n| n["work"] == p["work"])
            .map(|n| n["identity"].to_string())
            .collect::<Vec<_>>();
        let mut actual = vec![];
        for group in p["split"]
            .as_object()
            .ok_or("missing paper split")?
            .values()
        {
            for n in array(group)? {
                actual.push(n["identity"].to_string());
            }
        }
        expected.sort();
        actual.sort();
        require(expected == actual, "paper split differs")?;
    }
    require(meta["papers"] == papers, "paper count differs")?;
    let boards = json_source(root, "leaderboard.json")?;
    let rows: BTreeMap<_, _> = boards["boards"]
        .as_object()
        .ok_or("missing boards")?
        .iter()
        .map(|(k, v)| Ok((k.clone(), array(v)?.len())))
        .collect::<Result<_>>()?;
    require(
        meta["leaderboard_rows"] == serde_json::to_value(rows).map_err(|e| e.to_string())?,
        "leaderboard counts differ",
    )?;
    println!(
        "Projection hashes, sources, indexes and counts checked: {} nodes, {} curated targets. Lean not run.",
        nodes.len(),
        curated.len()
    );
    Ok(())
}
fn module_name(s: &str) -> bool {
    s.split('.').all(|p| {
        !p.is_empty()
            && p.bytes()
                .enumerate()
                .all(|(i, b)| b.is_ascii_alphabetic() || b == b'_' || i > 0 && b.is_ascii_digit())
    })
}
/// Lean comments nest; line comments are consumed before block markers.
pub fn imports(text: &str) -> Vec<String> {
    let chars: Vec<_> = text.chars().collect();
    let (mut i, mut depth) = (0, 0);
    let mut out = String::new();
    let mut quoted = false;
    let mut escaped = false;
    while i < chars.len() {
        let pair = chars.get(i..i + 2);
        if depth == 0 && !quoted && pair == Some(&['-', '-'][..]) {
            while i < chars.len() && chars[i] != '\n' {
                out.push(' ');
                i += 1;
            }
            continue;
        }
        if !quoted && pair == Some(&['/', '-'][..]) {
            depth += 1;
            out.push_str("  ");
            i += 2;
            continue;
        }
        if depth > 0 && pair == Some(&['-', '/'][..]) {
            depth -= 1;
            out.push_str("  ");
            i += 2;
            continue;
        }
        let c = chars[i];
        if depth == 0 {
            if c == '"' && !escaped {
                quoted = !quoted;
            }
            out.push(if quoted && c != '\n' { ' ' } else { c });
            escaped = c == '\\' && !escaped;
        } else {
            out.push(if c == '\n' { '\n' } else { ' ' });
        }
        i += 1;
    }
    out.lines()
        .filter_map(|l| l.trim().strip_prefix("import "))
        .flat_map(|l| l.split_whitespace().map(str::to_owned))
        .collect()
}
pub fn build(root: &Path, unit: &Value, workspace: &Path) -> Result<()> {
    let toolchain = string(&unit["toolchain"])?;
    let (lean, mathlib) = toolchain
        .split_once(", Mathlib ")
        .ok_or("invalid unit toolchain")?;
    require(
        fs::read_to_string(workspace.join("lean-toolchain"))
            .map_err(|e| e.to_string())?
            .trim()
            == lean,
        "workspace Lean pin differs",
    )?;
    let lock = read(&workspace.join("lake-manifest.json"))?;
    let packages: BTreeMap<_, _> = array(&lock["packages"])?
        .iter()
        .map(|p| Ok((string(&p["name"])?, p)))
        .collect::<Result<_>>()?;
    require(
        packages.get("mathlib").is_some_and(|p| p["rev"] == mathlib),
        "workspace Mathlib pin differs",
    )?;
    if let Some(libs) = unit["libraries"].as_array() {
        for l in libs {
            require(
                packages
                    .get(string(&l["name"])?)
                    .is_some_and(|p| p["rev"] == l["revision"]),
                "workspace prepared-library pin differs",
            )?;
        }
    }
    let path = string(&unit["path"])?;
    let mut sources: BTreeMap<String, String> = BTreeMap::new();
    if unit["kind"] == "bundle" {
        let b = json_source(root, &format!("{path}/bundle.json"))?;
        let r = &b["verification_request"];
        sources = serde_json::from_value(r.get("modules").cloned().unwrap_or_else(|| json!({})))
            .map_err(|e| e.to_string())?;
        require(
            !sources.contains_key("Target") && !sources.contains_key("Solution"),
            "reserved module collision",
        )?;
        sources.insert("Target".into(), string(&r["target"])?.into());
        sources.insert("Solution".into(), string(&r["solution"])?.into());
    } else {
        sources.insert("Target".into(), source(root, path)?);
    }
    let scratch = tempfile::tempdir().map_err(|e| e.to_string())?;
    for (name, text) in &sources {
        require(module_name(name), "invalid module name")?;
        let path = scratch
            .path()
            .join(format!("{}.lean", name.replace('.', "/")));
        fs::create_dir_all(path.parent().ok_or("module parent missing")?)
            .map_err(|e| e.to_string())?;
        fs::write(path, text).map_err(|e| e.to_string())?;
    }
    let mut pending = sources.clone();
    let mut done = BTreeSet::new();
    let mut search = vec![scratch.path().to_path_buf()];
    if let Some(old) = std::env::var_os("LEAN_PATH") {
        search.extend(std::env::split_paths(&old));
    }
    let lean_path = std::env::join_paths(search).map_err(|e| e.to_string())?;
    while !pending.is_empty() {
        let ready = pending
            .iter()
            .filter(|(_, text)| {
                imports(text)
                    .iter()
                    .all(|dep| !sources.contains_key(dep) || done.contains(dep))
            })
            .map(|(n, _)| n.clone())
            .collect::<Vec<_>>();
        require(!ready.is_empty(), "submitted module import cycle")?;
        for name in ready {
            let file = scratch
                .path()
                .join(format!("{}.lean", name.replace('.', "/")));
            let status = Command::new("lake")
                .args(["env", "lean"])
                .arg(format!("--root={}", scratch.path().display()))
                .arg("-o")
                .arg(file.with_extension("olean"))
                .arg(&file)
                .current_dir(workspace)
                .env("LEAN_PATH", &lean_path)
                .status()
                .map_err(|e| e.to_string())?;
            require(
                status.success(),
                "Lean build failed; no verification receipt issued",
            )?;
            pending.remove(&name);
            done.insert(name);
        }
    }
    println!("Compiled {path} (no Mathesis verification or credit)");
    Ok(())
}
pub fn run(args: Vec<String>) -> Result<()> {
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice(){
        ["check",root]=>check(Path::new(root)),
        ["build",root,unit]=>build_selected(Path::new(root),unit,None),
        ["build",root,unit,"--workspace",workspace]=>build_selected(Path::new(root),unit,Some(Path::new(workspace))),
        _=>Err("usage: mathesis-projection check ROOT | build ROOT targets|EXACT_UNIT [--workspace PREPARED_WORKSPACE]".into())
    }
}
fn build_selected(root: &Path, name: &str, workspace: Option<&Path>) -> Result<()> {
    check(root)?;
    let index = json_source(root, "index/modules.json")?;
    let units = array(&index["modules"])?;
    let selected = if name == "targets" {
        for u in units
            .iter()
            .filter(|u| u["kind"] != "bundle" && u["compatible"] != true)
        {
            println!("Skipped historical pin: {}", string(&u["path"])?);
        }
        units
            .iter()
            .filter(|u| u["kind"] != "bundle" && u["compatible"] == true)
            .collect::<Vec<_>>()
    } else {
        let selected = units
            .iter()
            .filter(|u| u["path"] == name)
            .collect::<Vec<_>>();
        require(
            selected.len() == 1,
            "choose an exact path from index/modules.json",
        )?;
        selected
    };
    for unit in &selected {
        let default = if unit["kind"] == "bundle" {
            root.to_path_buf()
        } else {
            root.join("ci/mathlib")
        };
        let workspace: PathBuf = workspace
            .unwrap_or(&default)
            .canonicalize()
            .map_err(|e| e.to_string())?;
        build(root, unit, &workspace)?;
    }
    println!(
        "Compiled {} independent build units. Proof bundles require individual selection.",
        selected.len()
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parser_does_not_read_imports_in_comments_or_strings() {
        assert_eq!(
            imports(
                "-- /- hidden\nimport Target\n/- outer /- inner -/ import Evil -/\nimport Support.Helpers\ndef s := \"import Other\"\n"
            ),
            vec!["Target", "Support.Helpers"]
        );
    }
}
