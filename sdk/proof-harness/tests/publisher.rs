//! Synthetic transport/evidence fixtures. No Lean execution or credit is asserted.
use mathesis_proof_harness::Result;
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
        pr: json!({"merged":true,"state":"open","draft":false,"merge_commit_sha":"d".repeat(40),"head":{"sha":"a".repeat(40)},"base":{"repo":{"full_name":REPO},"ref":"main","sha":"b".repeat(40)},"user":{"id":42,"login":"original-author"}}),
        run: json!({"id":8,"workflow_id":9,"event":"pull_request_target","path":".github/workflows/proof.yml","repository":{"full_name":REPO},"conclusion":"success","head_sha":"a".repeat(40),"run_attempt":1,"html_url":format!("https://github.com/{REPO}/actions/runs/8")}),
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
    };
    m.repack(false);
    m
}
impl Mock {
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
                a.first().is_some_and(|s| s == "release") && a.get(1).is_some_and(|s| s == "create")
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
            for (offset, expected) in [
                (3, self.receipt_raw.as_slice()),
                (4, self.plan_raw.as_slice()),
                (6, b"fixture kernel log".as_slice()),
            ] {
                assert_eq!(fs::read(&args[offset]).unwrap(), expected);
            }
            let record: Value =
                serde_json::from_slice(&fs::read(args.last().unwrap()).unwrap()).unwrap();
            assert_eq!(
                record["contribution"]["identity"]["contributor"],
                "original-author"
            );
            assert_eq!(record["execution"]["run_id"], 8);
            for (i, path) in args[3..7].iter().enumerate() {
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
                json!({"body":serde_json::to_string(&record).unwrap(),"html_url":"https://github.com/receipt","draft":false}),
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
        if path.contains("/releases/tags/") {
            if self.fail_lookup {
                return Err("lookup uncertain".into());
            }
            return Ok(self.saved.as_ref().map(|v| {
                let mut v = v.clone();
                v["assets"] = json!(
                    self.assets
                        .iter()
                        .map(|(id, (name, bytes))| json!({"id":id,"name":name,"size":bytes.len()}))
                        .collect::<Vec<_>>()
                );
                serde_json::to_vec(&v).unwrap()
            }));
        }
        let result = if path.ends_with("/pulls/7") {
            self.pr.clone()
        } else if path.contains("/pulls/7/files?") {
            json!([{"filename":if self.maintenance{"README.md"}else{"proofs/request-97/Solution.lean"}}])
        } else if path.ends_with("/workflows/proof.yml") {
            json!({"id":9})
        } else if path.contains("/artifacts?") {
            json!({"artifacts":[self.artifact]})
        } else if path.ends_with("/actions/runs/8") {
            self.run.clone()
        } else if path.ends_with("/trureturing-requests/issues/97") {
            json!({"state":if self.closed_request{"closed"}else{"open"},"title":"[Formalization] Synthetic"})
        } else {
            return Err(format!("unexpected test path: {path}"));
        };
        Ok(Some(serde_json::to_vec(&result).unwrap()))
    }
}
#[test]
fn publication_preserves_original_assets_and_idempotent_legacy_record() {
    let mut m = fixture();
    publisher::run(&mut m, &json!({"number":7})).unwrap();
    assert_eq!(m.creates(), 1);
    publisher::run(&mut m, &json!({"number":7})).unwrap();
    assert_eq!(m.creates(), 1);
    m.saved.as_mut().unwrap()["body"] = "{}".into();
    assert!(
        publisher::run(&mut m, &json!({"number":7}))
            .unwrap_err()
            .contains("refusing replacement")
    );
}
#[test]
fn maintenance_never_merges_or_issues_credit() {
    let mut m = fixture();
    m.maintenance = true;
    publisher::run(&mut m, &json!({"number":7})).unwrap();
    assert_eq!(m.creates(), 0);
    let mut m = fixture();
    m.pr["merged"] = false.into();
    m.mutate("plan", "maintenance", true.into());
    publisher::run(&mut m, &json!({"workflow_run":{"id":8}})).unwrap();
    assert_eq!((m.creates(), m.merges()), (0, 0));
}
#[test]
fn automatic_admission_archives_without_needing_another_workflow() {
    let mut m = fixture();
    m.pr["merged"] = false.into();
    publisher::run(&mut m, &json!({"workflow_run":{"id":8}})).unwrap();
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
            publisher::run(&mut m, &json!({"number":7})).is_err(),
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
            publisher::run(&mut m, &json!({"workflow_run":{"id":8}})).is_err(),
            "{case}"
        );
        assert_eq!((m.merges(), m.creates()), (0, 0));
    }
}
#[test]
fn uncertain_lookup_never_assumes_absence_and_uncertain_create_recovers_same_tag() {
    let mut m = fixture();
    m.fail_lookup = true;
    assert!(publisher::run(&mut m, &json!({"number":7})).is_err());
    assert_eq!(m.creates(), 0);
    let mut m = fixture();
    m.uncertain_create = true;
    assert!(publisher::run(&mut m, &json!({"number":7})).is_err());
    assert_eq!(m.creates(), 1);
    publisher::run(&mut m, &json!({"number":7})).unwrap();
    assert_eq!(m.creates(), 1);
}

#[test]
fn duplicate_zip_entry_is_not_hidden_by_the_archive_index() {
    let mut m = fixture();
    m.repack(true);
    assert!(
        publisher::run(&mut m, &json!({"number":7}))
            .unwrap_err()
            .contains("duplicate")
    );
    assert_eq!(m.creates(), 0);
}

#[test]
fn partially_published_release_recovers_missing_assets_and_never_replaces_corruption() {
    let mut m = fixture();
    publisher::run(&mut m, &json!({"number":7})).unwrap();
    let notes = m.saved.as_ref().unwrap()["body"].clone();
    m.saved.as_mut().unwrap()["draft"] = true.into();
    let id = m
        .assets
        .iter()
        .find(|(_, (n, _))| n == "kernel.log")
        .map(|(id, _)| *id)
        .unwrap();
    m.assets.remove(&id);
    publisher::run(&mut m, &json!({"number":7})).unwrap();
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
        publisher::run(&mut m, &json!({"number":7}))
            .unwrap_err()
            .contains("refusing replacement")
    );
    assert_eq!(m.creates(), 1);
}
