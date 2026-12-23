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
    note_only: bool,
    closed_request: bool,
    uncertain_create: bool,
    fail_lookup: bool,
    hide_draft_tag: bool,
    interrupt_upload: bool,
    bad_gateway_result: Option<&'static str>,
    starter_id: Option<u64>,
    elaboration: Option<Vec<u8>>,
    registry: Option<Value>,
    workflows: std::collections::BTreeMap<&'static str, Vec<u8>>,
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
        note_only: false,
        closed_request: false,
        uncertain_create: false,
        fail_lookup: false,
        hide_draft_tag: false,
        interrupt_upload: false,
        bad_gateway_result: None,
        starter_id: None,
        elaboration: None,
        registry: None,
        workflows: Default::default(),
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

    fn release_data(&self) -> Option<Value> {
        self.saved.as_ref().map(|saved| {
            let mut value = saved.clone();
            value["assets"] = Value::Array(
                self.assets
                    .iter()
                    .map(|(id, (name, bytes))| {
                        let state = if self.starter_id == Some(*id) {
                            "starter"
                        } else {
                            "uploaded"
                        };
                        json!({"id":id,"name":name,"size":bytes.len(),"state":state})
                    })
                    .collect(),
            );
            value
        })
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
                    "interrupted starter" => {
                        self.assets.insert(id, (name.to_owned(), vec![]));
                        self.starter_id = Some(id);
                        return Err("upload outcome uncertain".into());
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
            return Ok(self.release_data().map(|v| serde_json::to_vec(&v).unwrap()));
        }
        if let Some(relative) = path.split("/contents/").nth(1) {
            let (name, _) = relative.split_once('?').unwrap();
            let bytes = match name {
                paper::REGISTRY => serde_json::to_vec(self.registry.as_ref().unwrap()).unwrap(),
                paper::PROOF_WORKFLOW | paper::PUBLISH_WORKFLOW => self.workflows[name].clone(),
                paper::origin::PAPER_CONTINUITY_PATH => return Ok(None),
                _ => return Err("unexpected Git content".into()),
            };
            return Ok(Some(bytes));
        }
        let result = if path == &format!("repos/{REPO}") {
            json!({"id":1475848738,"full_name":REPO,"default_branch":"main"})
        } else if path
            == &format!(
                "repos/{}",
                self.provider["full_name"]
                    .as_str()
                    .unwrap_or("fixture/paper")
            )
        {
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
            let file = if self.maintenance {
                "README.md"
            } else if self.note_only {
                "paper/note.tex"
            } else if self.paper() {
                "lean/proofs/add-zero/Solution.lean"
            } else {
                "proofs/request-97/Solution.lean"
            };
            json!([{"filename":file}])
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
            Value::Array(self.release_data().into_iter().collect())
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
    for name in [paper::PROOF_WORKFLOW, paper::PUBLISH_WORKFLOW] {
        mock.workflows
            .insert(name, fs::read(local.path().join(name)).unwrap());
    }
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

struct RecoveryProvider {
    reads: std::collections::BTreeMap<String, Value>,
    zip: String,
    calls: Vec<String>,
}

impl Github for RecoveryProvider {
    fn call(&mut self, args: &[String]) -> Result<Option<Vec<u8>>> {
        assert_eq!(args.len(), 2);
        assert_eq!(args[0], "api");
        let path = &args[1];
        self.calls.push(path.clone());
        if path == &self.zip {
            return Ok(Some(b"wrong ZIP bytes".to_vec()));
        }
        let response = self
            .reads
            .get(path)
            .unwrap_or_else(|| panic!("unexpected recovery API read {path}"));
        Ok(Some(serde_json::to_vec(response).unwrap()))
    }
}

#[test]
fn historical_dispatch_rejects_unregistered_execution_or_wrong_protected_entry() {
    let repo = "lean4human/L4H-20261209-181838-768B-ZhangQubitIncompatibilityProbability";
    let mut event = json!({
        "repository":{"full_name":repo,"default_branch":"main","id":1490286082},
        "ref":"refs/heads/main",
        "inputs":{"pull_request":"2","proof_run":"48995649662","proof_attempt":"2"}
    });
    let mut mock = paper_fixture(false);
    let git_repo = std::path::Path::new(".");
    let workflow = format!(
        "{repo}/{}@refs/heads/main",
        paper::install::RECOVERY_WORKFLOW
    );
    assert!(
        publisher::run_paper_recovery(
            &mut mock,
            &event,
            repo,
            git_repo,
            "workflow_dispatch",
            &workflow,
        )
        .unwrap_err()
        .contains("lacks a reviewed recovery registration")
    );
    event["inputs"]["proof_attempt"] = "1".into();
    let ordinary = format!("{repo}/{}@refs/heads/main", paper::PUBLISH_WORKFLOW);
    assert!(
        publisher::run_paper_recovery(
            &mut mock,
            &event,
            repo,
            git_repo,
            "workflow_dispatch",
            &ordinary,
        )
        .unwrap_err()
        .contains("protected default-branch workflow dispatch")
    );
    event["inputs"]["elaboration_run"] = "48995649662".into();
    assert!(
        publisher::run_paper_recovery(
            &mut mock,
            &event,
            repo,
            git_repo,
            "workflow_dispatch",
            &workflow,
        )
        .unwrap_err()
        .contains("protected default-branch workflow dispatch")
    );
    assert!(
        publisher::run_paper(&mut mock, &event, repo, &"c".repeat(40))
            .unwrap_err()
            .contains("--recover-proof")
    );
    assert!(mock.calls.is_empty());
}

#[test]
fn historical_dispatch_selects_only_the_pinned_provider_artifact() {
    let cases = [
        (
            "lean4human/L4H-20261209-181838-768B-ZhangQubitIncompatibilityProbability",
            1490286082_u64,
            2,
            5793976464_u64,
            48995649662_u64,
            447320115,
            132456624189_u64,
            150700076666_u64,
            "d830658596c3c79959aad3a3813730b87cf3d823",
            "b8dd30d459bbc421ce09ad64ff57e4a9fb8f756b",
            "b1ee45d43505759c1f39535599ea7571e402cad1",
            16626032815_u64,
            "sha256:ee751209578a0f8f59f189bbb34677ccd57edae408e60899484934d1cec2b0b3",
        ),
        (
            "lean4human/L4H-20261209-130900-16B6-TaHoangNguyenFerrersStability",
            1489909462,
            4,
            5794057137,
            48999178651,
            446937806,
            132466227956,
            150711517013,
            "ba412b3e45c1d2ad8cdbb5c6505dd2ce27828a56",
            "dc254640d1d7985e58db3afcf2b8e1be89df3bc7",
            "b8055628fe67b645a262595f353565d67fd97cba",
            16627852254,
            "sha256:f3f37e2b8bccf984a2789215cebc9d4a1c34248c12dbaf643d419a69b9cdf710",
        ),
    ];
    for (repo, id, number, pr_id, run, workflow, suite, job, base, head, merge, asset, digest) in
        cases
    {
        let root = format!("repos/{repo}");
        let repository = json!({"id":id,"full_name":repo,"default_branch":"main"});
        let event = json!({"repository":repository,"ref":"refs/heads/main","inputs":{
            "pull_request":number.to_string(),"proof_run":run.to_string(),"proof_attempt":"1"
        }});
        let tip = "3".repeat(40);
        let pr = json!({
            "number":number,"id":pr_id,"user":{"id":1593871},"state":"closed",
            "draft":false,"merged":true,"merged_at":"2026-12-12T16:58:04Z","merge_commit_sha":merge,
            "head":{"sha":head,"ref":"proof","repo":repository},
            "base":{"sha":tip,"ref":"main","repo":repository}
        });
        let attempt = format!("{root}/actions/runs/{run}/attempts/1");
        let runs = json!({
            "id":run,"run_attempt":1,"workflow_id":workflow,"path":paper::PROOF_WORKFLOW,
            "event":"pull_request_target","status":"completed","conclusion":"success",
            "head_sha":head,"head_branch":"proof","repository":repository,"head_repository":repository,
            "check_suite_id":suite,"pull_requests":[]
        });
        let artifact = json!({
            "id":asset,"digest":digest,"name":format!("paper-proof-{number}-1"),
            "expired":false,"size_in_bytes":15,"created_at":"2026-12-12T16:57:47Z",
            "workflow_run":{"id":run,"repository_id":id,"head_repository_id":id,
                            "head_sha":head,"head_branch":"proof"}
        });
        let artifact_path = format!("{root}/actions/runs/{run}/artifacts?per_page=100");
        let pr_path = format!("{root}/pulls/{number}");
        let zip = format!("{root}/actions/artifacts/{asset}/zip");
        let jobs = format!("{attempt}/jobs?per_page=100");
        let check = format!("{root}/check-runs/{job}");
        let mut mock = RecoveryProvider {
            zip,
            calls: vec![],
            reads: [
                (root.clone(), repository),
                (format!("{root}/branches/main"), json!({"protected":true,"commit":{"sha":tip}})),
                (pr_path.clone(), pr),
                (format!("{root}/compare/{merge}...{tip}?per_page=1"),
                 json!({"base_commit":{"sha":merge},"merge_base_commit":{"sha":merge}})),
                (format!("{root}/compare/{base}...{merge}?per_page=1"),
                 json!({"base_commit":{"sha":base},"merge_base_commit":{"sha":base}})),
                (attempt.clone(), runs),
                (format!("{root}/actions/workflows/paper-proof.yml"),
                 json!({"id":workflow,"path":paper::PROOF_WORKFLOW})),
                (artifact_path.clone(), json!({"total_count":1,"artifacts":[artifact]})),
                (jobs, json!({"total_count":1,"jobs":[{
                    "name":"Paper contribution checks","id":job,"run_id":run,"run_attempt":1,
                    "head_sha":head,"status":"completed","conclusion":"success","steps":[
                        {"name":"Check the exact proof in the offline sandbox","number":16,
                         "status":"completed","conclusion":"success"},
                        {"name":"Preserve actual inputs and receipts","number":18,
                         "status":"completed","conclusion":"success",
                         "started_at":"2026-12-12T16:57:46Z","completed_at":"2026-12-12T16:57:47Z"}
                    ]
                }]})),
                (check.clone(), json!({"id":job,"head_sha":head,"check_suite":{"id":suite},"app":{"id":15368}})),
            ]
            .into_iter()
            .collect(),
        };
        let workflow_ref = format!(
            "{repo}/{}@refs/heads/main",
            paper::install::RECOVERY_WORKFLOW
        );
        let recover = |mock: &mut RecoveryProvider| {
            publisher::run_paper_recovery(
                mock,
                &event,
                repo,
                std::path::Path::new("."),
                "workflow_dispatch",
                &workflow_ref,
            )
            .unwrap_err()
        };
        assert!(recover(&mut mock).contains("size or checksum"));
        assert_eq!(mock.calls.last(), Some(&mock.zip));

        type Failure<'a> = (&'a str, fn(&mut Value), &'static str);
        let changes: [Failure<'_>; 7] = [
            (
                &attempt,
                |row| row["workflow_id"] = 1.into(),
                "trusted execution",
            ),
            (
                &attempt,
                |row| row["head_sha"] = "1".repeat(40).into(),
                "registered PR",
            ),
            (
                &pr_path,
                |row| row["merge_commit_sha"] = "2".repeat(40).into(),
                "actual protected merge",
            ),
            (
                &artifact_path,
                |row| row["artifacts"][0]["digest"] = "sha256:other".into(),
                "digest conflicts",
            ),
            (
                &artifact_path,
                |row| row["artifacts"][0]["id"] = 1.into(),
                "upload window",
            ),
            (
                &artifact_path,
                |row| {
                    let copy = row["artifacts"][0].clone();
                    row["artifacts"].as_array_mut().unwrap().push(copy);
                    row["total_count"] = 2.into();
                },
                "artifact name or digest conflicts",
            ),
            (
                &check,
                |row| row["check_suite"]["id"] = 1.into(),
                "check suite binding",
            ),
        ];
        for (path, change, expected) in changes {
            let mut row = mock.reads[path].clone();
            change(&mut row);
            let original = mock.reads.insert(path.into(), row).unwrap();
            mock.calls.clear();
            let error = recover(&mut mock);
            assert!(error.contains(expected), "{error}");
            assert!(!mock.calls.contains(&mock.zip));
            mock.reads.insert(path.into(), original);
        }
    }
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
fn paper_upload_resumes_a_starter_left_by_an_earlier_execution() {
    let mut mock = paper_fixture(false);
    mock.bad_gateway_result = Some("interrupted starter");
    mock.hide_draft_tag = true;
    let event = json!({"repository":{"full_name":"fixture/paper","default_branch":"main"},"workflow_run":{"id":8}});
    let run =
        |mock: &mut Mock| publisher::run_paper(mock, &event, "fixture/paper", &"c".repeat(40));
    assert!(
        run(&mut mock)
            .unwrap_err()
            .contains("upload outcome uncertain")
    );
    assert!(mock.starter_id.is_some());
    let original = mock.saved.as_ref().unwrap()["body"].clone();
    run(&mut mock).unwrap();
    assert_eq!(mock.creates(), 1);
    assert!(mock.starter_id.is_none());
    assert_eq!(mock.saved.as_ref().unwrap()["body"], original);
    assert_eq!(mock.saved.as_ref().unwrap()["draft"], false);
    assert_eq!(mock.assets.len(), 4);
    let writes = |mock: &Mock| {
        mock.calls
            .iter()
            .filter(|args| args.get(1).is_some_and(|arg| arg == "--method"))
            .count()
    };
    let published_writes = writes(&mock);
    run(&mut mock).unwrap();
    assert_eq!(writes(&mock), published_writes);
    let (_, bytes) = mock.assets.get_mut(&1).unwrap();
    bytes.clear();
    mock.starter_id = Some(1);
    assert!(run(&mut mock).unwrap_err().contains("asset is incomplete"));
    assert_eq!(writes(&mock), published_writes);
}

#[test]
fn tex_note_manual_and_merged_publication_require_the_original_proof_artifact() {
    let repo = "fixture/paper";
    let repository = json!({"full_name":repo,"default_branch":"main"});
    for merged in [false, true] {
        let mut mock = paper_fixture(false);
        mock.note_only = true;
        mock.pr["merged"] = merged.into();
        let event = if merged {
            json!({"repository":repository,"number":7,"pull_request":mock.pr})
        } else {
            json!({"repository":repository,"inputs":{"pull_request":"7"}})
        };
        let run = |mock: &mut Mock| publisher::run_paper(mock, &event, repo, &"c".repeat(40));
        mock.artifact["expired"] = true.into();
        assert!(run(&mut mock).is_err());
        assert_eq!(mock.creates(), 0);
        mock.artifact["expired"] = false.into();
        run(&mut mock).unwrap();
        run(&mut mock).unwrap();
        assert_eq!(mock.creates(), 1);
        assert_eq!(mock.merges(), 0);
        assert!(
            mock.assets
                .values()
                .any(|(name, bytes)| name == "receipt.json" && bytes == &mock.receipt_raw)
        );
    }
}

#[test]
fn receipt_writer_reuses_the_same_evidence_for_completion_manual_and_closed_events() {
    let repo = "fixture/paper";
    let repository = json!({"full_name":repo,"default_branch":"main"});
    let mut mock = paper_fixture(false);
    let completed = json!({"repository":repository,"workflow_run":{"id":8}});
    publisher::run_paper(&mut mock, &completed, repo, &"c".repeat(40)).unwrap();
    assert_eq!(mock.assets.len(), 4);
    let first = mock.calls.len();
    let original = mock.saved.as_ref().unwrap()["body"].clone();
    let manual = json!({"repository":repository,"inputs":{"pull_request":"7"}});
    publisher::run_paper(&mut mock, &manual, repo, &"c".repeat(40)).unwrap();
    mock.pr["merged"] = true.into();
    mock.pr["state"] = "closed".into();
    let closed = json!({"repository":repository,"number":7,"pull_request":mock.pr});
    publisher::run_paper(&mut mock, &closed, repo, &"c".repeat(40)).unwrap();
    assert!(
        mock.calls[first..]
            .iter()
            .all(|args| !args.iter().any(|arg| arg == "--method"))
    );
    assert_eq!(mock.creates(), 1);
    assert_eq!(mock.merges(), 0);
    assert_eq!(mock.saved.as_ref().unwrap()["body"], original);
}

#[test]
fn receipt_writer_reports_failed_upload_without_repeating_it() {
    let mut mock = paper_fixture(false);
    mock.interrupt_upload = true;
    let event = json!({"repository":{"full_name":"fixture/paper","default_branch":"main"},"workflow_run":{"id":8}});
    let error =
        publisher::run_paper(&mut mock, &event, "fixture/paper", &"c".repeat(40)).unwrap_err();
    assert_eq!(mock.assets.len(), 2);
    assert_eq!(mock.saved.as_ref().unwrap()["draft"], true);
    assert!(
        error.contains("ID 11") && error.contains("upload plan.json"),
        "{error}"
    );
}

#[test]
fn receipt_writer_does_not_publish_after_uncertain_readback() {
    struct LostRead(Mock);
    impl Github for LostRead {
        fn call(&mut self, args: &[String]) -> Result<Option<Vec<u8>>> {
            if args == ["api", "repos/fixture/paper/releases/11"] {
                return Err("connection lost".into());
            }
            self.0.call(args)
        }
    }
    let mut provider = LostRead(paper_fixture(false));
    let event = json!({"repository":{"full_name":"fixture/paper","default_branch":"main"},"workflow_run":{"id":8}});
    let error =
        publisher::run_paper(&mut provider, &event, "fixture/paper", &"c".repeat(40)).unwrap_err();
    assert_eq!(provider.0.assets.len(), 4);
    assert_eq!(provider.0.saved.as_ref().unwrap()["draft"], true);
    assert!(
        error.contains("ID 11") && error.contains("read back release"),
        "{error}"
    );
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
fn staging_template_checks_empty_elaboration_without_claiming_a_transfer() {
    let repo = "the-omega-institute/lean4human-prover-template-staging";
    let origin = "the-omega-institute/lean4human-prover-template";
    let event = json!({"repository":{"full_name":repo,"default_branch":"main"},"workflow_run":{"id":8,"run_attempt":1}});
    let fixture = || {
        let mut mock = paper_elaboration_fixture(origin, true);
        mock.provider = json!({"id":1494331159,"full_name":repo,"is_template":true,"fork":false,"default_branch":"main"});
        mock.run["repository"] = mock.provider.clone();
        mock.run["html_url"] = format!("https://github.com/{repo}/actions/runs/8").into();
        mock.registry.as_mut().unwrap()["auto_merge"] = false.into();
        mock
    };
    let run = |m: &mut Mock| publisher::run_paper(m, &event, repo, &"c".repeat(40));
    let mut staging = fixture();
    run(&mut staging).unwrap();
    assert_eq!(
        staging
            .calls
            .iter()
            .filter(|args| args[1].ends_with("/zip"))
            .count(),
        1
    );
    assert!(
        staging
            .calls
            .iter()
            .all(|args| args[0] == "api" && args[1].starts_with("repos/"))
    );
    for change in [
        "provider",
        "run",
        "template",
        "fork",
        "workspace",
        "targets",
        "auto_merge",
    ] {
        let mut mock = fixture();
        let registry = mock.registry.as_mut().unwrap();
        match change {
            "provider" => mock.provider["id"] = json!(1),
            "run" => mock.run["repository"]["id"] = json!(1),
            "template" => mock.provider["is_template"] = false.into(),
            "fork" => mock.provider["fork"] = true.into(),
            "workspace" => registry["repository"] = "fixture/template".into(),
            "targets" => {
                registry["targets"] =
                    paper_elaboration_fixture(origin, false).registry.unwrap()["targets"].clone()
            }
            "auto_merge" => registry["auto_merge"] = true.into(),
            _ => unreachable!(),
        }
        assert_eq!(
            run(&mut mock).unwrap_err(),
            "missing original continuity Git blob",
            "{change}"
        );
    }
    let mut damaged = fixture();
    damaged.artifact["digest"] = "sha256:wrong".into();
    assert!(run(&mut damaged).unwrap_err().contains("checksum mismatch"));
    assert_eq!(damaged.creates(), 0);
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
