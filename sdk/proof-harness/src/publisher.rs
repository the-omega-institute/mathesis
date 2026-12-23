//! Trusted intake and recovery publisher. Candidate code never executes here.
//! Original plan/receipt/kernel bytes are release assets, never reconstructed.
use crate::shared_proof_origin::{
    PROOF_REPOSITORY, shared_proof_name, shared_proof_provider, shared_proof_url,
};
use crate::{ContributionReceipt, Plan, Result};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Read},
    process::{Command, Stdio},
};
mod recovery;
pub use recovery::{inspect_paper_recovery, run_paper_recovery};

pub const REPO: &str = PROOF_REPOSITORY;
const CAP: usize = 64 * 1024 * 1024;
const PROOF_RECORD: &str = "record.json";
const UPLOAD_BAD_GATEWAY: &str = "release asset upload returned HTTP 502";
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
        if args
            .get(3)
            .is_some_and(|url| url.starts_with("https://uploads.github.com/"))
            && diagnostic.contains("(HTTP 502)")
        {
            return Err(UPLOAD_BAD_GATEWAY.into());
        }
        Err(github_failure(&diagnostic))
    }
}

fn github_failure(diagnostic: &str) -> String {
    // gh may include private response bodies or local paths. Only expose
    // the status suffix, never the surrounding diagnostic.
    let status = diagnostic
        .trim_end()
        .strip_suffix(')')
        .and_then(|line| line.rsplit_once("(HTTP "))
        .map(|(_, code)| code)
        .filter(|code| code.len() == 3 && code.bytes().all(|b| b.is_ascii_digit()))
        .unwrap_or("unknown");
    format!(
        "GitHub operation failed or has an uncertain outcome (HTTP {status}); retain original identity and retry recovery"
    )
}

fn call(g: &mut impl Github, args: &[&str]) -> Result<Vec<u8>> {
    g.call(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())?
        .ok_or_else(|| "GitHub object not found".into())
}
pub(crate) fn api(g: &mut impl Github, path: &str) -> Result<Value> {
    serde_json::from_slice(&call(g, &["api", path])?).map_err(|e| e.to_string())
}
#[derive(Clone, Copy)]
struct Route<'a> {
    repo: &'a str,
    paper_revision: Option<&'a str>,
    historical: bool,
}
const LEGACY: Route<'static> = Route {
    repo: REPO,
    paper_revision: None,
    historical: false,
};

impl Route<'_> {
    fn paper(self) -> bool {
        self.paper_revision.is_some()
    }
    fn artifact_prefix(self) -> &'static str {
        if self.paper() {
            "paper-proof"
        } else {
            "contribution"
        }
    }
    fn tag(self, number: u64, head: &str) -> String {
        let prefix = if self.paper() { "paper-proof" } else { "proof" };
        format!("{prefix}-pr-{number}-{head}")
    }
    fn workflow(self) -> &'static str {
        if self.paper() {
            crate::paper::PROOF_WORKFLOW
        } else {
            ".github/workflows/proof.yml"
        }
    }
    fn proof_prefix(self) -> &'static str {
        if self.paper() {
            crate::paper::PROOF_PREFIX
        } else {
            "proofs/"
        }
    }
}

pub fn producer(run: &Value, workflow: &Value) -> bool {
    trusted_producer(LEGACY, run, workflow)
}

fn trusted_producer(route: Route<'_>, run: &Value, workflow: &Value) -> bool {
    crate::paper::policy::trusted_producer(crate::paper::policy::Producer {
        workflow_id: workflow.as_u64(),
        run_id: run["id"].as_u64(),
        observed_workflow: run["workflow_id"].as_u64(),
        pr_event: run["event"] == "pull_request_target",
        exact_workflow_path: run["path"] == route.workflow(),
        repository: if route.paper() {
            run["repository"]["full_name"] == route.repo
        } else {
            shared_proof_provider(&run["repository"])
        },
        success: run["conclusion"] == "success",
        completed_if_required: !route.paper() || run["status"] == "completed",
    })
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
    checked_route_evidence(LEGACY, artifact, run, number, pr, raw, aggregate)
}
fn checked_zip(raw: &[u8]) -> Result<zip::ZipArchive<Cursor<&[u8]>>> {
    let zip = zip::ZipArchive::new(Cursor::new(raw)).map_err(|e| e.to_string())?;
    // Check the original directory count independently of the filename index.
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
    Ok(zip)
}

#[cfg(test)]
pub(crate) fn check_paper_fixture_archive(
    plan: &crate::paper::Plan,
    receipt: &crate::paper::ContributionReceipt,
    outcome: crate::paper::Outcome,
) {
    use std::io::Write;

    let plan_raw = serde_json::to_vec_pretty(plan).unwrap();
    let receipt_raw = serde_json::to_vec_pretty(receipt).unwrap();
    let kernel = receipt.comparison.as_ref().unwrap().report.as_bytes();
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in [
        ("plan.json", plan_raw.as_slice()),
        ("proof-output/receipt.json", receipt_raw.as_slice()),
        ("proof-output/kernel.log", kernel),
    ] {
        archive
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        archive.write_all(bytes).unwrap();
    }
    let raw = archive.finish().unwrap().into_inner();
    let identity = &plan.identity;
    let route = Route {
        repo: &identity.repository,
        paper_revision: Some(&identity.harness_revision),
        historical: false,
    };
    let run = json!({
        "id": 1, "run_attempt": 1, "workflow_id": 2, "head_sha": identity.head,
        "html_url": format!("https://github.com/{}/actions/runs/1", identity.repository),
    });
    let artifact = json!({
        "name": format!("paper-proof-{}-1", identity.pull_request),
        "expired": false, "size_in_bytes": raw.len(),
        "digest": format!("sha256:{}", hash(&raw)), "workflow_run": {"id": 1},
    });
    let pr = json!({
        "number": identity.pull_request, "head": {"sha": identity.head},
        "base": {"ref": plan.branch}, "user": {"id": identity.contributor_id},
    });
    let evidence = checked_route_evidence(
        route,
        &artifact,
        &run,
        identity.pull_request,
        &pr,
        &raw,
        |_, _| panic!("the paper artifact must use paper aggregation"),
    )
    .unwrap()
    .expect("the paper archive should be accepted");
    assert_eq!(evidence.record["outcome"], outcome.as_str());
    assert_eq!(evidence.plan_raw, plan_raw);
    assert_eq!(evidence.receipt_raw, receipt_raw);
    assert_eq!(evidence.kernel, kernel);
}

fn artifact_for_attempt(
    route: Route<'_>,
    artifact: &Value,
    run: &Value,
    number: u64,
) -> Result<bool> {
    let attempt = run["run_attempt"].as_u64().ok_or("missing run attempt")?;
    let name = format!("{}-{number}-{attempt}", route.artifact_prefix());
    Ok(crate::paper::policy::artifact_available(
        artifact["name"] == name,
        artifact["expired"] == false,
        artifact["size_in_bytes"].as_u64(),
        CAP as u64,
    ))
}

fn checked_route_evidence(
    route: Route<'_>,
    artifact: &Value,
    run: &Value,
    number: u64,
    pr: &Value,
    raw: &[u8],
    aggregate: impl FnOnce(&Value, &Value) -> Result<()>,
) -> Result<Option<Evidence>> {
    if !artifact_for_attempt(route, artifact, run, number)? {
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
        raw.len() <= CAP
            && (!route.historical || artifact["size_in_bytes"].as_u64() == Some(raw.len() as u64))
            && expected == format!("sha256:{}", hash(raw)),
        "result artifact size or checksum mismatch",
    )?;
    let mut zip = checked_zip(raw)?;
    let names = [
        "plan.json",
        "proof-output/receipt.json",
        "proof-output/kernel.log",
    ];
    let mut sizes = 0u64;
    let inventory = zip
        .file_names()
        .map(|entry| entry.map(|name| name.into_owned()))
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    for name in names {
        let count = inventory.iter().filter(|s| s.as_str() == name).count();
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
    // The numeric provider ID authenticates the author; preserve the original
    // login in accepted evidence even if the account is renamed before recovery.
    if !crate::paper::policy::original_pr(crate::paper::policy::PaperArtifact {
        repository: if route.paper() {
            id["repository"] == route.repo
        } else {
            id["repository"].as_str().is_some_and(shared_proof_name)
        },
        pr_number: id["pull_request"] == number,
        current_head: id["head"] == pr["head"]["sha"],
        contributor: id["contributor_id"] == pr["user"]["id"],
        run_head: id["head"] == run["head_sha"],
    }) {
        return Ok(None);
    }
    let record = if let Some(revision) = route.paper_revision {
        require(
            crate::paper::policy::original_execution(
                id["harness_revision"] == revision,
                plan["branch"] == pr["base"]["ref"],
                pr["number"] == number,
                artifact["workflow_run"]["id"] == run["id"],
            ),
            "paper artifact does not match its trusted PR, checker and run identity",
        )?;
        let typed_plan: crate::paper::Plan =
            serde_json::from_value(plan.clone()).map_err(|e| e.to_string())?;
        let typed_receipt: crate::paper::ContributionReceipt =
            serde_json::from_value(receipt).map_err(|e| e.to_string())?;
        let outcome = crate::paper::aggregate(&typed_plan, &typed_receipt)?;
        serde_json::to_value(crate::paper::AcceptedProof {
            schema: crate::paper::RECORD_SCHEMA.into(),
            contribution: typed_receipt,
            outcome,
            execution: crate::paper::Execution {
                run_id: run["id"].as_u64().ok_or("missing run ID")?,
                run_attempt: run["run_attempt"]
                    .as_u64()
                    .filter(|n| *n > 0)
                    .ok_or("missing run attempt")?,
                run_url: run["html_url"]
                    .as_str()
                    .filter(|s| {
                        *s == format!(
                            "https://github.com/{}/actions/runs/{}",
                            route.repo, run["id"]
                        )
                    })
                    .ok_or("invalid run URL")?
                    .into(),
                workflow_id: run["workflow_id"].as_u64().ok_or("missing workflow ID")?,
                artifact_digest: expected.into(),
            },
        })
        .map_err(|e| e.to_string())?
    } else {
        aggregate(&plan, &receipt)?;
        let original = id["repository"]
            .as_str()
            .ok_or("missing proof repository")?;
        let run_id = run["id"].as_u64().ok_or("missing run ID")?;
        require(
            shared_proof_url(run["html_url"].as_str().unwrap_or_default())
                .is_some_and(|(_, path)| path == format!("actions/runs/{run_id}")),
            "invalid shared proof run URL",
        )?;
        json!({"schema":"mathesis.accepted-proof.v1","contribution":receipt,"execution":{"run_id":run["id"],"run_url":format!("https://github.com/{original}/actions/runs/{run_id}"),"workflow_id":run["workflow_id"],"artifact_digest":expected}})
    };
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
    route: Route<'_>,
    a: &Value,
    r: &Value,
    n: u64,
    p: &Value,
) -> Result<Option<Evidence>> {
    if !artifact_for_attempt(route, a, r, n)? {
        return Ok(None);
    }
    let id = a["id"]
        .as_u64()
        .filter(|id| *id > 0)
        .ok_or("invalid artifact identity")?;
    let repo = route.repo;
    let raw = call(
        g,
        &["api", &format!("repos/{repo}/actions/artifacts/{id}/zip")],
    )?;
    let checked = checked_route_evidence(route, a, r, n, p, &raw, |plan, receipt| {
        let plan: Plan = serde_json::from_value(plan.clone()).map_err(|e| e.to_string())?;
        let receipt: ContributionReceipt =
            serde_json::from_value(receipt.clone()).map_err(|e| e.to_string())?;
        crate::aggregate(&plan, &[receipt])
    })?;
    if route.paper()
        && let Some(evidence) = &checked
    {
        let plan: crate::paper::Plan =
            serde_json::from_value(evidence.plan.clone()).map_err(|error| error.to_string())?;
        if let Some(expected) = &plan.repository_continuity {
            let location = authenticate_paper_location(g, route.repo, &plan.identity.base)?;
            require(
                location.continuity == *expected,
                "proof plan continuity differs from its owner admission",
            )?;
        }
    }
    Ok(checked)
}
fn verify_release(
    g: &mut impl Github,
    route: Route<'_>,
    saved: &Value,
    record: &Value,
    files: &[(&str, &[u8])],
    record_name: &str,
) -> Result<Vec<String>> {
    let body: Value =
        serde_json::from_str(saved["body"].as_str().ok_or("missing existing record")?)
            .map_err(|_| "existing proof record differs; refusing replacement")?;
    require(
        body == *record,
        "existing proof record differs; refusing replacement",
    )?;
    let assets = saved["assets"]
        .as_array()
        .ok_or("missing release asset inventory")?;
    if route.historical {
        require(
            assets.iter().all(|asset| {
                asset["name"] == record_name || files.iter().any(|(name, _)| asset["name"] == *name)
            }),
            "historical proof release contains unexpected assets",
        )?;
    }
    let repo = route.repo;
    let mut missing = vec![];
    for &(name, expected) in files.iter().chain(std::iter::once(&(record_name, &[][..]))) {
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
        if route.paper()
            && saved["draft"] == true
            && saved["author"]["login"] == "github-actions[bot]"
            && empty_starter(asset)
        {
            missing.push(name.to_owned());
            continue;
        }
        require(
            asset["state"] != "starter" && asset["size"].as_u64().is_some_and(|n| n <= CAP as u64),
            "release evidence asset is incomplete or exceeds bound",
        )?;
        let id = asset["id"]
            .as_u64()
            .ok_or("invalid release asset identity")?;
        let raw = call(
            g,
            &[
                "api",
                &format!("repos/{repo}/releases/assets/{id}"),
                "-H",
                "Accept: application/octet-stream",
            ],
        )?;
        if name == record_name {
            let stored: Value = serde_json::from_slice(&raw)
                .map_err(|_| "release record asset differs; refusing replacement")?;
            require(
                stored == *record,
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

fn finish_release(
    g: &mut impl Github,
    route: Route<'_>,
    mut saved: Value,
    record: &Value,
    files: &[(&str, &[u8])],
    record_name: &str,
    (tag, anchor): (&str, &str),
) -> Result<()> {
    let repo = route.repo;
    require(
        verify_release(g, route, &saved, record, files, record_name)?.is_empty(),
        "release lacks original evidence assets; recover under the same tag",
    )?;
    if saved["draft"] == true {
        if route.historical {
            recovery::check_release(g, repo, tag, anchor, Some(&saved))?;
        }
        if route.paper() {
            let id = saved["id"].as_u64().ok_or("missing draft release ID")?;
            call(
                g,
                &[
                    "api",
                    "--method",
                    "PATCH",
                    &format!("repos/{repo}/releases/{id}"),
                    "-F",
                    "draft=false",
                    "-f",
                    "make_latest=false",
                ],
            )?;
            saved = api(g, &format!("repos/{repo}/releases/{id}"))?;
        } else {
            g.call(&[
                "release".into(),
                "edit".into(),
                tag.into(),
                "--draft=false".into(),
                "--repo".into(),
                repo.into(),
            ])?
            .ok_or("release publication outcome not confirmed")?;
            saved = api(g, &format!("repos/{repo}/releases/tags/{tag}"))?;
        }
        require(
            verify_release(g, route, &saved, record, files, record_name)?.is_empty(),
            "published release lost original evidence assets",
        )?;
        if route.historical {
            recovery::check_release(g, repo, tag, anchor, Some(&saved))?;
        }
    }
    require(
        saved["draft"] == false,
        "original release publication not confirmed",
    )?;
    println!("{}", saved["html_url"].as_str().unwrap_or_default());
    Ok(())
}

pub fn publish(g: &mut impl Github, number: u64, pr: &Value, e: &Evidence) -> Result<()> {
    publish_route(g, LEGACY, number, pr, e)
}

impl Evidence {
    fn release_files(&self) -> [(&'static str, &[u8]); 3] {
        [
            ("receipt.json", &self.receipt_raw),
            ("plan.json", &self.plan_raw),
            ("kernel.log", &self.kernel),
        ]
    }
}

fn find_release(g: &mut impl Github, route: Route<'_>, tag: &str) -> Result<Option<Value>> {
    let repo = route.repo;
    if let Some(bytes) = g.call(&["api".into(), format!("repos/{repo}/releases/tags/{tag}")])? {
        return serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| e.to_string());
    }
    // The tag endpoint may not list unpublished drafts. Find the original
    // draft by exact tag in the publisher's authenticated release inventory.
    if route.paper() {
        for page in 1..=20 {
            let releases = api(
                g,
                &format!("repos/{repo}/releases?per_page=100&page={page}"),
            )?;
            let releases = releases.as_array().ok_or("missing release inventory")?;
            if let Some(saved) = releases.iter().find(|release| release["tag_name"] == tag) {
                return Ok(Some(saved.clone()));
            }
            if releases.len() < 100 {
                return Ok(None);
            }
        }
        return Err("paper release lookup exceeds its bounded inventory".into());
    }
    Ok(None)
}

fn publish_route(
    g: &mut impl Github,
    route: Route<'_>,
    number: u64,
    pr: &Value,
    e: &Evidence,
) -> Result<()> {
    require(
        route.paper() || pr["merged"] == true,
        "the intake PR has not merged",
    )?;
    let head = e.plan["identity"]["head"]
        .as_str()
        .ok_or("missing proof head")?;
    require(crate::sha(head), "invalid proof head")?;
    let tag = route.tag(number, head);
    let files = e.release_files();
    // Paper evidence is tied to the exact checked PR revision in the assets.
    // Anchor its release to the trusted base, which exists even for a fork PR.
    let anchor = if route.paper() {
        &e.plan["identity"]["base"]
    } else {
        &pr["merge_commit_sha"]
    };
    let anchor = anchor
        .as_str()
        .filter(|s| crate::sha(s))
        .ok_or("missing release anchor revision")?;
    let title = format!(
        "Checked proof: {}",
        e.plan["shards"][0]["title"]
            .as_str()
            .ok_or("missing target title")?
    );
    publish_assets(
        g,
        route,
        &tag,
        anchor,
        &title,
        &e.record,
        PROOF_RECORD,
        &files,
    )
}

fn create_paper_draft(
    g: &mut impl Github,
    repo: &str,
    tag: &str,
    anchor: &str,
    title: &str,
    notes: &std::path::Path,
) -> Result<Value> {
    let raw = call(
        g,
        &[
            "api",
            "--method",
            "POST",
            &format!("repos/{repo}/releases"),
            "-f",
            &format!("tag_name={tag}"),
            "-f",
            &format!("target_commitish={anchor}"),
            "-f",
            &format!("name={title}"),
            "-F",
            &format!("body=@{}", notes.display()),
            "-F",
            "draft=true",
            "-f",
            "make_latest=false",
        ],
    )?;
    let saved: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    require(
        saved["draft"] == true && saved["tag_name"] == tag && saved["target_commitish"] == anchor,
        "created draft differs from requested release",
    )?;
    Ok(saved)
}

fn upload_paper_assets(
    g: &mut impl Github,
    repo: &str,
    release: &Value,
    missing: &[String],
    folder: &std::path::Path,
) -> Result<Value> {
    let id = release["id"]
        .as_u64()
        .filter(|id| *id > 0)
        .ok_or("missing paper release ID")?;
    for name in missing {
        // The names come from the publisher's fixed evidence file list.
        let url =
            format!("https://uploads.github.com/repos/{repo}/releases/{id}/assets?name={name}");
        let content_type = if name == "kernel.log" {
            "text/x-log; charset=utf-8"
        } else {
            "application/json"
        };
        let header = format!("Content-Type: {content_type}");
        let path = folder.join(name);
        let upload = [
            "api",
            "--method",
            "POST",
            &url,
            "-H",
            &header,
            "--input",
            path.to_str().ok_or("invalid evidence path")?,
        ];
        if list(release, "assets")?
            .iter()
            .any(|asset| asset["name"] == *name && empty_starter(asset))
            && repair_interrupted_upload(g, repo, release, id, name)?
        {
            continue;
        }
        let upload_error = |error: String| format!("upload {name}: {error}");
        match call(g, &upload) {
            Ok(_) => {}
            Err(error) if error == UPLOAD_BAD_GATEWAY => {
                if !repair_interrupted_upload(g, repo, release, id, name)? {
                    call(g, &upload).map_err(upload_error)?;
                }
            }
            Err(error) => return Err(upload_error(error)),
        }
    }
    api(g, &format!("repos/{repo}/releases/{id}"))
        .map_err(|error| format!("read back release: {error}"))
}

fn empty_starter(asset: &Value) -> bool {
    asset["state"] == "starter" && asset["size"].as_u64() == Some(0)
}

// Return true for an already uploaded asset. The final readback checks its bytes.
fn repair_interrupted_upload(
    g: &mut impl Github,
    repo: &str,
    release: &Value,
    id: u64,
    name: &str,
) -> Result<bool> {
    let current = api(g, &format!("repos/{repo}/releases/{id}"))
        .map_err(|error| format!("read back interrupted upload {name}: {error}"))?;
    require(
        current["id"] == id
            && current["draft"] == true
            && current["author"]["login"] == "github-actions[bot]"
            && current["tag_name"] == release["tag_name"]
            && current["target_commitish"] == release["target_commitish"]
            && current["body"] == release["body"],
        "draft changed during asset upload",
    )?;
    let mut matching = list(&current, "assets")?
        .iter()
        .filter(|asset| asset["name"] == name);
    let asset = matching
        .next()
        .ok_or_else(|| format!("upload of {name} to draft {id} is unconfirmed"))?;
    require(
        matching.next().is_none(),
        "duplicate release evidence asset",
    )?;
    if asset["state"] == "uploaded" {
        return Ok(true);
    }
    require(
        empty_starter(asset),
        "unexpected state of interrupted release asset",
    )?;
    let asset_id = asset["id"]
        .as_u64()
        .filter(|id| *id > 0)
        .ok_or("invalid release asset identity")?;
    call(
        g,
        &[
            "api",
            "--method",
            "DELETE",
            &format!("repos/{repo}/releases/assets/{asset_id}"),
        ],
    )
    .map_err(|error| format!("delete empty starter {name}: {error}"))?;
    Ok(false)
}

// The same immutable release and partial-upload recovery path preserves both
// proof receipts and target-only elaboration evidence.
#[allow(clippy::too_many_arguments)]
fn publish_assets(
    g: &mut impl Github,
    route: Route<'_>,
    tag: &str,
    anchor: &str,
    title: &str,
    record: &Value,
    record_name: &str,
    files: &[(&str, &[u8])],
) -> Result<()> {
    let repo = route.repo;
    let existing = find_release(g, route, tag)?;
    if route.historical {
        recovery::check_release(g, repo, tag, anchor, existing.as_ref())?;
    }
    let missing = if let Some(saved) = &existing {
        let missing = verify_release(g, route, saved, record, files, record_name)?;
        require(
            !route.paper() || saved["draft"] == true || missing.is_empty(),
            "public paper release lacks original evidence assets",
        )?;
        missing
    } else {
        vec![]
    };
    if route.historical
        && !existing
            .as_ref()
            .is_some_and(|saved| saved["draft"] == false)
    {
        recovery::require_ordinary_publisher_quiescent(g, repo)?;
    }
    if let Some(saved) = existing.as_ref().filter(|_| missing.is_empty()) {
        return finish_release(
            g,
            route,
            saved.clone(),
            record,
            files,
            record_name,
            (tag, anchor),
        );
    }
    let folder = tempfile::tempdir().map_err(|e| e.to_string())?;
    for (name, bytes) in files {
        fs::write(folder.path().join(name), bytes).map_err(|e| e.to_string())?;
    }
    fs::write(
        folder.path().join(record_name),
        format!(
            "{}\n",
            serde_json::to_string_pretty(record).map_err(|e| e.to_string())?
        ),
    )
    .map_err(|e| e.to_string())?;
    if route.paper() {
        // A new draft can be absent from both tag and inventory lookups. Continue
        // with the ID returned by GitHub, including for partial-upload recovery.
        let (release, missing) = match existing {
            Some(saved) => (saved, missing),
            None => {
                let saved = create_paper_draft(
                    g,
                    repo,
                    tag,
                    anchor,
                    title,
                    &folder.path().join(record_name),
                )?;
                if route.historical {
                    recovery::check_release(g, repo, tag, anchor, Some(&saved))?;
                }
                let missing = verify_release(g, route, &saved, record, files, record_name)?;
                (saved, missing)
            }
        };
        let saved =
            upload_paper_assets(g, repo, &release, &missing, folder.path()).map_err(|error| {
                format!(
                    "paper release {repo} tag {tag} ID {}: {error}",
                    release["id"]
                )
            })?;
        return finish_release(g, route, saved, record, files, record_name, (tag, anchor));
    }
    if existing.is_some() {
        let mut args = vec!["release".into(), "upload".into(), tag.into()];
        for name in missing {
            args.push(folder.path().join(name).to_string_lossy().into_owned());
        }
        args.extend(["--repo".into(), repo.into()]);
        g.call(&args)?
            .ok_or("release recovery upload not confirmed")?;
        let saved = find_release(g, route, tag)?.ok_or("missing release after recovery")?;
        return finish_release(g, route, saved, record, files, record_name, (tag, anchor));
    }
    let mut args = vec!["release".into(), "create".into(), tag.into()];
    // Keep the historical proof asset order.
    for (index, (name, _)) in files.iter().enumerate() {
        if record_name == "record.json" && index == 2 {
            args.push(
                folder
                    .path()
                    .join(record_name)
                    .to_string_lossy()
                    .into_owned(),
            );
        }
        args.push(folder.path().join(name).to_string_lossy().into_owned());
    }
    if record_name != "record.json" {
        args.push(
            folder
                .path()
                .join(record_name)
                .to_string_lossy()
                .into_owned(),
        );
    }
    args.extend([
        "--repo".into(),
        repo.into(),
        "--target".into(),
        anchor.into(),
        "--title".into(),
        title.into(),
        "--notes-file".into(),
        folder
            .path()
            .join(record_name)
            .to_string_lossy()
            .into_owned(),
    ]);
    g.call(&args)?.ok_or("release publication not confirmed")?;
    let saved = find_release(g, route, tag)?.ok_or("missing release after creation")?;
    finish_release(g, route, saved, record, files, record_name, (tag, anchor))
}
fn list<'a>(value: &'a Value, key: &str) -> Result<&'a Vec<Value>> {
    value[key]
        .as_array()
        .ok_or_else(|| format!("missing GitHub {key}"))
}
fn destination(route: Route<'_>, pr: &Value, branch: &Value) -> Result<()> {
    require(
        (if route.paper() {
            pr["base"]["repo"]["full_name"] == route.repo
        } else {
            shared_proof_provider(&pr["base"]["repo"])
        }) && pr["base"]["ref"] == *branch,
        "unexpected proof repository or destination branch",
    )
}
pub fn run(g: &mut impl Github, event: &Value) -> Result<()> {
    let repository = api(g, &format!("repos/{REPO}"))?;
    require(
        shared_proof_provider(&repository)
            && repository["full_name"] == REPO
            && repository["default_branch"] == "main",
        "shared proof repository transfer identity differs",
    )?;
    require(
        shared_proof_provider(&event["repository"]),
        "shared proof publisher event repository differs",
    )?;
    run_route(g, LEGACY, event, &json!("main"))
}

pub fn run_paper(g: &mut impl Github, event: &Value, repo: &str, revision: &str) -> Result<()> {
    let branch = &event["repository"]["default_branch"];
    require(
        crate::paper::repository_name(repo)
            && crate::sha(revision)
            && event["repository"]["full_name"] == repo
            && branch.as_str().is_some_and(crate::paper::branch_name),
        "invalid paper publisher repository, branch or checker identity",
    )?;
    require(
        !["proof_run", "proof_attempt"].iter().any(|key| {
            let input = &event["inputs"][*key];
            !input.is_null() && input != ""
        }),
        "exact historical proof inputs require --recover-proof",
    )?;
    run_route(
        g,
        Route {
            repo,
            paper_revision: Some(revision),
            historical: false,
        },
        event,
        branch,
    )
}

fn unbound_workspace(
    g: &mut impl Github,
    repo: &str,
    run: &Value,
    head: &str,
    registry: &crate::paper::Registry,
) -> Result<bool> {
    let provider = api(g, &format!("repos/{repo}"))?;
    let source = &provider["template_repository"];
    if provider["full_name"] != repo
        || provider["id"].as_u64().is_none_or(|id| id == 0)
        || provider["id"] != run["repository"]["id"]
    {
        return Ok(false);
    }
    // As in publication.jq, the two official templates distribute the same
    // empty registry. The staging template itself is not a generated root.
    if repo == "the-omega-institute/lean4human-prover-template-staging" {
        return Ok(provider["id"] == 1494331159_u64
            && provider["is_template"] == true
            && provider["fork"] == false
            && provider["default_branch"] == "main"
            && registry.branch == "main"
            && registry.repository == "the-omega-institute/lean4human-prover-template"
            && !registry.auto_merge
            && registry.primary.is_none());
    }
    if source["full_name"] != registry.repository
        || source["is_template"] != true
        || source["id"].as_u64().is_none_or(|id| id == 0)
        || source["id"] == provider["id"]
    {
        return Ok(false);
    }
    let commit = api(g, &format!("repos/{repo}/git/commits/{head}"))?;
    Ok(commit["sha"] == head && commit["parents"].as_array().is_some_and(Vec::is_empty))
}

fn elaboration_asset(
    g: &mut impl Github,
    route: Route<'_>,
    run: &Value,
    branch: &Value,
    workflow: &Value,
) -> Result<Option<(Value, Vec<u8>)>> {
    let repo = route.repo;
    let revision = route.paper_revision.ok_or("paper checker required")?;
    let head = run["head_sha"]
        .as_str()
        .filter(|s| crate::sha(s))
        .ok_or("missing elaboration head")?;
    let run_id = run["id"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("missing elaboration run ID")?;
    let attempt = run["run_attempt"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("missing elaboration attempt")?;
    let run_url = format!("https://github.com/{repo}/actions/runs/{run_id}");
    require(
        workflow.as_u64().is_some_and(|n| n > 0)
            && run["workflow_id"] == *workflow
            && matches!(run["event"].as_str(), Some("push" | "workflow_dispatch"))
            && run["repository"]["full_name"] == repo
            && run["path"] == route.workflow()
            && run["head_branch"] == *branch
            && run["status"] == "completed"
            && run["conclusion"] == "success"
            && run["html_url"] == run_url,
        "not a successful trusted default-branch elaboration workflow",
    )?;
    let read_git = |g: &mut dyn Github, path: &str| -> Result<Vec<u8>> {
        g.call(&[
            "api".into(),
            format!("repos/{repo}/contents/{path}?ref={head}"),
            "-H".into(),
            "Accept: application/vnd.github.raw+json".into(),
        ])?
        .ok_or_else(|| "missing admitted paper Git source".into())
    };
    crate::paper::install::check_pair(
        revision,
        &read_git(g, crate::paper::PROOF_WORKFLOW)?,
        &read_git(g, crate::paper::PUBLISH_WORKFLOW)?,
    )?;
    let registry: crate::paper::Registry =
        serde_json::from_slice(&read_git(g, crate::paper::REGISTRY)?).map_err(|e| e.to_string())?;
    let unbound = registry.repository != repo
        && registry.targets.is_empty()
        && unbound_workspace(g, repo, run, head, &registry)?;
    if registry.repository != repo && !unbound {
        let location = authenticate_paper_location(g, repo, head)?;
        require(
            location.continuity.origin_repository == registry.repository,
            "elaboration registry differs from admitted immutable origin",
        )?;
    }
    require(
        registry.branch == branch.as_str().unwrap_or_default()
            && registry.harness_revision == revision,
        "elaboration registry identity differs",
    )?;
    let jobs = api(
        g,
        &format!("repos/{repo}/actions/runs/{run_id}/attempts/{attempt}/jobs?per_page=100"),
    )?;
    require(
        list(&jobs, "jobs")?.iter().any(|job| {
            job["name"] == "Paper contribution checks"
                && job["conclusion"] == "success"
                && [
                    "Extract target statements for maintenance validation",
                    "Preserve actual inputs and receipts",
                ]
                .iter()
                .all(|name| {
                    job["steps"].as_array().is_some_and(|steps| {
                        steps
                            .iter()
                            .any(|step| step["name"] == *name && step["conclusion"] == "success")
                    })
                })
        }),
        "actual pinned elaboration or preservation step did not succeed",
    )?;
    let artifacts = api(
        g,
        &format!("repos/{repo}/actions/runs/{run_id}/artifacts?per_page=100"),
    )?;
    let name = format!("paper-proof-catalog-{attempt}");
    let matching: Vec<_> = list(&artifacts, "artifacts")?
        .iter()
        .filter(|a| a["name"] == name)
        .collect();
    let [artifact] = matching.as_slice() else {
        return Err("missing unique original elaboration artifact".into());
    };
    require(
        artifact["expired"] == false
            && artifact["workflow_run"]["id"] == run_id
            && artifact["size_in_bytes"]
                .as_u64()
                .is_some_and(|size| size <= CAP as u64),
        "original elaboration artifact unavailable",
    )?;
    let id = artifact["id"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("missing elaboration artifact ID")?;
    let raw = call(
        g,
        &["api", &format!("repos/{repo}/actions/artifacts/{id}/zip")],
    )?;
    let artifact_digest = format!("sha256:{}", hash(&raw));
    require(
        raw.len() <= CAP && artifact["digest"] == artifact_digest,
        "elaboration artifact checksum mismatch",
    )?;
    let mut zip = checked_zip(&raw)?;
    let names: Vec<_> = zip
        .file_names()
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|name| {
            matches!(
                name.as_ref(),
                "elaboration.json" | "proof-output/elaboration.json"
            )
        })
        .map(|name| name.into_owned())
        .collect();
    let [name] = names.as_slice() else {
        return Err("missing unique original elaboration record".into());
    };
    let mut bytes = Vec::new();
    zip.by_name(name)
        .map_err(|e| e.to_string())?
        .take(CAP as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    require(bytes.len() <= CAP, "elaboration record exceeds bound")?;
    let elaboration: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    crate::paper::validate_elaboration(&registry, &elaboration)?;
    if unbound {
        return Ok(None);
    }
    Ok(Some((
        json!({"schema":"mathesis.paper-elaboration-evidence.v1", "repository":repo,
        "revision":head, "harness_revision":revision, "execution":{"run_id":run_id,"run_attempt":attempt,
        "run_url":run_url,"workflow_id":workflow,"artifact_digest":artifact_digest},"elaboration_sha256":hash(&bytes)}),
        bytes,
    )))
}

fn preserve_elaboration(
    g: &mut impl Github,
    route: Route<'_>,
    run: &Value,
    branch: &Value,
    workflow: &Value,
) -> Result<()> {
    let head = run["head_sha"]
        .as_str()
        .filter(|s| crate::sha(s))
        .ok_or("missing elaboration head")?;
    let tag = format!("paper-elaboration-{head}");
    let repo = route.repo;
    let mut original_run = run.clone();
    if let Some(saved) = find_release(g, route, &tag)? {
        let original: Value = serde_json::from_str(
            saved["body"]
                .as_str()
                .ok_or("missing original elaboration metadata")?,
        )
        .map_err(|e| e.to_string())?;
        require(
            saved["author"]["login"] == "github-actions[bot]"
                && saved["tag_name"] == tag
                && original["schema"] == "mathesis.paper-elaboration-evidence.v1"
                && original["repository"] == repo
                && original["revision"] == head
                && original["harness_revision"] == route.paper_revision.unwrap_or_default(),
            "existing elaboration release has different authority or identity",
        )?;
        if saved["draft"] == false {
            // A complete immutable release survives artifact expiry. Verify the stored original bytes.
            let assets = list(&saved, "assets")?;
            if let Some(asset) = assets.iter().find(|a| a["name"] == "elaboration.json") {
                let id = asset["id"]
                    .as_u64()
                    .ok_or("missing original elaboration asset ID")?;
                let bytes = call(
                    g,
                    &[
                        "api",
                        &format!("repos/{repo}/releases/assets/{id}"),
                        "-H",
                        "Accept: application/octet-stream",
                    ],
                )?;
                require(
                    original["elaboration_sha256"] == hash(&bytes),
                    "original elaboration bytes differ",
                )?;
                if verify_release(
                    g,
                    route,
                    &saved,
                    &original,
                    &[("elaboration.json", &bytes)],
                    "admission.json",
                )?
                .is_empty()
                {
                    return Ok(());
                }
            }
        }
        let id = original["execution"]["run_id"]
            .as_u64()
            .ok_or("missing original elaboration run")?;
        let attempt = original["execution"]["run_attempt"]
            .as_u64()
            .ok_or("missing original elaboration attempt")?;
        original_run = api(
            g,
            &format!("repos/{repo}/actions/runs/{id}/attempts/{attempt}"),
        )?;
    }
    let Some((record, bytes)) = elaboration_asset(g, route, &original_run, branch, workflow)?
    else {
        return Ok(());
    };
    require(
        record["revision"] == head,
        "original elaboration revision differs",
    )?;
    publish_assets(
        g,
        route,
        &tag,
        head,
        "Pinned target elaboration",
        &record,
        "admission.json",
        &[("elaboration.json", &bytes)],
    )
}

fn run_route(g: &mut impl Github, route: Route<'_>, event: &Value, branch: &Value) -> Result<()> {
    let repo = route.repo;
    let workflow_file = route.workflow().rsplit('/').next().unwrap();
    let artifact_prefix = route.artifact_prefix();
    if let Some(run_id) = event["workflow_run"]["id"].as_u64().or_else(|| {
        route
            .paper()
            .then(|| {
                event["inputs"]["elaboration_run"]
                    .as_str()?
                    .parse::<u64>()
                    .ok()
            })
            .flatten()
            .filter(|id| *id > 0)
    }) {
        let attempt = event["workflow_run"]["run_attempt"]
            .as_u64()
            .or_else(|| {
                event["inputs"]["elaboration_attempt"]
                    .as_str()?
                    .parse()
                    .ok()
            })
            .filter(|n| *n > 0);
        let run_path = if route.paper()
            && let Some(attempt) = attempt
        {
            format!("repos/{repo}/actions/runs/{run_id}/attempts/{attempt}")
        } else {
            format!("repos/{repo}/actions/runs/{run_id}")
        };
        let run = api(g, &run_path)?;
        let workflow = api(
            g,
            &format!("repos/{repo}/actions/workflows/{workflow_file}"),
        )?["id"]
            .clone();
        if route.paper() && matches!(run["event"].as_str(), Some("push" | "workflow_dispatch")) {
            return preserve_elaboration(g, route, &run, branch, &workflow);
        }
        require(
            trusted_producer(route, &run, &workflow),
            "not a successful trusted proof workflow",
        )?;
        let artifacts = api(
            g,
            &format!("repos/{repo}/actions/runs/{run_id}/artifacts?per_page=100"),
        )?;
        for artifact in list(&artifacts, "artifacts")? {
            let name = artifact["name"].as_str().unwrap_or_default();
            let Some((number, attempt)) = name
                .strip_prefix(&format!("{artifact_prefix}-"))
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
            let mut pr = api(g, &format!("repos/{repo}/pulls/{number}"))?;
            destination(route, &pr, branch)?;
            let Some(e) = evidence(g, route, artifact, &run, number, &pr)? else {
                continue;
            };
            if route.paper() {
                if pr["draft"] == true || pr["merged"] != true && pr["state"] != "open" {
                    return Ok(());
                }
                preserve_paper(g, route, number, &pr, e)?;
                return Ok(());
            }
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
                        &format!("repos/{repo}/pulls/{number}/merge"),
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
                pr = api(g, &format!("repos/{repo}/pulls/{number}"))?;
                require(
                    pr["head"]["sha"] == head,
                    "merged proof revision differs from checked source",
                )?;
            }
            return publish_route(g, route, number, &pr, &e);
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
        .ok_or(if route.paper() {
            "a proof PR is required"
        } else {
            "a merged proof PR is required"
        })?;
    let pr = api(g, &format!("repos/{repo}/pulls/{number}"))?;
    destination(route, &pr, branch)?;
    require(
        pr["merged"] == true || route.paper() && pr["state"] == "open" && pr["draft"] == false,
        if route.paper() {
            "a published proof needs an open ready or merged PR"
        } else {
            "the intake PR has not merged"
        },
    )?;
    let mut proof = false;
    for page in 1..=30 {
        let files = api(
            g,
            &format!("repos/{repo}/pulls/{number}/files?per_page=100&page={page}"),
        )?;
        let rows = files.as_array().ok_or("missing PR files")?;
        proof |= rows.iter().any(|r| {
            ["filename", "previous_filename"].iter().any(|key| {
                r[key].as_str().is_some_and(|path| {
                    path.starts_with(route.proof_prefix())
                        || route.paper() && path == crate::paper::NOTE_PATH
                })
            })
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
    let workflow = api(
        g,
        &format!("repos/{repo}/actions/workflows/{workflow_file}"),
    )?["id"]
        .clone();
    for page in 1..=10 {
        let artifacts = api(
            g,
            &format!("repos/{repo}/actions/artifacts?per_page=100&page={page}"),
        )?;
        let rows = list(&artifacts, "artifacts")?;
        for a in rows {
            if !a["name"]
                .as_str()
                .is_some_and(|s| s.starts_with(&format!("{artifact_prefix}-{number}-")))
                || a["expired"] != false
            {
                continue;
            }
            let run_id = a["workflow_run"]["id"]
                .as_u64()
                .ok_or("missing artifact run")?;
            let attempt = a["name"]
                .as_str()
                .and_then(|name| name.rsplit_once('-'))
                .and_then(|(_, attempt)| attempt.parse::<u64>().ok())
                .filter(|attempt| *attempt > 0)
                .ok_or("missing artifact run attempt")?;
            let run_path = if route.paper() {
                format!("repos/{repo}/actions/runs/{run_id}/attempts/{attempt}")
            } else {
                format!("repos/{repo}/actions/runs/{run_id}")
            };
            let run = api(g, &run_path)?;
            if trusted_producer(route, &run, &workflow)
                && let Some(e) = evidence(g, route, a, &run, number, &pr)?
            {
                return if route.paper() {
                    preserve_paper(g, route, number, &pr, e)
                } else {
                    publish_route(g, route, number, &pr, &e)
                };
            }
        }
        if rows.len() < 100 {
            break;
        }
    }
    Err(if route.paper() {
        "no successful trusted check for this exact proof revision; no record published"
    } else {
        "no successful trusted check for the exact merged proof; no record published"
    }
    .into())
}

fn preserve_paper(
    g: &mut impl Github,
    route: Route<'_>,
    number: u64,
    pr: &Value,
    evidence: Evidence,
) -> Result<()> {
    authenticate_paper_source(g, route, &evidence.plan)?;
    let repo = route.repo;
    let head = evidence.plan["identity"]["head"]
        .as_str()
        .ok_or("missing checked PR head")?;
    let tag = route.tag(number, head);
    if let Some(saved) = find_release(g, route, &tag)? {
        let original: crate::paper::AcceptedProof = serde_json::from_str(
            saved["body"]
                .as_str()
                .ok_or("missing original paper record")?,
        )
        .map_err(|error| error.to_string())?;
        require(
            saved["author"]["login"] == "github-actions[bot]"
                && saved["tag_name"] == tag
                && original.schema == crate::paper::RECORD_SCHEMA
                && original.contribution.identity.repository == repo
                && original.contribution.identity.pull_request == number
                && original.contribution.identity.head == head,
            "existing paper release has a different authority or proof identity",
        )?;
        let execution = original.execution;
        let complete = saved["draft"] == false
            && saved["assets"].as_array().is_some_and(|assets| {
                evidence
                    .release_files()
                    .into_iter()
                    .map(|(name, _)| name)
                    .chain(std::iter::once(PROOF_RECORD))
                    .all(|name| assets.iter().filter(|asset| asset["name"] == name).count() == 1)
            });
        use crate::paper::policy::{Publication, existing_publication};
        match existing_publication(
            evidence.record["execution"]["run_id"].as_u64(),
            evidence.record["execution"]["run_attempt"].as_u64(),
            execution.run_id,
            execution.run_attempt,
            complete,
        ) {
            Publication::PublishAttempt => publish_route(g, route, number, pr, &evidence)?,
            Publication::KeepOriginal => {}
            Publication::RecoverOriginal => {
                let original = read_original_paper(g, route, number, pr, &execution, None)?;
                publish_route(g, route, number, pr, &original)?;
            }
        }
    } else {
        publish_route(g, route, number, pr, &evidence)?;
    }
    if !crate::paper::policy::try_auto_merge(
        pr["merged"] == true,
        evidence.plan["auto_merge"] == true,
        evidence.record["outcome"] == "source-conflict",
        pr["base"]["sha"] == evidence.plan["identity"]["base"],
    ) {
        return Ok(());
    }
    let branch = evidence.plan["branch"]
        .as_str()
        .ok_or("missing paper branch")?;
    let encoded = branch.replace('/', "%2F");
    let reference = api(g, &format!("repos/{repo}/branches/{encoded}"))?;
    if reference["commit"]["sha"] != evidence.plan["identity"]["base"] {
        return Ok(());
    }
    // The head precondition protects the checked solution. Required strict
    // checks on the protected base protect against a concurrent base advance.
    let rules = api(g, &format!("repos/{repo}/rules/branches/{encoded}"))?;
    let strict_rule = rules.as_array().is_some_and(|rules| {
        rules.iter().any(|rule| {
            rule["type"] == "required_status_checks"
                && rule["parameters"]["strict_required_status_checks_policy"] == true
                && rule["parameters"]["required_status_checks"]
                    .as_array()
                    .is_some_and(|checks| {
                        checks
                            .iter()
                            .any(|check| check["context"] == "Mathesis paper proof")
                    })
        })
    });
    let classic_protection = !strict_rule
        && reference["protection"]["required_status_checks"]["contexts"]
            .as_array()
            .is_some_and(|contexts| contexts.iter().any(|name| name == "Mathesis paper proof"))
        && api(
            g,
            &format!("repos/{repo}/branches/{encoded}/protection/required_status_checks"),
        )
        .is_ok_and(|protection| protection["strict"] == true);
    if reference["protected"] != true || !(strict_rule || classic_protection) {
        return Err("automatic paper merge requires provider-confirmed strict protection with the Mathesis paper proof check. Original proof evidence is already published.".into());
    }
    let merged: Value = serde_json::from_slice(&call(
        g,
        &[
            "api",
            "--method",
            "PUT",
            &format!("repos/{repo}/pulls/{number}/merge"),
            "-f",
            &format!("sha={head}"),
            "-f",
            "merge_method=squash",
        ],
    )?)
    .map_err(|e| e.to_string())?;
    require(
        merged["merged"] == true,
        "protected proof merge was refused; original proof evidence is already published",
    )
}

// GitHub returns an opaque cursor. Carry only that parameter forward so every
// page uses the authenticated repository and original branch query.
fn next_activity_cursor(headers: &str) -> Option<&str> {
    headers
        .lines()
        .filter_map(|line| line.split_once(':'))
        .filter(|(name, _)| name.eq_ignore_ascii_case("link"))
        .flat_map(|(_, links)| links.split(','))
        .find_map(|link| {
            let (url, relation) = link.trim().split_once(">;")?;
            if relation.trim() != "rel=\"next\"" {
                return None;
            }
            url.split_once('?')?
                .1
                .split('&')
                .find_map(|param| param.strip_prefix("after="))
        })
        .filter(|cursor| !cursor.is_empty())
}

const ACTIONS_BOT: u64 = 41898282;
const INPUT_MESSAGE: &str = "Publish Lean4Human problem.json";

// Only the publication App may start a generation. Its signed input authorizes
// one manuscript and, before any correction, one registry-only commit.
enum Publication {
    Initial,
    Direct,
    Generate { correction: bool, digest: String },
    Register { digest: String },
    Correct { manuscript: String },
}

impl Publication {
    fn actor(&self, app: u64) -> u64 {
        match self {
            Self::Generate { .. } | Self::Register { .. } => ACTIONS_BOT,
            _ => app,
        }
    }

    fn advance(
        &self,
        g: &mut impl Github,
        repo: &str,
        app: u64,
        commit: &Value,
        parent: &str,
    ) -> Result<Self> {
        let message = &commit["commit"]["message"];
        let sha = commit["sha"].as_str().ok_or("missing commit")?;
        let only = |name: &str, status: &str| {
            matches!(commit["files"].as_array().map(Vec::as_slice),
            Some([file]) if file["filename"] == name && file["status"] == status)
        };
        match self {
            Self::Initial | Self::Direct if message != INPUT_MESSAGE => Ok(Self::Direct),
            Self::Initial | Self::Correct { .. } => {
                let correction = matches!(self, Self::Correct { .. });
                require(
                    matches!(
                        (repo.split_once('/'), app),
                        (Some(("lean4human", _)), 363727369)
                            | (Some(("lean4human-staging", _)), 366727284)
                    ) && message == INPUT_MESSAGE
                        && only(
                            "problem.json",
                            if correction { "modified" } else { "added" },
                        ),
                    "unbound problem input push",
                )?;
                let bytes = call(
                    g,
                    &[
                        "api",
                        &format!("repos/{repo}/contents/problem.json?ref={sha}"),
                        "-H",
                        "Accept: application/vnd.github.raw+json",
                    ],
                )?;
                let input: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                let lean = input["lean"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .ok_or("missing signed target")?;
                require(
                    input["schema"] == "lean4human.problem.v1"
                        && input["repository"] == repo
                        && input["base"] == parent
                        && input["registration"].is_object()
                        && match self {
                            Self::Correct { manuscript } => {
                                input["manuscript"]["previousRevision"] == *manuscript
                            }
                            _ => input.get("manuscript") == Some(&Value::Null),
                        },
                    "wrong signed manuscript input",
                )?;
                Ok(Self::Generate {
                    correction,
                    digest: hash(lean.as_bytes()),
                })
            }
            Self::Generate { correction, digest } => {
                require(
                    message == "Generate Lean4Human manuscript"
                        && manuscript_files(&commit["files"], *correction),
                    "unexpected generated manuscript files",
                )?;
                Ok(Self::Register {
                    digest: digest.clone(),
                })
            }
            Self::Register { .. } => {
                require(
                    message == "Register Lean4Human manuscript"
                        && only("lean/targets.json", "modified"),
                    "unexpected manuscript registration",
                )?;
                Ok(Self::Correct {
                    manuscript: parent.to_owned(),
                })
            }
            Self::Direct => Err("cannot start a generation after an unrelated App push".into()),
        }
    }
}

fn manuscript_files(files: &Value, correction: bool) -> bool {
    let Some(files) = files.as_array() else {
        return false;
    };
    let mut seen = std::collections::HashSet::new();
    for file in files {
        let Some(path) = file["filename"].as_str() else {
            return false;
        };
        let status = match path {
            "README.md" => "modified",
            "lean/targets.json"
            | ".chrono-harness/template-answers.yml"
            | "lean/engineering/.chrono-harness/template-answers.yml"
                if !correction =>
            {
                "modified"
            }
            "lean/preparation/portal-publication/README.md"
            | "lean/preparation/portal-publication/Target.lean"
            | "lean/targets/proposition/Target.lean" => {
                if correction {
                    "modified"
                } else {
                    "added"
                }
            }
            _ => return false,
        };
        if file["status"] != status || !seen.insert(path) {
            return false;
        }
    }
    seen.contains("README.md") && (correction || seen.len() == 7)
}

/// Repository-scoped provider activity binds an installed App to the generated
/// topic. Copied Git history or a bot name in the review packet cannot bind it.
fn authenticate_review_merger(
    g: &mut impl Github,
    repo: &str,
    pr: &Value,
    branch: &str,
    source_revision: &str,
    target_digest: &str,
) -> Result<()> {
    let actor = &pr["merged_by"];
    let login = actor["login"]
        .as_str()
        .filter(|s| crate::github_login(s))
        .ok_or("missing actual source-admission owner")?;
    let id = actor["id"]
        .as_u64()
        .filter(|id| *id > 0)
        .ok_or("missing source-admission actor ID")?;
    if actor["type"] == "User" {
        let permission = api(g, &format!("repos/{repo}/collaborators/{login}/permission"))?;
        return require(
            permission["user"]["id"] == id
                && permission["user"]["login"] == login
                && matches!(
                    permission["permission"].as_str(),
                    Some("admin" | "maintain")
                ),
            "source admission needs the authenticated repository owner or maintainer",
        );
    }
    require(
        actor["type"] == "Bot"
            && login.ends_with("[bot]")
            && pr["user"]["id"] == id
            && pr["user"]["type"] == "Bot"
            && pr["head"]["repo"]["full_name"] == repo
            && pr["head"]["repo"]["id"].as_u64().is_some_and(|n| n > 0)
            && pr["head"]["repo"]["id"] == pr["base"]["repo"]["id"]
            && crate::paper::branch_name(branch)
            && crate::sha(source_revision),
        "source review must be submitted and merged in this repository by its publication App",
    )?;
    let reference = format!("refs/heads/{branch}");
    let activities = format!("repos/{repo}/activity?ref={reference}&direction=asc&per_page=30");
    let mut page = activities.clone();
    let mut parent: Option<String> = None;
    let mut publication = Publication::Initial;
    loop {
        let response = String::from_utf8(call(g, &["api", &page, "--include"])?)
            .map_err(|_| "invalid branch activity response")?;
        let (headers, body) = response
            .split_once("\r\n\r\n")
            .or_else(|| response.split_once("\n\n"))
            .ok_or("missing branch activity response headers")?;
        let rows: Vec<Value> = serde_json::from_str(body).map_err(|e| e.to_string())?;
        require(
            !rows.is_empty(),
            "missing original branch publication activity",
        )?;
        for row in rows {
            let after = row["after"]
                .as_str()
                .filter(|sha| crate::sha(sha))
                .ok_or("invalid publication activity commit")?;
            let publisher = publication.actor(id);
            let expected_actor = row["ref"] == reference
                && row["actor"]["type"] == "Bot"
                && row["actor"]["id"] == publisher;
            let creation =
                row["activity_type"] == "branch_creation" && row["before"] == "0".repeat(40);
            let push =
                row["activity_type"] == "push" && row["before"].as_str() == parent.as_deref();
            require(
                crate::paper::policy::source_publication_activity(
                    parent.is_none(),
                    expected_actor,
                    creation,
                    push,
                ),
                "source-review App differs from the repository creation or frozen source push",
            )?;
            if let Some(before) = &parent {
                let commit = api(g, &format!("repos/{repo}/commits/{after}"))?;
                require(
                    crate::paper::policy::source_publication_commit(
                        publisher,
                        commit["author"]["id"].as_u64(),
                        commit["author"]["type"] == "Bot",
                        commit["commit"]["verification"]["verified"] == true,
                        commit["sha"] == after,
                        commit["parents"].as_array().is_some_and(|parents| {
                            parents.len() == 1 && parents[0]["sha"] == *before
                        }),
                    ),
                    "unverified commit or wrong publisher in frozen publication chain",
                )?;
                publication = publication.advance(g, repo, id, &commit, before)?;
                if after == source_revision {
                    return require(
                        match &publication {
                            Publication::Direct => true,
                            Publication::Register { digest } => digest == target_digest,
                            _ => false,
                        },
                        "source revision must be a manuscript",
                    );
                }
            }
            parent = Some(after.to_owned());
        }
        let cursor = next_activity_cursor(headers)
            .ok_or("missing publication activity through the frozen source")?;
        let next = format!("{activities}&after={cursor}");
        require(next != page, "repeated branch activity cursor")?;
        page = next;
    }
}

fn authenticate_paper_source(g: &mut impl Github, route: Route<'_>, plan: &Value) -> Result<()> {
    let target = &plan["shards"][0]["target"];
    let admission = &target["review"]["evidence"];
    // Original v1 evidence predating source packets remains recoverable. New
    // paper-plan refuses a fresh proof without the packets; this compatibility
    // path cannot create a new conforming plan at the updated checker.
    if admission.is_null() {
        return Ok(());
    }
    let repo = route.repo;
    let number = admission["owner_pull_request"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("missing owner source-admission PR")?;
    let pr = api(g, &format!("repos/{repo}/pulls/{number}"))?;
    let branch = plan["branch"].as_str().ok_or("missing paper branch")?;
    require(
        pr["merged"] == true
            && pr["number"] == number
            && pr["base"]["repo"]["full_name"] == repo
            && pr["base"]["ref"] == branch,
        "source admission is not an authenticated protected owner maintenance merge",
    )?;
    authenticate_review_merger(
        g,
        repo,
        &pr,
        branch,
        target["source"]["revision"].as_str().unwrap_or_default(),
        target["target_digest"].as_str().unwrap_or_default(),
    )?;
    let merge = pr["merge_commit_sha"]
        .as_str()
        .filter(|s| crate::sha(s))
        .ok_or("missing admission merge")?;
    let base = plan["identity"]["base"]
        .as_str()
        .ok_or("missing proof base")?;
    let comparison = api(g, &format!("repos/{repo}/compare/{merge}...{base}"))?;
    require(
        comparison["merge_base_commit"]["sha"] == merge,
        "source admission is outside the original proof base",
    )?;
    let head = pr["head"]["sha"]
        .as_str()
        .filter(|s| crate::sha(s))
        .ok_or("missing source-admission head")?;
    let id = plan["shards"][0]["id"].as_str().ok_or("missing target")?;
    let raw = |g: &mut dyn Github, path: &str| -> Result<Vec<u8>> {
        g.call(&[
            "api".into(),
            format!("repos/{repo}/contents/{path}?ref={head}"),
            "-H".into(),
            "Accept: application/vnd.github.raw+json".into(),
        ])?
        .ok_or_else(|| "missing admitted source artifact".into())
    };
    let registry: Value =
        serde_json::from_slice(&raw(g, crate::paper::REGISTRY)?).map_err(|e| e.to_string())?;
    let original = &registry["targets"][id];
    require(
        ["kind", "source", "target_digest", "review"]
            .iter()
            .all(|key| original[*key] == target[*key]),
        "owner admission covers another target or source-review scope",
    )?;
    let (proposal_path, audit_path) = crate::paper::source_review::paths(id);
    for (path, key) in [
        (&proposal_path, "proposal_sha256"),
        (&audit_path, "audit_sha256"),
    ] {
        require(
            admission[key] == hash(&raw(g, path)?),
            "source-admission artifacts differ",
        )?;
    }
    let mut files = Vec::new();
    for page in 1..=30 {
        let batch = api(
            g,
            &format!("repos/{repo}/pulls/{number}/files?per_page=100&page={page}"),
        )?;
        let batch = batch.as_array().ok_or("missing source-admission files")?;
        files.extend_from_slice(batch);
        if batch.len() < 100 {
            break;
        }
        require(page < 30, "source-admission file list exceeds bound")?;
    }
    require(
        [proposal_path, audit_path].iter().all(|path| {
            files.iter().any(|file| {
                file["filename"] == *path
                    && matches!(file["status"].as_str(), Some("added" | "modified"))
            })
        }),
        "owner maintenance must admit the original proposal and independent source audit",
    )
}

/// Read-only authentication using the existing GitHub port. Consumers must
/// preserve this packet and original bytes; no alias or copied registry is an
/// admission. No provider operation, queue or receipt authority is introduced.
pub fn authenticate_paper_location(
    g: &mut impl Github,
    repository: &str,
    revision: &str,
) -> Result<crate::paper::origin::PaperRepositoryLocation> {
    use crate::paper::origin::{
        PAPER_CONTINUITY_PATH, PaperRepositoryContinuity, PaperRepositoryLocation,
    };
    require(
        crate::paper::repository_name(repository) && crate::sha(revision),
        "invalid paper location query",
    )?;
    let raw = |g: &mut dyn Github, path: &str, reference: &str| -> Result<String> {
        let bytes = g
            .call(&[
                "api".into(),
                format!("repos/{repository}/contents/{path}?ref={reference}"),
                "-H".into(),
                "Accept: application/vnd.github.raw+json".into(),
            ])?
            .ok_or("missing original continuity Git blob")?;
        String::from_utf8(bytes).map_err(|_| "continuity Git blob must be UTF-8".into())
    };
    let installed = raw(g, PAPER_CONTINUITY_PATH, revision)?;
    let continuity: PaperRepositoryContinuity =
        serde_json::from_str(&installed).map_err(|e| e.to_string())?;
    continuity.validate()?;
    let provider_repository = api(g, &format!("repos/{repository}"))?;
    let owner_pr = api(
        g,
        &format!("repos/{repository}/pulls/{}", continuity.owner_pull_request),
    )?;
    let actor = owner_pr["merged_by"]["login"]
        .as_str()
        .filter(|s| crate::github_login(s))
        .ok_or("missing continuity owner merger")?;
    let owner_permission = api(
        g,
        &format!("repos/{repository}/collaborators/{actor}/permission"),
    )?;
    let head = owner_pr["head"]["sha"]
        .as_str()
        .filter(|s| crate::sha(s))
        .ok_or("missing continuity PR head")?;
    let merge = owner_pr["merge_commit_sha"]
        .as_str()
        .filter(|s| crate::sha(s))
        .ok_or("missing continuity merge")?;
    let location = PaperRepositoryLocation {
        head_continuity: raw(g, PAPER_CONTINUITY_PATH, head)?,
        merged_continuity: raw(g, PAPER_CONTINUITY_PATH, merge)?,
        anchor_registry: raw(g, crate::paper::REGISTRY, &continuity.anchor_revision)?,
        head_registry: raw(g, crate::paper::REGISTRY, head)?,
        changed_files: api(
            g,
            &format!(
                "repos/{repository}/pulls/{}/files?per_page=100&page=1",
                continuity.owner_pull_request
            ),
        )?,
        comparison: api(
            g,
            &format!("repos/{repository}/compare/{merge}...{revision}"),
        )?,
        continuity,
        repository: provider_repository,
        owner_pr,
        owner_permission,
        checked_revision: revision.into(),
    };
    location.validate(repository, revision)?;
    require(
        installed == location.merged_continuity,
        "current continuity differs from original admitted bytes",
    )?;
    Ok(location)
}

fn read_original_paper(
    g: &mut impl Github,
    route: Route<'_>,
    number: u64,
    pr: &Value,
    execution: &crate::paper::Execution,
    registration: Option<&recovery::Registration<'_>>,
) -> Result<Evidence> {
    let repo = route.repo;
    let run_id = execution.run_id;
    let attempt = execution.run_attempt;
    let run = api(
        g,
        &format!("repos/{repo}/actions/runs/{run_id}/attempts/{attempt}"),
    )?;
    let workflow = api(
        g,
        &format!("repos/{repo}/actions/workflows/paper-proof.yml"),
    )?;
    require(
        trusted_producer(route, &run, &workflow["id"])
            && run["id"] == run_id
            && run["run_attempt"] == attempt
            && run["workflow_id"] == execution.workflow_id
            && (registration.is_none() || workflow["path"] == crate::paper::PROOF_WORKFLOW),
        "original proof run is not a successful trusted execution",
    )?;
    let artifacts = api(
        g,
        &format!("repos/{repo}/actions/runs/{run_id}/artifacts?per_page=100"),
    )?;
    let name = format!("paper-proof-{number}-{attempt}");
    let rows = list(&artifacts, "artifacts")?;
    if registration.is_some() {
        require(
            artifacts["total_count"].as_u64() == Some(rows.len() as u64),
            "incomplete original artifact inventory",
        )?;
    }
    let mut matching = rows.iter().filter(|artifact| {
        artifact["name"] == name
            && (registration.is_some() || artifact["digest"] == execution.artifact_digest)
    });
    let original = matching
        .next()
        .ok_or("original proof artifact is unavailable; preserve the existing release identity")?;
    require(
        matching.next().is_none() && original["digest"] == execution.artifact_digest,
        "original proof artifact name or digest conflicts with its registered identity",
    )?;
    if let Some(registration) = registration {
        registration.check_artifact(g, &run, pr, original)?;
    }
    evidence(g, route, original, &run, number, pr)?.ok_or_else(|| {
        "original proof evidence is unavailable; preserve the existing release identity".into()
    })
}

#[cfg(test)]
mod review_publication_tests {
    use super::*;

    #[test]
    fn receipt_writer_only_exposes_a_bounded_http_status() {
        for (message, status) in [
            ("gh: private input (HTTP 422)\n", "HTTP 422"),
            ("gh: private input (HTTP 503)", "HTTP 503"),
            ("gh: private input (HTTP 4220)", "HTTP unknown"),
            ("gh: private input (HTTP 422) more", "HTTP unknown"),
            ("gh: private input", "HTTP unknown"),
        ] {
            let public = github_failure(message);
            assert!(public.contains(status), "{public}");
            assert!(!public.contains("private"));
        }
    }

    #[derive(Clone)]
    struct Provider {
        activities: Value,
        next_page: Option<Value>,
        source: Value,
        intermediate: Option<Value>,
    }

    impl Github for Provider {
        fn call(&mut self, args: &[String]) -> Result<Option<Vec<u8>>> {
            assert_eq!(args[0], "api");
            let path = args[1].as_str();
            if path.starts_with("repos/example/paper/activity?") {
                let (rows, link) = if path.ends_with("&after=cursor%3D") {
                    (self.next_page.as_ref().unwrap(), "")
                } else {
                    assert!(!path.contains("&after="));
                    let link = if self.next_page.is_some() {
                        "Link: <https://api.github.com/repositories/42/activity?ref=refs%2Fheads%2Fmain&direction=asc&per_page=30&after=cursor%3D>; rel=\"next\"\r\n"
                    } else {
                        ""
                    };
                    (&self.activities, link)
                };
                assert_eq!(args[2..], ["--include"]);
                return Ok(Some(
                    format!("HTTP/2.0 200 OK\r\n{link}\r\n{rows}").into_bytes(),
                ));
            }
            assert_eq!(args.len(), 2);
            assert!(path.starts_with("repos/example/paper/commits/"), "{path}");
            let sha = path.rsplit('/').next().unwrap();
            Ok([Some(&self.source), self.intermediate.as_ref()]
                .into_iter()
                .flatten()
                .find(|c| c["sha"] == sha)
                .map(|c| serde_json::to_vec(c).unwrap()))
        }
    }

    fn fixture() -> (Provider, Value) {
        let root = "b".repeat(40);
        let source = "a".repeat(40);
        let actor = json!({"id": 87, "login":"release-app[bot]","type":"Bot"});
        let topic = json!({"full_name":"example/paper","id":42});
        let pr =
            json!({"user":actor,"merged_by":actor,"head":{"repo":topic},"base":{"repo":topic}});
        let activities = json!([
            {"actor":actor,"ref":"refs/heads/main","activity_type":"branch_creation","before":"0".repeat(40),"after":root},
            {"actor":actor,"ref":"refs/heads/main","activity_type":"push","before":root,"after":source}
        ]);
        let commit = json!({"sha":source,"parents":[{"sha":root}],"author":actor,"commit":{"verification":{"verified":true}}});
        (
            Provider {
                activities,
                source: commit,
                next_page: None,
                intermediate: None,
            },
            pr,
        )
    }

    fn check(provider: &mut Provider, pr: &Value) -> Result<()> {
        authenticate_review_merger(provider, "example/paper", pr, "main", &"a".repeat(40), "")
    }

    #[derive(Clone)]
    struct Generated {
        repo: String,
        app: Value,
        rows: Vec<Value>,
        commits: Vec<Value>,
        inputs: Vec<Value>,
    }

    impl Github for Generated {
        fn call(&mut self, args: &[String]) -> Result<Option<Vec<u8>>> {
            assert_eq!(args[0], "api");
            let path = args[1]
                .strip_prefix(&format!("repos/{}/", self.repo))
                .unwrap();
            if path == "activity?ref=refs/heads/main&direction=asc&per_page=30" {
                assert_eq!(args[2..], ["--include"]);
                return Ok(Some(
                    format!("HTTP/2.0 200 OK\r\n\r\n{}", json!(self.rows)).into_bytes(),
                ));
            }
            let data = if let Some(rev) = path.strip_prefix("commits/") {
                self.commits.iter().find(|c| c["sha"] == rev)
            } else {
                let rev = path.strip_prefix("contents/problem.json?ref=").unwrap();
                assert_eq!(args[2..], ["-H", "Accept: application/vnd.github.raw+json"]);
                self.inputs.iter().find(|i| i["base"] == self.commits.iter()
                    .find(|c| c["sha"] == rev).unwrap()["parents"][0]["sha"])
            };
            Ok(data.map(|v| serde_json::to_vec(v).unwrap()))
        }
    }

    impl Generated {
        fn new(owner: &str, id: u64) -> Self {
            let app = json!({"id":id,"type":"Bot","login":format!("{owner}[bot]")});
            let first = json!({"activity_type":"branch_creation","ref":"refs/heads/main","before":"0".repeat(40),"after":"a".repeat(40),"actor":app});
            Self {
                repo: format!("{owner}/L4H-20261213-064013-4C39-Somos"),
                app,
                rows: vec![first],
                commits: vec![],
                inputs: vec![],
            }
        }
        fn push(&mut self, app: bool, message: &str, files: &[(&str, &str)]) {
            let actor = if app {
                self.app.clone()
            } else {
                json!({"id":41898282,"type":"Bot","login":"github-actions[bot]"})
            };
            let before = &self.rows.last().unwrap()["after"];
            let after = format!("{:040x}", self.rows.len());
            let files = files
                .iter()
                .map(|(path, status)| json!({"filename":path,"status":status}))
                .collect::<Vec<_>>();
            self.commits.push(json!({"sha":after,"author":actor,"parents":[{"sha":before}],"commit":{"message":message,"verification":{"verified":true}},"files":files}));
            self.rows.push(json!({"actor":actor,"ref":"refs/heads/main","activity_type":"push","before":before,"after":after}));
        }
        fn generate(&mut self, correction: bool) {
            let previous = self.rows.last().unwrap()["after"].clone();
            if correction {
                self.push(
                    false,
                    "Register Lean4Human manuscript",
                    &[("lean/targets.json", "modified")],
                );
            }
            self.inputs.push(json!({"schema":"lean4human.problem.v1","repository":self.repo,
                "base":self.rows.last().unwrap()["after"],"templateTree":"c".repeat(40),
                "lean":"import Mathlib","registration":{},"manuscript":if correction {json!({"previousRevision":previous})} else {Value::Null}}));
            self.push(
                true,
                "Publish Lean4Human problem.json",
                &[(
                    "problem.json",
                    if correction { "modified" } else { "added" },
                )],
            );
            let mut files = vec![("README.md", "modified")];
            if !correction {
                files.extend([
                    ("lean/targets.json", "modified"),
                    (".chrono-harness/template-answers.yml", "modified"),
                    (
                        "lean/engineering/.chrono-harness/template-answers.yml",
                        "modified",
                    ),
                    ("lean/preparation/portal-publication/README.md", "added"),
                    ("lean/preparation/portal-publication/Target.lean", "added"),
                    ("lean/targets/proposition/Target.lean", "added"),
                ]);
            }
            self.push(false, "Generate Lean4Human manuscript", &files);
        }
        fn verify(&self) -> Result<()> {
            let topic = json!({"full_name":self.repo,"id":42});
            let pr = json!({"user":self.app,"merged_by":self.app,"head":{"repo":topic},"base":{"repo":topic}});
            authenticate_review_merger(
                &mut self.clone(),
                &self.repo,
                &pr,
                "main",
                self.rows.last().unwrap()["after"].as_str().unwrap(),
                &hash(b"import Mathlib"),
            )
        }
    }

    #[test]
    fn verifies_signed_generated_manuscripts_and_corrections() {
        for (owner, id) in [("lean4human", 363727369), ("lean4human-staging", 366727284)] {
            let mut p = Generated::new(owner, id);
            p.generate(false);
            p.verify().unwrap();
            let mut tampered = p.clone();
            tampered.inputs[0]["lean"] = json!("changed");
            assert!(tampered.verify().is_err());
            p.generate(true);
            p.verify().unwrap();
            p.inputs[1]["manuscript"]["previousRevision"] = json!("b".repeat(40));
            assert!(p.verify().is_err());
        }
    }

    #[test]
    fn rejects_unbound_generated_publications() {
        for (owner, id) in [("lean4human-staging", 363727369), ("example", 363727369)] {
            let mut wrong = Generated::new(owner, id);
            wrong.generate(false);
            assert!(wrong.verify().is_err());
        }
        let mut p = Generated::new("lean4human", 363727369);
        p.generate(false);
        for (index, path, value) in [
            (0, "/commit/verification/verified", json!(false)),
            (0, "/files/0/filename", json!("other")),
            (1, "/author/id", json!(1)),
            (1, "/files/0/filename", json!(".github/workflows/other.yml")),
            (1, "/commit/verification/verified", json!(false)),
            (1, "/parents/0/sha", json!("b".repeat(40))),
        ] {
            let mut bad = p.clone();
            *bad.commits[index].pointer_mut(path).unwrap() = value;
            assert!(bad.verify().is_err(), "{path}");
        }
        p.rows[2]["actor"]["id"] = json!(1);
        assert!(p.verify().is_err());
    }

    #[test]
    fn authenticates_a_corrected_frozen_source_across_activity_pages() {
        let (mut provider, pr) = fixture();
        let middle = "c".repeat(40);
        let mut original = provider.source.clone();
        original["sha"] = json!(middle);
        provider.intermediate = Some(original);
        provider.source["parents"][0]["sha"] = json!(middle);
        let mut correction = provider.activities[1].clone();
        correction["before"] = json!(middle);
        provider.activities[1]["after"] = json!(middle);
        provider.next_page = Some(json!([correction, {"activity_type":"pr_merge"}]));
        check(&mut provider, &pr).unwrap();

        for (field, value) in [
            ("/author/id", json!(86)),
            ("/parents", json!([])),
            ("/commit/verification/verified", json!(false)),
        ] {
            let mut invalid = provider.clone();
            *invalid
                .intermediate
                .as_mut()
                .unwrap()
                .pointer_mut(field)
                .unwrap() = value;
            assert!(check(&mut invalid, &pr).is_err(), "{field}");
        }
        for (field, value) in [
            ("/0/actor/id", json!(86)),
            ("/0/ref", json!("refs/heads/other")),
            ("/0/before", json!("b".repeat(40))),
            ("/0/activity_type", json!("force_push")),
        ] {
            let mut invalid = provider.clone();
            *invalid
                .next_page
                .as_mut()
                .unwrap()
                .pointer_mut(field)
                .unwrap() = value;
            assert!(check(&mut invalid, &pr).is_err(), "{field}");
        }
        provider.next_page = None;
        assert!(check(&mut provider, &pr).is_err());
    }

    #[test]
    fn review_app_must_own_the_topic_and_its_original_frozen_push() {
        let (mut provider, pr) = fixture();
        check(&mut provider, &pr).unwrap();
        for (path, value) in [
            ("/user/id", json!(89)),
            ("/head/repo/id", json!(7)),
            ("/head/repo/full_name", json!("fork/paper")),
            ("/merged_by/type", json!("Organization")),
        ] {
            let (mut provider, mut changed) = fixture();
            *changed.pointer_mut(path).unwrap() = value;
            assert!(check(&mut provider, &changed).is_err(), "{path}");
        }
        for (path, value) in [
            ("/0/actor/id", json!(96)),
            ("/1/actor/id", json!(96)),
            ("/1/ref", json!("refs/heads/another")),
            ("/1/activity_type", json!("pr_merge")),
            ("/1/before", json!("c".repeat(40))),
            ("/1/after", json!("c".repeat(40))),
        ] {
            let (mut provider, pr) = fixture();
            *provider.activities.pointer_mut(path).unwrap() = value;
            assert!(check(&mut provider, &pr).is_err(), "{path}");
        }
        for (path, value) in [
            ("/author/id", json!(89)),
            ("/parents/0/sha", json!("c".repeat(40))),
            ("/commit/verification/verified", json!(false)),
        ] {
            let (mut provider, pr) = fixture();
            *provider.source.pointer_mut(path).unwrap() = value;
            assert!(check(&mut provider, &pr).is_err(), "{path}");
        }
    }
}
