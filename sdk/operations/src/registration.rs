//! Verify the committed Mathesis file registry using published Chrono judges.
use super::*;
use std::{collections::BTreeSet, io::Write};

const CONFIG: &str = ".chrono-harness/config.json";
const FILEMAP: &str = ".chrono-harness/FILEMAP.json";
const PROJECTS: &str = ".chrono-harness/projects.json";
const PINS: &str = ".config/mise/conf.d/chrono-harness.toml";

fn pinned_tools(root: &Path, install: bool) -> Result<BTreeMap<&'static str, PathBuf>> {
    use std::os::unix::fs::PermissionsExt;
    let platform = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => "linux-x64",
        ("macos", "aarch64") => "macos-arm64",
        _ => return Err(msg("unsupported Chrono release platform")),
    };
    let pins: toml::Value = toml::from_str(&fs::read_to_string(root.join(PINS))?)
        .map_err(|error| msg(error.to_string()))?;
    let directory = root.join(".chrono-harness/state/registration-tools");
    let mut tools = BTreeMap::new();
    for (name, repository) in [
        ("chrono-harness", "chrono-harness-runner"),
        (
            "chrono-judge-registration",
            "chrono-harness-judge-registration",
        ),
        ("chrono-judge-filemap", "chrono-harness-judge-filemap"),
    ] {
        let pin = &pins["tools"][format!("http:{name}")]["platforms"][platform];
        let expected = pin["checksum"]
            .as_str()
            .and_then(|s| s.strip_prefix("sha256:"))
            .filter(|s| hex(s, 64))
            .ok_or_else(|| msg("missing pinned native tool checksum"))?;
        let path = if install {
            let path = directory.join(name);
            if !path.is_file() || sha256(&fs::read(&path)?) != expected {
                let url = pin["url"]
                    .as_str()
                    .ok_or_else(|| msg("missing pinned native tool release URL"))?;
                require(
                    url.starts_with(&format!(
                        "https://github.com/chrono-harness/{repository}/releases/download/"
                    )),
                    "unexpected native tool source",
                )?;
                let client = Client::builder()
                    .timeout(Duration::from_secs(90))
                    .redirect(reqwest::redirect::Policy::limited(5))
                    .build()?;
                let data = bytes(client.get(url).send()?)?;
                require(
                    sha256(&data) == expected,
                    &format!("native tool checksum mismatch: {name}"),
                )?;
                fs::create_dir_all(&directory)?;
                let temporary = directory.join(format!("{name}.{}", std::process::id()));
                fs::write(&temporary, data)?;
                fs::set_permissions(&temporary, fs::Permissions::from_mode(0o755))?;
                fs::rename(temporary, &path)?;
            }
            path
        } else {
            std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                .map(|directory| directory.join(name))
                .find(|p| p.is_file())
                .ok_or_else(|| {
                    msg(format!(
                        "missing pinned native tool {name}; run harness setup"
                    ))
                })?
        };
        require(
            sha256(&fs::read(&path)?) == expected,
            &format!("native tool checksum mismatch: {name}"),
        )?;
        let path = path.canonicalize()?;
        let actual = String::from_utf8(command(
            path.to_str()
                .ok_or_else(|| msg("native tool path is not UTF-8"))?,
            &["--version".into()],
        )?)
        .map_err(|_| msg("native tool version is not UTF-8"))?;
        let version = pins["tools"][format!("http:{name}")]["version"]
            .as_str()
            .ok_or_else(|| msg("missing pinned native tool version"))?;
        let release_version = version.split('-').next().unwrap_or(version);
        require(
            actual == format!("{name} {version}\n")
                || actual == format!("{name} {release_version}\n"),
            &format!("native tool version mismatch: {name}"),
        )?;
        println!(
            "Chrono tool: {} | executable: {} | sha256: {}",
            actual.trim_end(),
            path.display(),
            expected
        );
        tools.insert(name, path);
    }
    Ok(tools)
}

fn native(root: &Path, program: &Path, operation: &str, input: &[Value]) -> Result<Vec<Value>> {
    let mut paths = vec![
        program
            .parent()
            .ok_or_else(|| msg("native tool missing parent"))?
            .to_path_buf(),
    ];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let mut child = Command::new(program)
        .arg(operation)
        .current_dir(root)
        .env(
            "PATH",
            std::env::join_paths(paths).map_err(|error| msg(error.to_string()))?,
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| msg("missing judge input"))?;
    for value in input {
        serde_json::to_writer(&mut stdin, value)?;
        stdin.write_all(b"\n")?;
    }
    drop(stdin);
    let mut output = Vec::new();
    let result = child
        .stdout
        .take()
        .ok_or_else(|| msg("missing judge output"))?
        .take(CAP as u64 + 1)
        .read_to_end(&mut output);
    if result.is_err() || output.len() > CAP {
        let _ = child.kill();
        let _ = child.wait();
        return Err(msg("native registration output exceeds bound"));
    }
    require(
        child.wait()?.success(),
        &format!("{} {operation} failed", program.display()),
    )?;
    serde_json::Deserializer::from_slice(&output)
        .into_iter::<Value>()
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(Into::into)
}

fn single(root: &Path, program: &Path, operation: &str, input: Value) -> Result<Value> {
    let mut responses = native(root, program, operation, &[input])?;
    require(
        responses.len() == 1,
        "unexpected native registration response count",
    )?;
    Ok(responses.remove(0))
}

fn validate_checkout(revision: &str, checkout: &Value) -> Result<()> {
    require(checkout["head"] == revision, "candidate revision changed")?;
    require(
        array(&checkout["tracked"])?.is_empty()
            && array(&checkout["untracked"])?.is_empty()
            && array(&checkout["index_flags"])?
                .iter()
                .all(|entry| entry["tag"] == "H"),
        "candidate has changed tracked inputs, unregistered files or index flags",
    )
}

fn validate_inventory(root: &Path, inventory: &Value, filemap: &Value) -> Result<()> {
    let entries = inventory["entries"]
        .as_object()
        .ok_or_else(|| msg("missing candidate inventory"))?;
    let mut declared = BTreeSet::new();
    for entry in array(&filemap["files"])? {
        let path = strval(&entry["path"])?;
        require(
            declared.insert(path),
            &format!("duplicate registered path {path}"),
        )?;
        let actual = entries
            .get(path)
            .ok_or_else(|| msg(format!("registered path missing from candidate: {path}")))?;
        let symlink = entry.get("symlink");
        require(
            (actual["mode"] == "120000") == symlink.is_some(),
            &format!("registered symlink type differs: {path}"),
        )?;
        if let Some(target) = symlink {
            require(
                fs::read_link(root.join(path))? == Path::new(strval(target)?),
                &format!("registered symlink target differs: {path}"),
            )?;
        }
    }
    let missing: Vec<_> = entries
        .keys()
        .filter(|path| !declared.contains(path.as_str()))
        .collect();
    require(
        missing.is_empty(),
        &format!("unregistered candidate paths: {missing:?}"),
    )
}

fn selection(
    root: &Path,
    program: &Path,
    edges: &[Value],
    path: &str,
    expected: &[&str],
) -> Result<()> {
    let result = single(
        root,
        program,
        "closure-v1",
        json!({
            "base": [], "candidate": edges,
            "seeds": [{"id":"changed-file","node":format!("file:{path}"),"reference":path,"reason":"changed"}],
            "reachable_only":true
        }),
    )?;
    let actual: BTreeSet<_> = array(&result["selected_tests"])?
        .iter()
        .map(strval)
        .collect::<Result<_>>()?;
    require(
        actual == expected.iter().copied().collect(),
        &format!("registered test selection differs for {path}: {actual:?}"),
    )
}

pub(crate) fn verify(args: &Args) -> Result<()> {
    args.allowed(&[], &["install-tools"], 0)?;
    let root = PathBuf::from(
        String::from_utf8(command(
            "git",
            &["rev-parse".into(), "--show-toplevel".into()],
        )?)
        .map_err(|_| msg("invalid Git root"))?
        .trim(),
    );
    let revision = String::from_utf8(command("git", &["rev-parse".into(), "HEAD".into()])?)
        .map_err(|_| msg("invalid Git revision"))?;
    let revision = revision.trim();
    require(hex(revision, 40), "missing exact candidate revision")?;
    let tools = pinned_tools(&root, args.flags.contains("install-tools"))?;
    let config = read_json(&root.join(CONFIG))?;
    let artifacts: Vec<_> = array(&config["artifacts"])?
        .iter()
        .map(|entry| strval(&entry["path"]))
        .collect::<Result<_>>()?;
    let facts = native(
        &root,
        &tools["chrono-harness"],
        "git-facts-v1",
        &[
            json!({"mode":"config","config":CONFIG,"base":revision,"candidate":revision}),
            json!({"op":"checked-out-snapshot","endpoint":"candidate"}),
            json!({"op":"candidate-inventory"}),
            json!({"op":"checkout-excluding","artifacts":artifacts}),
        ],
    )?;
    require(
        facts.len() == 4 && facts.iter().all(|fact| fact.get("Ok").is_some()),
        "native Git facts rejected the candidate",
    )?;
    validate_checkout(revision, &facts[3]["Ok"])?;
    let documents = &facts[1]["Ok"]["values"];
    require(
        documents[CONFIG] == config,
        "checked registry configuration differs",
    )?;
    let registered = single(
        &root,
        &tools["chrono-judge-registration"],
        "worktree-inputs-v1",
        json!({"operation":"snapshot","entry":CONFIG,"documents":documents}),
    )?;
    require(
        registered["effective_config"] == CONFIG && registered["filemap"] == documents[FILEMAP],
        "native registration differs from candidate",
    )?;
    let filemap = &documents[FILEMAP];
    validate_inventory(&root, &facts[2]["Ok"], filemap)?;
    let execution = single(
        &root,
        &tools["chrono-judge-registration"],
        "execution-declarations-v1",
        json!({"filemap":filemap,"projects":documents[PROJECTS]}),
    )?;
    require(
        execution["methods"].get("Ok").is_some(),
        "native execution declarations rejected",
    )?;
    let mut edges = Vec::new();
    for file in array(&filemap["files"])? {
        for edge in array(&file["edges"])? {
            edges.push(json!({"from":format!("file:{}", strval(&file["path"])?),"kind":edge["kind"],"to":edge["to"]}));
        }
    }
    selection(
        &root,
        &tools["chrono-judge-filemap"],
        &edges,
        "web/src/test/research-citations.json",
        &["test:api-tests", "test:web-tests"],
    )?;
    selection(
        &root,
        &tools["chrono-judge-filemap"],
        &edges,
        "api/crates/verifier/src/lib.rs",
        &[
            "test:api-tests",
            "test:sdk-catalog-tests",
            "test:sdk-contribute-tests",
            "test:sdk-operations-tests",
            "test:sdk-projection-tests",
            "test:sdk-proof-harness-tests",
            "test:verifier-tests",
        ],
    )?;
    selection(
        &root,
        &tools["chrono-judge-filemap"],
        &edges,
        "api/crates/layer2-core/src/lib.rs",
        &[
            "test:api-tests",
            "test:sdk-catalog-tests",
            "test:sdk-operations-tests",
        ],
    )?;
    selection(
        &root,
        &tools["chrono-judge-filemap"],
        &edges,
        "infra/verifier/lean-toolchain",
        &[
            "test:api-tests",
            "test:sdk-proof-harness-tests",
            "test:verifier-tests",
            "test:web-tests",
        ],
    )?;
    selection(
        &root,
        &tools["chrono-judge-filemap"],
        &edges,
        "sdk/catalog/projection/Cargo.toml",
        &[
            "test:sdk-catalog-tests",
            "test:sdk-contribute-tests",
            "test:sdk-operations-tests",
            "test:sdk-projection-tests",
            "test:sdk-proof-harness-tests",
        ],
    )?;
    println!("Mathesis registry verified at {revision}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_exact_candidate_inventory_and_instruction_symlink() {
        let root = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink("CLAUDE.md", root.path().join("AGENTS.md")).unwrap();
        let inventory =
            json!({"entries":{"CLAUDE.md":{"mode":"100644"},"AGENTS.md":{"mode":"120000"}}});
        let registered =
            json!({"files":[{"path":"CLAUDE.md"},{"path":"AGENTS.md","symlink":"CLAUDE.md"}]});
        validate_inventory(root.path(), &inventory, &registered).unwrap();
        assert!(
            validate_inventory(
                root.path(),
                &inventory,
                &json!({"files":[{"path":"CLAUDE.md"}]})
            )
            .is_err()
        );
        let mut changed = registered;
        changed["files"][1]["symlink"] = json!("README.md");
        assert!(validate_inventory(root.path(), &inventory, &changed).is_err());
    }

    #[test]
    fn requires_clean_candidate_and_ordinary_index() {
        let mut facts =
            json!({"head":"revision","tracked":[],"untracked":[],"index_flags":[{"tag":"H"}]});
        validate_checkout("revision", &facts).unwrap();
        assert!(validate_checkout("other", &facts).is_err());
        facts["untracked"] = json!(["new.rs"]);
        assert!(validate_checkout("revision", &facts).is_err());
        facts["untracked"] = json!([]);
        facts["index_flags"][0]["tag"] = json!("S");
        assert!(validate_checkout("revision", &facts).is_err());
    }
}
