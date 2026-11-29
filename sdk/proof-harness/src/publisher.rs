//! Trusted intake and recovery publisher. Candidate code never executes here.
//! Original plan/receipt/kernel bytes are release assets, never reconstructed.
use crate::{ContributionReceipt, Plan, Result};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Read},
    process::{Command, Stdio},
};
pub const REPO: &str = "mathesis-papers/contribute";
const CAP: usize = 64 * 1024 * 1024;
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn require(ok: bool, message: &str) -> Result<()> {
    if ok { Ok(()) } else { Err(message.into()) }
}
pub trait Github {
    /// None means a confirmed HTTP 404 only. Uncertainty must be an error.
    fn call(&mut self, args: &[String]) -> Result<Option<Vec<u8>>>;
}
pub struct Gh;
impl Github for Gh {
    fn call(&mut self, args: &[String]) -> Result<Option<Vec<u8>>> {
        let stderr = tempfile::tempfile().map_err(|e| e.to_string())?;
        let mut child = Command::new("gh")
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::from(stderr.try_clone().map_err(|e| e.to_string())?))
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut bytes = vec![];
        let read = child
            .stdout
            .take()
            .ok_or("missing gh stdout")?
            .take(CAP as u64 + 1)
            .read_to_end(&mut bytes);
        if read.is_err() || bytes.len() > CAP {
            let _ = child.kill();
            let _ = child.wait();
            return Err("GitHub result exceeds its bound".into());
        }
        if child.wait().map_err(|e| e.to_string())?.success() {
            return Ok(Some(bytes));
        }
        use std::io::{Seek, SeekFrom};
        let mut stderr = stderr;
        stderr.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        let mut diagnostic = String::new();
        stderr
            .take(8192)
            .read_to_string(&mut diagnostic)
            .map_err(|e| e.to_string())?;
        if args.first().is_some_and(|s| s == "api") && diagnostic.contains("(HTTP 404)") {
            return Ok(None);
        }
        Err("GitHub operation failed or has an uncertain outcome; retain original identity and retry recovery".into())
    }
}
fn call(g: &mut impl Github, args: &[&str]) -> Result<Vec<u8>> {
    g.call(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())?
        .ok_or_else(|| "GitHub object not found".into())
}
fn api(g: &mut impl Github, path: &str) -> Result<Value> {
    serde_json::from_slice(&call(g, &["api", path])?).map_err(|e| e.to_string())
}
pub fn producer(run: &Value, workflow: &Value) -> bool {
    workflow.as_u64().is_some_and(|n| n > 0)
        && run["id"].as_u64().is_some_and(|n| n > 0)
        && run["workflow_id"] == *workflow
        && run["event"] == "pull_request_target"
        && run["path"] == ".github/workflows/proof.yml"
        && run["repository"]["full_name"] == REPO
        && run["conclusion"] == "success"
}
pub struct Evidence {
    pub plan: Value,
    pub plan_raw: Vec<u8>,
    pub receipt_raw: Vec<u8>,
    pub kernel: Vec<u8>,
    pub record: Value,
}
pub fn checked_evidence(
    artifact: &Value,
    run: &Value,
    number: u64,
    pr: &Value,
    raw: &[u8],
    aggregate: impl FnOnce(&Value, &Value) -> Result<()>,
) -> Result<Option<Evidence>> {
    if artifact["name"]
        != format!(
            "contribution-{number}-{}",
            run["run_attempt"].as_u64().ok_or("missing run attempt")?
        )
        || artifact["expired"] != false
        || artifact["size_in_bytes"]
            .as_u64()
            .is_none_or(|n| n > CAP as u64)
    {
        return Ok(None);
    }
    let expected = artifact["digest"]
        .as_str()
        .ok_or("missing result artifact checksum")?;
    require(
        expected.len() == 71
            && expected.starts_with("sha256:")
            && expected[7..]
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "missing result artifact checksum",
    )?;
    require(
        raw.len() <= CAP && expected == format!("sha256:{}", hash(raw)),
        "result artifact size or checksum mismatch",
    )?;
    let mut zip = zip::ZipArchive::new(Cursor::new(raw)).map_err(|e| e.to_string())?;
    // zip 2 indexes by filename and coalesces duplicate central entries.
    // Compare the original directory count before trusting by_name().
    let footer = raw
        .windows(4)
        .enumerate()
        .rev()
        .find_map(|(i, sig)| {
            if sig != b"PK\x05\x06" || i + 22 > raw.len() {
                return None;
            }
            let comment = u16::from_le_bytes([raw[i + 20], raw[i + 21]]) as usize;
            (i + 22 + comment == raw.len()).then_some(i)
        })
        .ok_or("missing ZIP directory footer")?;
    let count = u16::from_le_bytes([raw[footer + 10], raw[footer + 11]]) as usize;
    require(
        count < 65535 && count == zip.len() && count <= 4096,
        "duplicate or unsupported ZIP result inventory",
    )?;
    let names = [
        "plan.json",
        "proof-output/receipt.json",
        "proof-output/kernel.log",
    ];
    let mut sizes = 0u64;
    for name in names {
        let count = zip.file_names().filter(|s| *s == name).count();
        if count == 0 {
            return Ok(None);
        }
        require(count == 1, "duplicate uncompressed result")?;
        sizes = sizes
            .checked_add(zip.by_name(name).map_err(|e| e.to_string())?.size())
            .ok_or("oversized uncompressed result")?;
    }
    require(sizes <= CAP as u64, "oversized uncompressed result")?;
    let mut read = |name: &str| -> Result<Vec<u8>> {
        let mut bytes = vec![];
        zip.by_name(name)
            .map_err(|e| e.to_string())?
            .take(CAP as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        require(bytes.len() <= CAP, "oversized uncompressed result")?;
        Ok(bytes)
    };
    let plan_raw = read(names[0])?;
    let receipt_raw = read(names[1])?;
    let kernel = read(names[2])?;
    let plan: Value = serde_json::from_slice(&plan_raw).map_err(|e| e.to_string())?;
    let receipt: Value = serde_json::from_slice(&receipt_raw).map_err(|e| e.to_string())?;
    if plan["maintenance"] == true {
        return Ok(None);
    }
    require(
        receipt["comparison"]["report_digest"] == hash(&kernel),
        "kernel execution report checksum mismatch",
    )?;
    let id = &plan["identity"];
    if id["repository"] != REPO
        || id["pull_request"] != number
        || id["head"] != pr["head"]["sha"]
        || id["contributor_id"] != pr["user"]["id"]
        || id["head"] != run["head_sha"]
    {
        return Ok(None);
    }
    aggregate(&plan, &receipt)?;
    let record = json!({"schema":"mathesis.accepted-proof.v1","contribution":receipt,"execution":{"run_id":run["id"],"run_url":run["html_url"],"workflow_id":run["workflow_id"],"artifact_digest":expected}});
    Ok(Some(Evidence {
        plan,
        plan_raw,
        receipt_raw,
        kernel,
        record,
    }))
}
fn evidence(
    g: &mut impl Github,
    a: &Value,
    r: &Value,
    n: u64,
    p: &Value,
) -> Result<Option<Evidence>> {
    if a["name"]
        != format!(
            "contribution-{n}-{}",
            r["run_attempt"].as_u64().ok_or("missing run attempt")?
        )
        || a["expired"] != false
        || a["size_in_bytes"].as_u64().is_none_or(|s| s > CAP as u64)
    {
        return Ok(None);
    }
    let id = a["id"].as_u64().ok_or("invalid artifact identity")?;
    let raw = call(
        g,
        &["api", &format!("repos/{REPO}/actions/artifacts/{id}/zip")],
    )?;
    checked_evidence(a, r, n, p, &raw, |plan, receipt| {
        let plan: Plan = serde_json::from_value(plan.clone()).map_err(|e| e.to_string())?;
        let receipt: ContributionReceipt =
            serde_json::from_value(receipt.clone()).map_err(|e| e.to_string())?;
        crate::aggregate(&plan, &[receipt])
    })
}
fn verify_release(g: &mut impl Github, saved: &Value, e: &Evidence) -> Result<Vec<String>> {
    let body: Value =
        serde_json::from_str(saved["body"].as_str().ok_or("missing existing record")?)
            .map_err(|_| "existing proof record differs; refusing replacement")?;
    require(
        body == e.record,
        "existing proof record differs; refusing replacement",
    )?;
    let assets = saved["assets"]
        .as_array()
        .ok_or("missing release asset inventory")?;
    let mut missing = vec![];
    for (name, expected) in [
        ("plan.json", e.plan_raw.as_slice()),
        ("receipt.json", e.receipt_raw.as_slice()),
        ("kernel.log", e.kernel.as_slice()),
        ("record.json", &[][..]),
    ] {
        let matching = assets
            .iter()
            .filter(|a| a["name"] == name)
            .collect::<Vec<_>>();
        if matching.is_empty() {
            missing.push(name.to_owned());
            continue;
        }
        require(matching.len() == 1, "duplicate release evidence asset")?;
        let asset = matching[0];
        require(
            asset["size"].as_u64().is_some_and(|n| n <= CAP as u64),
            "release evidence asset exceeds bound",
        )?;
        let id = asset["id"]
            .as_u64()
            .ok_or("invalid release asset identity")?;
        let raw = call(
            g,
            &[
                "api",
                &format!("repos/{REPO}/releases/assets/{id}"),
                "-H",
                "Accept: application/octet-stream",
            ],
        )?;
        if name == "record.json" {
            let record: Value = serde_json::from_slice(&raw)
                .map_err(|_| "release record asset differs; refusing replacement")?;
            require(
                record == e.record,
                "release record asset differs; refusing replacement",
            )?;
        } else {
            require(
                raw == expected,
                "original release evidence bytes differ; refusing replacement",
            )?;
        }
    }
    Ok(missing)
}

fn finish_release(g: &mut impl Github, mut saved: Value, e: &Evidence, tag: &str) -> Result<()> {
    require(
        verify_release(g, &saved, e)?.is_empty(),
        "release lacks original evidence assets; recover under the same tag",
    )?;
    if saved["draft"] == true {
        g.call(&[
            "release".into(),
            "edit".into(),
            tag.into(),
            "--draft=false".into(),
            "--repo".into(),
            REPO.into(),
        ])?
        .ok_or("release publication outcome not confirmed")?;
        saved = api(g, &format!("repos/{REPO}/releases/tags/{tag}"))?;
        require(
            verify_release(g, &saved, e)?.is_empty(),
            "published release lost original evidence assets",
        )?;
    }
    require(
        saved["draft"] == false,
        "original release publication not confirmed",
    )?;
    println!("{}", saved["html_url"].as_str().unwrap_or_default());
    Ok(())
}

pub fn publish(g: &mut impl Github, number: u64, pr: &Value, e: &Evidence) -> Result<()> {
    require(pr["merged"] == true, "the intake PR has not merged")?;
    let head = e.plan["identity"]["head"]
        .as_str()
        .ok_or("missing proof head")?;
    require(crate::sha(head), "invalid proof head")?;
    let tag = format!("proof-pr-{number}-{head}");
    let lookup = format!("repos/{REPO}/releases/tags/{tag}");
    let existing = g
        .call(&["api".into(), lookup.clone()])?
        .map(|bytes| serde_json::from_slice::<Value>(&bytes).map_err(|e| e.to_string()))
        .transpose()?;
    let missing = if let Some(saved) = &existing {
        verify_release(g, saved, e)?
    } else {
        vec![]
    };
    if let Some(saved) = existing.as_ref().filter(|_| missing.is_empty()) {
        return finish_release(g, saved.clone(), e, &tag);
    }
    let folder = tempfile::tempdir().map_err(|e| e.to_string())?;
    for (name, bytes) in [
        ("plan.json", e.plan_raw.as_slice()),
        ("receipt.json", e.receipt_raw.as_slice()),
        ("kernel.log", e.kernel.as_slice()),
    ] {
        fs::write(folder.path().join(name), bytes).map_err(|e| e.to_string())?;
    }
    fs::write(
        folder.path().join("record.json"),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&e.record).map_err(|e| e.to_string())?
        ),
    )
    .map_err(|e| e.to_string())?;
    if existing.is_some() {
        // Recover a partially uploaded original release without overwriting any
        // existing asset, changing its notes, or creating a second credit record.
        let mut args = vec!["release".into(), "upload".into(), tag.clone()];
        for name in missing {
            args.push(folder.path().join(name).to_string_lossy().into_owned());
        }
        args.extend(["--repo".into(), REPO.into()]);
        g.call(&args)?
            .ok_or("release recovery upload not confirmed")?;
        let saved = api(g, &lookup)?;
        return finish_release(g, saved, e, &tag);
    }
    let merge = pr["merge_commit_sha"]
        .as_str()
        .filter(|s| crate::sha(s))
        .ok_or("missing merged revision")?;
    let title = format!(
        "Checked proof: {}",
        e.plan["shards"][0]["title"]
            .as_str()
            .ok_or("missing target title")?
    );
    let mut args = vec!["release".into(), "create".into(), tag.clone()];
    for name in ["receipt.json", "plan.json", "record.json", "kernel.log"] {
        args.push(folder.path().join(name).to_string_lossy().into_owned());
    }
    args.extend([
        "--repo".into(),
        REPO.into(),
        "--target".into(),
        merge.into(),
        "--title".into(),
        title,
        "--notes-file".into(),
        folder
            .path()
            .join("record.json")
            .to_string_lossy()
            .into_owned(),
    ]);
    g.call(&args)?.ok_or("release publication not confirmed")?;
    let saved = api(g, &lookup)?;
    finish_release(g, saved, e, &tag)
}
fn list<'a>(value: &'a Value, key: &str) -> Result<&'a Vec<Value>> {
    value[key]
        .as_array()
        .ok_or_else(|| format!("missing GitHub {key}"))
}
fn destination(pr: &Value) -> Result<()> {
    require(
        pr["base"]["repo"]["full_name"] == REPO && pr["base"]["ref"] == "main",
        "unexpected proof repository or destination branch",
    )
}
pub fn run(g: &mut impl Github, event: &Value) -> Result<()> {
    if let Some(run_id) = event["workflow_run"]["id"].as_u64() {
        let run = api(g, &format!("repos/{REPO}/actions/runs/{run_id}"))?;
        let workflow = api(g, &format!("repos/{REPO}/actions/workflows/proof.yml"))?["id"].clone();
        require(
            producer(&run, &workflow),
            "not a successful trusted proof workflow",
        )?;
        let artifacts = api(
            g,
            &format!("repos/{REPO}/actions/runs/{run_id}/artifacts?per_page=100"),
        )?;
        for artifact in list(&artifacts, "artifacts")? {
            let name = artifact["name"].as_str().unwrap_or_default();
            let Some((number, attempt)) = name
                .strip_prefix("contribution-")
                .and_then(|s| s.split_once('-'))
            else {
                continue;
            };
            let (Ok(number), Ok(attempt)) = (number.parse::<u64>(), attempt.parse::<u64>()) else {
                continue;
            };
            if number == 0 || attempt == 0 {
                continue;
            }
            let mut pr = api(g, &format!("repos/{REPO}/pulls/{number}"))?;
            destination(&pr)?;
            let Some(e) = evidence(g, artifact, &run, number, &pr)? else {
                continue;
            };
            if pr["merged"] != true {
                require(
                    pr["state"] == "open"
                        && pr["draft"] == false
                        && pr["base"]["sha"] == e.plan["identity"]["base"],
                    "proof PR or trusted target base changed; recheck before admission",
                )?;
                let request = e.plan["shards"][0]["request"]
                    .as_u64()
                    .ok_or("missing canonical request")?;
                let request = api(g, &format!("repos/{}/issues/{request}", crate::QUEUE))?;
                require(
                    request["state"] == "open"
                        && request.get("pull_request").is_none()
                        && request["title"]
                            .as_str()
                            .is_some_and(|s| s.starts_with("[Formalization]")),
                    "the canonical formalization request is no longer open",
                )?;
                let head = e.plan["identity"]["head"].as_str().ok_or("missing head")?;
                let merged: Value = serde_json::from_slice(&call(
                    g,
                    &[
                        "api",
                        "--method",
                        "PUT",
                        &format!("repos/{REPO}/pulls/{number}/merge"),
                        "-f",
                        &format!("sha={head}"),
                        "-f",
                        "merge_method=squash",
                    ],
                )?)
                .map_err(|e| e.to_string())?;
                require(
                    merged["merged"] == true,
                    "protected proof admission was refused",
                )?;
                pr = api(g, &format!("repos/{REPO}/pulls/{number}"))?;
                require(
                    pr["head"]["sha"] == head,
                    "merged proof revision differs from checked source",
                )?;
            }
            return publish(g, number, &pr, &e);
        }
        println!("No proof receipt: catalog or maintenance requires owner review");
        return Ok(());
    }
    let number = event["number"]
        .as_u64()
        .or_else(|| {
            event["inputs"]["pull_request"]
                .as_str()
                .and_then(|s| s.parse().ok())
        })
        .filter(|n| *n > 0)
        .ok_or("a merged proof PR is required")?;
    let pr = api(g, &format!("repos/{REPO}/pulls/{number}"))?;
    destination(&pr)?;
    require(pr["merged"] == true, "the intake PR has not merged")?;
    let mut proof = false;
    for page in 1..=30 {
        let files = api(
            g,
            &format!("repos/{REPO}/pulls/{number}/files?per_page=100&page={page}"),
        )?;
        let rows = files.as_array().ok_or("missing PR files")?;
        proof |= rows.iter().any(|r| {
            r["filename"]
                .as_str()
                .is_some_and(|s| s.starts_with("proofs/"))
        });
        if rows.len() < 100 {
            break;
        }
        if page == 30 {
            return Err("PR file listing exceeds bounded coverage".into());
        }
    }
    if !proof {
        println!("Maintenance merge; no proof receipt or credit issued");
        return Ok(());
    }
    let workflow = api(g, &format!("repos/{REPO}/actions/workflows/proof.yml"))?["id"].clone();
    for page in 1..=10 {
        let artifacts = api(
            g,
            &format!("repos/{REPO}/actions/artifacts?per_page=100&page={page}"),
        )?;
        let rows = list(&artifacts, "artifacts")?;
        for a in rows {
            if !a["name"]
                .as_str()
                .is_some_and(|s| s.starts_with(&format!("contribution-{number}-")))
                || a["expired"] != false
            {
                continue;
            }
            let run_id = a["workflow_run"]["id"]
                .as_u64()
                .ok_or("missing artifact run")?;
            let run = api(g, &format!("repos/{REPO}/actions/runs/{run_id}"))?;
            if producer(&run, &workflow)
                && let Some(e) = evidence(g, a, &run, number, &pr)?
            {
                return publish(g, number, &pr, &e);
            }
        }
        if rows.len() < 100 {
            break;
        }
    }
    Err("no successful trusted check for the exact merged proof; no record published".into())
}
