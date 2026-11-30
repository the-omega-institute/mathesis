//! Explicit operator import of reviewed scientific packages. Never exports review
//! reasons, private identities, task execution history, or inferred account credit.
use super::*;
fn canonical(v: &Value) -> Result<Vec<u8>> {
    fn sorted(v: &Value) -> Value {
        match v {
            Value::Object(m) => Value::Object(
                m.iter()
                    .map(|(k, v)| (k.clone(), sorted(v)))
                    .collect::<BTreeMap<_, _>>()
                    .into_iter()
                    .collect(),
            ),
            Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
            v => v.clone(),
        }
    }
    Ok(serde_json::to_vec(&sorted(v))?)
}
fn public_url(s: &str) -> Result<&str> {
    let u = reqwest::Url::parse(s).map_err(|_| msg("invalid public HTTPS source"))?;
    require(
        u.scheme() == "https"
            && u.host_str().is_some()
            && u.username().is_empty()
            && u.password().is_none(),
        "source link must be public HTTPS",
    )?;
    Ok(s)
}
fn checked_file(root: &Path, work: &str, artifact: &Value) -> Result<PathBuf> {
    let name = strval(&artifact["name"])?;
    require(
        !name.is_empty() && name != "." && name != ".." && !name.contains(['\\', '/']),
        "artifact must be a single filename",
    )?;
    let path = inside(root, &format!("{work}/{name}"))?;
    let content = fs::read(&path)?;
    require(
        artifact["bytes"] == content.len() as u64 && artifact["sha256"] == sha256(&content),
        "artifact differs from reviewed package",
    )?;
    Ok(path)
}
fn revision_note(s: &str) -> bool {
    s.strip_prefix("note-v")
        .and_then(|s| s.strip_suffix(".json"))
        .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
}
pub fn prepare(
    selection_file: &Path,
    artifact_root: &Path,
    published_on: &str,
) -> Result<(Value, Vec<(PathBuf, String)>)> {
    let selection = read_json(selection_file)?;
    let result = &selection["result"];
    let review = &selection["review"];
    let envelope = &selection["envelope"];
    require(
        result["outcome"] == "completed" && review["verdict"] == "PASS",
        "only completed upstream-approved packages can be indexed",
    )?;
    let digest = sha256(&canonical(result)?);
    require(
        envelope["result_hash"] == digest && review["binding"]["result_hash"] == digest,
        "upstream review not bound to package",
    )?;
    for key in ["task_id", "workflow_hash"] {
        require(
            review["binding"][key] == envelope[key],
            "upstream review identity mismatch",
        )?;
    }
    let paper = &envelope["metadata"]["paper"];
    require(
        paper["purpose"] == "publication" && paper["make_public_after_acceptance"] == true,
        "private-review package cannot enter public collection",
    )?;
    let work = strval(&envelope["metadata"]["work_id"])?;
    require(
        !work.is_empty()
            && work.len() <= 160
            && work.as_bytes()[0].is_ascii_alphanumeric()
            && work
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
        "invalid work identifier",
    )?;
    let artifacts = array(&result["artifacts"])?;
    let manifests = artifacts
        .iter()
        .filter(|a| a["name"].as_str().is_some_and(revision_note))
        .collect::<Vec<_>>();
    let (note, meta) = if manifests.len() == 1 {
        let note = read_json(&checked_file(artifact_root, work, manifests[0])?)?;
        require(
            note["schema_version"] == "short-note.v1",
            "unsupported note package",
        )?;
        let meta = note["metadata"].clone();
        (note, meta)
    } else if manifests.is_empty() {
        let handoffs = artifacts
            .iter()
            .filter(|a| a["name"] == "handoff.json")
            .collect::<Vec<_>>();
        require(
            handoffs.len() == 1,
            "one reviewed scientific manifest required",
        )?;
        let note = read_json(&checked_file(artifact_root, work, handoffs[0])?)?;
        require(
            note["schema_version"] == "outreach-mathesis-handoff.v1",
            "unsupported handoff package",
        )?;
        let meta = note["source_note"].clone();
        (note, meta)
    } else {
        return Err(msg("ambiguous scientific manifests"));
    };
    let revision = meta["revision"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or_else(|| msg("revision must be positive integer"))?
        .to_string();
    require(
        result["task_id"] == envelope["task_id"]
            && meta["id"] == work
            && envelope["metadata"]["version"] == revision,
        "note task/identity/version differs from selected delivery",
    )?;
    require(
        meta["creators"] == paper["authors"] && meta["title"] == paper["title"],
        "reviewed authors/title differ from delivery",
    )?;
    require(
        strval(&meta["license"])?.to_lowercase() == "cc-by-4.0",
        "import requires CC BY 4.0",
    )?;
    let authors = array(&meta["creators"])?
        .iter()
        .map(|a| {
            Value::Object(
                ["name", "affiliation", "orcid"]
                    .iter()
                    .filter_map(|k| a.get(k).map(|v| ((*k).into(), v.clone())))
                    .collect(),
            )
        })
        .collect::<Vec<_>>();
    let mut files = BTreeMap::new();
    let mut copies = vec![];
    for (role, field) in [("note-pdf", "pdf"), ("source-archive", "source")] {
        let matches = artifacts
            .iter()
            .filter(|a| {
                a["role"] == role && (field != "source" || a["name"] == envelope["source"]["name"])
            })
            .collect::<Vec<_>>();
        require(
            matches.len() == 1,
            "exactly one scientific artifact per role required",
        )?;
        let artifact = matches[0];
        if field == "source" {
            for key in ["name", "bytes", "sha256"] {
                require(
                    artifact[key] == envelope["source"][key],
                    "source artifact differs from selected delivery",
                )?;
            }
        }
        let source = checked_file(artifact_root, work, artifact)?;
        let name = strval(&artifact["name"])?;
        require(
            note["files"][name] == artifact["sha256"],
            "scientific manifest does not bind file",
        )?;
        let destination = format!("/collections/trureturing/{work}/v{revision}/{name}");
        files.insert(
            field,
            json!({"url":destination,"sha256":artifact["sha256"]}),
        );
        copies.push((source, destination));
    }
    let proof = public_url(strval(&meta["evidence_url"])?)?;
    let suffix = proof
        .strip_prefix("https://github.com/the-omega-institute/trureturing/blob/")
        .ok_or_else(|| msg("Lean evidence needs exact public source revision"))?;
    let (rev, path) = suffix
        .split_once('/')
        .ok_or_else(|| msg("missing Lean source path"))?;
    let (path, fragment) = path
        .split_once('#')
        .map(|(p, f)| (p, Some(f)))
        .unwrap_or((path, None));
    require(
        hex(rev, 40)
            && path.ends_with(".lean")
            && !path.is_empty()
            && fragment.is_none_or(|s| {
                s.strip_prefix('L')
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            }),
        "Lean evidence needs exact public source revision",
    )?;
    let confirmation = read_json(
        &selection_file
            .parent()
            .ok_or_else(|| msg("selection parent missing"))?
            .join("checked-confirmation.json"),
    )?;
    require(
        confirmation["source_sha256"] == envelope["source"]["sha256"],
        "original problem metadata not bound to selected source",
    )?;
    let mut problems = vec![];
    let mut seen = vec![];
    for claim in array(&confirmation["claims"])? {
        if claim["excluded"] == true {
            continue;
        }
        if let Some(problem) = claim.get("settles").filter(|p| !p.is_null()) {
            if seen.contains(problem) {
                continue;
            }
            seen.push(problem.clone());
            let source = &problem["source"];
            require(
                [
                    "arxiv",
                    "doi",
                    "oeis",
                    "zenodo",
                    "url",
                    "named_work",
                    "personal",
                    "hexagon",
                ]
                .contains(&source["kind"].as_str().unwrap_or_default()),
                "unsupported original source",
            )?;
            if source["kind"] == "url" {
                public_url(strval(&source["locator"])?)?;
            }
            let source: serde_json::Map<_, _> = ["kind", "locator", "year"]
                .iter()
                .filter_map(|k| source.get(k).map(|v| ((*k).into(), v.clone())))
                .collect();
            problems.push(json!({"name":problem["name"],"source":source}));
        }
    }
    let mut work = json!({"id":work,"revision":revision,"title":meta["title"],"abstract":meta["abstract"],"summary":meta["summary"],"authors":authors,"license":"CC-BY-4.0","published_on":published_on,"problem_ids":meta["problem_ids"],"problems":problems,"lean":{"url":proof,"revision":rev},"review":{"basis":"upstream_manuscript_review","source":"Trureturing research workflow"}});
    for (field, value) in files {
        work[field] = value;
    }
    Ok((work, copies))
}
pub fn run(a: &Args) -> Result<()> {
    a.allowed(
        &["selections", "artifacts", "published-on", "web"],
        &["authorize-publication"],
        0,
    )?;
    require(
        a.flags.contains("authorize-publication"),
        "explicit --authorize-publication required",
    )?;
    let date = a.get("published-on")?;
    let fmt = time::format_description::parse_borrowed::<1>("[year]-[month]-[day]")
        .map_err(|e| msg(e.to_string()))?;
    time::Date::parse(date, &fmt).map_err(|_| msg("publication date must be YYYY-MM-DD"))?;
    require(date.len() == 10, "publication date must be YYYY-MM-DD")?;
    let web = Path::new(a.value_or("web", "web"));
    let output = web.join("src/data/project-notes.json");
    let existing = if output.exists() {
        read_json(&output)?
    } else {
        json!({"schema":"mathesis.project-notes.v1","works":[]})
    };
    require(
        existing["schema"] == "mathesis.project-notes.v1",
        "unsupported project note schema",
    )?;
    let mut works = BTreeMap::new();
    for w in array(&existing["works"])? {
        let key = (
            strval(&w["id"])?.to_owned(),
            strval(&w["revision"])?
                .parse::<u64>()
                .map_err(|_| msg("invalid published revision"))?,
        );
        require(
            works.insert(key, w.clone()).is_none(),
            "duplicate published revision",
        )?;
    }
    let mut selections = vec![];
    for row in fs::read_dir(a.get("selections")?)? {
        let row = row?;
        if row.file_type()?.is_dir() {
            let p = row.path().join("selection.json");
            if p.exists() {
                selections.push(p);
            }
        }
    }
    selections.sort();
    require(!selections.is_empty(), "no selected notes")?;
    let mut copies = vec![];
    for selection in selections {
        let (mut work, files) = prepare(&selection, Path::new(a.get("artifacts")?), date)?;
        let key = (
            strval(&work["id"])?.to_owned(),
            strval(&work["revision"])?
                .parse::<u64>()
                .map_err(|_| msg("invalid revision"))?,
        );
        if let Some(old) = works.get(&key) {
            work["published_on"] = old["published_on"].clone();
            if let Some(guide) = old.get("plain_language") {
                work["plain_language"] = guide.clone();
            }
            require(work == *old, "published scientific revision is immutable")?;
        }
        works.insert(key, work);
        copies.extend(files);
    }
    // Complete all input, immutability and destination checks before any write.
    for (source, url) in &copies {
        let dest = web.join("public").join(url.trim_start_matches('/'));
        if dest.exists() {
            require(
                fs::read(source)? == fs::read(&dest)?,
                "refusing to overwrite published artifact",
            )?;
        }
    }
    for (source, url) in &copies {
        let dest = web.join("public").join(url.trim_start_matches('/'));
        fs::create_dir_all(
            dest.parent()
                .ok_or_else(|| msg("artifact destination missing"))?,
        )?;
        fs::copy(source, dest)?;
    }
    write_json(
        &output,
        &json!({"schema":existing["schema"],"works":works.values().collect::<Vec<_>>()}),
    )?;
    println!(
        "{}",
        json!({"notes":works.keys().map(|(id,_)|id).collect::<std::collections::BTreeSet<_>>().len(),"versions":works.len(),"scientific_files":copies.len()})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture {
        root: tempfile::TempDir,
        selection: Value,
    }
    impl Fixture {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let folder = root.path().join("artifacts/test-note");
            fs::create_dir_all(&folder).unwrap();
            fs::create_dir_all(root.path().join("selections/test-note")).unwrap();
            let scientific = BTreeMap::from([
                ("note-v1.pdf", b"%PDF-public-science".to_vec()),
                ("source-v1.zip", b"public-source".to_vec()),
            ]);
            let meta = json!({"id":"test-note","revision":1,"title":"A result","creators":[{"name":"An Author","affiliation":"Chrono AI, Singapore","private_account":"SECRET"}],"license":"cc-by-4.0","abstract":"An abstract","summary":"A summary","problem_ids":["original-question"],"evidence_url":format!("https://github.com/the-omega-institute/trureturing/blob/{}/Proof.lean#L10","a".repeat(40))});
            let hashes: BTreeMap<_, _> = scientific.iter().map(|(n, b)| (*n, sha256(b))).collect();
            let manifest = json!({"schema_version":"short-note.v1","metadata":meta,"files":hashes});
            let mut artifacts = vec![];
            for (name, content) in scientific.into_iter().chain(std::iter::once((
                "note-v1.json",
                canonical(&manifest).unwrap(),
            ))) {
                fs::write(folder.join(name), &content).unwrap();
                artifacts.push(json!({"name":name,"bytes":content.len(),"sha256":sha256(&content),"role":if name.ends_with(".pdf"){"note-pdf"}else if name.ends_with(".zip"){"source-archive"}else{"manifest"}}));
            }
            let source = artifacts
                .iter()
                .find(|a| a["name"] == "source-v1.zip")
                .unwrap()
                .clone();
            let result = json!({"outcome":"completed","task_id":"PRIVATE-TASK","artifacts":artifacts,"report":"SECRET PRIVATE REVIEW"});
            let hash = sha256(&canonical(&result).unwrap());
            let selection = json!({"result":result,"review":{"verdict":"PASS","binding":{"result_hash":hash,"task_id":"PRIVATE-TASK","workflow_hash":"workflow"}},"envelope":{"result_hash":hash,"task_id":"PRIVATE-TASK","workflow_hash":"workflow","source":source,"metadata":{"work_id":"test-note","version":"1","paper":{"purpose":"publication","make_public_after_acceptance":true,"authors":meta["creators"],"title":meta["title"]}}}});
            let f = Self { root, selection };
            f.save();
            write_json(&f.root.path().join("selections/test-note/checked-confirmation.json"),&json!({"source_sha256":source["sha256"],"claims":[{"settles":{"name":"Original Poser's question","source":{"kind":"oeis","locator":"A123456","private_note":"SECRET"},"internal":"SECRET"}}]})).unwrap();
            f
        }
        fn save(&self) {
            write_json(
                &self.root.path().join("selections/test-note/selection.json"),
                &self.selection,
            )
            .unwrap();
        }
        fn prepare(&self) -> Result<(Value, Vec<(PathBuf, String)>)> {
            prepare(
                &self.root.path().join("selections/test-note/selection.json"),
                &self.root.path().join("artifacts"),
                "2026-11-04",
            )
        }
        fn args(&self, authorize: bool) -> Args {
            let mut a = Args::default();
            for (k, v) in [
                (
                    "selections",
                    self.root
                        .path()
                        .join("selections")
                        .to_string_lossy()
                        .into_owned(),
                ),
                (
                    "artifacts",
                    self.root
                        .path()
                        .join("artifacts")
                        .to_string_lossy()
                        .into_owned(),
                ),
                (
                    "web",
                    self.root.path().join("web").to_string_lossy().into_owned(),
                ),
                ("published-on", "2026-11-04".into()),
            ] {
                a.options.insert(k.into(), v);
            }
            if authorize {
                a.flags.insert("authorize-publication".into());
            }
            a
        }
    }
    #[test]
    fn only_science_is_public_and_exact_retry_preserves_reading_guide() {
        let f = Fixture::new();
        let (work, copies) = f.prepare().unwrap();
        assert_eq!(copies.len(), 2);
        assert_eq!(work["authors"][0]["name"], "An Author");
        assert_eq!(work["problems"][0]["name"], "Original Poser's question");
        let public = serde_json::to_string(&work).unwrap();
        assert!(!public.contains("SECRET") && !public.contains("PRIVATE-TASK"));
        run(&f.args(true)).unwrap();
        let path = f.root.path().join("web/src/data/project-notes.json");
        let mut existing = read_json(&path).unwrap();
        existing["works"][0]["plain_language"] =
            json!({"en":"A complete guide.","zh":"完整的论文解读。"});
        write_json(&path, &existing).unwrap();
        run(&f.args(true)).unwrap();
        assert_eq!(read_json(&path).unwrap(), existing);
    }
    #[test]
    fn deliberate_publication_and_complete_batch_validation_precede_writes() {
        let f = Fixture::new();
        assert!(run(&f.args(false)).is_err());
        assert!(!f.root.path().join("web").exists());
        fs::write(
            f.root.path().join("artifacts/test-note/note-v1.pdf"),
            b"tampered",
        )
        .unwrap();
        assert!(run(&f.args(true)).is_err());
        assert!(!f.root.path().join("web").exists());
    }
    #[test]
    fn publication_date_requires_a_real_zero_padded_calendar_date_before_writes() {
        let f = Fixture::new();
        for date in [
            "2026-02-29",
            "2026-04-31",
            "2026-00-01",
            "2026-01-00",
            "2026-1-04",
            "2026-11-4",
            "+2026-11-04",
            "2026-11-04T00:00:00Z",
        ] {
            let mut args = f.args(true);
            args.options.insert("published-on".into(), date.into());
            assert!(run(&args).is_err(), "accepted invalid date {date}");
            assert!(!f.root.path().join("web").exists());
        }
        let mut args = f.args(true);
        args.options
            .insert("published-on".into(), "2024-02-29".into());
        run(&args).unwrap();
        let output = read_json(&f.root.path().join("web/src/data/project-notes.json")).unwrap();
        assert_eq!(output["works"][0]["published_on"], "2024-02-29");
    }
    #[test]
    fn unapproved_private_or_unbound_packages_are_refused() {
        for case in ["review", "result", "task", "private", "version"] {
            let mut f = Fixture::new();
            match case {
                "review" => f.selection["review"]["verdict"] = "FAIL".into(),
                "result" => f.selection["result"]["report"] = "changed".into(),
                "task" => f.selection["review"]["binding"]["task_id"] = "wrong".into(),
                "private" => {
                    f.selection["envelope"]["metadata"]["paper"]["make_public_after_acceptance"] =
                        false.into()
                }
                "version" => f.selection["envelope"]["metadata"]["version"] = "2".into(),
                _ => unreachable!(),
            };
            f.save();
            assert!(f.prepare().is_err(), "{case}");
        }
    }
    #[test]
    fn published_versions_and_artifact_bytes_are_immutable() {
        let f = Fixture::new();
        run(&f.args(true)).unwrap();
        let path = f.root.path().join("web/src/data/project-notes.json");
        let mut old = read_json(&path).unwrap();
        old["works"][0]["title"] = "Previously published title".into();
        write_json(&path, &old).unwrap();
        let bytes = fs::read(&path).unwrap();
        assert!(run(&f.args(true)).is_err());
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}
