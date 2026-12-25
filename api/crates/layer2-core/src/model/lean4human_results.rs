//! Pure replay of Catalog 66666323's native receiver-public-report wire contract.
//! Public response reports remain distinct from kernel receipts/admission/credit.
use super::{PreprintSourceBinding, archive_sha256};
use crate::{CoreError, CoreResult};
use base64::Engine;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
const SCHEMA: &str = "mathesis.lean4human-results-index.v1";
const SNAPSHOT: &str = "mathesis.lean4human-result-observation.v1";
const DESTINATION: &str = "https://lean4human.org";
const MAX_PAGES: usize = 100;
const MAX_TOTAL: usize = 16 * 1024 * 1024;
pub const LEAN4HUMAN_RESULTS_MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_INDEX: usize = LEAN4HUMAN_RESULTS_MAX_BYTES;
const MAX_REQUEST: usize = 256 * 1024;
const MAX_RESPONSE: usize = 2 * 1024 * 1024;
#[derive(Debug, thiserror::Error)]
enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Json(#[from] serde_json::Error),
}
type Result<T> = std::result::Result<T, Error>;
fn ensure(ok: bool, message: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Error::Invalid(message.into()))
    }
}
fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn object(v: &Value) -> Result<&serde_json::Map<String, Value>> {
    v.as_object()
        .ok_or_else(|| Error::Invalid("expected object".into()))
}
fn sha(b: &[u8]) -> String {
    archive_sha256(b)
}
fn sorted(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let m: BTreeMap<_, _> = m.iter().map(|(k, v)| (k.clone(), sorted(v))).collect();
            serde_json::to_value(m).expect("JSON")
        }
        Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
        _ => v.clone(),
    }
}
fn hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn hash(v: &Value) -> Result<&str> {
    ensure(hex(s(v), 64), "invalid SHA256")?;
    Ok(s(v))
}
fn full_sha(s: &str) -> Result<()> {
    ensure(hex(s, 40), "invalid Git revision")
}
fn uuid(key: &str) -> String {
    let mut h = key.as_bytes()[..32].to_vec();
    h[12] = b'8';
    h[16] = b'8';
    let h = String::from_utf8(h).expect("hex");
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}
// The finite native grammar, kept here without a second general regex engine.
fn matches(pattern: &str, v: &str) -> bool {
    match pattern {
        r"^(?:[a-f0-9]{40}|[a-f0-9]{64})$" => hex(v, 40) || hex(v, 64),
        r"^[a-f0-9]{24}$" => hex(v, 24),
        r"^[A-Za-z0-9_-]{1,100}$" => {
            !v.is_empty()
                && v.len() <= 100
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        }
        r"^[A-Za-z0-9][A-Za-z0-9-]{0,99}$" => {
            !v.is_empty()
                && v.len() <= 100
                && v.as_bytes()[0].is_ascii_alphanumeric()
                && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        }
        r"^L4H-[0-9]{8}-[0-9]{6}-(?:[0-9A-F]{2}){2,8}-[A-Za-z0-9]+(?:-[A-Za-z0-9]+)*$" => {
            let p: Vec<_> = v.split('-').collect();
            p.len() >= 5
                && p[0] == "L4H"
                && p[1].len() == 8
                && p[1].bytes().all(|b| b.is_ascii_digit())
                && p[2].len() == 6
                && p[2].bytes().all(|b| b.is_ascii_digit())
                && (4..=16).contains(&p[3].len())
                && p[3].len() % 2 == 0
                && p[3]
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
                && p[4..]
                    .iter()
                    .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric()))
        }
        _ => false,
    }
}
pub(crate) fn lean4human_problem_id_shape(id: &str) -> bool {
    matches(
        r"^L4H-[0-9]{8}-[0-9]{6}-(?:[0-9A-F]{2}){2,8}-[A-Za-z0-9]+(?:-[A-Za-z0-9]+)*$",
        id,
    )
}

trait Fetch {
    fn fetch(&self, url: &str, cap: usize) -> Result<Vec<u8>>;
}
fn validate_preprint_origin(row: &Value) -> Result<()> {
    let source = &row["source"];
    if source["kind"] != "preprint" {
        return ensure(
            source.get("preprint").is_none(),
            "preprint binding on another source kind",
        );
    }
    let binding: PreprintSourceBinding = serde_json::from_value(source["preprint"].clone())?;
    binding
        .validate()
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let p = &binding.preparation;
    let prefix = format!("preprints/v{}/manuscript/", p.release.version);
    let relative = s(&source["path"])
        .strip_prefix(&prefix)
        .ok_or_else(|| Error::Invalid("preprint member/version differs".into()))?;
    let f = if relative == "source.md" {
        Some(&p.manuscript)
    } else {
        p.media
            .iter()
            .find(|m| relative == format!("media/{}-{}", m.resource, m.version))
            .map(|m| &m.file)
    }
    .ok_or_else(|| Error::Invalid("unselected preprint member".into()))?;
    let url = source["path"]
        .as_str()
        .unwrap_or_default()
        .split('/')
        .map(|p| {
            url::form_urlencoded::byte_serialize(p.as_bytes())
                .collect::<String>()
                .replace('+', "%20")
        })
        .collect::<Vec<_>>()
        .join("/");
    ensure(
        row["work"] == p.release.id
            && source["reading"].is_null()
            && row["version"] == p.release.version
            && row["archive_sha256"] == p.source.sha256
            && source["authors"] == binding.release["authors"]
            && source["sha256"] == f.sha256
            && source["bytes"] == f.bytes
            && row["repository"]["origin"] == format!("mathesis-papers/paper-{}", p.release.paper)
            && row["repository"]["id"].as_u64().is_some_and(|id| id > 0)
            && row["identity"]
                == format!(
                    "{}/{}",
                    s(&row["repository"]["origin"]),
                    s(&row["target"]["id"])
                )
            && s(&row["repository"]["current"]).starts_with("mathesis-papers/")
            && source["url"]
                == format!(
                    "https://github.com/{}/blob/{}/{url}",
                    s(&row["repository"]["current"]),
                    s(&source["revision"])
                ),
        "preprint original source binding differs",
    )?;
    full_sha(s(&source["revision"]))
}
/// Validate exact native bytes without network/model/kernel execution. Core separately admits delivery identity.
/// The receiver may revise editorial metadata of a publication (title, source
/// note, value, further tags, translated titles and notes). The mathematical
/// target may not change: statement, assumptions, Lean input and registration,
/// and every translated statement or assumptions the original request carried.
/// This is the producer's own comparison (Catalog `same_publication_target`).
fn same_publication_target(original: &Value, received: &Value) -> bool {
    [
        "statement",
        "assumptions",
        "leanInputKind",
        "leanStatement",
        "targetRegistration",
    ]
    .into_iter()
    .all(|field| original[field] == received[field])
        && original["translations"].as_object().is_none_or(|locales| {
            locales.iter().all(|(locale, text)| {
                ["statement", "assumptions"].into_iter().all(|field| {
                    text.get(field)
                        .is_none_or(|value| *value == received["translations"][locale][field])
                })
            })
        })
}

/// Exactly the original source-form tag remains among the receiver's form tags.
fn same_publication_form(original: &Value, received: &Value) -> bool {
    original.get("tags").is_none()
        || received["tags"].as_array().is_some_and(|tags| {
            tags.iter()
                .filter(|tag| {
                    tag["category"] == "form"
                        && matches!(
                            s(&tag["key"]),
                            "proved-in-source"
                                | "open-question"
                                | "conjecture"
                                | "definition"
                                | "other"
                        )
                })
                .map(|tag| &tag["key"])
                .eq(std::iter::once(&original["tags"][0]["key"]))
        })
}

pub fn parse_lean4human_results_index(bytes: &[u8]) -> CoreResult<Vec<Value>> {
    if bytes.len() > MAX_INDEX {
        return Err(CoreError::invalid("result index exceeds bound"));
    }
    let v: Value = serde_json::from_slice(bytes).map_err(|e| CoreError::invalid(e.to_string()))?;
    validate_projection(&v).map_err(|e| CoreError::invalid(e.to_string()))?;
    Ok(v["entries"].as_array().expect("validated entries").clone())
}
fn native_sha(value: &str) -> Result<()> {
    ensure(
        matches(r"^(?:[a-f0-9]{40}|[a-f0-9]{64})$", value),
        "invalid receiver Git SHA",
    )
}

fn decimal(value: &Value) -> bool {
    value.as_str().is_some_and(|s| {
        !s.is_empty()
            && s.len() <= 20
            && !s.starts_with('0')
            && s.bytes().all(|c| c.is_ascii_digit())
    })
}

struct Reads<'a> {
    fetch: &'a dyn Fetch,
    responses: Vec<Value>,
    total: usize,
}
impl Reads<'_> {
    fn get(&mut self, url: &str) -> Result<Vec<u8>> {
        let bytes = self.fetch.fetch(url, MAX_RESPONSE)?;
        self.total += bytes.len();
        ensure(
            self.total <= MAX_TOTAL,
            "result readback exceeds total bound",
        )?;
        self.responses.push(json!({"url":url,"sha256":sha(&bytes),"bytes":bytes.len(),"base64":base64::engine::general_purpose::STANDARD.encode(&bytes)}));
        Ok(bytes)
    }
    fn json(&mut self, url: &str) -> Result<Value> {
        Ok(serde_json::from_slice(&self.get(url)?)?)
    }
}

fn proof(proof: &Value, repository: &str) -> Result<()> {
    let sha = s(&proof["proofSha"]);
    native_sha(sha)?;
    ensure(
        ["proved", "disproved"].contains(&s(&proof["verdict"]))
            && proof["proofUrl"] == format!("{repository}/commit/{sha}"),
        "invalid receiver proof citation",
    )?;
    if !proof["runId"].is_null() {
        ensure(decimal(&proof["runId"]), "invalid receiver run ID")?;
    }
    if !proof["runAttempt"].is_null() {
        ensure(
            decimal(&proof["runId"]) && proof["runAttempt"].as_u64().is_some_and(|v| v > 0),
            "invalid receiver run attempt",
        )?;
    }
    if !proof["runUrl"].is_null() && !proof["runId"].is_null() && !proof["runAttempt"].is_null() {
        ensure(
            decimal(&proof["runId"])
                && proof["runAttempt"].as_u64().is_some_and(|v| v > 0)
                && proof["runUrl"]
                    == format!(
                        "{repository}/actions/runs/{}/attempts/{}",
                        s(&proof["runId"]),
                        proof["runAttempt"]
                    ),
            "wrong receiver run citation",
        )?;
    } else if !proof["runUrl"].is_null() {
        let suffix = s(&proof["runUrl"])
            .strip_prefix(&format!("{repository}/actions/runs/"))
            .unwrap_or_default();
        let parts: Vec<_> = suffix.split("/attempts/").collect();
        ensure(
            (1..=2).contains(&parts.len()) && parts.iter().all(|p| decimal(&json!(p))),
            "wrong legacy receiver run citation",
        )?;
    }
    if !proof["pullRequestNumber"].is_null() {
        ensure(
            decimal(&proof["pullRequestNumber"])
                && proof["pullRequestUrl"]
                    == format!("{repository}/pull/{}", s(&proof["pullRequestNumber"])),
            "wrong receiver PR citation",
        )?;
    } else {
        ensure(proof["pullRequestUrl"].is_null(), "unbound receiver PR URL")?;
    }
    if !proof["author"].is_null() {
        ensure(
            decimal(&proof["author"]["githubId"])
                && matches(
                    r"^[A-Za-z0-9][A-Za-z0-9-]{0,99}$",
                    s(&proof["author"]["login"]),
                ),
            "invalid receiver author",
        )?;
    }
    Ok(())
}
fn observe_result(
    record: &Value,
    package: &Value,
    request: &Value,
    receipt: &Value,
    previous: Option<&Value>,
    ready: Option<&Value>,
    reads: &mut Reads<'_>,
) -> Result<Value> {
    let id = s(&record["remote"]["problemId"]);
    ensure(
        lean4human_problem_id_shape(id),
        "invalid saved receiver problem",
    )?;
    let repository = format!("https://github.com/lean4human/{id}");
    let api = format!("{DESTINATION}/api/v1/problems/{id}");
    let problem = reads.json(&api)?;
    let target = &problem["target"];
    let baseline = s(&target["baselineSha"]);
    native_sha(baseline)?;
    let target_id = s(&target["id"]);
    ensure(
        matches(r"^[A-Za-z0-9_-]{1,100}$", target_id)
            && problem["problemId"] == id
            && decimal(&problem["repository"]["id"])
            && problem["repository"]["id"] == receipt["repository"]["id"]
            && problem["repository"]["url"] == repository
            && target["digest"] == record["targetSha256"]
            && problem["leanStatement"] == request["leanStatement"]
            && target["sourcePath"] == format!("lean/targets/{target_id}/Target.lean")
            && target["proofPath"] == format!("lean/proofs/{target_id}/Solution.lean"),
        "public receiver target identity differs",
    )?;
    let binding = json!({"problem_id":id,"repository_id":problem["repository"]["id"],"repository_url":repository,
        "target_id":target_id,"target_sha256":target["digest"],"baseline_sha":baseline,
        "source_path":target["sourcePath"],"proof_path":target["proofPath"],"environment":record["environment"]});
    if let Some(previous) = previous {
        ensure(
            previous["receiver"] == binding,
            "receiver changed original target/baseline binding",
        )?;
    }
    if let Some(ready) = ready {
        ensure(
            ready["schema"] == "mathesis.lean4human-ready-readback.v1"
                && ready["identity"] == record["identity"]
                && ready["problemId"] == id
                && ready["repositoryId"] == problem["repository"]["id"]
                && ready["baselineSha"] == baseline
                && ready["target_sha256"] == target["digest"]
                && ready["environment"] == record["environment"]
                && ready["target_url"]
                    == format!("{repository}/blob/{baseline}/{}", s(&target["sourcePath"])),
            "original ready readback differs",
        )?;
    }
    let prefix = format!("https://raw.githubusercontent.com/lean4human/{id}/{baseline}");
    let registry = reads.json(&format!("{prefix}/lean/targets.json"))?;
    ensure(
        registry["environment"] == record["environment"]
            && registry["targets"][target_id]["target_digest"] == target["digest"]
            && registry["targets"][target_id]["state"] == "ready",
        "receiver environment or admitted target differs",
    )?;
    ensure(
        reads.get(&format!("{prefix}/{}", s(&target["sourcePath"])))?
            == s(&package["target"]["lean"]).as_bytes(),
        "original receiver Target.lean changed",
    )?;
    let mut proofs = BTreeMap::new();
    let mut after = String::new();
    let mut cursors = BTreeSet::new();
    let mut status = String::new();
    let mut complete = false;
    for _ in 0..MAX_PAGES {
        let url = if after.is_empty() {
            format!("{api}/proofs")
        } else {
            format!("{api}/proofs?after={after}")
        };
        let page = reads.json(&url)?;
        let reported = s(&page["status"]);
        ensure(
            ["unproved", "proved", "disproved"].contains(&reported)
                && (status.is_empty() || status == reported),
            "receiver status changed while paging",
        )?;
        status = reported.into();
        let rows = page["proofs"]
            .as_array()
            .filter(|p| p.len() <= 50)
            .ok_or_else(|| Error::Invalid("invalid native proof page".into()))?;
        for row in rows {
            proof(row, &repository)?;
            let sha = s(&row["proofSha"]);
            ensure(
                sha > after.as_str() && proofs.insert(sha.to_owned(), row.clone()).is_none(),
                "duplicate or unordered native proof history",
            )?;
            after = sha.into();
        }
        if page["nextCursor"].is_null() {
            complete = true;
            break;
        }
        let next = s(&page["nextCursor"]);
        native_sha(next)?;
        ensure(
            !rows.is_empty() && next == after && cursors.insert(next.to_owned()),
            "nonadvancing native proof cursor",
        )?;
    }
    ensure(
        complete,
        "native proof history exceeds page bound; observation incomplete",
    )?;
    ensure(
        (status == "unproved" && proofs.is_empty())
            || (status != "unproved" && proofs.values().any(|p| p["verdict"] == status)),
        "inconsistent receiver status/history",
    )?;
    // A concurrent proof/target update during paging never becomes a complete
    // observation. Keep its raw responses and retry the original binding.
    let final_problem = reads.json(&api)?;
    ensure(
        final_problem["target"] == problem["target"]
            && final_problem["repository"] == problem["repository"]
            && final_problem["status"] == status
            && problem["status"] == status,
        "receiver changed during readback",
    )?;
    Ok(
        json!({"receiver":binding,"reported_status":status,"proofs":proofs.into_values().collect::<Vec<_>>()}),
    )
}

fn exact(value: &Value, names: &[&str]) -> Result<()> {
    let keys = object(value)?;
    ensure(
        keys.len() == names.len() && names.iter().all(|n| keys.contains_key(*n)),
        "unexpected result projection fields",
    )
}
fn decoded(value: &Value) -> Result<Vec<u8>> {
    let text = value
        .as_str()
        .filter(|s| s.len() <= MAX_TOTAL * 2)
        .ok_or_else(|| Error::Invalid("invalid result evidence encoding".into()))?;
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .map_err(|_| Error::Invalid("invalid result evidence base64".into()))
}
/// Consumer-side deterministic validation, using only the projected original
/// request, publication response and exact public GET bytes. Core must also join
/// `origin` to its OWN exact source/release; this grants no proof/credit authority.
fn validate_projection(document: &Value) -> Result<()> {
    ensure(
        serde_json::to_vec(document)?.len() <= MAX_INDEX,
        "result index exceeds byte bound",
    )?;
    exact(
        document,
        &["schema", "destination", "entries", "remote_mutations"],
    )?;
    ensure(
        document["schema"] == SCHEMA
            && document["destination"] == DESTINATION
            && document["remote_mutations"] == 0,
        "unexpected result projection schema",
    )?;
    let rows = document["entries"]
        .as_array()
        .filter(|r| r.len() <= 10000)
        .ok_or_else(|| Error::Invalid("result index exceeds bound".into()))?;
    let mut seen = BTreeSet::new();
    for row in rows {
        exact(
            row,
            &[
                "observation_sha256",
                "observation",
                "last_read_state",
                "last_checked_at",
            ],
        )?;
        let observed = &row["observation"];
        exact(
            observed,
            &[
                "schema",
                "origin",
                "receiver",
                "reported_status",
                "proofs",
                "evidence",
                "evidence_kind",
                "kernel_receipt",
                "mathesis_proof_admission",
                "mathesis_credit",
            ],
        )?;
        ensure(
            observed["schema"] == SNAPSHOT
                && sha(&serde_json::to_vec(&sorted(observed))?) == row["observation_sha256"]
                && observed["evidence_kind"] == "receiver_public_report"
                && observed["kernel_receipt"].is_null()
                && observed["mathesis_proof_admission"] == false
                && observed["mathesis_credit"] == false
                && ["complete", "unavailable_or_mismatched"].contains(&s(&row["last_read_state"]))
                && row["last_checked_at"].as_i64().is_some(),
            "invalid result observation envelope",
        )?;
        let origin = &observed["origin"];
        validate_preprint_origin(origin)?;
        exact(
            origin,
            &[
                "identity",
                "work",
                "version",
                "archive_sha256",
                "source",
                "repository",
                "target",
                "package_sha256",
                "request_sha256",
                "request_base64",
                "entry_fingerprint",
                "catalog_revision",
                "subject",
                "idempotency_key",
                "publication_id",
                "publication_receipt",
            ],
        )?;
        ensure(
            seen.insert(s(&origin["identity"]).to_owned())
                && !s(&origin["identity"]).is_empty()
                && !s(&origin["subject"]).is_empty()
                && origin["version"].as_u64().is_some_and(|v| v > 0)
                && !s(&origin["work"]).is_empty(),
            "duplicate or missing original result source",
        )?;
        for field in [
            "archive_sha256",
            "package_sha256",
            "request_sha256",
            "entry_fingerprint",
        ] {
            hash(&origin[field])?;
        }
        if !origin["catalog_revision"].is_null() {
            full_sha(s(&origin["catalog_revision"]))?;
        }
        ensure(
            origin["idempotency_key"] == uuid(&sha(s(&origin["identity"]).as_bytes())),
            "result publisher key differs",
        )?;
        let request_bytes = decoded(&origin["request_base64"])?;
        ensure(
            request_bytes.len() <= MAX_REQUEST && sha(&request_bytes) == origin["request_sha256"],
            "result original request digest differs",
        )?;
        let request: Value = serde_json::from_slice(&request_bytes)?;
        let receipt = &origin["publication_receipt"];
        exact(receipt, &["sha256", "base64"])?;
        let receipt_bytes = decoded(&receipt["base64"])?;
        ensure(
            receipt_bytes.len() <= MAX_RESPONSE && sha(&receipt_bytes) == receipt["sha256"],
            "result original response digest differs",
        )?;
        let receipt: Value = serde_json::from_slice(&receipt_bytes)?;
        ensure(
            receipt["publishedBy"] == origin["subject"]
                && receipt["id"] == origin["publication_id"]
                && receipt["stage"] == "ready"
                && matches(r"^[a-f0-9]{24}$", s(&receipt["id"]))
                && request.is_object()
                && same_publication_target(&request, &receipt["content"])
                && same_publication_form(&request, &receipt["content"])
                && request["leanStatement"] == origin["target"]["lean"]
                && sha(s(&origin["target"]["lean"]).as_bytes()) == origin["target"]["sha256"]
                && request["targetRegistration"]["authors"] == origin["source"]["authors"],
            "result original request/source/receiver differs",
        )?;
        struct Tape<'a> {
            rows: &'a [Value],
            next: std::cell::Cell<usize>,
        }
        impl Fetch for Tape<'_> {
            fn fetch(&self, url: &str, cap: usize) -> Result<Vec<u8>> {
                let n = self.next.get();
                let row = self
                    .rows
                    .get(n)
                    .ok_or_else(|| Error::Invalid("result evidence exhausted".into()))?;
                exact(row, &["url", "sha256", "bytes", "base64"])?;
                let bytes = decoded(&row["base64"])?;
                ensure(
                    row["url"] == url
                        && bytes.len() <= cap
                        && row["bytes"] == bytes.len()
                        && row["sha256"] == sha(&bytes),
                    "result exact response evidence differs",
                )?;
                self.next.set(n + 1);
                Ok(bytes)
            }
        }
        let rows = observed["evidence"]
            .as_array()
            .ok_or_else(|| Error::Invalid("result response evidence missing".into()))?;
        let tape = Tape {
            rows,
            next: std::cell::Cell::new(0),
        };
        let mut reads = Reads {
            fetch: &tape,
            responses: vec![],
            total: 0,
        };
        let record = json!({"remote":{"problemId":receipt["problemId"]},"targetSha256":origin["target"]["sha256"],"environment":origin["target"]["environment"]});
        let checked = observe_result(
            &record,
            &json!({"target":origin["target"]}),
            &request,
            &receipt,
            None,
            None,
            &mut reads,
        )?;
        ensure(
            tape.next.get() == rows.len()
                && ["receiver", "reported_status", "proofs"]
                    .iter()
                    .all(|k| checked[*k] == observed[*k]),
            "result projection differs from receiver responses",
        )?;
    }
    Ok(())
}

/// The immutable first binding of one original delivery identity, not a proof.
/// The configured producer's first validated report for an exactly matching retained
/// preparation creates it; the staff route accepts the same three fields.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lean4HumanDeliveryBinding {
    pub producer: String,
    pub origin: Value,
    pub receiver: Value,
}
/// Provenance of a binding created without staff admission: the exact validated
/// report that carried it and the server time of that reconciliation.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Lean4HumanAutomaticBinding {
    pub observation_sha256: String,
    pub bound_at: chrono::DateTime<chrono::Utc>,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Lean4HumanReadState {
    pub observation_sha256: String,
    pub last_read_state: String,
    pub last_checked_at: i64,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Lean4HumanResults {
    pub revision: u64,
    pub prepared: BTreeMap<String, super::PreparedPaperTarget>,
    pub deliveries: BTreeMap<String, Lean4HumanDeliveryBinding>,
    pub observations: BTreeMap<String, Value>,
    /// Deduplicated projection; exact original rows remain in immutable observations.
    #[serde(default)]
    pub proof_reports: BTreeMap<String, Value>,
    pub latest: BTreeMap<String, Lean4HumanReadState>,
    pub quarantine: BTreeMap<String, Value>,
    /// Identities in `deliveries` whose binding the configured producer created.
    /// A binding without an entry here was admitted by staff. Histories saved
    /// before this field existed load with an empty map.
    #[serde(default)]
    pub automatic_deliveries: BTreeMap<String, Lean4HumanAutomaticBinding>,
}

impl Lean4HumanResults {
    pub fn validate_successor(&self, next: &Self) -> CoreResult<()> {
        if next.revision != self.revision + 1
            || !self
                .prepared
                .iter()
                .all(|(k, v)| next.prepared.get(k) == Some(v))
            || !self
                .deliveries
                .iter()
                .all(|(k, v)| next.deliveries.get(k) == Some(v))
            || !self
                .observations
                .iter()
                .all(|(k, v)| next.observations.get(k) == Some(v))
            || !self
                .quarantine
                .iter()
                .all(|(k, v)| next.quarantine.get(k) == Some(v))
            || !self.latest.iter().all(|(k, v)| {
                next.latest
                    .get(k)
                    .is_some_and(|n| n.last_checked_at >= v.last_checked_at)
            })
            // The automatic marker is written once, together with the binding it
            // describes. It is never added to, or removed from, a saved binding.
            || !next.automatic_deliveries.iter().all(|(k, v)| {
                match self.automatic_deliveries.get(k) {
                    Some(old) => old == v,
                    None => !self.deliveries.contains_key(k) && next.deliveries.contains_key(k),
                }
            })
            || !self
                .automatic_deliveries
                .keys()
                .all(|k| next.automatic_deliveries.contains_key(k))
        {
            return Err(CoreError::conflict(
                "original external result history is append-only",
            ));
        }
        if serde_json::to_vec(next)
            .map_err(|_| CoreError::invalid("invalid external result history"))?
            .len()
            > 128 * 1024 * 1024
        {
            return Err(CoreError::invalid(
                "external result history exceeds 128 MiB",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture_bytes() -> Vec<u8> {
        base64::engine::general_purpose::STANDARD
            .decode(
                include_str!("../../../../fixtures/lean4human-results-index.json.base64").trim(),
            )
            .unwrap()
    }
    fn fixture() -> Value {
        serde_json::from_slice(&fixture_bytes()).unwrap()
    }
    fn check(v: &Value) -> CoreResult<Vec<Value>> {
        parse_lean4human_results_index(&serde_json::to_vec(v).unwrap())
    }
    /// Rewrites the saved publication receipt and rehashes the observation.
    fn with_receipt_content(edit: impl FnOnce(&mut Value)) -> Value {
        use base64::Engine as _;
        let engine = base64::engine::general_purpose::STANDARD;
        let mut v = fixture();
        let o = &mut v["entries"][0]["observation"];
        let mut receipt: Value = serde_json::from_slice(
            &engine
                .decode(s(&o["origin"]["publication_receipt"]["base64"]))
                .unwrap(),
        )
        .unwrap();
        edit(&mut receipt["content"]);
        let bytes = serde_json::to_vec(&receipt).unwrap();
        o["origin"]["publication_receipt"] =
            json!({"sha256":sha(&bytes),"base64":engine.encode(&bytes)});
        v["entries"][0]["observation_sha256"] = json!(super::super::canonical_research_digest(
            &v["entries"][0]["observation"]
        ));
        v
    }
    #[test]
    fn receiver_editorial_metadata_may_differ_while_the_mathematical_target_may_not() {
        // The receiver revises display metadata after publication.
        let edited = with_receipt_content(|content| {
            content["title"] = json!("A clearer display title");
            content["source"] = json!("A written proof is in the cited paper.");
            content["translations"]["en"] = json!({"title":"A clearer display title","source":"A written proof is in the cited paper."});
            content["translations"]["zh"]["title"] = json!("更清楚的展示题名");
            content["translations"]["zh"]["source"] = json!("书面证明见所引论文。");
        });
        assert_eq!(check(&edited).unwrap().len(), 1);
        for field in ["statement", "leanStatement", "targetRegistration"] {
            let changed = with_receipt_content(|content| content[field] = json!("changed"));
            assert!(check(&changed).is_err(), "{field}");
        }
        let request = json!({"statement":"S","assumptions":"A","leanInputKind":"k","leanStatement":"L",
            "targetRegistration":{"authors":["A"]},"title":"T",
            "translations":{"zh":{"title":"题","statement":"命题"}},
            "tags":[{"category":"form","key":"proved-in-source"}]});
        let mut received = request.clone();
        received["title"] = json!("Edited");
        received["translations"]["zh"]["title"] = json!("改");
        received["tags"]
            .as_array_mut()
            .unwrap()
            .push(json!({"category":"field","key":"algebra"}));
        assert!(same_publication_target(&request, &received));
        assert!(same_publication_form(&request, &received));
        let mut statement = received.clone();
        statement["translations"]["zh"]["statement"] = json!("另一个命题");
        assert!(!same_publication_target(&request, &statement));
        let mut assumptions = received.clone();
        assumptions["assumptions"] = json!("B");
        assert!(!same_publication_target(&request, &assumptions));
        let mut form = received.clone();
        form["tags"][0]["key"] = json!("conjecture");
        assert!(!same_publication_form(&request, &form));
        let mut second = received.clone();
        second["tags"]
            .as_array_mut()
            .unwrap()
            .push(json!({"category":"form","key":"open-question"}));
        assert!(!same_publication_form(&request, &second));
    }
    #[test]
    fn pinned_native_result_replays_exact_public_response_bytes() {
        let v = fixture();
        let rows = parse_lean4human_results_index(&fixture_bytes()).unwrap();
        assert_eq!(check(&v).unwrap(), rows);
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0]["observation_sha256"],
            "6ea3119f159684ae7233eeb76bf7b9d6118bf113fd7fc77c7c6e9d84304698b5"
        );
        for field in [
            "kernel_receipt",
            "mathesis_credit",
            "mathesis_proof_admission",
        ] {
            let mut v = fixture();
            v["entries"][0]["observation"][field] = json!(true);
            v["entries"][0]["observation_sha256"] = json!(super::super::canonical_research_digest(
                &v["entries"][0]["observation"]
            ));
            assert!(check(&v).is_err(), "{field}");
        }
    }
    #[test]
    fn changed_native_evidence_and_binding_cannot_be_rehashed_into_a_result() {
        for mode in [
            "url", "bytes", "hash", "base64", "baseline", "status", "machine", "request",
            "unknown", "cursor",
        ] {
            let mut v = fixture();
            let o = &mut v["entries"][0]["observation"];
            match mode {
                "url" => o["evidence"][0]["url"] = json!("https://example.test/fake"),
                "bytes" => o["evidence"][0]["bytes"] = json!(1),
                "hash" => o["evidence"][0]["sha256"] = json!("0".repeat(64)),
                "base64" => o["evidence"][0]["base64"] = json!("broken"),
                "baseline" => o["receiver"]["baseline_sha"] = json!("2".repeat(40)),
                "status" => o["reported_status"] = json!("proved"),
                "machine" => o["origin"]["subject"] = json!("other-machine"),
                "request" => o["origin"]["request_sha256"] = json!("0".repeat(64)),
                "unknown" => o["private"] = json!(true),
                "cursor" => {
                    let b=br#"{"status":"unproved","proofs":[],"nextCursor":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}"#;
                    o["evidence"][3]["base64"] =
                        json!(base64::engine::general_purpose::STANDARD.encode(b));
                    o["evidence"][3]["bytes"] = json!(b.len());
                    o["evidence"][3]["sha256"] = json!(sha(b));
                }
                _ => unreachable!(),
            }
            v["entries"][0]["observation_sha256"] = json!(super::super::canonical_research_digest(
                &v["entries"][0]["observation"]
            ));
            assert!(check(&v).is_err(), "{mode}");
        }
        let mut v = fixture();
        let row = v["entries"][0].clone();
        v["entries"].as_array_mut().unwrap().push(row);
        assert!(check(&v).is_err());
    }
}
