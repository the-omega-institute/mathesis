//! Refresh only published JSON/config locks; never fetch/build Lean sources.
use super::*;
fn table(root: &Path) -> Result<(BTreeMap<String, String>, toml::Value)> {
    let mut inputs = BTreeMap::new();
    for name in [
        "lean-toolchain",
        "lakefile.toml",
        "mathesis-libraries.json",
        "library-modules.txt",
        "Lean.Dockerfile",
    ] {
        inputs.insert(
            name.into(),
            fs::read_to_string(root.join("infra/verifier").join(name))?,
        );
    }
    let parsed = inputs["lakefile.toml"]
        .parse::<toml::Value>()
        .map_err(|e| msg(e.to_string()))?;
    Ok((inputs, parsed))
}
fn repo(dep: &toml::Value) -> Result<String> {
    let url = dep["git"]
        .as_str()
        .ok_or_else(|| msg("missing dependency git URL"))?;
    let repo = url
        .strip_prefix("https://github.com/")
        .ok_or_else(|| msg("dependency must be public GitHub"))?
        .trim_end_matches(".git");
    require(
        repo.split('/').count() == 2
            && repo.split('/').all(|s| {
                !s.is_empty()
                    && s != "."
                    && s != ".."
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
            }),
        "invalid dependency repository",
    )?;
    Ok(repo.into())
}
fn get(url: &str) -> Result<Vec<u8>> {
    bytes(
        http()?
            .get(url)
            .header("User-Agent", "mathesis-catalog-pins")
            .send()?,
    )
}
pub fn refresh(a: &Args) -> Result<()> {
    a.allowed(&["root"], &[], 0)?;
    let root = Path::new(a.get("root")?);
    let (inputs, parsed) = table(root)?;
    let requirements = parsed["require"]
        .as_array()
        .ok_or_else(|| msg("missing verifier requirements"))?;
    let mut packages: BTreeMap<String, Value> = BTreeMap::new();
    let mut origins = vec![];
    for dep in requirements {
        let rev = dep["rev"]
            .as_str()
            .ok_or_else(|| msg("missing dependency pin"))?;
        require(hex(rev, 40), "require exact dependency revisions")?;
        let url = format!(
            "https://raw.githubusercontent.com/{}/{rev}/lake-manifest.json",
            repo(dep)?
        );
        let raw = get(&url)?;
        let manifest: Value = serde_json::from_slice(&raw)?;
        for entry in array(&manifest["packages"])? {
            let name = strval(&entry["name"])?;
            require(
                entry["type"] == "git" && entry["rev"].as_str().is_some_and(|s| hex(s, 40)),
                "non-pinned transitive package",
            )?;
            if let Some(old) = packages.get(name) {
                require(
                    old["rev"] == entry["rev"] && old["url"] == entry["url"],
                    "conflicting transitive dependency",
                )?;
            }
            let mut entry = entry.clone();
            entry["inherited"] = true.into();
            packages.insert(name.into(), entry);
        }
        origins.push(json!({"url":url,"sha256":sha256(&raw),"manifest":manifest}));
    }
    for dep in requirements {
        let name = dep["name"]
            .as_str()
            .ok_or_else(|| msg("missing dependency name"))?;
        let rev = dep["rev"]
            .as_str()
            .ok_or_else(|| msg("missing dependency pin"))?;
        let repository = repo(dep)?;
        let mut config = None;
        for candidate in ["lakefile.toml", "lakefile.lean"] {
            let response = http()?
                .get(format!(
                    "https://raw.githubusercontent.com/{repository}/{rev}/{candidate}"
                ))
                .header("User-Agent", "mathesis-catalog-pins")
                .send()?;
            if response.status().as_u16() == 404 {
                continue;
            }
            bytes(response)?;
            config = Some(candidate);
            break;
        }
        let config = config.ok_or_else(|| msg("dependency has no published Lake configuration"))?;
        if let Some(old) = packages.get(name) {
            require(old["rev"] == rev, "direct/transitive revision conflict")?;
        }
        packages.insert(name.into(),json!({"name":name,"url":dep["git"].as_str(),"rev":rev,"inputRev":rev,"type":"git","subDir":null,"scope":"","inherited":false,"manifestFile":"lake-manifest.json","configFile":config}));
    }
    let name = parsed["name"]
        .as_str()
        .ok_or_else(|| msg("missing Lake name"))?;
    let lock = json!({"version":"1.3.0","packagesDir":".lake/packages","lakeDir":".lake","name":name,"fixedToolchain":false,"packages":packages.values().collect::<Vec<_>>()});
    let mathlib = requirements
        .iter()
        .find(|d| d["name"].as_str() == Some("mathlib"))
        .ok_or_else(|| msg("missing Mathlib dependency"))?;
    let remove = requirements
        .iter()
        .filter_map(|d| d["name"].as_str())
        .filter(|n| *n != "mathlib")
        .collect::<std::collections::BTreeSet<_>>();
    let mut mathlib_lock = lock.clone();
    mathlib_lock["packages"] = json!(
        packages
            .values()
            .filter(|p| !remove.contains(p["name"].as_str().unwrap_or_default()))
            .collect::<Vec<_>>()
    );
    let mathlib_lake = format!(
        "name = \"{name}\"\nversion = \"0.1.0\"\n\n[[require]]\nname = \"mathlib\"\ngit = \"{}\"\nrev = \"{}\"\n",
        mathlib["git"]
            .as_str()
            .ok_or_else(|| msg("missing Mathlib URL"))?,
        mathlib["rev"]
            .as_str()
            .ok_or_else(|| msg("missing Mathlib pin"))?
    );
    let sha: BTreeMap<_, _> = inputs
        .iter()
        .map(|(n, s)| (n.clone(), sha256(s.as_bytes())))
        .collect();
    let joined = [
        "lean-toolchain",
        "lakefile.toml",
        "mathesis-libraries.json",
        "library-modules.txt",
        "Lean.Dockerfile",
    ]
    .iter()
    .map(|n| inputs[*n].as_str())
    .collect::<String>();
    let value = json!({"schema":"mathesis.verifier-pins.v1","inputs":inputs,"input_sha256":sha,"lean_image_tag":&sha256(joined.as_bytes())[..12],"toolchain":format!("{}, Mathlib {}",inputs["lean-toolchain"].trim(),mathlib["rev"].as_str().ok_or_else(||msg("missing Mathlib pin"))?),"lake_manifest":lock,"mathlib_manifest":mathlib_lock,"mathlib_lakefile":mathlib_lake,"origins":origins});
    write_json(&root.join("sdk/catalog/verifier-pins.json"), &value)
}
pub fn theory(a: &Args) -> Result<()> {
    a.allowed(&["tree", "root"], &[], 0)?;
    let root = Path::new(a.get("root")?);
    let (_, parsed) = table(root)?;
    let deps = parsed["require"]
        .as_array()
        .ok_or_else(|| msg("missing verifier dependencies"))?;
    let revision = deps
        .iter()
        .find(|d| d["name"].as_str() == Some("mathlib"))
        .and_then(|d| d["rev"].as_str())
        .filter(|s| hex(s, 40))
        .ok_or_else(|| msg("missing exact Mathlib pin"))?;
    let tree = read_json(Path::new(a.get("tree")?))?;
    require(
        tree["sha"] == revision && tree["truncated"] == false,
        "need complete recursive tree for current exact Mathlib pin",
    )?;
    let mut modules = array(&tree["tree"])?
        .iter()
        .filter(|r| r["type"] == "blob")
        .filter_map(|r| r["path"].as_str())
        .filter(|s| s.starts_with("Mathlib/") && s.ends_with(".lean"))
        .map(|s| s.trim_end_matches(".lean").replace('/', "."))
        .collect::<Vec<_>>();
    modules.sort();
    let unique = modules.iter().collect::<std::collections::BTreeSet<_>>();
    require(
        !modules.is_empty()
            && unique.len() == modules.len()
            && modules.iter().all(|n| {
                n.split('.').all(|s| {
                    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                })
            }),
        "invalid/duplicate module identity",
    )?;
    let areas = read_json(&root.join("web/src/data/theory-areas.json"))?;
    let mut roots = vec![];
    for area in array(&areas)? {
        for part in array(&area["roots"])? {
            roots.push(strval(part)?.to_owned());
        }
        for topic in array(&area["topics"])? {
            require(
                modules.iter().any(|m| topic["module"] == *m),
                "reading topic points outside source version",
            )?;
        }
    }
    let actual = modules
        .iter()
        .filter_map(|n| n.split('.').nth(1))
        .collect::<std::collections::BTreeSet<_>>();
    let expected = roots
        .iter()
        .map(String::as_str)
        .collect::<std::collections::BTreeSet<_>>();
    require(
        expected.len() == roots.len() && expected == actual,
        "reading areas must cover every source root exactly once",
    )?;
    write_json(
        &root.join("web/src/data/mathlib-catalog.json"),
        &json!({"repository":"https://github.com/leanprover-community/mathlib4","revision":revision,"license":"Apache-2.0","modules":modules}),
    )?;
    println!("{} source paths at {revision}", modules.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn complete_current_tree_is_required_before_replacing_theory_data() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("infra/verifier")).unwrap();
        fs::create_dir_all(root.path().join("web/src/data")).unwrap();
        for (name, text) in [
            (
                "lean-toolchain",
                include_str!("../../../../infra/verifier/lean-toolchain"),
            ),
            (
                "lakefile.toml",
                include_str!("../../../../infra/verifier/lakefile.toml"),
            ),
            (
                "mathesis-libraries.json",
                include_str!("../../../../infra/verifier/mathesis-libraries.json"),
            ),
            (
                "library-modules.txt",
                include_str!("../../../../infra/verifier/library-modules.txt"),
            ),
            (
                "Lean.Dockerfile",
                include_str!("../../../../infra/verifier/Lean.Dockerfile"),
            ),
        ] {
            fs::write(root.path().join("infra/verifier").join(name), text).unwrap();
        }
        write_json(
            &root.path().join("web/src/data/theory-areas.json"),
            &json!([{"roots":["Data"],"topics":[{"module":"Mathlib.Data.Basic"}]}]),
        )
        .unwrap();
        let tree = root.path().join("tree.json");
        let value = json!({"sha":"56a005855ea17e0b0958f73ec801ae140b0a1679","truncated":false,"tree":[{"type":"blob","path":"Mathlib/Data/Basic.lean"}]});
        write_json(&tree, &value).unwrap();
        let mut a = Args::default();
        a.options
            .insert("root".into(), root.path().to_string_lossy().into_owned());
        a.options
            .insert("tree".into(), tree.to_string_lossy().into_owned());
        theory(&a).unwrap();
        let output = root.path().join("web/src/data/mathlib-catalog.json");
        let accepted = fs::read(&output).unwrap();
        for case in ["truncated", "revision", "duplicate", "area"] {
            let mut bad = value.clone();
            match case {
                "truncated" => bad["truncated"] = true.into(),
                "revision" => bad["sha"] = "a".repeat(40).into(),
                "duplicate" => {
                    let row = bad["tree"][0].clone();
                    bad["tree"].as_array_mut().unwrap().push(row);
                }
                "area" => bad["tree"][0]["path"] = "Mathlib/Other/Basic.lean".into(),
                _ => unreachable!(),
            };
            write_json(&tree, &bad).unwrap();
            assert!(theory(&a).is_err(), "{case}");
            assert_eq!(fs::read(&output).unwrap(), accepted);
        }
    }
}
