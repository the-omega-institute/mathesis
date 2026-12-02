//! Fixed, read-only GitHub adapter. A failed refresh never replaces the last snapshot.
use crate::config::RequestsGitHubApiBase;
use base64::Engine;
use chrono::{Timelike, Utc};
use mathesis_core::{app::App, model::*};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

// Response identities stay canonical even when transport uses a proxy.
const API: &str = "https://api.github.com";
const CURATION_REPOSITORY: &str = "the-omega-institute/mathesis-formalization";
const CURATION_REPOSITORY_ID: u64 = 1456642364;
const LIBRARY: &str = "the-omega-institute/trureturing";

struct GitHub {
    #[cfg(test)]
    responses: Option<BTreeMap<String, Value>>,
    client: reqwest::Client,
    base: url::Url,
    authorization: Option<reqwest::header::HeaderValue>,
}
impl GitHub {
    fn new(base: &RequestsGitHubApiBase, token: Option<String>) -> Result<Self, String> {
        let authorization = token
            .map(|token| {
                let token = token.trim();
                if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
                    return Err("shared request Bearer credential is invalid");
                }
                let mut value = reqwest::header::HeaderValue::from_str(&format!("Bearer {token}"))
                    .map_err(|_| "shared request Bearer credential is invalid")?;
                value.set_sensitive(true);
                Ok(value)
            })
            .transpose()?;
        Ok(Self {
            #[cfg(test)]
            responses: None,
            client: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(45))
                .user_agent("Mathesis/1.0 (canonical formalization requests)")
                .build()
                .map_err(|_| "shared request client unavailable")?,
            base: base.url().clone(),
            authorization,
        })
    }

    fn request(&self, path: &str) -> Result<reqwest::RequestBuilder, String> {
        let path_only = path.split('?').next().unwrap_or_default();
        if ![
            REQUEST_REPOSITORY,
            PROOF_REPOSITORY,
            CURATION_REPOSITORY,
            LIBRARY,
        ]
        .iter()
        .any(|repository| {
            let prefix = format!("/repos/{repository}");
            path_only == prefix || path_only.starts_with(&format!("{prefix}/"))
        }) || path.contains(['#', '\\', '%'])
            || path
                .bytes()
                .any(|b| b.is_ascii_whitespace() || b.is_ascii_control())
            || path_only.contains("//")
        {
            return Err("shared request path is outside canonical repositories".into());
        }
        // Concatenation preserves the configured service prefix. A leading-slash
        // Url::join would discard it. Reject normalization rather than allowing
        // source metadata to traverse out of the canonical repository or prefix.
        let prefix = self.base.path().trim_end_matches('/');
        let raw = format!("{}{path}", self.base.as_str().trim_end_matches('/'));
        let url = url::Url::parse(&raw).map_err(|_| "invalid shared request path")?;
        if url.origin() != self.base.origin()
            || url.path() != format!("{prefix}{path_only}")
            || url.query() != path.split_once('?').map(|(_, query)| query)
            || url.fragment().is_some()
        {
            return Err("shared request path escapes its trusted base".into());
        }
        let mut request = self.client.get(url);
        if let Some(authorization) = &self.authorization {
            request = request.header(reqwest::header::AUTHORIZATION, authorization.clone());
        }
        Ok(request)
    }

    async fn get(&self, path: &str) -> Result<Value, String> {
        let request = self.request(path)?;
        #[cfg(test)]
        if let Some(responses) = &self.responses {
            return responses
                .get(path)
                .cloned()
                .ok_or_else(|| format!("unexpected fixture read: {path}"));
        }
        let mut response = request
            .send()
            .await
            .map_err(|_| "shared request transport failed")?;
        if !response.status().is_success() {
            // A request can mention a normal issue number in the library repo.
            // It is not merged-PR evidence; other transport/auth failures stop refresh.
            if response.status() == reqwest::StatusCode::NOT_FOUND
                && (path.contains("/pulls/")
                    || path.starts_with(&format!("/repos/{PROOF_REPOSITORY}/"))
                    || path.starts_with(&format!("/repos/{CURATION_REPOSITORY}/")))
            {
                return Ok(Value::Null);
            }
            return Err(format!(
                "shared request GitHub HTTP {} at {path}",
                response.status()
            ));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| "shared request read interrupted")?
        {
            let cap = if path.contains("/git/blobs/") {
                48 * 1024 * 1024
            } else {
                8 * 1024 * 1024
            };
            if bytes.len() + chunk.len() > cap {
                return Err("shared request response exceeds its bound".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&bytes).map_err(|_| "invalid shared request GitHub JSON".into())
    }
    async fn pages(&self, path: &str) -> Result<Vec<Value>, String> {
        let mut rows = vec![];
        for page in 1..=100 {
            let separator = if path.contains('?') { '&' } else { '?' };
            let value = self
                .get(&format!("{path}{separator}per_page=100&page={page}"))
                .await?;
            let items = value.as_array().ok_or("invalid shared request list")?;
            rows.extend(items.iter().cloned());
            if items.len() < 100 {
                return Ok(rows);
            }
        }
        Err("shared request list exceeds its page bound".into())
    }
}

fn contributor(value: &Value) -> Option<RequestContributor> {
    let login = value["login"].as_str()?;
    if login.is_empty()
        || login.len() > 100
        || !login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-[]".contains(&b))
    {
        return None;
    }
    Some(RequestContributor {
        id: value["id"].as_u64().filter(|id| *id > 0),
        login: login.into(),
        url: format!("https://github.com/{login}"),
        agent: value["type"] == "Bot" || login.ends_with("[bot]"),
    })
}

fn references(text: &str) -> BTreeSet<u64> {
    let mut found = BTreeSet::new();
    for prefix in [
        "https://github.com/the-omega-institute/trureturing/pull/",
        "the-omega-institute/trureturing#",
    ] {
        for suffix in text.split(prefix).skip(1) {
            let number: String = suffix.chars().take_while(char::is_ascii_digit).collect();
            if let Ok(number) = number.parse::<u64>()
                && number > 0
            {
                found.insert(number);
            }
        }
    }
    found
}

fn link(text: &str, prefix: &str) -> Option<String> {
    let suffix = text.split_once(prefix)?.1;
    let tail: String = suffix
        .chars()
        .take_while(|c| !c.is_whitespace() && !"<>)]`\"".contains(*c))
        .collect();
    let tail = tail.trim_end_matches(['.', ',', ';']);
    if tail.is_empty() {
        return None;
    }
    Some(format!("{prefix}{tail}"))
}

fn claimants(issue: &Value, comments: &[Value]) -> Vec<RequestContributor> {
    let mut people: BTreeMap<String, RequestContributor> = issue["assignees"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(contributor)
        .map(|p| (p.login.to_lowercase(), p))
        .collect();
    // Only an explicit self-claim changes ownership. Mentioning somebody is not a claim.
    let mut ordered: Vec<_> = comments.iter().collect();
    ordered.sort_by_key(|c| c["created_at"].as_str().unwrap_or_default());
    for comment in ordered {
        let Some(person) = contributor(&comment["user"]) else {
            continue;
        };
        match comment["body"].as_str().unwrap_or_default().trim() {
            "/claim" => {
                people.insert(person.login.to_lowercase(), person);
            }
            "/unclaim" | "/release" => {
                let assigned = issue["assignees"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|a| {
                        a["login"]
                            .as_str()
                            .is_some_and(|s| s.eq_ignore_ascii_case(&person.login))
                    });
                if !assigned {
                    people.remove(&person.login.to_lowercase());
                }
            }
            _ => {}
        }
    }
    people.into_values().collect()
}

fn discussion(comments: &[Value]) -> Result<Vec<RequestComment>, String> {
    comments
        .iter()
        .map(|comment| {
            Ok(RequestComment {
                id: comment["id"]
                    .as_u64()
                    .filter(|id| *id > 0)
                    .ok_or("invalid request comment id")?,
                author: contributor(&comment["user"]).ok_or("request comment author missing")?,
                body: comment["body"].as_str().unwrap_or_default().into(),
                created_at: comment["created_at"]
                    .as_str()
                    .ok_or("request comment date missing")?
                    .parse()
                    .map_err(|_| "invalid request comment date")?,
                updated_at: comment["updated_at"]
                    .as_str()
                    .ok_or("request comment update missing")?
                    .parse()
                    .map_err(|_| "invalid request comment update")?,
            })
        })
        .collect()
}

fn comment_threads(comments: Vec<Value>) -> Result<BTreeMap<u64, Vec<Value>>, String> {
    let prefix = format!("{API}/repos/{REQUEST_REPOSITORY}/issues/");
    let mut threads = BTreeMap::<u64, Vec<Value>>::new();
    for comment in comments {
        let number = comment["issue_url"]
            .as_str()
            .and_then(|url| url.strip_prefix(&prefix))
            .and_then(|number| number.parse::<u64>().ok())
            .filter(|number| *number > 0)
            .ok_or("invalid request comment issue")?;
        threads.entry(number).or_default().push(comment);
    }
    for thread in threads.values_mut() {
        thread.sort_by(|a, b| {
            a["created_at"]
                .as_str()
                .cmp(&b["created_at"].as_str())
                .then_with(|| a["id"].as_u64().cmp(&b["id"].as_u64()))
        });
    }
    Ok(threads)
}

fn refers_to_request(body: &str, number: u64) -> bool {
    [
        format!("https://github.com/{REQUEST_REPOSITORY}/issues/{number}"),
        format!("{REQUEST_REPOSITORY}#{number}"),
    ]
    .iter()
    .any(|reference| {
        body.match_indices(reference).any(|(at, _)| {
            !body[at + reference.len()..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit())
        })
    })
}

fn ranked(
    person: &RequestContributor,
    requester: &str,
    excluded: &BTreeSet<String>,
    eligible: &BTreeSet<String>,
) -> bool {
    eligible.contains(&person.login.to_lowercase())
        && !excluded.contains(&person.login.to_lowercase())
        && !person.login.eq_ignore_ascii_case(requester)
}

fn completion(
    pr: &Value,
    candidate: u64,
    number: u64,
    requester: &str,
    excluded: &BTreeSet<String>,
    eligible: &BTreeSet<String>,
) -> Option<RequestCompletion> {
    if pr["merged"] != true || !refers_to_request(pr["body"].as_str().unwrap_or_default(), number) {
        return None;
    }
    let person = contributor(&pr["user"])?;
    let revision = pr["merge_commit_sha"]
        .as_str()
        .filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))?;
    Some(RequestCompletion {
        url: format!("https://github.com/{LIBRARY}/pull/{candidate}"),
        revision: revision.into(),
        merged_at: pr["merged_at"].as_str()?.parse().ok()?,
        ranked: ranked(&person, requester, excluded, eligible),
        contributor: person,
        proof_origin: None,
        paper_export: None,
    })
}

fn prepared_targets(
    value: &Value,
    revision: &str,
    evidence: Option<&Value>,
) -> Result<BTreeMap<u64, PreparedRequestTarget>, String> {
    if value["schema"] != "mathesis.proof-targets.v1"
        || revision.len() != 40
        || !revision.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("invalid contribution target catalog".into());
    }
    let environment = &value["environment"];
    if environment
        .get("libraries")
        .is_some_and(|v| v.as_array().is_none_or(|a| !a.is_empty()))
    {
        return Err("unsupported public target library profile".into());
    }
    let lean = environment["lean_toolchain"]
        .as_str()
        .ok_or("missing target toolchain")?;
    let mathlib = environment["mathlib_revision"]
        .as_str()
        .ok_or("missing target Mathlib revision")?;
    let toolchain =
        mathesis_verifier::Environment::parse(&format!("{lean}, Mathlib {mathlib}"))?.label();
    let targets = value["targets"]
        .as_object()
        .ok_or("missing target catalog")?;
    if targets.len() > 2000 {
        return Err("too many contribution targets".into());
    }
    let mut rows = BTreeMap::new();
    let bindings = mathesis_verifier::source_binding::resolve(value, evidence)?;
    for (id, target) in targets {
        if target["state"] != "ready" {
            continue;
        }
        let lean = target["lean"]
            .as_str()
            .ok_or("missing exact target source")?;
        let target_digest = target["target_digest"]
            .as_str()
            .ok_or("missing target digest")?;
        if mathesis_verifier::digest(lean) != target_digest {
            return Err("public target digest mismatch".into());
        }
        mathesis_verifier::validate_target(lean)?;
        let number = target["request"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or("missing canonical request")?;
        let row = PreparedRequestTarget {
            request_source_digest: bindings[id].source_digest.clone(),
            id: id.clone(),
            revision: revision.into(),
            lean: lean.into(),
            target_digest: target_digest.into(),
            toolchain: toolchain.clone(),
            source_url: target["source_url"]
                .as_str()
                .ok_or("missing mathematical source")?
                .into(),
            review: serde_json::from_value(target["review"].clone())
                .map_err(|_| "incomplete mathematical correspondence review")?,
        };
        if rows.insert(number, row).is_some() {
            return Err("multiple ready targets for one request are not supported".into());
        }
    }
    Ok(rows)
}

#[derive(Default)]
struct PreparedContributions {
    // Preserve the source identity even when a Solution removes proof intake.
    admitted: BTreeMap<u64, PreparedRequestTarget>,
    targets: BTreeMap<u64, PreparedRequestTarget>,
    submitted: BTreeMap<u64, String>,
    curated: BTreeMap<u64, RequestCuration>,
    priorities: BTreeMap<u64, RequestPriority>,
}

/// Consume the same validator as protected maintenance. Editorial metadata
/// cannot modify historical target records or acquire admission authority.
fn priority_projection(
    registry: &Value,
    evidence: Option<&Value>,
    sidecar: &Value,
) -> Result<BTreeMap<u64, RequestPriority>, String> {
    use mathesis_verifier::priority::{Tier, validate};
    let validated = validate(registry, evidence, sidecar)?;
    Ok(validated
        .targets
        .into_iter()
        .map(|(id, entry)| {
            let (group, en, zh) = match entry.priority {
                Tier::StartHere => ("start_here", "Start here", "建议从这里开始"),
                Tier::Next => ("next", "Build on related results", "承接已有基础"),
                Tier::Deep => ("deep", "Choose by specialist background", "按专业背景选择"),
            };
            let reading = RequestPriorityReading {
                label: en.into(),
                why: entry.why.en,
                prerequisites: entry.prerequisites.en,
                effort: entry.effort.en,
            };
            let translated = RequestPriorityReading {
                label: zh.into(),
                why: entry.why.zh,
                prerequisites: entry.prerequisites.zh,
                effort: entry.effort.zh,
            };
            (
                entry.request,
                RequestPriority {
                    target_id: id,
                    target_digest: entry.target_digest,
                    source_digest: entry.canonical_source_digest,
                    group: group.into(),
                    dependencies: entry.dependencies,
                    reading,
                    translations: BTreeMap::from([("zh".into(), translated)]),
                },
            )
        })
        .collect())
}

fn available_targets(
    targets: BTreeMap<u64, PreparedRequestTarget>,
    tree: &Value,
    revision: &str,
) -> Result<PreparedContributions, String> {
    if tree["truncated"] != false {
        return Err("incomplete contribution source tree".into());
    }
    let files: BTreeSet<_> = tree["tree"]
        .as_array()
        .ok_or("missing contribution source tree")?
        .iter()
        .filter(|entry| entry["type"] == "blob" && entry["mode"] == "100644")
        .filter_map(|entry| entry["path"].as_str())
        .collect();
    let mut result = PreparedContributions {
        admitted: targets.clone(),
        ..Default::default()
    };
    for (number, target) in targets {
        let path = format!("proofs/{}/Solution.lean", target.id);
        if files.contains(path.as_str()) {
            // This is submitted source, not a new completion or ranking event.
            result.submitted.insert(
                number,
                format!("https://github.com/{PROOF_REPOSITORY}/blob/{revision}/{path}"),
            );
        } else {
            result.targets.insert(number, target);
        }
    }
    Ok(result)
}

/// Retain the previously published immutable source link across the transfer.
/// The current protected tree must still contain the same admitted target's proof.
fn submitted_source(
    prepared: &PreparedContributions,
    number: u64,
    previous: Option<&SharedFormalizationRequest>,
) -> Option<String> {
    let current = prepared.submitted.get(&number)?;
    if let Some(previous) = previous {
        let binding = prepared
            .admitted
            .get(&number)?
            .current_binding(&previous.source_digest);
        if binding.is_some() && previous.admitted_target == binding {
            let path = |url: &str| {
                let (_, path) = shared_proof_url(url)?;
                let (revision, path) = path.strip_prefix("blob/")?.split_once('/')?;
                (revision.len() == 40 && revision.bytes().all(|b| b.is_ascii_hexdigit()))
                    .then(|| path.to_owned())
            };
            if let Some(saved) = &previous.lean_source
                && shared_proof_url(saved).is_some_and(|(name, _)| name == PROOF_ORIGIN_REPOSITORY)
            {
                if path(saved).is_some_and(|saved| path(current).as_ref() == Some(&saved)) {
                    return Some(saved.clone());
                }
            }
        }
    }
    Some(current.clone())
}

async fn fetch_prepared_targets(github: &GitHub) -> Result<PreparedContributions, String> {
    let repository = github.get(&format!("/repos/{PROOF_REPOSITORY}")).await?;
    if !shared_proof_provider(&repository)
        || repository["full_name"] != PROOF_REPOSITORY
        || repository["default_branch"] != "main"
    {
        return Err("shared contribution transfer identity differs".into());
    }
    let branch = github
        .get(&format!("/repos/{PROOF_REPOSITORY}/git/ref/heads/main"))
        .await?;
    if branch.is_null() {
        return Ok(PreparedContributions::default());
    }
    let revision = branch["object"]["sha"]
        .as_str()
        .filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("invalid contribution catalog revision")?;
    let tree = github
        .get(&format!(
            "/repos/{PROOF_REPOSITORY}/git/trees/{revision}?recursive=1"
        ))
        .await?;
    if tree["truncated"] != false {
        return Err("incomplete contribution source tree".into());
    }
    // Contents API omits inline data above 1 MiB. Git blobs preserve the same
    // immutable tree identity while supporting the measured whole queue.
    let bytes = tree_blob(
        github,
        PROOF_REPOSITORY,
        &tree,
        "targets.json",
        32 * 1024 * 1024,
    )
    .await?;
    let binding_path = mathesis_verifier::source_binding::FILE;
    let evidence = if tree["tree"]
        .as_array()
        .is_some_and(|entries| entries.iter().any(|e| e["path"] == binding_path))
    {
        let bytes = tree_blob(
            github,
            PROOF_REPOSITORY,
            &tree,
            binding_path,
            8 * 1024 * 1024,
        )
        .await?;
        Some(serde_json::from_slice(&bytes).map_err(|_| "invalid target source binding JSON")?)
    } else {
        None
    };
    let registry = serde_json::from_slice(&bytes).map_err(|_| "invalid target catalog JSON")?;
    let targets = prepared_targets(&registry, revision, evidence.as_ref())?;
    let mut result = available_targets(targets, &tree, revision)?;
    let priority_path = mathesis_verifier::priority::FILE;
    if tree["tree"]
        .as_array()
        .is_some_and(|entries| entries.iter().any(|e| e["path"] == priority_path))
    {
        // Failure of an optional reading must not discard a current target,
        // submitted proof, source review or real completion receipt.
        let priority = async {
            let bytes = tree_blob(
                github,
                PROOF_REPOSITORY,
                &tree,
                priority_path,
                4 * 1024 * 1024,
            )
            .await?;
            let value =
                serde_json::from_slice(&bytes).map_err(|_| "invalid priority sidecar JSON")?;
            priority_projection(&registry, evidence.as_ref(), &value)
        }
        .await;
        match priority {
            Ok(rows) => result.priorities = rows,
            Err(error) => {
                tracing::warn!(%error, "optional target recommendations withheld; authoritative contribution records retained")
            }
        }
    }
    // Derived queue discoveries live in the existing publication repository.
    // Only the protected contribute tree can supply actual fixed targets.
    if let Some(curated) = fetch_curation(github).await? {
        result.curated = curated;
    } else {
        // Additive rollout: old protected snapshots remain readable until the
        // first derived publication, without granting that publication authority.
        load_curation(github, PROOF_REPOSITORY, &tree, &mut result).await?;
    }
    Ok(result)
}

async fn fetch_curation(github: &GitHub) -> Result<Option<BTreeMap<u64, RequestCuration>>, String> {
    let info = github.get(&format!("/repos/{CURATION_REPOSITORY}")).await?;
    if info.is_null() {
        return Ok(None);
    }
    if info["id"] != CURATION_REPOSITORY_ID || info["full_name"] != CURATION_REPOSITORY {
        return Err("curation publication transfer identity differs".into());
    }
    let branch = info["default_branch"]
        .as_str()
        .filter(|s| !s.is_empty() && !s.contains(['?', '#']))
        .ok_or("missing curation publication branch")?;
    let reference = github
        .get(&format!(
            "/repos/{CURATION_REPOSITORY}/git/ref/heads/{branch}"
        ))
        .await?;
    let revision = reference["object"]["sha"]
        .as_str()
        .filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("invalid curation revision")?;
    let tree = github
        .get(&format!(
            "/repos/{CURATION_REPOSITORY}/git/trees/{revision}?recursive=1"
        ))
        .await?;
    if tree["truncated"] != false {
        return Err("incomplete curation publication tree".into());
    }
    let mut result = PreparedContributions::default();
    if !load_curation(github, CURATION_REPOSITORY, &tree, &mut result).await? {
        return Ok(None);
    }
    Ok(Some(result.curated))
}

async fn load_curation(
    github: &GitHub,
    repository: &str,
    tree: &Value,
    result: &mut PreparedContributions,
) -> Result<bool, String> {
    let has_curation = tree["tree"]
        .as_array()
        .is_some_and(|rows| rows.iter().any(|r| r["path"] == "curation/index.json"));
    if has_curation {
        let bytes = tree_blob(github, repository, tree, "curation/index.json", 64 * 1024).await?;
        let index: Value = serde_json::from_slice(&bytes).map_err(|_| "invalid curation index")?;
        if index["schema"] != "mathesis.request-curation.v1" || index["queue"] != REQUEST_REPOSITORY
        {
            return Err("unsupported request curation contract".into());
        }
        let pages = index["pages"]
            .as_array()
            .filter(|p| p.len() <= 64)
            .ok_or("invalid curation page inventory")?;
        for page in pages {
            let path = page["path"].as_str().ok_or("missing curation path")?;
            if !path.starts_with("curation/page-")
                || !path.ends_with(".json")
                || path.contains("..")
            {
                return Err("invalid curation page path".into());
            }
            let data = tree_blob(github, repository, tree, path, 512 * 1024).await?;
            if page["bytes"].as_u64() != Some(data.len() as u64)
                || page["sha256"].as_str()
                    != Some(
                        mathesis_verifier::digest(
                            std::str::from_utf8(&data).map_err(|_| "invalid curation UTF-8")?,
                        )
                        .as_str(),
                    )
            {
                return Err("curation page digest mismatch".into());
            }
            let rows: Vec<RequestCuration> =
                serde_json::from_slice(&data).map_err(|_| "invalid request curation page")?;
            if page["records"].as_u64() != Some(rows.len() as u64) {
                return Err("curation page count differs".into());
            }
            for row in rows {
                if row.request == 0 || result.curated.insert(row.request, row).is_some() {
                    return Err("duplicate or invalid curated request".into());
                }
            }
        }
        if index["records"].as_u64() != Some(result.curated.len() as u64)
            || result.curated.len() > 10000
        {
            return Err("incomplete request curation inventory".into());
        }
    }
    Ok(has_curation)
}

async fn tree_blob(
    github: &GitHub,
    repository: &str,
    tree: &Value,
    path: &str,
    cap: usize,
) -> Result<Vec<u8>, String> {
    let entry = tree["tree"]
        .as_array()
        .ok_or("missing contribution tree")?
        .iter()
        .find(|r| r["path"] == path && r["type"] == "blob" && r["mode"] == "100644")
        .ok_or_else(|| format!("missing regular contribution file: {path}"))?;
    let size = entry["size"]
        .as_u64()
        .filter(|n| *n <= cap as u64)
        .ok_or("contribution blob exceeds bound")?;
    let sha = entry["sha"]
        .as_str()
        .filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("invalid contribution blob identity")?;
    let blob = github
        .get(&format!("/repos/{repository}/git/blobs/{sha}"))
        .await?;
    if blob["sha"] != sha || blob["size"].as_u64() != Some(size) || blob["encoding"] != "base64" {
        return Err("unreadable contribution blob".into());
    }
    let encoded: String = blob["content"]
        .as_str()
        .ok_or("missing contribution blob")?
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| "invalid contribution blob encoding")?;
    if bytes.len() != size as usize || bytes.len() > cap {
        return Err("contribution blob size differs".into());
    }
    Ok(bytes)
}

fn current_curation(
    prepared: &PreparedContributions,
    number: u64,
    title: &str,
    body: &str,
) -> Option<RequestCuration> {
    let digest = mathesis_verifier::source_binding::canonical_digest(title, body);
    if let Some(target) = prepared.admitted.get(&number)
        && target.request_source_digest.as_deref() != Some(digest.as_str())
    {
        // Independently fence old/retagged derived projections as well as proof
        // intake. Keep the prior review and submitted source as history only.
        let (code, detail) = if target.request_source_digest.is_some() {
            (
                "target_revision",
                "The canonical title or body differs from the reviewed input for this admitted target. Review the changed scope in protected maintenance; the earlier statement and proof do not establish coverage of this request.",
            )
        } else {
            (
                "source_binding",
                "A matching reviewed canonical-input binding is missing for this admitted target. Review the complete canonical title/body against the unchanged target, source and credit in protected maintenance before associating it with the current request.",
            )
        };
        return Some(RequestCuration {
            request: number,
            request_kind: "fixed_target_revision".into(),
            source_digest: digest,
            statement: String::new(),
            motivation: String::new(),
            contribution: String::new(),
            known_evidence: format!(
                "Historical admitted statement for {}: {}\n\nThis original review and any submitted proof remain available as historical evidence; they are not a reviewed reading of the current request.",
                target.id, target.review.source_statement
            ),
            credit: target.review.scope.clone(),
            references: vec![target.source_url.clone()],
            state: "preparing".into(),
            basis: "unassociated_historical_target".into(),
            gaps: vec![RequestPreparationGap {
                code: code.into(),
                detail: detail.into(),
            }],
            translations: BTreeMap::new(),
        });
    }
    prepared
        .curated
        .get(&number)
        .filter(|r| r.source_digest == digest)
        // A derived reading never supplies target/proof admission authority.
        .filter(|r| {
            !(r.basis == "existing_admitted_target"
                || ["fixed_target", "proof_submitted"].contains(&r.state.as_str()))
                || prepared
                    .admitted
                    .get(&number)
                    .is_some_and(|t| t.request_source_digest.as_deref() == Some(digest.as_str()))
        })
        .cloned()
}

fn proof_origin_reference(body: &str) -> Option<(u64, String)> {
    let lines = |prefix: &str| {
        body.lines()
            .filter_map(|line| line.strip_prefix(prefix))
            .map(str::trim)
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let urls = lines("Mathesis proof contribution:");
    let revisions = lines("Mathesis proof revision:");
    if urls.len() != 1 || revisions.len() != 1 {
        return None;
    }
    let (_, path) = shared_proof_url(&urls[0])?;
    let number = path
        .strip_prefix("pull/")?
        .parse::<u64>()
        .ok()
        .filter(|n| *n > 0)?;
    let revision = &revisions[0];
    if revision.len() != 40 || !revision.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((number, revision.clone()))
}

/// Paper repositories use the same reviewed PR provenance lines as the
/// existing contribution repository, plus the exact original receipt digest.
/// This is only a reference until Mathesis joins the validated paper feed.
fn paper_export_reference(body: &str) -> Option<PaperExportReference> {
    let line = |prefix: &str| {
        let mut lines = body.lines().filter_map(|line| line.strip_prefix(prefix));
        let value = lines.next()?.trim().to_owned();
        lines.next().is_none().then_some(value)
    };
    let url = line("Mathesis proof contribution:")?;
    let (repository, number) = url
        .strip_prefix("https://github.com/")?
        // This route ends in a PR number; owner/repository names may be `pull`.
        .rsplit_once("/pull/")?;
    let reference = PaperExportReference {
        repository: repository.into(),
        pull_request: number.parse().ok()?,
        revision: line("Mathesis proof revision:")?,
        receipt_sha256: line("Mathesis proof receipt SHA-256:")?,
    };
    (reference.valid()
        && url
            == format!(
                "https://github.com/{}/pull/{}",
                reference.repository, reference.pull_request
            ))
    .then_some(reference)
}

fn original_contributor(
    source: &Value,
    revision: &str,
    request: u64,
) -> Option<RequestContributor> {
    if source["merged"] != true
        || source["head"]["sha"] != revision
        || !shared_proof_provider(&source["base"]["repo"])
        || !refers_to_request(source["body"].as_str().unwrap_or_default(), request)
    {
        return None;
    }
    contributor(&source["user"])
}

fn released_proof(
    release: &Value,
    source: &Value,
    number: u64,
    revision: &str,
    request: u64,
) -> Option<Value> {
    let tag = format!("proof-pr-{number}-{revision}");
    if release["tag_name"] != tag
        || release["author"]["login"] != "github-actions[bot]"
        || release["author"]["type"] != "Bot"
        || release["draft"] == true
        || release["prerelease"] == true
        || !shared_proof_url(release["html_url"].as_str().unwrap_or_default())
            .is_some_and(|(_, path)| path == format!("releases/tag/{tag}"))
    {
        return None;
    }
    let record: Value = serde_json::from_str(release["body"].as_str()?).ok()?;
    let contribution = &record["contribution"];
    let identity = &contribution["identity"];
    let receipt = &contribution["receipt"];
    let comparison = &contribution["comparison"];
    let sha256 = |value: &Value| {
        value
            .as_str()
            .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    let git_revision = |value: &Value| {
        value
            .as_str()
            .is_some_and(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    if record["schema"] != "mathesis.accepted-proof.v1"
        || contribution["schema"] != "mathesis.proof-contribution.v1"
        || !identity["repository"]
            .as_str()
            .is_some_and(shared_proof_name)
        || identity["pull_request"] != number
        || identity["head"] != revision
        || identity["contributor_id"].as_u64().is_none_or(|id| id == 0)
        || identity["contributor_id"] != source["user"]["id"]
        || !git_revision(&identity["base"])
        || !git_revision(&identity["harness_revision"])
        || contribution["request"] != request
        || !sha256(&contribution["input_digest"])
        || !sha256(&receipt["target_digest"])
        || !sha256(&receipt["solution_digest"])
        || comparison["backend"] != "lean-lake-comparator.v1"
        || comparison["sandboxed"] != true
        || comparison["lean_kernel"] != true
        || comparison["nanoda"] != true
        || comparison["target_digest"] != receipt["target_digest"]
        || comparison["solution_digest"] != receipt["solution_digest"]
        || comparison["toolchain"] != receipt["toolchain"]
        || comparison["permitted_axioms"] != serde_json::json!(mathesis_verifier::STANDARD_AXIOMS)
        || !sha256(&comparison["report_digest"])
        || !["proved", "disproved"].contains(&receipt["verdict"].as_str()?)
        || receipt["axioms"].as_array()?.iter().any(|a| {
            !a.as_str()
                .is_some_and(|a| mathesis_verifier::STANDARD_AXIOMS.contains(&a))
        })
        || mathesis_verifier::Environment::parse(receipt["toolchain"].as_str()?).is_err()
        || record["execution"]["run_id"]
            .as_u64()
            .is_none_or(|n| n == 0)
    {
        return None;
    }
    Some(record)
}

fn proof_execution_matches(record: &Value, run: &Value) -> bool {
    let execution = &record["execution"];
    // The run API records the candidate; the trusted base comes from the
    // pull_request_target event and is preserved separately in the receipt.
    let head = &record["contribution"]["identity"]["head"];
    run["id"] == execution["run_id"]
        && run["workflow_id"] == execution["workflow_id"]
        && run["event"] == "pull_request_target"
        && run["conclusion"] == "success"
        && run["path"] == ".github/workflows/proof.yml"
        && run["head_sha"] == *head
        && shared_proof_provider(&run["repository"])
        && shared_proof_url(run["html_url"].as_str().unwrap_or_default())
            .is_some_and(|(_, path)| path == format!("actions/runs/{}", run["id"]))
        && shared_proof_url(execution["run_url"].as_str().unwrap_or_default()).is_some_and(
            |(name, path)| {
                name == record["contribution"]["identity"]["repository"]
                    && path == format!("actions/runs/{}", run["id"])
            },
        )
}

fn completion_ranked(
    done: &RequestCompletion,
    requester: &str,
    excluded: &BTreeSet<String>,
    eligible: &BTreeSet<String>,
) -> bool {
    if done.paper_export.is_some() {
        // Eligibility and original attribution come from the paper projection.
        false
    } else if done.proof_origin.is_some() {
        !excluded.contains(&done.contributor.login.to_lowercase())
            && !done.contributor.login.eq_ignore_ascii_case(requester)
    } else {
        ranked(&done.contributor, requester, excluded, eligible)
    }
}

pub(crate) async fn fetch(
    previous: &SharedRequestsSnapshot,
    base: &RequestsGitHubApiBase,
    token: Option<String>,
    excluded: &BTreeSet<String>,
    eligible: &BTreeSet<String>,
) -> Result<SharedRequestsSnapshot, String> {
    let github = GitHub::new(base, token)?;
    fetch_from(&github, previous, excluded, eligible).await
}

async fn fetch_from(
    github: &GitHub,
    previous: &SharedRequestsSnapshot,
    excluded: &BTreeSet<String>,
    eligible: &BTreeSet<String>,
) -> Result<SharedRequestsSnapshot, String> {
    let prepared = fetch_prepared_targets(github).await?;
    let issues = github
        .pages(&format!(
            "/repos/{REQUEST_REPOSITORY}/issues?state=all&sort=updated&direction=desc"
        ))
        .await?;
    // One repository-wide paginated read replaces a separate call for every
    // issue. The current queue has hundreds of discussions, beyond the
    // anonymous hourly allowance if fetched individually.
    let mut threads = comment_threads(
        github
            .pages(&format!(
                "/repos/{REQUEST_REPOSITORY}/issues/comments?sort=created&direction=asc"
            ))
            .await?,
    )?;
    let old: BTreeMap<_, _> = previous.requests.iter().map(|r| (r.number, r)).collect();
    let mut requests = vec![];
    let mut pulls = BTreeMap::<u64, Value>::new();
    for issue in issues {
        if issue.get("pull_request").is_some() {
            continue;
        }
        let title = issue["title"].as_str().ok_or("request title is missing")?;
        let number = issue["number"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or("invalid request number")?;
        let updated_at = issue["updated_at"]
            .as_str()
            .ok_or("request update time missing")?
            .parse()
            .map_err(|_| "invalid request update time")?;
        let comments = threads.remove(&number).unwrap_or_default();
        if let Some(saved) = old.get(&number)
            && saved.updated_at == updated_at
            // A PR can merge after its issue was closed without updating the issue.
            // Recheck closed requests daily, staggered across the anonymous budget.
            && !(issue["state"] == "closed" && number % 24 == u64::from(Utc::now().hour()))
        {
            let mut saved = (*saved).clone();
            saved.title = title.trim_start_matches("[Formalization]").trim().into();
            saved.body = issue["body"].as_str().unwrap_or_default().into();
            saved.source_digest = mathesis_verifier::digest(&format!("{title}\n{}", saved.body));
            saved.curated_target = current_curation(&prepared, number, title, &saved.body);
            saved.admitted_target = prepared
                .admitted
                .get(&number)
                .and_then(|target| target.current_binding(&saved.source_digest));
            saved.comments = discussion(&comments)?;
            saved.claimants = claimants(&issue, &comments);
            saved.contribution_target = if issue["state"] == "open" {
                prepared
                    .targets
                    .get(&number)
                    .filter(|target| {
                        target.request_source_digest.as_ref().is_some_and(|d| {
                            d == &mathesis_verifier::digest(&format!(
                                "{title}\n{}",
                                issue["body"].as_str().unwrap_or_default()
                            ))
                        })
                    })
                    .cloned()
            } else {
                None
            };
            saved.lean_source = submitted_source(&prepared, number, old.get(&number).copied())
                .or_else(|| {
                    link(
                        &saved.body,
                        "https://github.com/the-omega-institute/trureturing/blob/",
                    )
                });
            if issue["state"] == "open" {
                saved.state = if saved.claimants.is_empty() {
                    "open"
                } else {
                    "claimed"
                }
                .into();
            }
            for done in &mut saved.completions {
                done.ranked = completion_ranked(done, &saved.requested_by, excluded, eligible);
            }
            requests.push(saved);
            continue;
        }
        let body = issue["body"].as_str().unwrap_or_default();
        let mut candidates = references(body);
        for comment in &comments {
            candidates.extend(references(comment["body"].as_str().unwrap_or_default()));
        }
        let requested_by = contributor(&issue["user"])
            .ok_or("request author missing")?
            .login;
        let mut completions = vec![];
        if issue["state"] == "closed" && issue["state_reason"] != "not_planned" {
            for candidate in candidates {
                if let std::collections::btree_map::Entry::Vacant(entry) = pulls.entry(candidate) {
                    entry.insert(
                        github
                            .get(&format!("/repos/{LIBRARY}/pulls/{candidate}"))
                            .await?,
                    );
                }
                let pr = &pulls[&candidate];
                if let Some(mut done) =
                    completion(pr, candidate, number, &requested_by, excluded, eligible)
                {
                    let body = pr["body"].as_str().unwrap_or_default();
                    if let Some(reference) = paper_export_reference(body) {
                        done.paper_export = Some(reference);
                        done.ranked = false;
                    } else if body.contains("Mathesis proof contribution:") {
                        let Some((original, revision)) = proof_origin_reference(body) else {
                            continue;
                        };
                        let source = github
                            .get(&format!("/repos/{PROOF_REPOSITORY}/pulls/{original}"))
                            .await?;
                        let Some(person) = original_contributor(&source, &revision, number) else {
                            continue;
                        };
                        let tag = format!("proof-pr-{original}-{revision}");
                        let release = github
                            .get(&format!("/repos/{PROOF_REPOSITORY}/releases/tags/{tag}"))
                            .await?;
                        let Some(record) =
                            released_proof(&release, &source, original, &revision, number)
                        else {
                            continue;
                        };
                        let run_id = record["execution"]["run_id"]
                            .as_u64()
                            .expect("validated proof run");
                        let run = github
                            .get(&format!("/repos/{PROOF_REPOSITORY}/actions/runs/{run_id}"))
                            .await?;
                        if !proof_execution_matches(&record, &run) {
                            continue;
                        }
                        let original_repository = record["contribution"]["identity"]["repository"]
                            .as_str()
                            .expect("validated proof repository");
                        done.proof_origin = Some(RequestProofOrigin {
                            url: format!(
                                "https://github.com/{original_repository}/pull/{original}"
                            ),
                            revision,
                            receipt_url: format!(
                                "https://github.com/{original_repository}/releases/tag/{tag}"
                            ),
                            integrator: done.contributor.clone(),
                        });
                        done.contributor = person;
                        done.ranked = completion_ranked(&done, &requested_by, excluded, eligible);
                    }
                    completions.push(done);
                }
            }
        }
        let claimants = claimants(&issue, &comments);
        let state = if issue["state"] == "closed" {
            if completions.is_empty() {
                "closed"
            } else {
                "merged"
            }
        } else if claimants.is_empty() {
            "open"
        } else {
            "claimed"
        };
        requests.push(SharedFormalizationRequest {
            priority: None,
            admitted_target: prepared.admitted.get(&number).and_then(|target| {
                target.current_binding(&mathesis_verifier::digest(&format!("{title}\n{body}")))
            }),
            source_digest: mathesis_verifier::digest(&format!(
                "{title}\n{}",
                issue["body"].as_str().unwrap_or_default()
            )),
            curated_target: current_curation(
                &prepared,
                number,
                title,
                issue["body"].as_str().unwrap_or_default(),
            ),
            number,
            title: title.trim_start_matches("[Formalization]").trim().into(),
            body: body.into(),
            comments: discussion(&comments)?,
            url: format!("https://github.com/{REQUEST_REPOSITORY}/issues/{number}"),
            state: state.into(),
            updated_at,
            requested_by,
            claimants,
            completions,
            paper_repository: link(body, "https://github.com/mathesis-papers/")
                .map(|s| s.split("/blob/").next().unwrap_or(&s).to_owned()),
            lean_source: submitted_source(&prepared, number, old.get(&number).copied()).or_else(
                || {
                    link(
                        body,
                        "https://github.com/the-omega-institute/trureturing/blob/",
                    )
                },
            ),
            contribution_target: if issue["state"] == "open" {
                prepared
                    .targets
                    .get(&number)
                    .filter(|target| {
                        target.request_source_digest.as_ref().is_some_and(|d| {
                            d == &mathesis_verifier::digest(&format!(
                                "{title}\n{}",
                                issue["body"].as_str().unwrap_or_default()
                            ))
                        })
                    })
                    .cloned()
            } else {
                None
            },
        });
    }
    // Protected guidance can change without updating the canonical issue.
    // Refresh both cached and fresh rows against their current source and target.
    for request in &mut requests {
        request.priority = prepared.priorities.get(&request.number).cloned();
        request.priority = request.current_priority().cloned();
    }
    requests.sort_by_key(|r| std::cmp::Reverse(r.number));
    Ok(SharedRequestsSnapshot {
        revision: previous.revision + 1,
        observed_at: Some(Utc::now()),
        requests,
    })
}

pub(super) async fn refresh(
    app: &App,
    base: &RequestsGitHubApiBase,
    token: Option<String>,
    excluded: &BTreeSet<String>,
    eligible: &BTreeSet<String>,
) -> Result<(), String> {
    let github = GitHub::new(base, token)?;
    refresh_from(app, &github, excluded, eligible).await
}

async fn refresh_from(
    app: &App,
    github: &GitHub,
    excluded: &BTreeSet<String>,
    eligible: &BTreeSet<String>,
) -> Result<(), String> {
    let previous = app
        .shared_formalization_requests()
        .await
        .map_err(|e| e.to_string())?;
    let snapshot = fetch_from(github, &previous, excluded, eligible).await?;
    app.replace_shared_formalization_requests(&snapshot, previous.revision)
        .await
        .map_err(|e| e.to_string())
}

pub(crate) async fn read_token(token_file: Option<&str>) -> Result<Option<String>, String> {
    match token_file.filter(|s| !s.trim().is_empty()) {
        Some(path) => {
            let token = tokio::fs::read_to_string(path)
                .await
                .map_err(|_| "shared request credential file unavailable")?;
            if token.trim().is_empty() {
                return Err("shared request credential file is empty".into());
            }
            Ok(Some(token.trim().to_owned()))
        }
        None => Ok(None),
    }
}

/// Request synchronization cannot delay reviews, archive discovery or material publication.
pub(crate) async fn run(
    app: std::sync::Arc<App>,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
    base: RequestsGitHubApiBase,
    token_file: Option<String>,
    excluded: BTreeSet<String>,
    eligible: BTreeSet<String>,
) {
    loop {
        tokio::select! {
            result = async {
                let token = read_token(token_file.as_deref()).await?;
                refresh(&app, &base, token, &excluded, &eligible).await
            } => match result {
                Ok(()) => tracing::info!("refreshed canonical formalization requests and contributions"),
                Err(error) => tracing::warn!(%error, "shared requests retain their previous snapshot"),
            },
            _ = shutdown.changed() => break,
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(3600)) => {},
            _ = shutdown.changed() => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    mod transport {
        use super::*;
        use axum::{
            Router,
            http::{HeaderMap, StatusCode, header},
            response::IntoResponse,
        };
        use std::sync::{Arc, Mutex};

        const PREFIX: &str = "/api/v1/proxy/s/api-github";

        fn marker() -> String {
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>())
        }

        #[derive(Clone)]
        enum Reply {
            Json(Value),
            Raw(StatusCode, String),
            Redirect(StatusCode, String),
        }

        struct Server {
            base: url::Url,
            replies: Arc<Mutex<BTreeMap<String, Reply>>>,
            seen: Arc<Mutex<Vec<(String, HeaderMap)>>>,
            task: tokio::task::JoinHandle<()>,
        }

        impl Drop for Server {
            fn drop(&mut self) {
                self.task.abort();
            }
        }

        impl Server {
            async fn start(responses: BTreeMap<String, Value>) -> Self {
                let replies: Arc<Mutex<BTreeMap<_, _>>> = Arc::new(Mutex::new(
                    responses
                        .into_iter()
                        .map(|(k, v)| (k, Reply::Json(v)))
                        .collect(),
                ));
                let seen = Arc::new(Mutex::new(vec![]));
                let (saved_replies, saved_seen) = (replies.clone(), seen.clone());
                let router = Router::new().fallback(move |request: axum::extract::Request| {
                    let path = request.uri().path_and_query().unwrap().to_string();
                    assert_eq!(request.method(), "GET");
                    saved_seen
                        .lock()
                        .unwrap()
                        .push((path.clone(), request.headers().clone()));
                    let reply = path
                        .strip_prefix(PREFIX)
                        .and_then(|p| saved_replies.lock().unwrap().get(p).cloned())
                        .unwrap_or_else(|| {
                            Reply::Raw(StatusCode::BAD_REQUEST, "unexpected path".into())
                        });
                    async move {
                        match reply {
                            Reply::Json(value) => axum::Json(value).into_response(),
                            Reply::Raw(status, body) => (status, body).into_response(),
                            Reply::Redirect(status, location) => {
                                (status, [(header::LOCATION, location)], "").into_response()
                            }
                        }
                    }
                });
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                let base = url::Url::parse(&format!(
                    "http://{}{PREFIX}",
                    listener.local_addr().unwrap()
                ))
                .unwrap();
                let task =
                    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
                Self {
                    base,
                    replies,
                    seen,
                    task,
                }
            }

            fn github(&self, token: Option<String>) -> GitHub {
                let mut github =
                    GitHub::new(&RequestsGitHubApiBase::parse(None).unwrap(), token).unwrap();
                // Only the test fixture bypasses HTTPS, avoiding certificates
                // and external traffic. It uses the production client/policy.
                github.base = self.base.clone();
                github
            }
        }

        #[test]
        fn direct_and_proxy_requests_preserve_identity_query_and_sensitive_header() {
            let token = marker();
            for raw in [
                None,
                Some("https://api.nyxid.ai/api/v1/proxy/s/api-github"),
                Some("https://api.nyxid.ai/api/v1/proxy/s/api-github/"),
            ] {
                let base = RequestsGitHubApiBase::parse(raw).unwrap();
                for credential in [None, Some(token.clone())] {
                    let github = GitHub::new(&base, credential.clone()).unwrap();
                    for path in [
                        format!(
                            "/repos/{REQUEST_REPOSITORY}/issues?state=all&sort=updated&direction=desc&per_page=100&page=2"
                        ),
                        format!(
                            "/repos/{PROOF_REPOSITORY}/git/trees/{}?recursive=1",
                            "a".repeat(40)
                        ),
                        format!("/repos/{CURATION_REPOSITORY}"),
                        format!("/repos/{LIBRARY}/pulls/30294"),
                    ] {
                        let request = github.request(&path).unwrap().build().unwrap();
                        assert_eq!(
                            request.url().as_str(),
                            format!("{}{path}", base.url().as_str().trim_end_matches('/'))
                        );
                        assert_eq!(request.method(), "GET");
                        let auth = request.headers().get(header::AUTHORIZATION);
                        if let Some(token) = &credential {
                            assert_eq!(auth.unwrap().to_str().unwrap(), format!("Bearer {token}"));
                            assert!(auth.unwrap().is_sensitive());
                        } else {
                            assert!(auth.is_none());
                        }
                    }
                    for path in [
                        "https://other.test/repos/mathesis-papers/contribute",
                        "//other.test/repos/mathesis-papers/contribute",
                        "/repos/other/repository/issues",
                        "/repos/mathesis-papers/contribute-other/issues",
                        "/repos/mathesis-papers/contribute/../../../other",
                        "/repos/mathesis-papers/contribute/%2e%2e/other",
                        "/repos/mathesis-papers/contribute/%2fother",
                        "/repos/mathesis-papers/contribute/\\other",
                        "/repos/mathesis-papers/contribute//other",
                        "/repos/mathesis-papers/contribute#fragment",
                        "/repos/mathesis-papers/contribute\n",
                    ] {
                        assert!(github.request(path).is_err(), "{path}");
                    }
                }
            }
        }

        #[tokio::test]
        async fn credential_files_fail_closed_and_invalid_headers_are_redacted() {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("credential");
            let path = file.to_str().unwrap();
            assert!(read_token(None).await.unwrap().is_none());
            assert!(read_token(Some("")).await.unwrap().is_none());
            assert!(read_token(Some(path)).await.is_err());
            tokio::fs::write(&file, " \n").await.unwrap();
            assert!(read_token(Some(path)).await.is_err());
            let token = marker();
            tokio::fs::write(&file, format!("{token}\n")).await.unwrap();
            assert_eq!(read_token(Some(path)).await.unwrap(), Some(token.clone()));
            for invalid in [
                String::new(),
                format!("{token}\r\nInjected: value"),
                format!("{token} extra"),
            ] {
                let error =
                    GitHub::new(&RequestsGitHubApiBase::parse(None).unwrap(), Some(invalid))
                        .err()
                        .unwrap();
                assert!(!error.contains(&token));
                assert_eq!(error, "shared request Bearer credential is invalid");
            }
        }

        #[tokio::test]
        async fn authenticated_and_anonymous_pages_use_the_same_selected_prefix() {
            let path = format!("/repos/{REQUEST_REPOSITORY}/issues?state=all");
            let first = format!("{path}&per_page=100&page=1");
            let second = format!("{path}&per_page=100&page=2");
            let server = Server::start(BTreeMap::from([
                (
                    first.clone(),
                    Value::Array((1..=100).map(|n| json!({"number": n})).collect()),
                ),
                (second.clone(), json!([{"number":101}])),
            ]))
            .await;
            for credential in [None, Some(marker())] {
                server.seen.lock().unwrap().clear();
                let rows = server
                    .github(credential.clone())
                    .pages(&path)
                    .await
                    .unwrap();
                assert_eq!(rows.len(), 101);
                let seen = server.seen.lock().unwrap();
                assert_eq!(
                    seen.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>(),
                    [format!("{PREFIX}{first}"), format!("{PREFIX}{second}")]
                );
                for (_, headers) in seen.iter() {
                    assert_eq!(
                        headers[header::USER_AGENT],
                        "Mathesis/1.0 (canonical formalization requests)"
                    );
                    assert_eq!(
                        headers
                            .get(header::AUTHORIZATION)
                            .and_then(|h| h.to_str().ok()),
                        credential
                            .as_ref()
                            .map(|t| format!("Bearer {t}"))
                            .as_deref()
                    );
                }
            }
            server.seen.lock().unwrap().clear();
            server
                .replies
                .lock()
                .unwrap()
                .insert(second, Reply::Raw(StatusCode::FORBIDDEN, String::new()));
            assert!(server.github(Some(marker())).pages(&path).await.is_err());
            assert_eq!(server.seen.lock().unwrap().len(), 2);
        }

        #[tokio::test]
        async fn redirects_and_http_errors_never_retry_or_forward_credentials() {
            let server = Server::start(BTreeMap::new()).await;
            let other = Server::start(BTreeMap::new()).await;
            let path = format!("/repos/{PROOF_REPOSITORY}/git/ref/heads/main");
            let github = server.github(Some(marker()));
            for status in [
                StatusCode::MOVED_PERMANENTLY,
                StatusCode::FOUND,
                StatusCode::SEE_OTHER,
                StatusCode::TEMPORARY_REDIRECT,
                StatusCode::PERMANENT_REDIRECT,
            ] {
                for location in [
                    format!("{}{path}", server.base),
                    format!("{}/outside", server.base.origin().ascii_serialization()),
                    format!("{}{path}", other.base),
                ] {
                    server.seen.lock().unwrap().clear();
                    server
                        .replies
                        .lock()
                        .unwrap()
                        .insert(path.clone(), Reply::Redirect(status, location));
                    assert!(github.get(&path).await.is_err());
                    assert_eq!(server.seen.lock().unwrap().len(), 1);
                    assert!(other.seen.lock().unwrap().is_empty());
                }
            }
            for status in [
                StatusCode::UNAUTHORIZED,
                StatusCode::FORBIDDEN,
                StatusCode::TOO_MANY_REQUESTS,
                StatusCode::INTERNAL_SERVER_ERROR,
            ] {
                server.seen.lock().unwrap().clear();
                server
                    .replies
                    .lock()
                    .unwrap()
                    .insert(path.clone(), Reply::Raw(status, marker()));
                assert!(github.get(&path).await.is_err());
                assert_eq!(server.seen.lock().unwrap().len(), 1);
            }
            let request_path = format!("/repos/{REQUEST_REPOSITORY}/issues");
            server.replies.lock().unwrap().insert(
                request_path.clone(),
                Reply::Raw(StatusCode::NOT_FOUND, String::new()),
            );
            assert!(github.get(&request_path).await.is_err());
            // Existing narrowly scoped missing-evidence behavior stays intact.
            for path in [
                format!("/repos/{LIBRARY}/pulls/1"),
                format!("/repos/{CURATION_REPOSITORY}/git/ref/heads/main"),
            ] {
                server.replies.lock().unwrap().insert(
                    path.clone(),
                    Reply::Raw(StatusCode::NOT_FOUND, String::new()),
                );
                assert!(github.get(&path).await.unwrap().is_null());
            }
        }

        #[tokio::test]
        async fn proxied_source_bound_refresh_is_atomic_on_transport_and_digest_failure() {
            use mathesis_core::{memory::MemoryStores, policy::Policy, ports::SystemClock};
            let (registry, evidence, issues) = source_fixture();
            let responses = association_github(&registry, Some(&evidence), &issues, true)
                .responses
                .unwrap();
            let page_sha = responses
                .values()
                .find_map(|value| {
                    value["tree"]
                        .as_array()?
                        .iter()
                        .find(|row| row["path"] == "curation/page-001.json")?["sha"]
                        .as_str()
                })
                .unwrap();
            let page_path = format!("/repos/{PROOF_REPOSITORY}/git/blobs/{page_sha}");
            let mut damaged_page = responses[&page_path].clone();
            damaged_page["content"] = base64::engine::general_purpose::STANDARD
                .encode(vec![b'x'; damaged_page["size"].as_u64().unwrap() as usize])
                .into();
            let server = Server::start(responses).await;
            let github = server.github(Some(marker()));
            let stores = Arc::new(MemoryStores::default());
            let app = App::new(
                stores.ports(Arc::new(SystemClock), Arc::new(crate::latex::LatexReader)),
                Policy::default(),
                BTreeSet::new(),
            );
            let set = BTreeSet::new();
            refresh_from(&app, &github, &set, &set).await.unwrap();
            let saved = app.shared_formalization_requests().await.unwrap();
            assert_eq!(saved.requests.len(), issues.len());
            assert!(saved.requests.iter().all(|r| r.comments.is_empty()));
            assert!(saved.requests.iter().all(|r| {
                r.url
                    .starts_with(&format!("https://github.com/{REQUEST_REPOSITORY}/issues/"))
            }));
            assert!(
                saved
                    .requests
                    .iter()
                    .any(|r| r.contribution_target.is_some())
            );
            assert!(saved.requests.iter().any(|r| {
                r.lean_source
                    .as_ref()
                    .is_some_and(|url| url.contains("/Solution.lean"))
            }));
            assert!(
                saved
                    .requests
                    .iter()
                    .all(|r| r.state == "claimed" && r.claimants[0].login == "participant")
            );

            let first = format!("/repos/{PROOF_REPOSITORY}");
            let original = server.replies.lock().unwrap()[&first].clone();
            for reply in [
                Reply::Raw(StatusCode::FORBIDDEN, marker()),
                Reply::Raw(StatusCode::TOO_MANY_REQUESTS, marker()),
                Reply::Raw(StatusCode::SERVICE_UNAVAILABLE, marker()),
                Reply::Raw(StatusCode::OK, "not JSON".into()),
                Reply::Redirect(StatusCode::FOUND, format!("{}{first}", server.base)),
            ] {
                server.seen.lock().unwrap().clear();
                server.replies.lock().unwrap().insert(first.clone(), reply);
                assert!(refresh_from(&app, &github, &set, &set).await.is_err());
                assert_eq!(server.seen.lock().unwrap().len(), 1);
                assert_eq!(app.shared_formalization_requests().await.unwrap(), saved);
            }
            server.replies.lock().unwrap().insert(first, original);
            server
                .replies
                .lock()
                .unwrap()
                .insert(page_path, Reply::Json(damaged_page));
            assert!(
                refresh_from(&app, &github, &set, &set)
                    .await
                    .unwrap_err()
                    .contains("digest mismatch")
            );
            assert_eq!(app.shared_formalization_requests().await.unwrap(), saved);
        }
    }

    fn source_fixture() -> (Value, Value, Vec<Value>) {
        let mut registry: Value = serde_json::from_str(include_str!(
            "../../../verifier/tests/fixtures/source-bindings/targets.json"
        ))
        .unwrap();
        let evidence: Value = serde_json::from_str(include_str!(
            "../../../verifier/tests/fixtures/source-bindings/source-bindings.json"
        ))
        .unwrap();
        let candidate: Value = serde_json::from_str(include_str!(
            "../../../verifier/tests/fixtures/source-bindings/candidate-563.json"
        ))
        .unwrap();
        // Source-bound transport fixture only. Admission of the real #563
        // fixed statement is separate from proving it; this fixture is neither.
        registry["targets"]["request-563"] = candidate["target"].clone();
        registry["targets"]["request-563"]["state"] = "ready".into();
        let mut issues: Vec<Value> = evidence["bindings"].as_object().unwrap().values().map(|b| {
            json!({"number":b["request"],"title":b["canonical_input"]["title"],"body":b["canonical_input"]["body"]})
        }).collect();
        issues.push(
            serde_json::from_str(include_str!(
                "../../../verifier/tests/fixtures/source-bindings/issue-563.json"
            ))
            .unwrap(),
        );
        for issue in &mut issues {
            issue["state"] = "open".into();
            issue["updated_at"] = "2026-11-29T00:00:00Z".into();
            issue["user"] = json!({"login":"original-requester","type":"User"});
            issue["assignees"] = json!([]);
        }
        (registry, evidence, issues)
    }

    fn association_github(
        registry: &Value,
        evidence: Option<&Value>,
        issues: &[Value],
        activity: bool,
    ) -> GitHub {
        let revision = "a".repeat(40);
        let mut tree = vec![];
        let mut responses = BTreeMap::new();
        let mut add = |path: &str, value: &Value, index: usize| {
            let bytes = serde_json::to_vec(value).unwrap();
            let sha = format!("{index:040x}");
            tree.push(
                json!({"path":path,"type":"blob","mode":"100644","sha":sha,"size":bytes.len()}),
            );
            responses.insert(format!("/repos/{PROOF_REPOSITORY}/git/blobs/{sha}"), json!({"sha":sha,"size":bytes.len(),"encoding":"base64","content":base64::engine::general_purpose::STANDARD.encode(&bytes)}));
            bytes
        };
        add("targets.json", registry, 1);
        if let Some(evidence) = evidence {
            add("source-bindings.json", evidence, 2);
        }
        // Simulate the previously faulty producer retagging old admitted reviews
        // with *current* issue hashes. The consumer must independently refuse it.
        let curated = Value::Array(issues.iter().map(|i| {
            let n = i["number"].as_u64().unwrap();
            let t = &registry["targets"][format!("request-{n}")];
            json!({"request":n,"request_kind":"formalization","source_digest":mathesis_verifier::source_binding::canonical_digest(i["title"].as_str().unwrap(),i["body"].as_str().unwrap()),"statement":t["review"]["source_statement"],"motivation":"Prior admitted mathematical motivation.","known_evidence":t["review"]["correspondence"],"credit":t["review"]["scope"],"references":[],"state":if [735,737].contains(&n) {"proof_submitted"} else {"fixed_target"},"basis":"existing_admitted_target","gaps":[],"translations":{}})
        }).collect());
        let page = add("curation/page-001.json", &curated, 3);
        add(
            "curation/index.json",
            &json!({"schema":"mathesis.request-curation.v1","queue":REQUEST_REPOSITORY,"records":issues.len(),"pages":[{"path":"curation/page-001.json","bytes":page.len(),"sha256":mathesis_verifier::digest(std::str::from_utf8(&page).unwrap()),"records":issues.len()}]}),
            4,
        );
        for n in [735, 737] {
            tree.push(json!({"path":format!("proofs/request-{n}/Solution.lean"),"type":"blob","mode":"100644"}));
        }
        responses.insert(
            format!("/repos/{PROOF_REPOSITORY}/git/ref/heads/main"),
            json!({"object":{"sha":revision}}),
        );
        responses.insert(
            format!("/repos/{PROOF_REPOSITORY}/git/trees/{revision}?recursive=1"),
            json!({"truncated":false,"tree":tree}),
        );
        responses.insert(
            format!("/repos/{PROOF_REPOSITORY}"),
            json!({"full_name":PROOF_REPOSITORY,"id":PROOF_REPOSITORY_ID,"default_branch":"main"}),
        );
        responses.insert(format!("/repos/{CURATION_REPOSITORY}"), Value::Null);
        responses.insert(format!("/repos/{REQUEST_REPOSITORY}/issues?state=all&sort=updated&direction=desc&per_page=100&page=1"), json!(issues));
        let comments: Vec<_> = if activity {
            issues.iter().map(|i| {
            let n = i["number"].as_u64().unwrap();
            json!({"id":n,"issue_url":format!("{API}/repos/{REQUEST_REPOSITORY}/issues/{n}"),"user":{"login":"participant","type":"User"},"body":"/claim","created_at":"2026-11-29T01:00:00Z","updated_at":"2026-11-29T01:00:00Z"})
        }).collect()
        } else {
            vec![]
        };
        responses.insert(format!("/repos/{REQUEST_REPOSITORY}/issues/comments?sort=created&direction=asc&per_page=100&page=1"), json!(comments));
        GitHub {
            responses: Some(responses),
            ..GitHub::new(&RequestsGitHubApiBase::parse(None).unwrap(), None).unwrap()
        }
    }

    fn priority_fixture(registry: &Value, evidence: &Value) -> Value {
        let target = &registry["targets"]["request-563"];
        let source = mathesis_verifier::source_binding::resolve(registry, Some(evidence)).unwrap()
            ["request-563"]
            .source_digest
            .clone()
            .unwrap();
        json!({"schema":mathesis_verifier::priority::SCHEMA,"targets":{"request-563":{
            "request":563,"target_digest":target["target_digest"],"canonical_source_digest":source,"priority":"start_here",
            "why":{"en":"The coefficient congruence supplies the integral triangular construction.","zh":"系数同余为后续逐项构造提供整除基础，适合熟悉形式幂级数的贡献者。"},
            "dependencies":[],"prerequisites":{"en":["Integer formal power series and coefficient extraction"],"zh":["整数形式幂级数、系数提取与整除证明"]},
            "effort":{"en":"A complete coefficient proof including composite and endpoint cases.","zh":"完整系数同余证明，必须覆盖合数与两个端点；不是预计工时。"}
        }}})
    }

    fn priority_github(
        registry: &Value,
        evidence: &Value,
        issues: &[Value],
        revision: &str,
        sidecar: Option<&Value>,
    ) -> GitHub {
        let mut github = association_github(registry, Some(evidence), issues, false);
        let responses = github.responses.as_mut().unwrap();
        let mut tree = responses
            .remove(&format!(
                "/repos/{PROOF_REPOSITORY}/git/trees/{}?recursive=1",
                "a".repeat(40)
            ))
            .unwrap();
        if let Some(value) = sidecar {
            let bytes = serde_json::to_vec(value).unwrap();
            let sha =
                mathesis_verifier::digest(std::str::from_utf8(&bytes).unwrap())[..40].to_owned();
            tree["tree"].as_array_mut().unwrap().push(json!({"path":mathesis_verifier::priority::FILE,"type":"blob","mode":"100644","sha":sha,"size":bytes.len()}));
            responses.insert(format!("/repos/{PROOF_REPOSITORY}/git/blobs/{sha}"), json!({"sha":sha,"size":bytes.len(),"encoding":"base64","content":base64::engine::general_purpose::STANDARD.encode(&bytes)}));
        }
        responses.insert(
            format!("/repos/{PROOF_REPOSITORY}/git/ref/heads/main"),
            json!({"object":{"sha":revision}}),
        );
        responses.insert(
            format!("/repos/{PROOF_REPOSITORY}/git/trees/{revision}?recursive=1"),
            tree,
        );
        github
    }

    fn with_completed_proof(mut github: GitHub) -> GitHub {
        let revision = "a".repeat(40);
        let tag = format!("proof-pr-7-{revision}");
        let responses = github.responses.as_mut().unwrap();
        responses.insert(format!("/repos/{REQUEST_REPOSITORY}/issues/comments?sort=created&direction=asc&per_page=100&page=1"), json!([{
            "id":735,"issue_url":format!("{API}/repos/{REQUEST_REPOSITORY}/issues/735"),
            "user":{"login":"porting-bot","type":"Bot"},
            "body":format!("https://github.com/{LIBRARY}/pull/1"),
            "created_at":"2026-11-29T01:00:00Z","updated_at":"2026-11-29T01:00:00Z"
        }]));
        responses.insert(format!("/repos/{LIBRARY}/pulls/1"), json!({
            "merged":true,"merge_commit_sha":"b".repeat(40),"merged_at":"2026-11-29T02:00:00Z",
            "user":{"login":"porting-bot","id":43,"type":"Bot"},
            "body":format!("Shared request: https://github.com/{REQUEST_REPOSITORY}/issues/735\nMathesis proof contribution: https://github.com/{PROOF_REPOSITORY}/pull/7\nMathesis proof revision: {revision}")
        }));
        responses.insert(format!("/repos/{PROOF_REPOSITORY}/pulls/7"), json!({
            "merged":true,"head":{"sha":revision},"base":{"repo":{"full_name":PROOF_REPOSITORY,"id":PROOF_REPOSITORY_ID}},
            "body":format!("Shared request: https://github.com/{REQUEST_REPOSITORY}/issues/735"),
            "user":{"login":"formalizer","id":42,"type":"User"}
        }));
        let mut historical = accepted_proof_record(735);
        historical["contribution"]["identity"]["repository"] = json!(PROOF_ORIGIN_REPOSITORY);
        historical["execution"]["run_url"] = json!(format!(
            "https://github.com/{PROOF_ORIGIN_REPOSITORY}/actions/runs/8"
        ));
        responses.insert(
            format!("/repos/{PROOF_REPOSITORY}/releases/tags/{tag}"),
            json!({
                "author":{"login":"github-actions[bot]","type":"Bot"},"tag_name":tag,
                "html_url":format!("https://github.com/{PROOF_REPOSITORY}/releases/tag/{tag}"),
                "body":historical.to_string()
            }),
        );
        responses.insert(
            format!("/repos/{PROOF_REPOSITORY}/actions/runs/8"),
            json!({
                "id":8,"workflow_id":9,"event":"pull_request_target","conclusion":"success",
                "path":".github/workflows/proof.yml","head_sha":revision,
                "repository":{"full_name":PROOF_REPOSITORY,"id":PROOF_REPOSITORY_ID},
                "html_url":format!("https://github.com/{PROOF_REPOSITORY}/actions/runs/8")
            }),
        );
        github
    }

    #[tokio::test]
    async fn reviewed_paper_export_reference_survives_production_refresh_without_integrator_credit()
    {
        let (registry, evidence, mut issues) = source_fixture();
        issues.iter_mut().find(|i| i["number"] == 735).unwrap()["state"] = "closed".into();
        let revision = "a".repeat(40);
        let digest = "c".repeat(64);
        let mut github = with_completed_proof(priority_github(
            &registry, &evidence, &issues, &revision, None,
        ));
        let key = format!("/repos/{LIBRARY}/pulls/1");
        let body = format!(
            "Shared request: https://github.com/{REQUEST_REPOSITORY}/issues/735\nMathesis proof contribution: https://github.com/fixture-owner/example/pull/55\nMathesis proof revision: {revision}\nMathesis proof receipt SHA-256: {digest}"
        );
        github.responses.as_mut().unwrap().get_mut(&key).unwrap()["body"] = json!(body);
        let excluded = BTreeSet::new();
        let eligible = BTreeSet::from(["porting-bot".into()]);
        let snapshot = fetch_from(
            &github,
            &SharedRequestsSnapshot::default(),
            &excluded,
            &eligible,
        )
        .await
        .unwrap();
        let completed = &snapshot
            .requests
            .iter()
            .find(|row| row.number == 735)
            .unwrap()
            .completions[0];
        assert_eq!(completed.contributor.login, "porting-bot");
        assert!(!completed.ranked);
        assert!(completed.proof_origin.is_none());
        let reference = completed.paper_export.as_ref().unwrap();
        assert_eq!(reference.repository, "fixture-owner/example");
        assert_eq!(reference.pull_request, 55);
        assert_eq!(reference.revision, revision);
        assert_eq!(reference.receipt_sha256, digest);
        assert!(snapshot.leaderboard(false).is_empty());
        let replay = fetch_from(&github, &snapshot, &excluded, &eligible)
            .await
            .unwrap();
        assert_eq!(
            replay
                .requests
                .iter()
                .find(|row| row.number == 735)
                .unwrap()
                .completions,
            std::slice::from_ref(completed)
        );
        assert!(
            paper_export_reference(&body.replace("receipt SHA-256:", "receipt link:")).is_none()
        );
        assert!(paper_export_reference(&body.replace("/pull/55", "/pull/55?untrusted")).is_none());
        assert!(paper_export_reference(&format!("{body}\n{body}")).is_none());
        assert!(
            paper_export_reference("https://github.com/fixture-owner/example/pull/55").is_none()
        );
    }

    #[test]
    fn paper_export_route_words_keep_exact_original_repository_and_receipt() {
        let cases: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/paper-route-links.json"
        )))
        .unwrap();
        for pair in cases["repositories"].as_array().unwrap() {
            for repository in pair.as_array().unwrap() {
                let repository = repository.as_str().unwrap();
                let body = format!(
                    "Mathesis proof contribution: https://github.com/{repository}/pull/55\nMathesis proof revision: {}\nMathesis proof receipt SHA-256: {}",
                    "b".repeat(40),
                    "c".repeat(64)
                );
                let reference = paper_export_reference(&body).unwrap();
                assert_eq!(reference.repository, repository);
                assert_eq!(reference.pull_request, 55);
                assert_eq!(reference.revision, "b".repeat(40));
                assert_eq!(reference.receipt_sha256, "c".repeat(64));
                assert_eq!(paper_export_reference(&body), Some(reference.clone()));
                let mut proof: PaperTargetProof = serde_json::from_value(json!({
                    "contributor":{"id":7,"login":"fixture","url":"https://github.com/fixture","agent":false},
                    "pull_url":format!("https://github.com/{repository}/pull/55"),
                    "proof_url":"","receipt_url":format!("https://github.com/{repository}/releases/tag/paper-proof-pr-55-{}", reference.revision),"receipt_sha256":reference.receipt_sha256,
                    "run_url":"","checked_at":"2026-11-30T00:10:00Z","outcome":"proved",
                    "original_receipt":{"identity":{"repository":repository,"pull_request":55,"head":reference.revision}},
                    "original_plan_sha256":"","original_record_sha256":"","original_kernel_sha256":"","execution":{}
                })).unwrap();
                assert!(reference.matches(&proof));
                proof.original_receipt["identity"]["repository"] =
                    json!(format!("{repository}-copy"));
                assert!(!reference.matches(&proof));
                for route in [
                    "/pull/55?foreign",
                    "/pull/55#foreign",
                    "/extra/pull/55",
                    "/pull/55/pull/56",
                ] {
                    assert!(
                        paper_export_reference(&body.replace("/pull/55", route)).is_none(),
                        "{repository}: {route}"
                    );
                }
                assert!(paper_export_reference(&format!("{body}\n{body}")).is_none());
            }
        }
    }

    #[tokio::test]
    async fn durable_cached_refresh_publishes_edits_and_withdraws_optional_priorities() {
        use mathesis_core::{memory::MemoryStores, policy::Policy, ports::SystemClock};
        use std::sync::Arc;

        let (registry, evidence, mut issues) = source_fixture();
        issues.iter_mut().find(|i| i["number"] == 735).unwrap()["state"] = "closed".into();
        let original_sources = serde_json::to_vec(&(&registry, &evidence, &issues)).unwrap();
        let sidecar = priority_fixture(&registry, &evidence);
        let mut edited = sidecar.clone();
        let entry = &mut edited["targets"]["request-563"];
        entry["priority"] = "next".into();
        entry["why"] = json!({"en":"The coefficient lemma supports the integral recursive construction.","zh":"此系数引理为后续整系数递归构造提供基础。"});
        entry["prerequisites"] = json!({"en":["Coefficient extraction and integer divisibility"],"zh":["系数提取以及整数整除的基础知识"]});
        entry["effort"] = json!({"en":"Prove every coefficient case before applying the construction.","zh":"应用构造之前，需要证明每个系数情形。"});
        let stores = Arc::new(MemoryStores::default());
        let app = App::new(
            stores.ports(Arc::new(SystemClock), Arc::new(crate::latex::LatexReader)),
            Policy::default(),
            BTreeSet::new(),
        );
        let set = BTreeSet::new();
        let initial_revision = "a".repeat(40);
        let github = with_completed_proof(priority_github(
            &registry,
            &evidence,
            &issues,
            &initial_revision,
            None,
        ));
        refresh_from(&app, &github, &set, &set).await.unwrap();
        let baseline = app.shared_formalization_requests().await.unwrap();
        assert!(baseline.requests.iter().all(|r| r.priority.is_none()));
        assert!(
            baseline
                .requests
                .iter()
                .find(|r| r.number == 563)
                .unwrap()
                .contribution_target
                .is_some()
        );
        let completed = baseline.requests.iter().find(|r| r.number == 735).unwrap();
        assert_eq!(completed.completions.len(), 1);
        assert_eq!(completed.completions[0].contributor.id, Some(42));
        assert!(completed.completions[0].ranked);
        assert_eq!(
            completed.completions[0].proof_origin.as_ref().unwrap().url,
            format!("https://github.com/{PROOF_ORIGIN_REPOSITORY}/pull/7")
        );
        assert!(completed.lean_source.is_some());
        let mut previous_revision = baseline.revision;
        // Restore guidance before each optional failure, so stale cached values
        // must be removed, rather than merely staying absent from a fresh row.
        for (step, variant) in [
            "current",
            "edited",
            "missing",
            "restore",
            "target_drift",
            "restore",
            "source_drift",
            "restore",
            "malformed",
            "restore",
            "unavailable",
        ]
        .into_iter()
        .enumerate()
        {
            let revision = format!("{:040x}", step + 1);
            let mut value = if variant == "current" {
                sidecar.clone()
            } else {
                edited.clone()
            };
            match variant {
                "target_drift" => {
                    value["targets"]["request-563"]["target_digest"] = json!("f".repeat(64))
                }
                "source_drift" => {
                    value["targets"]["request-563"]["canonical_source_digest"] =
                        json!("f".repeat(64))
                }
                "malformed" => value["schema"] = json!("unsupported"),
                _ => (),
            }
            let mut github = with_completed_proof(priority_github(
                &registry,
                &evidence,
                &issues,
                &revision,
                (variant != "missing").then_some(&value),
            ));
            if variant == "unavailable" {
                let responses = github.responses.as_mut().unwrap();
                let tree = &responses
                    [&format!("/repos/{PROOF_REPOSITORY}/git/trees/{revision}?recursive=1")];
                let sha = tree["tree"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|e| e["path"] == mathesis_verifier::priority::FILE)
                    .unwrap()["sha"]
                    .as_str()
                    .unwrap();
                let path = format!("/repos/{PROOF_REPOSITORY}/git/blobs/{sha}");
                responses.insert(path, Value::Null);
            }
            refresh_from(&app, &github, &set, &set).await.unwrap();
            let snapshot = app.shared_formalization_requests().await.unwrap();
            assert_eq!(snapshot.revision, previous_revision + 1, "{variant}");
            previous_revision = snapshot.revision;
            let row = snapshot.requests.iter().find(|r| r.number == 563).unwrap();
            assert_eq!(
                row.priority.is_some(),
                ["current", "edited", "restore"].contains(&variant),
                "{variant}"
            );
            if let Some(priority) = &row.priority {
                let expected = &value["targets"]["request-563"];
                assert_eq!(
                    priority.group,
                    expected["priority"].as_str().unwrap(),
                    "{variant}"
                );
                for (language, reading) in [
                    ("en", &priority.reading),
                    ("zh", &priority.translations["zh"]),
                ] {
                    assert_eq!(
                        json!({"why":reading.why,"prerequisites":reading.prerequisites,"effort":reading.effort}),
                        json!({"why":expected["why"][language],"prerequisites":expected["prerequisites"][language],"effort":expected["effort"][language]}),
                        "{variant}, {language}"
                    );
                }
            }
            assert_eq!(snapshot.requests.len(), baseline.requests.len());
            for row in &snapshot.requests {
                let mut expected = baseline
                    .requests
                    .iter()
                    .find(|r| r.number == row.number)
                    .unwrap()
                    .clone();
                // Only immutable Git locators advance with the protected ref.
                // The complete target, environment, source review, submitted
                // proof, receipt and original contributor records stay intact.
                if let Some(target) = &mut expected.contribution_target {
                    target.revision = revision.clone();
                }
                if let Some(source) = &mut expected.lean_source {
                    *source = source.replace(
                        &format!("/blob/{initial_revision}/"),
                        &format!("/blob/{revision}/"),
                    );
                }
                expected.priority = row.priority.clone();
                assert_eq!(row, &expected, "{variant}, request {}", row.number);
            }
        }
        assert_eq!(
            serde_json::to_vec(&(&registry, &evidence, &issues)).unwrap(),
            original_sources
        );
    }

    #[tokio::test]
    async fn transfer_preserves_saved_submitted_source_and_original_credit() {
        let (registry, evidence, issues) = source_fixture();
        let set = BTreeSet::new();
        let github = association_github(&registry, Some(&evidence), &issues, false);
        let mut previous = fetch_from(&github, &SharedRequestsSnapshot::default(), &set, &set)
            .await
            .unwrap();
        let submitted = previous
            .requests
            .iter_mut()
            .find(|row| row.number == 737)
            .unwrap();
        assert!(submitted.admitted_target.is_some());
        let historical = submitted
            .lean_source
            .as_ref()
            .unwrap()
            .replace(PROOF_REPOSITORY, PROOF_ORIGIN_REPOSITORY);
        submitted.lean_source = Some(historical.clone());
        let current = fetch_from(&github, &previous, &set, &set).await.unwrap();
        let row = current
            .requests
            .iter()
            .find(|row| row.number == 737)
            .unwrap();
        assert_eq!(row.lean_source.as_ref(), Some(&historical));
    }

    #[tokio::test]
    async fn protected_priorities_bind_actual_sources_and_optional_failures_keep_targets_and_proofs()
     {
        let (registry, evidence, issues) = source_fixture();
        let original_registry = registry.clone();
        let sidecar = priority_fixture(&registry, &evidence);
        let empty = SharedRequestsSnapshot::default();
        let set = BTreeSet::new();
        let baseline = fetch_from(
            &association_github(&registry, Some(&evidence), &issues, false),
            &empty,
            &set,
            &set,
        )
        .await
        .unwrap();
        for variant in [
            "current",
            "target_drift",
            "source_drift",
            "malformed",
            "unavailable",
            "changed_request",
        ] {
            let mut current_issues = issues.clone();
            if variant == "changed_request" {
                let issue = current_issues
                    .iter_mut()
                    .find(|i| i["number"] == 563)
                    .unwrap();
                issue["body"] = json!(format!(
                    "{}\nA changed source clause.",
                    issue["body"].as_str().unwrap()
                ));
            }
            let mut github = association_github(&registry, Some(&evidence), &current_issues, false);
            let mut value = sidecar.clone();
            match variant {
                "target_drift" => {
                    value["targets"]["request-563"]["target_digest"] = json!("f".repeat(64))
                }
                "source_drift" => {
                    value["targets"]["request-563"]["canonical_source_digest"] =
                        json!("f".repeat(64))
                }
                "malformed" => value["schema"] = json!("unsupported"),
                _ => (),
            }
            let bytes = serde_json::to_vec(&value).unwrap();
            let sha = "e".repeat(40);
            let responses = github.responses.as_mut().unwrap();
            responses.get_mut(&format!("/repos/{PROOF_REPOSITORY}/git/trees/{}?recursive=1", "a".repeat(40))).unwrap()["tree"].as_array_mut().unwrap().push(json!({"path":mathesis_verifier::priority::FILE,"type":"blob","mode":"100644","sha":sha,"size":bytes.len()}));
            responses.insert(format!("/repos/{PROOF_REPOSITORY}/git/blobs/{sha}"), if variant == "unavailable" { Value::Null } else { json!({"sha":sha,"size":bytes.len(),"encoding":"base64","content":base64::engine::general_purpose::STANDARD.encode(&bytes)}) });
            let snapshot = fetch_from(&github, &empty, &set, &set).await.unwrap();
            let row = snapshot.requests.iter().find(|r| r.number == 563).unwrap();
            assert_eq!(row.priority.is_some(), variant == "current", "{variant}");
            for row in &snapshot.requests {
                let before = baseline
                    .requests
                    .iter()
                    .find(|r| r.number == row.number)
                    .unwrap();
                if row.number != 563 || variant != "changed_request" {
                    assert_eq!(
                        row.contribution_target, before.contribution_target,
                        "{variant}"
                    );
                }
                assert_eq!(row.lean_source, before.lean_source, "{variant}");
                assert_eq!(row.completions, before.completions, "{variant}");
            }
        }
        assert_eq!(registry, original_registry);
    }

    #[tokio::test]
    async fn both_import_paths_fence_actual_legacy_and_source_bound_associations_including_submitted_proofs()
     {
        let (registry, evidence, original) = source_fixture();
        let empty = SharedRequestsSnapshot::default();
        let set = BTreeSet::new();
        let baseline = fetch_from(
            &association_github(&registry, Some(&evidence), &original, false),
            &empty,
            &set,
            &set,
        )
        .await
        .unwrap();
        for mutation in [
            "unchanged",
            "claim_comment",
            "title",
            "body",
            "missing",
            "mismatched",
            "missing_candidate",
        ] {
            let mut issues = original.clone();
            let mut evidence = evidence.clone();
            let mut registry = registry.clone();
            if mutation == "missing" {
                evidence = Value::Null;
            }
            for issue in &mut issues {
                let id = format!("request-{}", issue["number"]);
                match mutation {
                    "title" => {
                        issue["title"] = format!(
                            "{}; also prove a different conclusion",
                            issue["title"].as_str().unwrap()
                        )
                        .into()
                    }
                    "body" => {
                        issue["body"] = format!(
                            "{}\nAlso prove a different conclusion.",
                            issue["body"].as_str().unwrap()
                        )
                        .into()
                    }
                    "mismatched" if id != "request-563" => {
                        evidence["bindings"][&id]["target_record_digest"] = "f".repeat(64).into()
                    }
                    "missing_candidate" if id == "request-563" => {
                        registry["targets"][&id]
                            .as_object_mut()
                            .unwrap()
                            .remove("request_source_digest");
                    }
                    _ => (),
                }
            }
            for previous in [&empty, &baseline] {
                let github = association_github(
                    &registry,
                    (!evidence.is_null()).then_some(&evidence),
                    &issues,
                    mutation == "claim_comment",
                );
                let snapshot = fetch_from(&github, previous, &set, &set).await.unwrap();
                for row in &snapshot.requests {
                    let legacy = row.number != 563;
                    let associated = match mutation {
                        "title" | "body" => false,
                        "missing" | "mismatched" => !legacy,
                        "missing_candidate" => legacy,
                        _ => true,
                    };
                    assert_eq!(
                        row.contribution_target.is_some(),
                        associated && ![735, 737].contains(&row.number),
                        "{mutation}, {}, cached={}",
                        row.number,
                        previous.revision > 0
                    );
                    assert_eq!(
                        row.admitted_target
                            .as_ref()
                            .and_then(|binding| binding.toolchain.as_deref()),
                        associated.then(|| baseline
                            .requests
                            .iter()
                            .find(|original| original.number == row.number)
                            .unwrap()
                            .admitted_target
                            .as_ref()
                            .unwrap()
                            .toolchain
                            .as_deref()
                            .unwrap()),
                        "pin retention: {mutation}, {}",
                        row.number
                    );
                    let curated = row.curated_target.as_ref().unwrap();
                    assert_eq!(
                        curated.gaps.is_empty(),
                        associated,
                        "{mutation}, {}",
                        row.number
                    );
                    if !associated {
                        assert_eq!(curated.request_kind, "fixed_target_revision");
                        assert!(curated.statement.is_empty());
                        assert!(
                            curated
                                .known_evidence
                                .contains("Historical admitted statement")
                        );
                    }
                    if [735, 737].contains(&row.number) {
                        assert!(
                            row.lean_source
                                .as_ref()
                                .unwrap()
                                .contains(&format!("proofs/request-{}/Solution.lean", row.number))
                        );
                    }
                    if mutation == "claim_comment" {
                        assert_eq!(row.state, "claimed");
                        assert_eq!(row.claimants[0].login, "participant");
                        // Import preserves canonical activity; the existing
                        // public domain projection hides command-only comments.
                        assert!(row.comments.iter().all(|c| request_command_only(&c.body)));
                    }
                }
            }
        }
    }
    #[tokio::test]
    async fn derived_curation_pins_publication_pages_without_supplying_proof_authority() {
        let revision = "a".repeat(40);
        let rows = json!([{"request":563,"request_kind":"formalization","source_digest":"b".repeat(64),"statement":"Complete source review still required.","motivation":"A coefficient construction.","known_evidence":"A prime-only declaration.","credit":"Original source authors.","references":[],"state":"preparing","basis":"canonical_issue_text","gaps":[],"translations":{}}]);
        let page = serde_json::to_vec_pretty(&rows).unwrap();
        let index = serde_json::to_vec(&json!({"schema":"mathesis.request-curation.v1","queue":REQUEST_REPOSITORY,"records":1,"pages":[{"path":"curation/page-001.json","bytes":page.len(),"sha256":mathesis_verifier::digest(std::str::from_utf8(&page).unwrap()),"records":1}]})).unwrap();
        let index_sha = "c".repeat(40);
        let page_sha = "d".repeat(40);
        let blob = |data: &[u8], sha: &str| json!({"sha":sha,"size":data.len(),"encoding":"base64","content":base64::engine::general_purpose::STANDARD.encode(data)});
        let responses = BTreeMap::from([
            (
                format!("/repos/{CURATION_REPOSITORY}"),
                json!({"default_branch":"main","id":CURATION_REPOSITORY_ID,"full_name":CURATION_REPOSITORY}),
            ),
            (
                format!("/repos/{CURATION_REPOSITORY}/git/ref/heads/main"),
                json!({"object":{"sha":revision}}),
            ),
            (
                format!("/repos/{CURATION_REPOSITORY}/git/trees/{revision}?recursive=1"),
                json!({"truncated":false,"tree":[{"path":"curation/index.json","type":"blob","mode":"100644","sha":index_sha,"size":index.len()},{"path":"curation/page-001.json","type":"blob","mode":"100644","sha":page_sha,"size":page.len()}]}),
            ),
            (
                format!("/repos/{CURATION_REPOSITORY}/git/blobs/{index_sha}"),
                blob(&index, &index_sha),
            ),
            (
                format!("/repos/{CURATION_REPOSITORY}/git/blobs/{page_sha}"),
                blob(&page, &page_sha),
            ),
        ]);
        let mut github = GitHub {
            responses: Some(responses),
            ..GitHub::new(&RequestsGitHubApiBase::parse(None).unwrap(), None).unwrap()
        };
        let curated = fetch_curation(&github).await.unwrap().unwrap();
        assert_eq!(curated[&563].state, "preparing");
        let prepared = PreparedContributions {
            curated,
            ..Default::default()
        };
        assert!(prepared.targets.is_empty());
        assert!(prepared.submitted.is_empty());
        // Mutated immutable page data is refused, never read as a partial inventory.
        github.responses.as_mut().unwrap().insert(
            format!("/repos/{CURATION_REPOSITORY}/git/blobs/{page_sha}"),
            blob(&vec![b'x'; page.len()], &page_sha),
        );
        assert!(
            fetch_curation(&github)
                .await
                .unwrap_err()
                .contains("digest mismatch")
        );
    }

    #[test]
    fn curation_is_bound_to_exact_issue_bytes_and_survives_claim_timestamp_changes() {
        let title = "[Formalization] Coprime exponents";
        let body = "All positive coprime exponents, including composites and one.";
        let row: RequestCuration = serde_json::from_value(serde_json::json!({
            "request":563,"request_kind":"formalization",
            "source_digest":mathesis_verifier::digest(&format!("{title}\n{body}")),
            "statement":body,"motivation":"Supplies an integral coefficient construction.",
            "known_evidence":"A prime-only lemma is insufficient.","credit":"Original authors and sequence poser.",
            "references":["https://example.invalid/pinned-source"],"state":"preparing","basis":"canonical_issue_text",
            "gaps":[{"code":"source_audit","detail":"Independently inspect all clauses."}],"translations":{}
        })).unwrap();
        let mut prepared = PreparedContributions::default();
        prepared.curated.insert(563, row);
        assert!(current_curation(&prepared, 563, title, body).is_some());
        assert!(
            current_curation(
                &prepared,
                563,
                title,
                &format!("{body} An extra conclusion.")
            )
            .is_none()
        );
        assert!(current_curation(&prepared, 563, "Changed title", body).is_none());
    }

    #[test]
    fn original_proof_attribution_requires_merged_source_exact_revision_and_request() {
        let revision = "a".repeat(40);
        let body = format!(
            "Mathesis proof contribution: https://github.com/mathesis-papers/contribute/pull/7\nMathesis proof revision: {revision}\n"
        );
        assert_eq!(proof_origin_reference(&body), Some((7, revision.clone())));
        assert!(proof_origin_reference(&body.replace("/pull/7", "/pull/7?fake")).is_none());
        assert!(proof_origin_reference(&format!("{body}{body}")).is_none());
        let mut source = json!({"merged":true,"head":{"sha":revision},"base":{"repo":{"full_name":PROOF_REPOSITORY,"id":PROOF_REPOSITORY_ID}},
            "body":format!("Shared request: https://github.com/{REQUEST_REPOSITORY}/issues/97"),"user":{"login":"original-formalizer","type":"User"}});
        assert_eq!(
            original_contributor(&source, &revision, 97).unwrap().login,
            "original-formalizer"
        );
        assert!(original_contributor(&source, &"b".repeat(40), 97).is_none());
        assert!(original_contributor(&source, &revision, 970).is_none());
        source["merged"] = json!(false);
        assert!(original_contributor(&source, &revision, 97).is_none());
    }

    fn accepted_proof_record(request: u64) -> Value {
        let revision = "a".repeat(40);
        let mut record = json!({"schema":"mathesis.accepted-proof.v1","contribution":{
            "schema":"mathesis.proof-contribution.v1","request":request,"input_digest":"b".repeat(64),
            "identity":{"repository":PROOF_REPOSITORY,"pull_request":7,"head":revision,"base":"c".repeat(40),"harness_revision":"d".repeat(40),"contributor":"formalizer","contributor_id":42},
            "receipt":{"target_digest":"e".repeat(64),"solution_digest":"f".repeat(64),"verdict":"proved","axioms":[],
                "toolchain":format!("leanprover/lean4:v4.35.0, Mathlib {}","a".repeat(40))}},
            "execution":{"run_id":8,"workflow_id":9,"run_url":format!("https://github.com/{PROOF_REPOSITORY}/actions/runs/8")}});
        record["contribution"]["comparison"] = json!({"backend":"lean-lake-comparator.v1","sandboxed":true,"lean_kernel":true,"nanoda":true,
            "target_digest":"e".repeat(64),"solution_digest":"f".repeat(64),"toolchain":format!("leanprover/lean4:v4.35.0, Mathlib {}","a".repeat(40)),
            "permitted_axioms":mathesis_verifier::STANDARD_AXIOMS,"report_digest":"b".repeat(64)});
        record
    }

    #[test]
    fn accepted_proof_requires_the_actual_target_receipt_and_correct_workflow_execution() {
        let revision = "a".repeat(40);
        let source = json!({"user":{"login":"formalizer","id":42}});
        let mut record = accepted_proof_record(97);
        let release = |record: &Value| json!({"author":{"login":"github-actions[bot]","type":"Bot"},"tag_name":format!("proof-pr-7-{revision}"),"html_url":format!("https://github.com/{PROOF_REPOSITORY}/releases/tag/proof-pr-7-{revision}"),"body":record.to_string()});
        assert!(released_proof(&release(&record), &source, 7, &revision, 97).is_some());
        assert!(released_proof(&release(&record), &source, 7, &revision, 970).is_none());
        let mut run = json!({"id":8,"workflow_id":9,"event":"pull_request_target","conclusion":"success","path":".github/workflows/proof.yml","head_sha":revision,"repository":{"full_name":PROOF_REPOSITORY,"id":PROOF_REPOSITORY_ID},"html_url":format!("https://github.com/{PROOF_REPOSITORY}/actions/runs/8")});
        assert!(proof_execution_matches(&record, &run));
        let mut historical = record.clone();
        historical["contribution"]["identity"]["repository"] = json!(PROOF_ORIGIN_REPOSITORY);
        historical["execution"]["run_url"] = json!(format!(
            "https://github.com/{PROOF_ORIGIN_REPOSITORY}/actions/runs/8"
        ));
        assert!(released_proof(&release(&historical), &source, 7, &revision, 97).is_some());
        assert!(proof_execution_matches(&historical, &run));
        run["repository"]["id"] = json!(1);
        assert!(!proof_execution_matches(&historical, &run));
        run["repository"]["id"] = json!(PROOF_REPOSITORY_ID);
        run["head_sha"] = record["contribution"]["identity"]["base"].clone();
        assert!(!proof_execution_matches(&record, &run));
        run["head_sha"] = json!(revision);
        run["path"] = json!(".github/workflows/unrelated.yml");
        assert!(!proof_execution_matches(&record, &run));
        record["contribution"]["receipt"]["axioms"] = json!(["sorryAx"]);
        assert!(released_proof(&release(&record), &source, 7, &revision, 97).is_none());
        let done = RequestCompletion {
            url: "https://github.com/the-omega-institute/trureturing/pull/1".into(),
            revision: "a".repeat(40),
            merged_at: "2026-11-29T00:00:00Z".parse().unwrap(),
            contributor: RequestContributor {
                id: Some(42),
                login: "formalizer".into(),
                url: "https://github.com/formalizer".into(),
                agent: false,
            },
            ranked: false,
            proof_origin: Some(RequestProofOrigin {
                url: "https://github.com/mathesis-papers/contribute/pull/7".into(),
                revision: revision.clone(),
                receipt_url: format!(
                    "https://github.com/{PROOF_REPOSITORY}/releases/tag/proof-pr-7-{revision}"
                ),
                integrator: RequestContributor {
                    id: None,
                    login: "porting-bot".into(),
                    url: "https://github.com/porting-bot".into(),
                    agent: true,
                },
            }),
            paper_export: None,
        };
        assert!(
            completion_ranked(&done, "author", &BTreeSet::new(), &BTreeSet::new()),
            "new independently checked community contributions do not need a manual allowlist"
        );
        assert!(!completion_ranked(
            &done,
            "author",
            &BTreeSet::from(["formalizer".into()]),
            &BTreeSet::new()
        ));
        assert!(!completion_ranked(
            &done,
            "formalizer",
            &BTreeSet::new(),
            &BTreeSet::new()
        ));
    }

    #[test]
    fn ready_targets_preserve_exact_public_source_and_reject_digest_drift() {
        let lean = "import Mathlib\ndef wishpool_target_prop : Prop := True\n";
        let mut value = json!({"schema":"mathesis.proof-targets.v1", "environment":{
            "lean_toolchain":"leanprover/lean4:v4.35.0","mathlib_revision":"a".repeat(40)},
            "targets":{"request-97":{"state":"ready","request":97,"lean":lean,"target_digest":mathesis_verifier::digest(lean),"source_url":"https://example.invalid/source", "review":{
                "reviewer":"maintainer","source_statement":"Fixture.","definitions":"None.","hypotheses":"None.","conclusion":"True.","correspondence":"Exact fixture.","scope":"Test only."}}}});
        assert_eq!(
            prepared_targets(&value, &"b".repeat(40), None).unwrap()[&97].lean,
            lean
        );
        value["targets"]["request-97"]["lean"] = json!(format!("{lean} "));
        assert!(prepared_targets(&value, &"b".repeat(40), None).is_err());
    }

    #[test]
    fn submitted_source_is_not_offered_again_and_incomplete_trees_fail_closed() {
        let target = PreparedRequestTarget {
            request_source_digest: None,
            id: "request-97".into(),
            revision: "b".repeat(40),
            lean: String::new(),
            target_digest: String::new(),
            toolchain: String::new(),
            source_url: "https://example.invalid/fixture".into(),
            review: RequestTargetReview {
                reviewer: "fixture".into(),
                source_statement: "Fixture only.".into(),
                definitions: "None.".into(),
                hypotheses: "None.".into(),
                conclusion: "Fixture.".into(),
                correspondence: "No mathematical credit.".into(),
                scope: "Tests only.".into(),
            },
        };
        let targets = BTreeMap::from([(97, target)]);
        let tree = json!({"truncated":false,"tree":[{
            "path":"proofs/request-97/Solution.lean","type":"blob","mode":"100644"
        }]});
        let result = available_targets(targets.clone(), &tree, &"b".repeat(40)).unwrap();
        assert!(result.targets.is_empty());
        assert_eq!(
            result.submitted[&97],
            format!(
                "https://github.com/{PROOF_REPOSITORY}/blob/{}/proofs/request-97/Solution.lean",
                "b".repeat(40)
            )
        );
        let other = json!({"truncated":false,"tree":[{"path":"proofs/request-970/Solution.lean","type":"blob","mode":"100644"}]});
        assert!(
            available_targets(targets.clone(), &other, &"b".repeat(40))
                .unwrap()
                .targets
                .contains_key(&97)
        );
        assert!(
            available_targets(
                targets.clone(),
                &json!({"truncated":true,"tree":[]}),
                &"b".repeat(40)
            )
            .is_err()
        );
        assert!(available_targets(targets, &Value::Null, &"b".repeat(40)).is_err());
    }
    #[test]
    fn repository_comments_stay_in_their_issue_and_keep_chronological_order() {
        let comment = |number, id, created_at| {
            json!({
                "issue_url": format!("{API}/repos/{REQUEST_REPOSITORY}/issues/{number}"),
                "id": id, "created_at": created_at
            })
        };
        let threads = comment_threads(vec![
            comment(2, 3, "2026-11-24T00:00:00Z"),
            comment(1, 2, "2026-11-24T01:00:00Z"),
            comment(1, 1, "2026-11-24T00:00:00Z"),
        ])
        .unwrap();
        assert_eq!(
            threads[&1]
                .iter()
                .map(|c| c["id"].as_u64().unwrap())
                .collect::<Vec<_>>(),
            [1, 2]
        );
        assert_eq!(threads[&2].len(), 1);
        assert!(
            comment_threads(vec![json!({"issue_url": "https://example.test/issues/1"})]).is_err()
        );
        assert!(comment_threads(vec![json!({
            "issue_url": format!("https://api.nyxid.ai/api/v1/proxy/s/api-github/repos/{REQUEST_REPOSITORY}/issues/1")
        })]).is_err());
    }
    #[test]
    fn discussion_keeps_authorship_markdown_and_comment_edits() {
        let comment = json!({"id": 123, "user": {"login": "alice", "type": "User"},
            "body": "A **proof** of $x = x$", "created_at": "2026-11-24T00:00:00Z", "updated_at": "2026-11-24T01:00:00Z"});
        let saved = discussion(std::slice::from_ref(&comment)).unwrap();
        assert_eq!(saved[0].author.login, "alice");
        assert_eq!(saved[0].body, "A **proof** of $x = x$");
        assert!(saved[0].updated_at > saved[0].created_at);
        let mut invalid = comment;
        invalid["user"]["login"] = json!("invalid/link");
        assert!(discussion(&[invalid]).is_err());
    }
    #[test]
    fn claims_are_self_authored_explicit_and_release_does_not_erase_an_assignee() {
        let person = |login| json!({"login":login,"type":"User"});
        let comment = |login, body, at| json!({"user":person(login),"body":body,"created_at":at});
        let issue = json!({"assignees":[person("assigned")]});
        let comments = vec![
            comment("alice", "/claim", "1"),
            comment("bob", "please assign @alice", "2"),
            comment("alice", "/release", "3"),
            comment("assigned", "/unclaim", "4"),
        ];
        assert_eq!(
            claimants(&issue, &comments)
                .iter()
                .map(|p| p.login.as_str())
                .collect::<Vec<_>>(),
            vec!["assigned"]
        );
    }
    #[test]
    fn proof_links_and_backlinks_are_exact_and_repository_scoped() {
        assert_eq!(
            references(
                "trureturing#2 unrelated#4 https://github.com/the-omega-institute/trureturing/pull/42; the-omega-institute/trureturing#31"
            ),
            BTreeSet::from([31, 42])
        );
        assert!(refers_to_request(
            "Fixes the-omega-institute/trureturing-requests#459.",
            459
        ));
        assert!(!refers_to_request(
            "Fixes the-omega-institute/trureturing-requests#4590.",
            459
        ));
        assert!(!refers_to_request("Closes #459", 459));
    }
    #[test]
    fn completion_requires_merged_exact_request_evidence_and_keeps_unranked_credit() {
        let mut pr = json!({"merged":true,"body":"Fixes the-omega-institute/trureturing-requests#459",
            "user":{"login":"external","type":"User"}, "merge_commit_sha":"a".repeat(40), "merged_at":"2026-11-23T00:00:00Z"});
        let excluded = BTreeSet::from(["platform".into()]);
        let eligible = BTreeSet::from([
            "external".into(),
            "author".into(),
            "platform".into(),
            "automation[bot]".into(),
        ]);
        assert!(
            completion(&pr, 32816, 459, "author", &excluded, &eligible)
                .unwrap()
                .ranked
        );
        assert!(completion(&pr, 32816, 4590, "author", &excluded, &eligible).is_none());
        assert!(
            !completion(&pr, 32816, 459, "author", &excluded, &BTreeSet::new())
                .unwrap()
                .ranked,
            "an unresolved author identity cannot earn competitive credit"
        );
        pr["merged"] = json!(false);
        assert!(completion(&pr, 32816, 459, "author", &excluded, &eligible).is_none());
        pr["merged"] = json!(true);
        for login in ["author", "platform"] {
            pr["user"]["login"] = json!(login);
            let done = completion(&pr, 32816, 459, "author", &excluded, &eligible).unwrap();
            assert!(!done.ranked);
            assert_eq!(done.contributor.login, login);
        }
        pr["user"]["login"] = json!("automation[bot]");
        assert!(
            completion(&pr, 32816, 459, "author", &excluded, &eligible)
                .unwrap()
                .ranked,
            "verified external people and agents follow the same credit rule"
        );
        pr["merge_commit_sha"] = json!("short");
        assert!(completion(&pr, 32816, 459, "author", &excluded, &eligible).is_none());
    }
}
