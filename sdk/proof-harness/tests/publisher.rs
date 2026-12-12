//! Synthetic transport/evidence fixtures. No Lean execution or credit is asserted.
use mathesis_proof_harness::Result;
use mathesis_proof_harness::paper;
use mathesis_proof_harness::publisher::{self, Github, REPO};
use mathesis_verifier::{STANDARD_AXIOMS, digest};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Write},
};
struct Mock {
    pr: Value,
    run: Value,
    artifact: Value,
    raw: Vec<u8>,
    plan_raw: Vec<u8>,
    receipt_raw: Vec<u8>,
    calls: Vec<Vec<String>>,
    saved: Option<Value>,
    assets: std::collections::BTreeMap<u64, (String, Vec<u8>)>,
    maintenance: bool,
    closed_request: bool,
    uncertain_create: bool,
    fail_lookup: bool,
    hide_draft_tag: bool,
    interrupt_upload: bool,
    bad_gateway_result: Option<&'static str>,
    starter_id: Option<u64>,
    elaboration: Option<Vec<u8>>,
    registry: Option<Value>,
    provider: Value,
    commit: Value,
}
fn fixture() -> Mock {
    let identity = json!({"repository":REPO,"pull_request":7,"contributor":"original-author","contributor_id":42,"base":"b".repeat(40),"head":"a".repeat(40),"harness_revision":"c".repeat(40)});
    let target = "import Mathlib\ndef wishpool_target_prop : Prop := True\n";
    let solution =
        "import Target\ntheorem wishpool_solution : wishpool_target_prop := by trivial\n";
    let toolchain = "leanprover/lean4:v4.35.0, Mathlib 56a005855ea17e0b0958f73ec801ae140b0a1679";
    let plan = json!({"schema":"mathesis.proof-contribution.v1","identity":identity,"maintenance":false,"shards":[{"id":"request-97","request":97,"title":"A synthetic target","source_url":"https://example.org/source","environment":{"lean_toolchain":"leanprover/lean4:v4.35.0","mathlib_revision":"56a005855ea17e0b0958f73ec801ae140b0a1679"},"environment_files":{},"input_digest":"fixture-input","verification":{"target":target,"target_digest":digest(target),"toolchain":toolchain,"solution":solution}}]});
    let receipt = json!({"schema":"mathesis.proof-contribution.v1","identity":identity,"target":"request-97","request":97,"input_digest":"fixture-input","receipt":{"verdict":"proved","reason":"Synthetic transport fixture only","target_digest":digest(target),"solution_digest":digest(solution),"toolchain":toolchain,"axioms":[],"checked_at":"2026-11-30T00:00:00Z","duration":1},"comparison":{"backend":"lean-lake-comparator.v1","sandboxed":true,"lean_kernel":true,"nanoda":true,"target_digest":digest(target),"solution_digest":digest(solution),"toolchain":toolchain,"permitted_axioms":STANDARD_AXIOMS,"report_digest":digest("fixture kernel log")}});
    let mut m = Mock {
        pr: json!({"merged":true,"state":"open","draft":false,"merge_commit_sha":"d".repeat(40),"head":{"sha":"a".repeat(40)},"base":{"repo":{"full_name":REPO,"id":1475848738},"ref":"main","sha":"b".repeat(40)},"user":{"id":42,"login":"original-author"}}),
        run: json!({"id":8,"workflow_id":9,"event":"pull_request_target","path":".github/workflows/proof.yml","repository":{"full_name":REPO,"id":1475848738},"conclusion":"success","head_sha":"a".repeat(40),"run_attempt":1,"html_url":format!("https://github.com/{REPO}/actions/runs/8")}),
        artifact: json!({"id":1,"name":"contribution-7-1","expired":false,"size_in_bytes":1,"workflow_run":{"id":8}}),
        raw: vec![],
        plan_raw: serde_json::to_vec_pretty(&plan).unwrap(),
        receipt_raw: serde_json::to_vec_pretty(&receipt).unwrap(),
        calls: vec![],
        saved: None,
        assets: Default::default(),
        maintenance: false,
        closed_request: false,
        uncertain_create: false,
        fail_lookup: false,
        hide_draft_tag: false,
        interrupt_upload: false,
        bad_gateway_result: None,
        starter_id: None,
        elaboration: None,
        registry: None,
        provider: Value::Null,
        commit: Value::Null,
    };
    m.repack(false);
    m
}
impl Mock {
    fn paper(&self) -> bool {
        self.run["path"] == paper::PROOF_WORKFLOW
    }

    fn repack(&mut self, duplicate: bool) {
        let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
        for (name, bytes) in [
            ("plan.json", self.plan_raw.as_slice()),
            ("proof-output/receipt.json", self.receipt_raw.as_slice()),
            ("proof-output/kernel.log", b"fixture kernel log".as_slice()),
        ] {
            z.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(bytes).unwrap();
        }
        if let Some(elaboration) = &self.elaboration {
            z.start_file(
                "proof-output/elaboration.json",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            z.write_all(elaboration).unwrap();
        }
        if duplicate {
            z.start_file("copy.json", zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(b"{}").unwrap();
        }
        self.raw = z.finish().unwrap().into_inner();
        if duplicate {
            let offsets = self
                .raw
                .windows(9)
                .enumerate()
                .filter_map(|(i, b)| (b == b"copy.json").then_some(i))
                .collect::<Vec<_>>();
            for i in offsets {
                self.raw[i..i + 9].copy_from_slice(b"plan.json");
            }
        }
        self.artifact["size_in_bytes"] = json!(self.raw.len());
        self.artifact["digest"] = json!(format!("sha256:{:x}", Sha256::digest(&self.raw)));
    }
    fn mutate(&mut self, part: &str, field: &str, value: Value) {
        let raw = if part == "plan" {
            &mut self.plan_raw
        } else {
            &mut self.receipt_raw
        };
        let mut v: Value = serde_json::from_slice(raw).unwrap();
        v[field] = value;
        *raw = serde_json::to_vec_pretty(&v).unwrap();
        self.repack(false);
    }
    fn creates(&self) -> usize {
        self.calls
            .iter()
            .filter(|a| {
                a.starts_with(&["release".into(), "create".into()])
                    || (a.get(2).is_some_and(|s| s == "POST")
                        && a.get(3).is_some_and(|s| s.ends_with("/releases")))
            })
            .count()
    }
    fn merges(&self) -> usize {
        self.calls
            .iter()
            .filter(|a| a.get(2).is_some_and(|s| s == "PUT"))
            .count()
    }
}
impl Github for Mock {
    fn call(&mut self, args: &[String]) -> Result<Option<Vec<u8>>> {
        self.calls.push(args.to_vec());
        if self.paper() && args.starts_with(&["api".into(), "--method".into(), "POST".into()]) {
            let endpoint = args[3].as_str();
            if endpoint == "repos/fixture/paper/releases" {
                let field = |key: &str| args.iter().find_map(|arg| arg.strip_prefix(key)).unwrap();
                let tag = field("tag_name=");
                let anchor = field("target_commitish=");
                assert!(args.iter().any(|arg| arg == "draft=true"));
                assert!(args.iter().any(|arg| arg == "make_latest=false"));
                let body = fs::read_to_string(field("body=@")).unwrap();
                let record: Value = serde_json::from_str(&body).unwrap();
                assert_eq!(record["execution"]["run_id"], 8);
                self.saved = Some(json!({"id":11, "draft":true, "tag_name":tag,
                    "target_commitish":anchor, "body":body, "assets":[], "author":{"login":"github-actions[bot]"},
                    "html_url":"https://github.com/receipt"}));
                if self.uncertain_create {
                    return Err("publication uncertain".into());
                }
                return Ok(Some(
                    serde_json::to_vec(self.saved.as_ref().unwrap()).unwrap(),
                ));
            }
            let name = endpoint
                .strip_prefix(
                    "https://uploads.github.com/repos/fixture/paper/releases/11/assets?name=",
                )
                .expect("upload to the created release");
            let content_type = if name == "kernel.log" {
                "Content-Type: text/x-log; charset=utf-8"
            } else {
                "Content-Type: application/json"
            };
            assert_eq!(&args[4..7], ["-H", content_type, "--input"]);
            assert_eq!(std::path::Path::new(&args[7]).file_name().unwrap(), name);
            assert!(!self.assets.values().any(|(n, _)| n == name));
            let id = self.assets.keys().last().copied().unwrap_or(0) + 1;
            if let Some(state) = self.bad_gateway_result.take() {
                match state {
                    "starter" => {
                        self.assets.insert(id, (name.to_owned(), vec![]));
                        self.starter_id = Some(id);
                    }
                    "uploaded" => {
                        self.assets
                            .insert(id, (name.to_owned(), fs::read(&args[7]).unwrap()));
                    }
                    "conflicting bytes" => {
                        self.assets
                            .insert(id, (name.to_owned(), b"other receipt".to_vec()));
                    }
                    "absent" => {}
                    _ => unreachable!(),
                }
                return Err("release asset upload returned HTTP 502".into());
            }
            self.assets
                .insert(id, (name.to_string(), fs::read(&args[7]).unwrap()));
            if self.interrupt_upload && self.assets.len() == 2 {
                self.interrupt_upload = false;
                return Err("upload outcome uncertain".into());
            }
            return Ok(Some(b"uploaded".to_vec()));
        }
        if args.get(2).is_some_and(|s| s == "DELETE") {
            let id = self
                .starter_id
                .take()
                .expect("only an empty starter can be deleted");
            assert_eq!(args[3], format!("repos/fixture/paper/releases/assets/{id}"));
            assert!(self.assets.remove(&id).unwrap().1.is_empty());
            return Ok(Some(vec![]));
        }
        if args.get(2).is_some_and(|s| s == "PATCH") && self.paper() {
            self.saved.as_mut().unwrap()["draft"] = false.into();
            return Ok(Some(b"published".to_vec()));
        }
        if args.first().is_some_and(|s| s == "release") && args.get(1).is_some_and(|s| s == "edit")
        {
            assert!(args.iter().any(|s| s == "--draft=false"));
            self.saved.as_mut().unwrap()["draft"] = false.into();
            return Ok(Some(b"published".to_vec()));
        }
        if args.first().is_some_and(|s| s == "release")
            && args.get(1).is_some_and(|s| s == "upload")
        {
            assert!(!args.iter().any(|s| s == "--clobber"));
            for path in args.iter().skip(3).take_while(|s| s.as_str() != "--repo") {
                let name = std::path::Path::new(path)
                    .file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_owned();
                assert!(!self.assets.values().any(|(n, _)| n == &name));
                let id = self.assets.keys().last().copied().unwrap_or(0) + 1;
                self.assets.insert(id, (name, fs::read(path).unwrap()));
            }
            return Ok(Some(b"uploaded".to_vec()));
        }
        if args.first().is_some_and(|s| s == "release") {
            if self.elaboration.is_none() {
                for (offset, expected) in [
                    (3, self.receipt_raw.as_slice()),
                    (4, self.plan_raw.as_slice()),
                    (6, b"fixture kernel log".as_slice()),
                ] {
                    assert_eq!(fs::read(&args[offset]).unwrap(), expected);
                }
            }
            let record: Value = serde_json::from_slice(
                &fs::read(&args[args.iter().position(|arg| arg == "--notes-file").unwrap() + 1])
                    .unwrap(),
            )
            .unwrap();
            if let Some(original) = &self.elaboration {
                assert_eq!(record["schema"], "mathesis.paper-elaboration-evidence.v1");
                assert_eq!(fs::read(&args[3]).unwrap(), *original);
            } else {
                assert_eq!(
                    record["contribution"]["identity"]["contributor"],
                    "original-author"
                );
            }
            assert_eq!(record["execution"]["run_id"], 8);
            for (i, path) in args[3..]
                .iter()
                .take_while(|s| s.as_str() != "--repo")
                .enumerate()
            {
                let name = std::path::Path::new(path)
                    .file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_owned();
                self.assets
                    .insert(i as u64 + 1, (name, fs::read(path).unwrap()));
            }
            self.saved = Some(
                json!({"body":serde_json::to_string(&record).unwrap(),"html_url":"https://github.com/receipt","tag_name":args[2],"id":11,"author":{"login":"github-actions[bot]"},"draft":self.paper()}),
            );
            if self.uncertain_create {
                return Err("publication uncertain".into());
            }
            return Ok(Some(b"published".to_vec()));
        }
        if args.get(2).is_some_and(|s| s == "PUT") {
            assert!(args.iter().any(|s| s == &format!("sha={}", "a".repeat(40))));
            self.pr["merged"] = true.into();
            return Ok(Some(serde_json::to_vec(&json!({"merged":true})).unwrap()));
        }
        let path = &args[1];
        if let Some(id) = path.split("/releases/assets/").nth(1) {
            let id = id.parse::<u64>().unwrap();
            return Ok(self.assets.get(&id).map(|(_, bytes)| bytes.clone()));
        }
        if path.ends_with("/zip") {
            return Ok(Some(self.raw.clone()));
        }
        if path.contains("/releases/tags/")
            && self.hide_draft_tag
            && self.saved.as_ref().is_some_and(|r| r["draft"] == true)
        {
            return Ok(None);
        }
        if path.contains("/releases/tags/") || path.ends_with("/releases/11") {
            if self.fail_lookup {
                return Err("lookup uncertain".into());
            }
            return Ok(self.saved.as_ref().map(|v| {
                let mut v = v.clone();
                v["assets"] = json!(
                    self.assets
                        .iter()
                        .map(|(id, (name, bytes))| json!({"id":id,"name":name,"size":bytes.len(),"state":if self.starter_id == Some(*id) {"starter"} else {"uploaded"}}))
                        .collect::<Vec<_>>()
                );
                serde_json::to_vec(&v).unwrap()
            }));
        }
        if let Some(relative) = path.split("/contents/").nth(1) {
            let (name, _) = relative.split_once('?').unwrap();
            let bytes = match name {
                paper::REGISTRY => serde_json::to_vec(self.registry.as_ref().unwrap()).unwrap(),
                paper::PROOF_WORKFLOW => include_str!("../templates/paper/proof.yml")
                    .replace("__HARNESS_REVISION__", &"c".repeat(40))
                    .into_bytes(),
                paper::PUBLISH_WORKFLOW => include_str!("../templates/paper/publish.yml")
                    .replace("__HARNESS_REVISION__", &"c".repeat(40))
                    .into_bytes(),
                paper::origin::PAPER_CONTINUITY_PATH => return Ok(None),
                _ => return Err("unexpected Git content".into()),
            };
            return Ok(Some(bytes));
        }
        let result = if path == &format!("repos/{REPO}") {
            json!({"id":1475848738,"full_name":REPO,"default_branch":"main"})
        } else if path == "repos/fixture/paper" {
            self.provider.clone()
        } else if path
            == &format!(
                "repos/fixture/paper/git/commits/{}",
                self.run["head_sha"].as_str().unwrap()
            )
        {
            self.commit.clone()
        } else if path.contains("/jobs?") {
            json!({"jobs":[{"name":"Paper contribution checks","conclusion":"success","steps":[{"name":"Extract target statements for maintenance validation","conclusion":"success"},{"name":"Preserve actual inputs and receipts","conclusion":"success"}]}]})
        } else if path.ends_with("/pulls/7") {
            self.pr.clone()
        } else if path.contains("/pulls/7/files?") {
            json!([{"filename":if self.maintenance{"README.md"}else{"proofs/request-97/Solution.lean"}}])
        } else if path.ends_with("/workflows/proof.yml")
            || path.ends_with("/workflows/paper-proof.yml")
        {
            json!({"id":9})
        } else if path.contains("/artifacts?") {
            json!({"artifacts":[self.artifact]})
        } else if path.ends_with("/actions/runs/8") || path.ends_with("/actions/runs/8/attempts/1")
        {
            self.run.clone()
        } else if path.contains("/releases?") {
            json!([])
        } else if path.ends_with("/branches/main") && !path.contains("/rules/") {
            json!({"protected":true,"commit":{"sha":self.pr["base"]["sha"]}})
        } else if path.ends_with("/rules/branches/main") {
            json!([{"type":"required_status_checks","parameters":{"strict_required_status_checks_policy":true,"required_status_checks":[{"context":"Mathesis paper proof"}]}}])
        } else if path.ends_with("/trureturing-requests/issues/97") {
            json!({"state":if self.closed_request{"closed"}else{"open"},"title":"[Formalization] Synthetic"})
        } else {
            return Err(format!("unexpected test path: {path}"));
        };
        Ok(Some(serde_json::to_vec(&result).unwrap()))
    }
}

fn paper_fixture(auto_merge: bool) -> Mock {
    let mut mock = fixture();
    let mut plan: Value = serde_json::from_slice(&mock.plan_raw).unwrap();
    let mut receipt: Value = serde_json::from_slice(&mock.receipt_raw).unwrap();
    let registry: Value =
        serde_json::from_str(include_str!("fixtures/paper/targets.json")).unwrap();
    let repo = registry["repository"].as_str().unwrap();
    let revision = registry["harness_revision"].as_str().unwrap();
    let local = tempfile::tempdir().unwrap();
    paper::install::init(
        local.path(),
        repo,
        "main",
        revision,
        paper::install::Profile::Mathlib,
    )
    .unwrap();
    let mut locks = std::collections::BTreeMap::new();
    for name in ["lean-toolchain", "lakefile.toml", "lake-manifest.json"] {
        locks.insert(
            name.to_owned(),
            digest(&fs::read_to_string(local.path().join("lean/environment").join(name)).unwrap()),
        );
    }
    let target = include_str!("fixtures/paper/add-zero.lean");
    let solution = include_str!("fixtures/paper/proof.lean");
    let target_identity = &registry["targets"]["add-zero"];
    plan["schema"] = paper::SCHEMA.into();
    plan["identity"]["repository"] = repo.into();
    plan["branch"] = "main".into();
    plan["auto_merge"] = auto_merge.into();
    plan["shards"][0] = json!({
        "id":"add-zero","title":target_identity["reading"]["en"]["title"],"target":target_identity,
        "environment":registry["environment"],"environment_files":locks,"input_digest":"",
        "verification":{"target":target,"target_digest":digest(target),"solution":solution,"toolchain":receipt["receipt"]["toolchain"]}
    });
    let mut typed: paper::Plan = serde_json::from_value(plan).unwrap();
    receipt["schema"] = paper::SCHEMA.into();
    receipt["identity"]["repository"] = repo.into();
    receipt["target"] = "add-zero".into();
    receipt["kind"] = "written-result".into();
    receipt["source"] = target_identity["source"].clone();
    receipt["input_digest"] = bind_fixture_shard(&mut typed).into();
    receipt.as_object_mut().unwrap().remove("request");
    for part in ["comparison", "receipt"] {
        receipt[part]["target_digest"] = digest(target).into();
        receipt[part]["solution_digest"] = digest(solution).into();
    }
    mock.plan_raw = serde_json::to_vec_pretty(&typed).unwrap();
    mock.receipt_raw = serde_json::to_vec_pretty(&receipt).unwrap();
    mock.pr["number"] = 7.into();
    mock.pr["merged"] = false.into();
    mock.pr["base"]["repo"]["full_name"] = repo.into();
    mock.run["path"] = paper::PROOF_WORKFLOW.into();
    mock.run["status"] = "completed".into();
    mock.run["repository"]["full_name"] = repo.into();
    mock.run["html_url"] = format!("https://github.com/{repo}/actions/runs/8").into();
    mock.artifact["name"] = "paper-proof-7-1".into();
    mock.repack(false);
    mock
}

fn bind_fixture_shard(plan: &mut paper::Plan) -> String {
    let shard = &mut plan.shards[0];
    shard.input_digest = digest(
        &serde_json::to_string(&(
            paper::SCHEMA,
            &plan.identity,
            &plan.branch,
            plan.auto_merge,
            &shard.id,
            &shard.target,
            &shard.environment,
            &shard.environment_files,
            &shard.verification,
        ))
        .unwrap(),
    );
    shard.input_digest.clone()
}

const HISTORICAL_CHECKER: &str = "7c4d354f939d2feac97eac7fb0ee0a1ef09fe091";
const PAPER_REPO: &str = "fixture/paper";
const PUBLISHER_REF: &str = "fixture/paper/.github/workflows/paper-publish.yml@refs/heads/main";
const ATTEMPT: &str = "actions/runs/8/attempts/2";
const ARTIFACTS: &str = "actions/runs/8/artifacts?per_page=100";
const BASE_REGISTRY_BLOB: &str = "5555555555555555555555555555555555555555";
const BASE_WORKFLOW_BLOB: &str = "6666666666666666666666666666666666666666";

struct HistoricalMock {
    inner: Mock,
    event: Value,
    reads: std::collections::BTreeMap<String, Vec<u8>>,
}

impl Github for HistoricalMock {
    fn call(&mut self, args: &[String]) -> Result<Option<Vec<u8>>> {
        let path = args[1].strip_prefix("repos/fixture/paper/");
        if let Some(bytes) = path.and_then(|path| self.reads.get(path)) {
            self.inner.calls.push(args.to_vec());
            return Ok(Some(bytes.clone()));
        }
        if let Some(tag) = path.and_then(|path| path.strip_prefix("git/ref/tags/")) {
            self.inner.calls.push(args.to_vec());
            return Ok(self
                .inner
                .saved
                .as_ref()
                .filter(|saved| saved["draft"] == false)
                .map(|saved| {
                    serde_json::to_vec(&json!({
                        "ref":format!("refs/tags/{tag}"),
                        "object":{"type":"commit","sha":saved["target_commitish"]}
                    }))
                    .unwrap()
                }));
        }
        self.inner.call(args)
    }
}

impl HistoricalMock {
    fn new() -> Self {
        let mut inner = paper_fixture(false);
        let mut plan: paper::Plan = serde_json::from_slice(&inner.plan_raw).unwrap();
        let mut receipt: Value = serde_json::from_slice(&inner.receipt_raw).unwrap();
        let mut registry: Value =
            serde_json::from_str(include_str!("fixtures/paper/targets.json")).unwrap();
        let proposal = "{}";
        let audit = "{\n}";
        let admission = json!({
            "owner_pull_request":1, "proposal_sha256":digest(proposal), "audit_sha256":digest(audit)
        });
        plan.identity.harness_revision = HISTORICAL_CHECKER.into();
        receipt["identity"]["harness_revision"] = HISTORICAL_CHECKER.into();
        registry["harness_revision"] = HISTORICAL_CHECKER.into();
        registry["targets"]["add-zero"]["review"]["evidence"] = admission;
        let frozen = "e".repeat(40);
        registry["targets"]["add-zero"]["source"]["revision"] = json!(frozen);
        receipt["source"] = registry["targets"]["add-zero"]["source"].clone();
        plan.shards[0].target =
            serde_json::from_value(registry["targets"]["add-zero"].clone()).unwrap();
        receipt["input_digest"] = bind_fixture_shard(&mut plan).into();
        inner.plan_raw = serde_json::to_vec_pretty(&plan).unwrap();
        inner.receipt_raw = serde_json::to_vec_pretty(&receipt).unwrap();

        let base = &plan.identity.base;
        let head = &plan.identity.head;
        let merge = "d".repeat(40);
        let tip = "f".repeat(40);
        let admission_merge = "1".repeat(40);
        let admission_head = "2".repeat(40);
        let tree = "3".repeat(40);
        let repo = json!({"id":42,"full_name":PAPER_REPO,"default_branch":"main"});
        inner.provider = repo.clone();
        inner.pr["base"]["repo"] = repo.clone();
        inner.pr["base"]["sha"] = json!(tip);
        inner.pr["head"]["repo"] = repo.clone();
        inner.pr["head"]["ref"] = "proof".into();
        inner.pr["merged"] = true.into();
        inner.pr["state"] = "closed".into();
        inner.pr["merged_at"] = "2026-12-12T16:24:13Z".into();
        inner.pr["id"] = 700.into();
        inner.run["repository"] = repo.clone();
        inner.run["head_repository"] = repo.clone();
        inner.run["head_branch"] = "proof".into();
        inner.run["run_attempt"] = 2.into();
        inner.run["check_suite_id"] = 80.into();
        inner.run["created_at"] = "2026-12-12T16:08:00Z".into();
        inner.run["pull_requests"] = json!([{
            "id":700,"number":7,"base":{"repo":repo,"ref":"main"},
            "head":{"repo":repo,"ref":"proof","sha":head}
        }]);
        inner.artifact["name"] = "paper-proof-7-2".into();
        inner.artifact["created_at"] = "2026-12-12T16:23:55Z".into();
        inner.artifact["workflow_run"] =
            json!({"id":8,"repository_id":42,"head_repository_id":42,"head_sha":head});
        inner.repack(false);

        let event = json!({
            "ref":"main", "repository":repo,
            "inputs":{"pull_request":"7","proof_run":"8","proof_attempt":"2"}
        });
        let mut reads = std::collections::BTreeMap::new();
        let mut put = |key: &str, value: Value| {
            reads.insert(key.to_owned(), serde_json::to_vec(&value).unwrap());
        };
        put(
            "branches/main",
            json!({"protected":true,"commit":{"sha":tip}}),
        );
        for (older, newer) in [(merge.as_str(), tip.as_str()), (base, merge.as_str())] {
            put(
                &format!("compare/{older}...{newer}?per_page=1"),
                json!({"base_commit":{"sha":older},"merge_base_commit":{"sha":older}}),
            );
        }
        put(
            &format!("compare/{admission_merge}...{base}"),
            json!({"merge_base_commit":{"sha":admission_merge}}),
        );
        put(
            "actions/workflows/paper-proof.yml",
            json!({"id":9,"path":paper::PROOF_WORKFLOW}),
        );
        put(ATTEMPT, inner.run.clone());
        put(
            &format!("{ATTEMPT}/jobs?per_page=100"),
            json!({"total_count":1,"jobs":[{
                "name":"Paper contribution checks","id":81,"run_id":8,"run_attempt":2,
                "head_sha":head,"status":"completed","conclusion":"success","steps":[
                    {"name":"Check the exact proof in the offline sandbox","number":16,
                     "status":"completed","conclusion":"success"},
                    {"name":"Preserve actual inputs and receipts","number":18,
                     "status":"completed","conclusion":"success",
                     "started_at":"2026-12-12T16:23:54Z","completed_at":"2026-12-12T16:23:56Z"}
                ]
            }]}),
        );
        put(
            "check-runs/81",
            json!({"id":81,"head_sha":head,"check_suite":{"id":80},"app":{"id":15368}}),
        );
        let mut previous = inner.artifact.clone();
        previous["name"] = "paper-proof-7-1".into();
        previous["id"] = 10.into();
        put(
            ARTIFACTS,
            json!({"total_count":2,"artifacts":[previous,inner.artifact]}),
        );
        put(
            &format!("git/commits/{head}"),
            json!({"sha":head,"tree":{"sha":tree}}),
        );
        put(
            &format!("git/commits/{merge}"),
            json!({"sha":merge,"tree":{"sha":tree}}),
        );
        let actor = json!({"id":87,"login":"release-app[bot]","type":"Bot"});
        put(
            "pulls/1",
            json!({
                "number":1,"merged":true,"merge_commit_sha":admission_merge,"user":actor,
                "merged_by":actor,"base":{"repo":repo,"ref":"main"},
                "head":{"repo":repo,"sha":admission_head}
            }),
        );
        let (proposal_path, audit_path) = paper::source_review::paths("add-zero");
        put(
            "pulls/1/files?per_page=100&page=1",
            json!([
                {"filename":proposal_path,"status":"added"}, {"filename":audit_path,"status":"added"}
            ]),
        );
        let root = "4".repeat(40);
        put(
            &format!("commits/{frozen}"),
            json!({
                "sha":frozen,"author":actor,"commit":{"verification":{"verified":true}},
                "parents":[{"sha":root}]
            }),
        );
        let base_tree = "7".repeat(40);
        let lean_tree = "8".repeat(40);
        let github_tree = "9".repeat(40);
        let workflows_tree = "0".repeat(39) + "1";
        put(
            &format!("git/commits/{base}"),
            json!({"sha":base,"tree":{"sha":base_tree}}),
        );
        for (tree, entries) in [
            (
                &base_tree,
                json!([
                    {"path":"lean","type":"tree","mode":"040000","sha":lean_tree},
                    {"path":".github","type":"tree","mode":"040000","sha":github_tree}
                ]),
            ),
            (
                &lean_tree,
                json!([
                    {"path":"targets.json","type":"blob","mode":"100644","sha":BASE_REGISTRY_BLOB}
                ]),
            ),
            (
                &github_tree,
                json!([
                    {"path":"workflows","type":"tree","mode":"040000","sha":workflows_tree}
                ]),
            ),
            (
                &workflows_tree,
                json!([
                    {"path":"paper-proof.yml","type":"blob","mode":"100644","sha":BASE_WORKFLOW_BLOB}
                ]),
            ),
        ] {
            put(
                &format!("git/trees/{tree}"),
                json!({"sha":tree,"truncated":false,"tree":entries}),
            );
        }
        put(&format!("git/blobs/{BASE_REGISTRY_BLOB}"), registry.clone());
        put(
            &format!("contents/{}?ref={admission_head}", paper::REGISTRY),
            registry,
        );
        for (path, contents) in [(proposal_path, proposal), (audit_path, audit)] {
            reads.insert(
                format!("contents/{path}?ref={admission_head}"),
                contents.as_bytes().to_vec(),
            );
        }
        let activities = [
            (
                "desc",
                100,
                json!([
                    {"ref":"refs/heads/main","after":merge,"timestamp":"2026-12-12T16:24:13Z"},
                    {"ref":"refs/heads/main","after":base,"timestamp":"2026-12-12T15:55:40Z"}
                ]),
            ),
            (
                "asc",
                30,
                json!([
                    {"ref":"refs/heads/main","before":"0".repeat(40),"after":root,
                     "activity_type":"branch_creation","actor":actor},
                    {"ref":"refs/heads/main","before":root,"after":frozen,
                     "activity_type":"push","actor":actor}
                ]),
            ),
        ];
        for (direction, size, rows) in activities {
            reads.insert(
                format!("activity?ref=refs/heads/main&direction={direction}&per_page={size}"),
                format!("HTTP/2.0 200 OK\r\n\r\n{rows}").into_bytes(),
            );
        }
        // The recorded template's two jobs had a 50-minute budget. The
        // production digest check also fences all other bytes in this fixture.
        let (_, formal) = include_str!("../templates/paper/proof.yml")
            .split_once("    runs-on: ubuntu-24.04\n")
            .unwrap();
        let gated = format!(
            "{}    runs-on: ubuntu-24.04\n{formal}{}",
            include_str!("../templates/paper/fork-admission.yml").replace(
                "__PUBLICATION_FILTER__",
                &include_str!("../templates/paper/publication.jq")
                    .trim_end()
                    .replace('\n', "\n              "),
            ),
            include_str!("../templates/paper/fork-precheck.yml"),
        )
        .replace("timeout-minutes: 360", "timeout-minutes: 50")
        .replace("__HARNESS_REVISION__", HISTORICAL_CHECKER);
        reads.insert(
            format!("git/blobs/{BASE_WORKFLOW_BLOB}"),
            gated.into_bytes(),
        );
        Self {
            inner,
            event,
            reads,
        }
    }

    fn change(&mut self, path: &str, change: impl FnOnce(&mut Value)) {
        let bytes = self.reads.get_mut(path).unwrap();
        let mut value = serde_json::from_slice(bytes).unwrap();
        change(&mut value);
        *bytes = serde_json::to_vec(&value).unwrap();
    }

    fn publish(&mut self) -> Result<()> {
        let event = self.event.clone();
        publisher::run_paper_recovery(
            self,
            &event,
            PAPER_REPO,
            &"c".repeat(40),
            "workflow_dispatch",
            PUBLISHER_REF,
        )
    }

    fn writes(&self) -> usize {
        self.inner
            .calls
            .iter()
            .filter(|args| args.get(1).is_some_and(|a| a == "--method"))
            .count()
    }
}

#[test]
fn historical_recovery_publishes_exact_bytes_and_rechecks_existing_assets() {
    let mut mock = HistoricalMock::new();
    mock.inner.interrupt_upload = true;
    assert!(
        mock.publish()
            .unwrap_err()
            .contains("upload outcome uncertain")
    );
    assert_eq!(mock.inner.saved.as_ref().unwrap()["draft"], true);
    mock.publish().unwrap();
    let saved = mock.inner.saved.as_ref().unwrap();
    assert_eq!(saved["draft"], false);
    assert_eq!(saved["target_commitish"], "b".repeat(40));
    let record: Value = serde_json::from_str(saved["body"].as_str().unwrap()).unwrap();
    assert_eq!(record["execution"]["run_id"], 8);
    assert_eq!(record["execution"]["run_attempt"], 2);
    assert_eq!(
        record["execution"]["artifact_digest"],
        mock.inner.artifact["digest"]
    );
    assert_eq!(
        record["contribution"]["identity"]["harness_revision"],
        HISTORICAL_CHECKER
    );
    let assets: std::collections::BTreeMap<_, _> = mock
        .inner
        .assets
        .values()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    assert_eq!(assets.len(), 4);
    assert_eq!(assets["plan.json"], mock.inner.plan_raw.as_slice());
    assert_eq!(assets["receipt.json"], mock.inner.receipt_raw.as_slice());
    assert_eq!(assets["kernel.log"], b"fixture kernel log");
    assert_eq!(
        serde_json::from_slice::<Value>(assets["record.json"]).unwrap(),
        record
    );
    assert_eq!(mock.inner.creates(), 1);
    assert_eq!(mock.inner.merges(), 0);

    let writes = mock.writes();
    mock.publish().unwrap();
    assert_eq!(mock.writes(), writes);
    let (_, kernel) = mock
        .inner
        .assets
        .values_mut()
        .find(|(name, _)| name == "kernel.log")
        .unwrap();
    kernel.push(b'\n');
    assert!(
        mock.publish()
            .unwrap_err()
            .contains("original release evidence bytes differ")
    );
    assert_eq!(mock.writes(), writes);
    let mut conflict = record;
    conflict["execution"]["run_attempt"] = 1.into();
    mock.inner.saved.as_mut().unwrap()["body"] = json!(conflict.to_string());
    assert!(
        mock.publish()
            .unwrap_err()
            .contains("existing proof record differs")
    );
    assert_eq!(mock.writes(), writes);
}

#[test]
fn historical_recovery_rejects_untrusted_or_incomplete_evidence_before_writes() {
    type Failure = (&'static str, fn(&mut Value), &'static str);
    let changes: [Failure; 10] = [
        (
            ATTEMPT,
            |v| v["run_attempt"] = 1.into(),
            "requested attempt",
        ),
        (
            "branches/main",
            |v| v["protected"] = false.into(),
            "provider-confirmed as protected",
        ),
        (
            "pulls/7",
            |v| v["merged"] = false.into(),
            "already be merged",
        ),
        (
            "pulls/7",
            |v| v["merged_at"] = "2026-12-12T16:23:50Z".into(),
            "before the PR merged",
        ),
        (
            "check-runs/81",
            |v| v["check_suite"]["id"] = 1.into(),
            "check suite",
        ),
        (
            ARTIFACTS,
            |v| v["artifacts"][0] = v["artifacts"][1].clone(),
            "exactly one original",
        ),
        (
            ARTIFACTS,
            |v| v["artifacts"][1]["expired"] = true.into(),
            "expired",
        ),
        (
            ARTIFACTS,
            |v| v["artifacts"][1]["created_at"] = "2026-12-12T16:24:00Z".into(),
            "attempt upload",
        ),
        (
            ARTIFACTS,
            |v| v["artifacts"][1]["size_in_bytes"] = 1.into(),
            "size or checksum",
        ),
        (
            "merge",
            |v| v["tree"]["sha"] = json!("5".repeat(40)),
            "landed Git tree",
        ),
    ];
    for (path, change, error) in changes {
        let mut mock = HistoricalMock::new();
        match path {
            "pulls/7" => {
                change(&mut mock.inner.pr);
            }
            "merge" => mock.change(&format!("git/commits/{}", "d".repeat(40)), change),
            _ => mock.change(path, change),
        }
        let result = mock.publish().unwrap_err();
        assert!(result.contains(error), "{result}");
        assert_eq!(mock.writes(), 0);
    }

    let mut mock = HistoricalMock::new();
    mock.change(&format!("git/blobs/{BASE_REGISTRY_BLOB}"), |v| {
        v["harness_revision"] = json!("c".repeat(40));
    });
    assert!(
        mock.publish()
            .unwrap_err()
            .contains("no registered historical checker")
    );
    assert_eq!(mock.writes(), 0);

    let mut mock = HistoricalMock::new();
    mock.reads
        .get_mut(&format!("git/blobs/{BASE_WORKFLOW_BLOB}"))
        .unwrap()
        .push(b'\n');
    assert!(
        mock.publish()
            .unwrap_err()
            .contains("registered historical workflow")
    );
    assert_eq!(mock.writes(), 0);

    let mut mock = HistoricalMock::new();
    let mut plan: Value = serde_json::from_slice(&mock.inner.plan_raw).unwrap();
    plan["identity"]["harness_revision"] = json!("c".repeat(40));
    mock.inner.plan_raw = serde_json::to_vec(&plan).unwrap();
    mock.inner.repack(false);
    let artifact = mock.inner.artifact.clone();
    mock.change(ARTIFACTS, |v| v["artifacts"][1] = artifact);
    assert!(
        mock.publish()
            .unwrap_err()
            .contains("checker and run identity")
    );
    assert_eq!(mock.writes(), 0);

    let mut mock = HistoricalMock::new();
    mock.change(&format!("commits/{}", "e".repeat(40)), |v| {
        v["commit"]["verification"]["verified"] = false.into();
    });
    assert!(
        mock.publish()
            .unwrap_err()
            .contains("original source admission")
    );
    assert_eq!(mock.writes(), 0);
}

#[test]
fn recovery_coordinates_cannot_switch_the_ordinary_publisher_or_use_a_different_workflow() {
    let mut mock = HistoricalMock::new();
    let event = mock.event.clone();
    let revision = "c".repeat(40);
    assert!(
        publisher::run_paper(&mut mock, &event, PAPER_REPO, &revision)
            .unwrap_err()
            .contains("--recover-proof")
    );
    assert!(
        publisher::run_paper_recovery(
            &mut mock,
            &event,
            PAPER_REPO,
            &revision,
            "workflow_dispatch",
            "fixture/paper/.github/workflows/paper-publish.yml@refs/heads/proof"
        )
        .unwrap_err()
        .contains("protected default-branch paper publisher dispatch")
    );
    mock.event["inputs"]["proof_attempt"] = Value::Null;
    assert!(
        mock.publish()
            .unwrap_err()
            .contains("positive proof_attempt")
    );
    assert!(mock.inner.calls.is_empty());
}

#[test]
fn paper_publishes_when_new_draft_is_not_listed_by_tag_or_inventory() {
    let mut mock = paper_fixture(false);
    mock.hide_draft_tag = true;
    let event = json!({"repository":{"full_name":"fixture/paper","default_branch":"main"},"workflow_run":{"id":8}});
    publisher::run_paper(&mut mock, &event, "fixture/paper", &"c".repeat(40)).unwrap();
    assert_eq!(mock.creates(), 1);
    assert_eq!(mock.saved.as_ref().unwrap()["draft"], false);
    assert_eq!(mock.assets.len(), 4);
}

#[test]
fn paper_upload_reads_back_bad_gateway_outcomes_before_retry_or_publish() {
    let event = json!({"repository":{"full_name":"fixture/paper","default_branch":"main"},"workflow_run":{"id":8}});
    for state in ["starter", "uploaded", "conflicting bytes", "absent"] {
        let mut mock = paper_fixture(false);
        mock.bad_gateway_result = Some(state);
        mock.hide_draft_tag = true;
        let result = publisher::run_paper(&mut mock, &event, "fixture/paper", &"c".repeat(40));
        let published = matches!(state, "starter" | "uploaded");
        assert_eq!(result.is_ok(), published, "{state}: {result:?}");
        assert_eq!(mock.creates(), 1);
        assert_eq!(mock.saved.as_ref().unwrap()["draft"], !published);
        let deletions = mock
            .calls
            .iter()
            .filter(|cmd| cmd.get(2).is_some_and(|s| s == "DELETE"))
            .count();
        assert_eq!(deletions, usize::from(state == "starter"));
        if state == "absent" {
            assert!(result.unwrap_err().contains("ID 11"));
            assert!(mock.assets.is_empty());
        }
    }
}

#[test]
fn paper_proof_publishes_before_merge_and_recovers_original_assets() {
    for auto_merge in [false, true] {
        let mut mock = paper_fixture(auto_merge);
        let event = json!({"repository":{"full_name":"fixture/paper","default_branch":"main"},"workflow_run":{"id":8}});
        let run =
            |mock: &mut Mock| publisher::run_paper(mock, &event, "fixture/paper", &"c".repeat(40));
        mock.interrupt_upload = true;
        assert!(run(&mut mock).is_err());
        let original = mock.saved.as_ref().unwrap()["body"].clone();
        assert_eq!(mock.assets.len(), 2);
        run(&mut mock).unwrap();
        assert_eq!(mock.creates(), 1);
        assert_eq!(mock.merges(), usize::from(auto_merge));
        assert_eq!(mock.saved.as_ref().unwrap()["body"], original);
        assert_eq!(mock.saved.as_ref().unwrap()["draft"], false);
        assert!(
            mock.assets
                .values()
                .any(|(name, bytes)| name == "receipt.json" && bytes == &mock.receipt_raw)
        );
    }
}
#[test]
fn paper_publication_and_recovery_use_durable_author_id_after_rename() {
    let event = json!({"repository":{"full_name":"fixture/paper","default_branch":"main"},"workflow_run":{"id":8}});
    let run =
        |mock: &mut Mock| publisher::run_paper(mock, &event, "fixture/paper", &"c".repeat(40));
    let mut mock = paper_fixture(false);
    let plan = mock.plan_raw.clone();
    let receipt = mock.receipt_raw.clone();
    mock.pr["user"]["login"] = "renamed-author".into();
    mock.uncertain_create = true;
    assert!(run(&mut mock).is_err());
    let record = mock.saved.as_ref().unwrap()["body"].clone();
    mock.pr["user"]["login"] = "renamed-again-before-recovery".into();
    assert!(mock.assets.is_empty());
    run(&mut mock).unwrap();
    assert_eq!(mock.creates(), 1);
    assert_eq!(mock.saved.as_ref().unwrap()["body"], record);
    for (name, original) in [("plan.json", plan), ("receipt.json", receipt)] {
        assert!(
            mock.assets
                .values()
                .any(|(n, bytes)| n == name && bytes == &original)
        );
    }
    let accepted: Value = serde_json::from_str(record.as_str().unwrap()).unwrap();
    assert_eq!(
        accepted["contribution"]["identity"]["contributor"],
        "original-author"
    );
    for login in ["original-author", "renamed-author"] {
        let mut other = paper_fixture(false);
        other.pr["user"]["id"] = 99.into();
        other.pr["user"]["login"] = login.into();
        run(&mut other).unwrap();
        assert_eq!(other.creates(), 0);
        assert!(other.saved.is_none());
    }
}

fn paper_elaboration_fixture(repository: &str, empty: bool) -> Mock {
    let mut mock = paper_fixture(false);
    let mut registry: Value =
        serde_json::from_str(include_str!("fixtures/paper/targets.json")).unwrap();
    let plan: Value = serde_json::from_slice(&mock.plan_raw).unwrap();
    registry["repository"] = repository.into();
    if empty {
        registry["primary"] = Value::Null;
        registry["targets"] = json!({});
    }
    let targets: serde_json::Map<String, Value> = registry["targets"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(id, target)| (id.clone(), target["target_digest"].clone()))
        .collect();
    let original = serde_json::to_vec_pretty(&json!({"schema":"mathesis.target-elaboration.v1","environment":registry["environment"],"environment_files":plan["shards"][0]["environment_files"],"targets":targets,"closed_prop_guard":true,"checked_at":"2026-11-30T00:00:00Z","scope":"target elaboration only; no semantic admission, proof receipt or credit"})).unwrap();
    mock.run["event"] = "push".into();
    mock.run["head_branch"] = "main".into();
    mock.artifact["name"] = "paper-proof-catalog-1".into();
    mock.elaboration = Some(original);
    mock.registry = Some(registry);
    mock.repack(false);
    mock
}

#[test]
fn only_a_generated_unbound_empty_root_finishes_without_publishing() {
    let mut mock = paper_elaboration_fixture("fixture/template", true);
    let populated = paper_elaboration_fixture("fixture/template", false);
    mock.provider = json!({"id":mock.run["repository"]["id"],"full_name":"fixture/paper",
        "template_repository":{"id":900,"full_name":"fixture/template","is_template":true}});
    mock.commit = json!({"sha":mock.run["head_sha"],"parents":[]});
    let event = json!({"repository":{"full_name":"fixture/paper","default_branch":"main"},"workflow_run":{"id":8,"run_attempt":1}});
    let run =
        |mock: &mut Mock| publisher::run_paper(mock, &event, "fixture/paper", &"c".repeat(40));
    run(&mut mock).unwrap();
    assert!(
        !mock
            .calls
            .iter()
            .flatten()
            .any(|a| a.contains("repository-continuity.json"))
    );
    for (field, value) in [
        (
            "commit",
            json!({"sha":mock.run["head_sha"],"parents":[{"sha":"b".repeat(40)}]}),
        ),
        ("commit", json!({"sha":"b".repeat(40),"parents":[]})),
        (
            "template",
            json!({"id":900,"full_name":"fixture/unrelated","is_template":true}),
        ),
        ("template", Value::Null),
        ("id", json!(901)),
        ("targets", populated.registry.unwrap()["targets"].clone()),
    ] {
        let registry = mock.registry.clone();
        let provider = mock.provider.clone();
        let commit = mock.commit.clone();
        match field {
            "commit" => mock.commit = value,
            "template" => mock.provider["template_repository"] = value,
            "id" => mock.provider["id"] = value,
            "targets" => mock.registry.as_mut().unwrap()["targets"] = value,
            _ => unreachable!(),
        }
        assert_eq!(
            run(&mut mock).unwrap_err(),
            "missing original continuity Git blob"
        );
        mock.commit = commit;
        mock.provider = provider;
        mock.registry = registry;
    }
    mock.elaboration = Some(b"{}".to_vec());
    mock.repack(false);
    assert!(run(&mut mock).unwrap_err().contains("elaboration record"));
    assert_eq!((mock.creates(), mock.merges()), (0, 0));
    assert!(mock.assets.is_empty());
}

#[test]
fn paper_elaboration_preserves_the_original_record_and_recovers_without_credit() {
    let mut mock = paper_elaboration_fixture("fixture/paper", false);
    let original = mock.elaboration.clone().unwrap();
    let event = json!({"repository":{"full_name":"fixture/paper","default_branch":"main"},"workflow_run":{"id":8,"run_attempt":1}});
    let run =
        |mock: &mut Mock| publisher::run_paper(mock, &event, "fixture/paper", &"c".repeat(40));
    mock.uncertain_create = true;
    assert!(run(&mut mock).is_err());
    let saved = mock.saved.as_ref().unwrap()["body"].clone();
    assert!(mock.assets.is_empty());
    run(&mut mock).unwrap();
    assert_eq!(mock.creates(), 1);
    assert_eq!(mock.merges(), 0);
    assert_eq!(mock.saved.as_ref().unwrap()["body"], saved);
    assert_eq!(mock.saved.as_ref().unwrap()["draft"], false);
    assert!(
        mock.assets
            .values()
            .any(|(name, bytes)| name == "elaboration.json" && *bytes == original)
    );
    assert_eq!(mock.assets.len(), 2);
    mock.artifact["expired"] = true.into();
    run(&mut mock).unwrap();
    assert_eq!(mock.creates(), 1);
    mock.saved = None;
    mock.assets.clear();
    mock.artifact["expired"] = false.into();
    let mut invalid: Value = serde_json::from_slice(&original).unwrap();
    invalid["closed_prop_guard"] = false.into();
    mock.elaboration = Some(serde_json::to_vec(&invalid).unwrap());
    mock.repack(false);
    assert!(run(&mut mock).is_err());
    assert_eq!(mock.creates(), 1);
    assert_eq!(mock.merges(), 0);
}

#[test]
fn publication_preserves_original_assets_and_idempotent_legacy_record() {
    let mut m = fixture();
    for raw in [&mut m.plan_raw, &mut m.receipt_raw] {
        let mut value: Value = serde_json::from_slice(raw).unwrap();
        value["identity"]["repository"] = json!("mathesis-papers/contribute");
        *raw = serde_json::to_vec_pretty(&value).unwrap();
    }
    m.repack(false);
    publisher::run(
        &mut m,
        &json!({"number":7,"repository":{"full_name":REPO,"id":1475848738}}),
    )
    .unwrap();
    assert_eq!(m.creates(), 1);
    let first: Value =
        serde_json::from_str(m.saved.as_ref().unwrap()["body"].as_str().unwrap()).unwrap();
    assert_eq!(
        first["execution"]["run_url"],
        "https://github.com/mathesis-papers/contribute/actions/runs/8"
    );
    publisher::run(
        &mut m,
        &json!({"number":7,"repository":{"full_name":REPO,"id":1475848738}}),
    )
    .unwrap();
    assert_eq!(m.creates(), 1);
    m.saved.as_mut().unwrap()["body"] = "{}".into();
    assert!(
        publisher::run(
            &mut m,
            &json!({"number":7,"repository":{"full_name":REPO,"id":1475848738}})
        )
        .unwrap_err()
        .contains("refusing replacement")
    );
}
#[test]
fn maintenance_never_merges_or_issues_credit() {
    let mut m = fixture();
    m.maintenance = true;
    publisher::run(
        &mut m,
        &json!({"number":7,"repository":{"full_name":REPO,"id":1475848738}}),
    )
    .unwrap();
    assert_eq!(m.creates(), 0);
    let mut m = fixture();
    m.pr["merged"] = false.into();
    m.mutate("plan", "maintenance", true.into());
    publisher::run(
        &mut m,
        &json!({"workflow_run":{"id":8},"repository":{"full_name":REPO,"id":1475848738}}),
    )
    .unwrap();
    assert_eq!((m.creates(), m.merges()), (0, 0));
}
#[test]
fn automatic_admission_archives_without_needing_another_workflow() {
    let mut m = fixture();
    m.pr["merged"] = false.into();
    publisher::run(
        &mut m,
        &json!({"workflow_run":{"id":8},"repository":{"full_name":REPO,"id":1475848738}}),
    )
    .unwrap();
    assert_eq!((m.creates(), m.merges()), (1, 1));
}
#[test]
fn corrupt_missing_or_wrong_execution_receipts_cannot_publish() {
    for case in [
        "checksum",
        "missing",
        "stale",
        "unrelated",
        "run_revision",
        "contributor",
        "kernel",
        "wrong_proof",
    ] {
        let mut m = fixture();
        match case {
            "checksum" => m.artifact["digest"] = format!("sha256:{}", "0".repeat(64)).into(),
            "missing" => {
                m.artifact.as_object_mut().unwrap().remove("digest");
            }
            "stale" => m.pr["head"]["sha"] = "c".repeat(40).into(),
            "unrelated" => m.run["workflow_id"] = 99.into(),
            "run_revision" => m.run["head_sha"] = "b".repeat(40).into(),
            "contributor" => m.pr["user"]["id"] = 99.into(),
            "kernel" => {
                let mut r: Value = serde_json::from_slice(&m.receipt_raw).unwrap();
                r["comparison"]["report_digest"] = "0".repeat(64).into();
                m.receipt_raw = serde_json::to_vec(&r).unwrap();
                m.repack(false);
            }
            "wrong_proof" => {
                let mut r: Value = serde_json::from_slice(&m.receipt_raw).unwrap();
                r["receipt"]["verdict"] = "rejected".into();
                m.receipt_raw = serde_json::to_vec(&r).unwrap();
                m.repack(false);
            }
            _ => unreachable!(),
        };
        assert!(
            publisher::run(
                &mut m,
                &json!({"number":7,"repository":{"full_name":REPO,"id":1475848738}})
            )
            .is_err(),
            "{case}"
        );
        assert_eq!(m.creates(), 0, "{case}");
    }
}
#[test]
fn changed_base_draft_closed_request_or_foreign_destination_prevent_merge() {
    for case in ["base", "draft", "closed", "destination", "producer"] {
        let mut m = fixture();
        m.pr["merged"] = false.into();
        match case {
            "base" => m.pr["base"]["sha"] = "c".repeat(40).into(),
            "draft" => m.pr["draft"] = true.into(),
            "closed" => m.closed_request = true,
            "destination" => m.pr["base"]["ref"] = "other".into(),
            "producer" => m.run["workflow_id"] = 99.into(),
            _ => unreachable!(),
        };
        assert!(
            publisher::run(
                &mut m,
                &json!({"workflow_run":{"id":8},"repository":{"full_name":REPO,"id":1475848738}})
            )
            .is_err(),
            "{case}"
        );
        assert_eq!((m.merges(), m.creates()), (0, 0));
    }
}
#[test]
fn uncertain_lookup_never_assumes_absence_and_uncertain_create_recovers_same_tag() {
    let mut m = fixture();
    m.fail_lookup = true;
    assert!(
        publisher::run(
            &mut m,
            &json!({"number":7,"repository":{"full_name":REPO,"id":1475848738}})
        )
        .is_err()
    );
    assert_eq!(m.creates(), 0);
    let mut m = fixture();
    m.uncertain_create = true;
    assert!(
        publisher::run(
            &mut m,
            &json!({"number":7,"repository":{"full_name":REPO,"id":1475848738}})
        )
        .is_err()
    );
    assert_eq!(m.creates(), 1);
    publisher::run(
        &mut m,
        &json!({"number":7,"repository":{"full_name":REPO,"id":1475848738}}),
    )
    .unwrap();
    assert_eq!(m.creates(), 1);
}

#[test]
fn duplicate_zip_entry_is_not_hidden_by_the_archive_index() {
    let mut m = fixture();
    m.repack(true);
    assert!(
        publisher::run(
            &mut m,
            &json!({"number":7,"repository":{"full_name":REPO,"id":1475848738}})
        )
        .unwrap_err()
        .contains("duplicate")
    );
    assert_eq!(m.creates(), 0);
}

#[test]
fn partially_published_release_recovers_missing_assets_and_never_replaces_corruption() {
    let mut m = fixture();
    publisher::run(
        &mut m,
        &json!({"number":7,"repository":{"full_name":REPO,"id":1475848738}}),
    )
    .unwrap();
    let notes = m.saved.as_ref().unwrap()["body"].clone();
    m.saved.as_mut().unwrap()["draft"] = true.into();
    let id = m
        .assets
        .iter()
        .find(|(_, (n, _))| n == "kernel.log")
        .map(|(id, _)| *id)
        .unwrap();
    m.assets.remove(&id);
    publisher::run(
        &mut m,
        &json!({"number":7,"repository":{"full_name":REPO,"id":1475848738}}),
    )
    .unwrap();
    assert_eq!(m.creates(), 1);
    assert_eq!(m.saved.as_ref().unwrap()["body"], notes);
    assert_eq!(m.saved.as_ref().unwrap()["draft"], false);
    assert!(
        m.assets
            .values()
            .any(|(n, b)| n == "kernel.log" && b == b"fixture kernel log")
    );
    let (_, bytes) = m
        .assets
        .values_mut()
        .find(|(n, _)| n == "plan.json")
        .unwrap();
    bytes.push(b'!');
    assert!(
        publisher::run(
            &mut m,
            &json!({"number":7,"repository":{"full_name":REPO,"id":1475848738}})
        )
        .unwrap_err()
        .contains("refusing replacement")
    );
    assert_eq!(m.creates(), 1);
}

struct LocationMock {
    packet: Value,
    calls: Vec<Vec<String>>,
}
impl Github for LocationMock {
    fn call(&mut self, args: &[String]) -> Result<Option<Vec<u8>>> {
        self.calls.push(args.to_vec());
        assert_eq!(args[0], "api");
        assert!(
            !args
                .iter()
                .any(|arg| matches!(arg.as_str(), "POST" | "PUT" | "PATCH" | "DELETE"))
        );
        let packet = &self.packet;
        let repo = packet["continuity"]["current_repository"].as_str().unwrap();
        let prefix = format!("repos/{repo}");
        let path = args[1]
            .strip_prefix(&prefix)
            .expect("exact current repository route");
        let value = match path {
            "" => packet["repository"].clone(),
            "/pulls/17" => packet["owner_pr"].clone(),
            "/collaborators/fixture-owner/permission" => packet["owner_permission"].clone(),
            "/pulls/17/files?per_page=100&page=1" => packet["changed_files"].clone(),
            path if path.starts_with("/compare/") => packet["comparison"].clone(),
            path if path.starts_with("/contents/") => {
                let (path, reference) = path
                    .trim_start_matches("/contents/")
                    .split_once("?ref=")
                    .unwrap();
                let text = if path == paper::origin::PAPER_CONTINUITY_PATH {
                    if reference == packet["owner_pr"]["head"]["sha"].as_str().unwrap() {
                        &packet["head_continuity"]
                    } else {
                        &packet["merged_continuity"]
                    }
                } else {
                    assert_eq!(path, paper::REGISTRY);
                    if reference == packet["continuity"]["anchor_revision"].as_str().unwrap() {
                        &packet["anchor_registry"]
                    } else {
                        &packet["head_registry"]
                    }
                };
                return Ok(Some(text.as_str().unwrap().as_bytes().to_vec()));
            }
            _ => panic!("unexpected continuity read {path}"),
        };
        Ok(Some(serde_json::to_vec(&value).unwrap()))
    }
}

#[test]
fn continuity_authentication_reads_exact_owner_provider_and_git_facts_without_writes() {
    let packet: Value = serde_json::from_str(include_str!(
        "../../../api/fixtures/paper-repository-continuity.json"
    ))
    .unwrap();
    let current = packet["continuity"]["current_repository"].as_str().unwrap();
    let revision = packet["checked_revision"].as_str().unwrap();
    let mut mock = LocationMock {
        packet: packet.clone(),
        calls: vec![],
    };
    let first = publisher::authenticate_paper_location(&mut mock, current, revision).unwrap();
    let repeat = publisher::authenticate_paper_location(&mut mock, current, revision).unwrap();
    assert_eq!(first, repeat);
    assert_eq!(serde_json::to_value(first).unwrap(), packet);
    assert_eq!(mock.calls.len(), 20);
    for (path, changed) in [
        ("/repository/id", json!(999)),
        ("/owner_pr/base/repo/id", json!(999)),
        ("/owner_pr/merged", json!(false)),
        ("/owner_permission/permission", json!("write")),
        ("/comparison/merge_base_commit/sha", json!("e".repeat(40))),
        ("/head_continuity", json!("{}")),
        ("/head_registry", json!("{}")),
    ] {
        let mut invalid = packet.clone();
        *invalid.pointer_mut(path).unwrap() = changed;
        let mut mock = LocationMock {
            packet: invalid,
            calls: vec![],
        };
        assert!(
            publisher::authenticate_paper_location(&mut mock, current, revision).is_err(),
            "{path}"
        );
    }
}
