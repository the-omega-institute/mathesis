//! Read the public catalog projection. The paper harness and catalog own proof validation.
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::Duration,
};

use chrono::{DateTime, Utc};
use mathesis_core::{
    app::App,
    model::{
        PaperProofEligibility, PaperProofOutcome, PaperProofTarget, PaperTargetKind,
        PaperTargetState, paper_repository_link_tail,
    },
};
use serde::Deserialize;
use tokio::sync::watch;

const MAX_BYTES: usize = 8 * 1024 * 1024;
const POLL: Duration = Duration::from_secs(300);

mod codec;

#[derive(Deserialize)]
struct Feed {
    schema: String,
    generated_at: DateTime<Utc>,
    targets: Vec<PaperProofTarget>,
}

fn hex(value: &str, len: usize) -> bool {
    value.len() == len && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn segment(value: &str) -> bool {
    !matches!(value, "" | "." | "..")
        && value.len() <= 100
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn repo_link(raw: &str, repo: &str, prefix: &str) -> bool {
    raw.strip_prefix(repo)
        .and_then(|path| path.strip_prefix(prefix))
        .is_some_and(|tail| !tail.is_empty() && raw.len() <= 2048)
        && !raw.contains(['\\', '\r', '\n', '\t', '?', '#'])
        && url::Url::parse(raw).is_ok_and(|parsed| {
            parsed.as_str() == raw
                && (prefix == "/tree/" || !parsed.path().to_ascii_lowercase().contains("%2f"))
                && !parsed.path().to_ascii_lowercase().contains("%5c")
        })
}

fn admitted_repository(target: &PaperProofTarget, name: &str) -> bool {
    target.repository_location.as_ref().map_or_else(
        || target.repository_url == format!("https://github.com/{name}"),
        |location| location.continuity.contains(name),
    )
}

fn admitted_link<'a>(raw: &'a str, target: &PaperProofTarget, prefix: &str) -> Option<&'a str> {
    let tail = paper_repository_link_tail(
        raw,
        &target.repository_url,
        target
            .repository_location
            .as_ref()
            .map(|location| &location.continuity),
        prefix,
    )?;
    let repo = &raw[..raw.len() - tail.len() - prefix.len()];
    repo_link(raw, repo, prefix).then_some(tail)
}

fn valid_elaboration(target: &PaperProofTarget) -> bool {
    let Some(evidence) = &target.elaboration else {
        return false;
    };
    let record = &evidence["record"];
    let elaboration = &evidence["original_elaboration"];
    let execution = &record["execution"];
    let run_id = execution["run_id"].as_u64().filter(|id| *id > 0);
    let original_repository = record["repository"].as_str().unwrap_or_default();
    let original_url = format!("https://github.com/{original_repository}");
    record["schema"] == "mathesis.paper-elaboration-evidence.v1"
        && admitted_repository(target, original_repository)
        && record["revision"] == target.registry_revision
        && record["harness_revision"] == target.harness_revision
        && record["elaboration_sha256"]
            .as_str()
            .is_some_and(|v| hex(v, 64))
        && evidence["release_url"]
            == format!(
                "{}/releases/tag/paper-elaboration-{}",
                original_url, target.registry_revision
            )
        && run_id
            .is_some_and(|id| execution["run_url"] == format!("{original_url}/actions/runs/{id}"))
        && execution["run_attempt"].as_u64().is_some_and(|n| n > 0)
        && execution["workflow_id"].as_u64().is_some_and(|n| n > 0)
        && execution["artifact_digest"]
            .as_str()
            .and_then(|v| v.strip_prefix("sha256:"))
            .is_some_and(|v| hex(v, 64))
        && elaboration["schema"] == "mathesis.target-elaboration.v1"
        && (elaboration["closed_prop_guard"] == true
            || elaboration["paper_interface_guard"] == true)
        && elaboration["environment"] == target.environment
        && elaboration["environment_files"].is_object()
        && elaboration["targets"][&target.id].as_str() == target.target_sha256.as_deref()
        && elaboration["checked_at"]
            .as_str()
            .is_some_and(|at| at.parse::<DateTime<Utc>>().is_ok())
}

fn parse(bytes: &[u8]) -> Result<Feed, String> {
    let document = codec::decode(bytes)?;
    let mut feed: Feed =
        serde_json::from_value(document).map_err(|_| "invalid paper target feed")?;
    if feed.schema != "mathesis.paper-targets-index.v1" || feed.targets.len() > 10_000 {
        return Err("unsupported paper target feed or target count".into());
    }
    let mut identities = BTreeSet::new();
    let mut primary = BTreeSet::new();
    let mut proof_identities = BTreeSet::new();
    let mut repository_origins = BTreeMap::new();
    for target in &mut feed.targets {
        let repo = &target.repository_url;
        let name = repo
            .strip_prefix("https://github.com/")
            .ok_or("invalid paper repository")?;
        let (owner, slug) = name.split_once('/').ok_or("invalid paper repository")?;
        if let Some(location) = &target.repository_location {
            location.validate(name, &target.registry_revision)?;
        }
        let origin = target
            .repository_location
            .as_ref()
            .map_or(name, |location| {
                location.continuity.origin_repository.as_str()
            });
        if repository_origins
            .insert(name.to_ascii_lowercase(), origin.to_ascii_lowercase())
            .is_some_and(|previous| previous != origin.to_ascii_lowercase())
        {
            return Err("one provider repository cannot project two paper origins".into());
        }
        if !segment(owner)
            || !segment(slug)
            || !segment(&target.id)
            || target.identity != format!("{origin}/{}", target.id)
            || !identities.insert(target.identity.to_ascii_lowercase())
            || target.primary && !primary.insert(origin.to_ascii_lowercase())
            || target.work.is_empty()
            || target.version == 0
            || target.translations.get("en") != Some(&target.reading)
            || !target.translations.contains_key("zh")
            || !hex(&target.source_sha256, 64)
            || !hex(&target.source_blob_sha256, 64)
            || !hex(&target.registry_sha256, 64)
            || !hex(&target.registry_revision, 40)
            || !hex(&target.harness_revision, 40)
            || !admitted_link(&target.source_url, target, "/blob/")
                .and_then(|value| value.split_once('/'))
                .is_some_and(|(rev, _)| hex(rev, 40))
            || target.target_url.as_deref().is_none_or(|url| {
                admitted_link(url, target, "/blob/").is_none_or(|tail| {
                    tail != format!(
                        "{}/lean/targets/{}/Target.lean",
                        target.registry_revision, target.id
                    )
                })
            })
            || target
                .target_sha256
                .as_deref()
                .is_none_or(|value| !hex(value, 64))
            || target.request_alias.as_ref().is_some_and(|alias| {
                alias.request == 0
                    || !hex(&alias.request_source_digest, 64)
                    || target.target_sha256.as_deref() != Some(alias.target_digest.as_str())
            })
        {
            return Err("paper target identity or source is inconsistent".into());
        }
        let solution = format!("lean/proofs/{}/Solution.lean", target.id);
        let open = target.state == PaperTargetState::Ready;
        if open
            && (target.solution_path.as_deref() != Some(solution.as_str())
                || target
                    .contribution_url
                    .as_deref()
                    .is_none_or(|url| !repo_link(url, repo, "/tree/") || !url.ends_with("/lean"))
                || target.admission.is_none()
                || !valid_elaboration(target))
        {
            return Err("ready paper target is missing its admitted participation links".into());
        }
        if !open {
            target.contribution_url = None;
        }
        let source_path = admitted_link(&target.source_url, target, "/blob/")
            .and_then(|value| value.split_once('/'))
            .ok_or("missing paper source revision")?;
        for proof in &mut target.proofs {
            let identity = &proof.original_receipt["identity"];
            let receipt = &proof.original_receipt["receipt"];
            let head = identity["head"].as_str().unwrap_or_default();
            let proof_repository = identity["repository"].as_str().unwrap_or_default();
            let proof_repo = format!("https://github.com/{proof_repository}");
            let same_repository = target.repository_location.as_ref().map_or_else(
                || proof_repository == name,
                |location| location.continuity.contains(proof_repository),
            );
            let pull = identity["pull_request"]
                .as_u64()
                .filter(|n| *n > 0)
                .ok_or("missing paper proof PR")?;
            let run = proof.execution["run_id"]
                .as_u64()
                .filter(|n| *n > 0)
                .ok_or("missing paper proof run")?;
            let login = &proof.contributor.login;
            let login_stem = login.strip_suffix("[bot]").unwrap_or(login);
            let verdict = match proof.outcome {
                PaperProofOutcome::Proved => "proved",
                PaperProofOutcome::Disproved => "disproved",
            };
            if !hex(head, 40)
                || login_stem.is_empty()
                || login.len() > 100
                || !login_stem
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                || proof.contributor.id.filter(|id| *id > 0) != identity["contributor_id"].as_u64()
                || proof.contributor.id.is_none()
                || proof.contributor.url != format!("https://github.com/{login}")
                || identity["contributor"] != *login
                || !same_repository
                || !proof_identities.insert((origin.to_ascii_lowercase(), pull))
                // Original evidence may have been produced by an earlier
                // supported checker. The catalog verifies that original pin.
                || identity["harness_revision"].as_str().is_none_or(|sha| !hex(sha, 40))
                || proof.original_receipt["schema"] != "mathesis.paper-contribution.v1"
                || proof.original_receipt["target"] != target.id
                || proof.original_receipt["kind"]
                    != match target.kind {
                        PaperTargetKind::WrittenResult => "written-result",
                        PaperTargetKind::OpenQuestion => "open-question",
                    }
                || proof.original_receipt["source"]["sha256"] != target.source_blob_sha256
                || proof.original_receipt["source"]["revision"] != source_path.0
                || proof.original_receipt["source"]["locator"] != target.source_location
                || receipt["target_digest"].as_str() != target.target_sha256.as_deref()
                || receipt["verdict"] != verdict
                || receipt["checked_at"]
                    .as_str()
                    .and_then(|s| s.parse::<DateTime<Utc>>().ok())
                    != Some(proof.checked_at)
                || !hex(&proof.receipt_sha256, 64)
                || !hex(&proof.original_plan_sha256, 64)
                || !hex(&proof.original_record_sha256, 64)
                || !hex(&proof.original_kernel_sha256, 64)
                || proof.pull_url != format!("{proof_repo}/pull/{pull}")
                || proof.proof_url != format!("{proof_repo}/blob/{head}/{solution}")
                || proof.receipt_url != format!("{proof_repo}/releases/tag/paper-proof-pr-{pull}-{head}")
                || proof.run_url != format!("{proof_repo}/actions/runs/{run}")
                || proof.execution["run_url"] != proof.run_url
            {
                return Err("inconsistent original paper proof evidence".into());
            }
            // Proof attribution is original evidence. Ranking is computed
            // by Layer 2 from established account and authorship bindings.
            proof.ranked = false;
            proof.ranking_eligibility = PaperProofEligibility::Unknown;
            proof.library_url = None;
        }
        let state = match target.proofs.first().map(|proof| proof.outcome) {
            Some(PaperProofOutcome::Proved) => PaperTargetState::Verified,
            Some(PaperProofOutcome::Disproved) if target.kind == PaperTargetKind::WrittenResult => {
                PaperTargetState::SourceConflict
            }
            Some(PaperProofOutcome::Disproved) => PaperTargetState::Disproved,
            None if target.state == PaperTargetState::Ready => PaperTargetState::Ready,
            None => PaperTargetState::Preparing,
        };
        if target.state != state {
            return Err("paper target state differs from original proof outcome".into());
        }
    }
    Ok(feed)
}

pub(crate) async fn run(app: Arc<App>, mut shutdown: watch::Receiver<bool>, url: String) {
    loop {
        tokio::select! {
            result = async {
                let bytes = super::materials::fetch_public_index(&url, MAX_BYTES).await?;
                let feed = parse(&bytes)?;
                app.replace_paper_target_projection(feed.generated_at, feed.targets).await
                    .map_err(|e| e.to_string())
            } => if let Err(error) = result {
                tracing::warn!(%error, "paper targets retain their previous snapshot");
            },
            _ = shutdown.changed() => break,
        }
        tokio::select! {
            _ = tokio::time::sleep(POLL) => {},
            _ = shutdown.changed() => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};

    const CATALOG_FIXTURE: &[u8] = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/paper-targets-catalog-feed.json"
    ));

    fn replace_fixture_repository(value: &mut Value, old: &str, new: &str) {
        match value {
            Value::String(text) => *text = text.replace(old, new),
            Value::Array(values) => values
                .iter_mut()
                .for_each(|v| replace_fixture_repository(v, old, new)),
            Value::Object(values) => values
                .values_mut()
                .for_each(|v| replace_fixture_repository(v, old, new)),
            _ => {}
        }
    }

    fn route_word_location(origin: &str, current: &str) -> Value {
        let mut packet: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/paper-repository-continuity.json"
        )))
        .unwrap();
        replace_fixture_repository(&mut packet, "fixture-owner/example", origin);
        replace_fixture_repository(
            &mut packet,
            "fixture-owner/10.5281-zenodo.123-readable-title",
            current,
        );
        let digest = format!(
            "{:x}",
            Sha256::digest(packet["anchor_registry"].as_str().unwrap().as_bytes())
        );
        packet["continuity"]["anchor_registry_sha256"] = json!(digest);
        packet["head_continuity"] = json!(serde_json::to_string(&packet["continuity"]).unwrap());
        packet["merged_continuity"] = packet["head_continuity"].clone();
        packet
    }

    #[test]
    fn route_word_legacy_and_migrated_feeds_preserve_source_and_original_receipts() {
        let cases: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/paper-route-links.json"
        )))
        .unwrap();
        for pair in cases["repositories"].as_array().unwrap() {
            let origin = pair[0].as_str().unwrap();
            let current = pair[1].as_str().unwrap();
            for path in cases["source_paths"].as_array().unwrap() {
                let mut feed = proof_feed();
                replace_fixture_repository(&mut feed, "fixture-owner/example", origin);
                feed["targets"][0]["source_url"] = json!(format!(
                    "https://github.com/{origin}/blob/{}/{path}",
                    "b".repeat(40),
                    path = path.as_str().unwrap()
                ));
                let load = |value: &Value| parse(&serde_json::to_vec(value).unwrap());
                let original = load(&feed).unwrap().targets.remove(0);
                // B1: the ordinary fixture-owner/blob manuscript/source.tex
                // case must reach both the source revision and proof checks.
                assert_eq!(original.proofs.len(), 1);
                let mut preparing = feed.clone();
                preparing["targets"][0]["state"] = json!("preparing");
                preparing["targets"][0]["proofs"] = json!([]);
                assert!(load(&preparing).is_ok());
                feed["targets"][0]["repository_url"] =
                    json!(format!("https://github.com/{current}"));
                feed["targets"][0]["repository_location"] = route_word_location(origin, current);
                let migrated = load(&feed).unwrap().targets.remove(0);
                assert_eq!(migrated.proofs, original.proofs);
                assert_eq!(migrated.source_url, original.source_url);
                assert_eq!(migrated.target_url, original.target_url);
                assert_eq!(migrated.identity, original.identity);
                assert_eq!(migrated.registry_revision, original.registry_revision);
                assert_eq!(migrated.registry_sha256, original.registry_sha256);
                assert_eq!(migrated.environment, original.environment);
                // A separate synthetic later receipt may genuinely originate at
                // the destination; it cannot replace the original winner.
                let mut with_later_proof = feed.clone();
                let mut later = with_later_proof["targets"][0]["proofs"][0].clone();
                replace_fixture_repository(&mut later, origin, current);
                later["original_receipt"]["identity"]["pull_request"] = json!(5);
                later["pull_url"] = json!(format!("https://github.com/{current}/pull/5"));
                later["receipt_url"] = json!(format!(
                    "https://github.com/{current}/releases/tag/paper-proof-pr-5-{}",
                    "f".repeat(40)
                ));
                let receipt = later["original_receipt"].clone();
                with_later_proof["targets"][0]["proofs"]
                    .as_array_mut()
                    .unwrap()
                    .push(later);
                let checked = load(&with_later_proof).unwrap().targets.remove(0);
                assert_eq!(checked.proofs[0], original.proofs[0]);
                assert_eq!(checked.proofs[1].original_receipt, receipt);
                for field in ["source_url", "target_url"] {
                    let mut current_links = feed.clone();
                    replace_fixture_repository(
                        &mut current_links["targets"][0][field],
                        origin,
                        current,
                    );
                    assert!(load(&current_links).is_ok(), "{origin}: {field}");
                    for foreign in [
                        format!("{origin}-copy"),
                        format!("{current}-copy"),
                        format!("{current}/extra"),
                        "foreign/blob".into(),
                    ] {
                        let mut invalid = feed.clone();
                        replace_fixture_repository(
                            &mut invalid["targets"][0][field],
                            origin,
                            &foreign,
                        );
                        assert!(load(&invalid).is_err(), "{origin}: {field}: {foreign}");
                    }
                }
                for field in ["pull_url", "proof_url", "receipt_url", "run_url"] {
                    // Even an admitted destination cannot relabel an origin receipt.
                    for other in [current, "foreign/blob"] {
                        let mut invalid = feed.clone();
                        replace_fixture_repository(
                            &mut invalid["targets"][0]["proofs"][0][field],
                            origin,
                            other,
                        );
                        assert!(load(&invalid).is_err(), "{origin}: {field}: {other}");
                    }
                }
                let mut invalid = feed.clone();
                invalid["targets"][0]["proofs"][0]["original_receipt"]["source"]["revision"] =
                    json!("f".repeat(40));
                assert!(load(&invalid).is_err());
                let mut invalid = feed.clone();
                invalid["targets"][0]["repository_location"] = Value::Null;
                assert!(load(&invalid).is_err());
                for path in [
                    "manuscript%2Fsource.tex",
                    "manuscript%5Csource.tex",
                    "../source.tex",
                    "source.tex?copy",
                    "source.tex#copy",
                ] {
                    let mut invalid = feed.clone();
                    invalid["targets"][0]["source_url"] = json!(format!(
                        "https://github.com/{origin}/blob/{}/{path}",
                        "b".repeat(40)
                    ));
                    assert!(load(&invalid).is_err(), "{path}");
                }
            }
        }
    }

    #[test]
    fn route_word_ready_links_keep_current_tree_and_exact_elaboration_repository() {
        let cases: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/paper-route-links.json"
        )))
        .unwrap();
        for pair in cases["repositories"].as_array().unwrap() {
            let origin = pair[0].as_str().unwrap();
            let current = pair[1].as_str().unwrap();
            let mut feed: Value = serde_json::from_slice(CATALOG_FIXTURE).unwrap();
            replace_fixture_repository(&mut feed, "fixture-owner/example", origin);
            let row = &mut feed["targets"][0];
            let repo = format!("https://github.com/{origin}");
            row["state"] = json!("ready");
            row["solution_path"] = json!("lean/proofs/example/Solution.lean");
            row["admission"] = json!({"fixture":true});
            row["contribution_url"] = json!(format!("{repo}/tree/topic%2Fproof/lean"));
            row["elaboration"] = json!({
                "release_url":format!("{repo}/releases/tag/paper-elaboration-{}", row["registry_revision"].as_str().unwrap()),
                "record":{"schema":"mathesis.paper-elaboration-evidence.v1","repository":origin,
                    "revision":row["registry_revision"],"harness_revision":row["harness_revision"],"elaboration_sha256":"1".repeat(64),
                    "execution":{"run_id":5,"run_attempt":1,"workflow_id":8,"run_url":format!("{repo}/actions/runs/5"),
                        "artifact_digest":format!("sha256:{}", "2".repeat(64))}},
                "original_elaboration":{"schema":"mathesis.target-elaboration.v1","closed_prop_guard":true,
                    "environment":row["environment"],"environment_files":{},"targets":{"example":row["target_sha256"]},
                    "checked_at":"2026-11-30T00:10:00Z"}
            });
            let original = row["elaboration"].clone();
            let load = |value: &Value| parse(&serde_json::to_vec(value).unwrap());
            assert!(load(&feed).is_ok());
            feed["targets"][0]["repository_url"] = json!(format!("https://github.com/{current}"));
            feed["targets"][0]["repository_location"] = route_word_location(origin, current);
            feed["targets"][0]["contribution_url"] = json!(format!(
                "https://github.com/{current}/tree/topic%2Fproof/lean"
            ));
            let migrated = load(&feed).unwrap().targets.remove(0);
            assert_eq!(migrated.elaboration.as_ref(), Some(&original));
            assert_eq!(migrated.state, PaperTargetState::Ready);
            let mut destination_evidence = feed.clone();
            replace_fixture_repository(
                &mut destination_evidence["targets"][0]["elaboration"],
                origin,
                current,
            );
            assert!(load(&destination_evidence).is_ok());
            for foreign in [
                origin.to_owned(),
                format!("{current}-copy"),
                format!("{current}/extra"),
                "foreign/tree".into(),
            ] {
                let mut invalid = feed.clone();
                invalid["targets"][0]["contribution_url"] =
                    json!(format!("https://github.com/{foreign}/tree/main/lean"));
                assert!(load(&invalid).is_err(), "{foreign}");
            }
            for pointer in [
                "/targets/0/elaboration/release_url",
                "/targets/0/elaboration/record/execution/run_url",
            ] {
                let mut invalid = feed.clone();
                replace_fixture_repository(invalid.pointer_mut(pointer).unwrap(), origin, current);
                assert!(load(&invalid).is_err(), "{pointer}");
            }
        }
    }

    #[test]
    fn reads_the_catalog_fixture_with_both_source_digests_and_no_proof_action() {
        let feed = parse(CATALOG_FIXTURE).unwrap();
        let row = &feed.targets[0];
        assert_eq!(row.identity, "fixture-owner/example/example");
        assert_eq!(row.state, PaperTargetState::Preparing);
        assert_eq!(row.translations.len(), 2);
        assert!(row.contribution_url.is_none() && row.proofs.is_empty());
        assert_eq!(row.source_sha256.len(), 64);
        assert_eq!(row.source_blob_sha256.len(), 64);
    }

    #[test]
    fn ready_requires_current_bound_original_elaboration() {
        let mut feed: Value = serde_json::from_slice(CATALOG_FIXTURE).unwrap();
        let row = &mut feed["targets"][0];
        let repo = row["repository_url"].as_str().unwrap().to_owned();
        row["state"] = json!("ready");
        row["solution_path"] = json!("lean/proofs/example/Solution.lean");
        row["contribution_url"] = json!(format!("{repo}/tree/main/lean"));
        row["admission"] = json!({"fixture":true});
        let load = |value: &Value| parse(&serde_json::to_vec(value).unwrap());
        assert!(load(&feed).is_err());
        let row = &mut feed["targets"][0];
        row["elaboration"] = json!({
            "release_url":format!("{repo}/releases/tag/paper-elaboration-{}",row["registry_revision"].as_str().unwrap()),
            "record":{
                "schema":"mathesis.paper-elaboration-evidence.v1",
                "repository":"fixture-owner/example",
                "revision":row["registry_revision"],
                "harness_revision":row["harness_revision"],
                "elaboration_sha256":"1".repeat(64),
                "execution":{"run_id":5,"run_attempt":1,"workflow_id":8,
                    "run_url":format!("{repo}/actions/runs/5"),"artifact_digest":format!("sha256:{}","2".repeat(64))}
            },
            "original_elaboration":{
                "schema":"mathesis.target-elaboration.v1","environment":row["environment"],
                "environment_files":{},"targets":{"example":row["target_sha256"]},
                "closed_prop_guard":true,"checked_at":"2026-11-30T00:10:00Z","scope":"fixture"
            }
        });
        assert!(load(&feed).is_ok());
        for (pointer, changed) in [
            ("/targets/0/elaboration/record/repository", Value::Null),
            (
                "/targets/0/elaboration/record/repository",
                json!("foreign/copied-paper"),
            ),
            (
                "/targets/0/elaboration/record/revision",
                json!("b".repeat(40)),
            ),
            (
                "/targets/0/elaboration/record/harness_revision",
                json!("b".repeat(40)),
            ),
            (
                "/targets/0/elaboration/original_elaboration/environment",
                json!({"other":true}),
            ),
            (
                "/targets/0/elaboration/original_elaboration/targets/example",
                json!("f".repeat(64)),
            ),
            (
                "/targets/0/elaboration/original_elaboration/closed_prop_guard",
                json!(false),
            ),
        ] {
            let mut invalid = feed.clone();
            *invalid.pointer_mut(pointer).unwrap() = changed;
            assert!(load(&invalid).is_err(), "{pointer}");
        }
    }

    fn migrated(feed: &mut Value) {
        let packet: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/paper-repository-continuity.json"
        )))
        .unwrap();
        feed["targets"][0]["repository_url"] = json!(format!(
            "https://github.com/{}",
            packet["continuity"]["current_repository"].as_str().unwrap()
        ));
        feed["targets"][0]["repository_location"] = packet;
    }

    #[test]
    fn migrated_receipt_history_keeps_origin_urls_source_and_credit_identity() {
        let mut feed = proof_feed();
        let original = parse(&serde_json::to_vec(&feed).unwrap())
            .unwrap()
            .targets
            .remove(0);
        migrated(&mut feed);
        let bytes = serde_json::to_vec(&feed).unwrap();
        let first = parse(&bytes).unwrap().targets.remove(0);
        let repeat = parse(&bytes).unwrap().targets.remove(0);
        assert_eq!(first, repeat);
        assert_eq!(first.identity, original.identity);
        assert_eq!(first.proofs, original.proofs);
        assert_eq!(first.source_url, original.source_url);
        assert_eq!(first.target_url, original.target_url);
        assert_eq!(first.registry_revision, original.registry_revision);
        assert_eq!(first.registry_sha256, original.registry_sha256);
        assert_eq!(first.environment, original.environment);
        assert_ne!(first.repository_url, original.repository_url);
        for (path, value) in [
            ("/targets/0/repository_location/repository/id", json!(999)),
            (
                "/targets/0/repository_location/continuity/provider",
                json!("gitlab.com"),
            ),
            (
                "/targets/0/repository_location/checked_revision",
                json!("f".repeat(40)),
            ),
            (
                "/targets/0/proofs/0/original_receipt/identity/repository",
                json!("foreign/copied-paper"),
            ),
            (
                "/targets/0/identity",
                json!("fixture-owner/10.5281-zenodo.123-readable-title/example"),
            ),
            ("/targets/0/repository_location", Value::Null),
        ] {
            let mut invalid = feed.clone();
            *invalid.pointer_mut(path).unwrap() = value;
            assert!(
                parse(&serde_json::to_vec(&invalid).unwrap()).is_err(),
                "{path}"
            );
        }
        let mut duplicate = feed.clone();
        duplicate["targets"][0]["proofs"]
            .as_array_mut()
            .unwrap()
            .push(feed["targets"][0]["proofs"][0].clone());
        assert!(parse(&serde_json::to_vec(&duplicate).unwrap()).is_err());
        // Replacing navigation alone cannot produce an ordinary second identity.
        let mut duplicate = feed.clone();
        duplicate["targets"]
            .as_array_mut()
            .unwrap()
            .push(feed["targets"][0].clone());
        assert!(parse(&serde_json::to_vec(&duplicate).unwrap()).is_err());

        // Synthetic later evidence may name the current location. The old
        // winning packet stays first and byte-for-byte identical in projection.
        let mut with_later_proof = feed.clone();
        let row = &mut with_later_proof["targets"][0];
        let repo = row["repository_url"].as_str().unwrap().to_owned();
        let name = repo.strip_prefix("https://github.com/").unwrap();
        let mut later = row["proofs"][0].clone();
        later["original_receipt"]["identity"]["repository"] = json!(name);
        later["original_receipt"]["identity"]["pull_request"] = json!(5);
        later["pull_url"] = json!(format!("{repo}/pull/5"));
        later["proof_url"] = json!(format!(
            "{repo}/blob/{}/lean/proofs/example/Solution.lean",
            "f".repeat(40)
        ));
        later["receipt_url"] = json!(format!(
            "{repo}/releases/tag/paper-proof-pr-5-{}",
            "f".repeat(40)
        ));
        later["run_url"] = json!(format!("{repo}/actions/runs/5"));
        later["execution"]["run_url"] = later["run_url"].clone();
        row["proofs"].as_array_mut().unwrap().push(later);
        let checked = parse(&serde_json::to_vec(&with_later_proof).unwrap()).unwrap();
        assert_eq!(checked.targets[0].proofs[0], original.proofs[0]);
        assert_eq!(checked.targets[0].proofs.len(), 2);
        let row = &mut with_later_proof["targets"][0];
        row["proofs"][1]["original_receipt"]["identity"]["pull_request"] = json!(4);
        row["proofs"][1]["pull_url"] = json!(format!("{repo}/pull/4"));
        row["proofs"][1]["receipt_url"] = json!(format!(
            "{repo}/releases/tag/paper-proof-pr-4-{}",
            "f".repeat(40)
        ));
        assert!(parse(&serde_json::to_vec(&with_later_proof).unwrap()).is_err());
    }

    #[test]
    fn migrated_ready_target_keeps_its_original_elaboration_packet() {
        let mut feed: Value = serde_json::from_slice(CATALOG_FIXTURE).unwrap();
        let row = &mut feed["targets"][0];
        let repo = row["repository_url"].as_str().unwrap().to_owned();
        row["state"] = json!("ready");
        row["solution_path"] = json!("lean/proofs/example/Solution.lean");
        row["admission"] = json!({"fixture":true});
        row["elaboration"] = json!({
            "release_url":format!("{repo}/releases/tag/paper-elaboration-{}",row["registry_revision"].as_str().unwrap()),
            "record":{"schema":"mathesis.paper-elaboration-evidence.v1","repository":"fixture-owner/example",
                "revision":row["registry_revision"],"harness_revision":row["harness_revision"],"elaboration_sha256":"1".repeat(64),
                "execution":{"run_id":5,"run_attempt":1,"workflow_id":8,"run_url":format!("{repo}/actions/runs/5"),
                    "artifact_digest":format!("sha256:{}","2".repeat(64))}},
            "original_elaboration":{"schema":"mathesis.target-elaboration.v1","closed_prop_guard":true,
                "environment":row["environment"],"environment_files":{},"targets":{"example":row["target_sha256"]},
                "checked_at":"2026-11-30T00:10:00Z"}
        });
        let original = row["elaboration"].clone();
        migrated(&mut feed);
        let row = &mut feed["targets"][0];
        row["contribution_url"] = json!(format!(
            "{}/tree/main/lean",
            row["repository_url"].as_str().unwrap()
        ));
        let parsed = parse(&serde_json::to_vec(&feed).unwrap()).unwrap();
        assert_eq!(parsed.targets[0].elaboration.as_ref(), Some(&original));
        assert_eq!(parsed.targets[0].state, PaperTargetState::Ready);
        assert_eq!(parsed.targets[0].identity, "fixture-owner/example/example");
    }

    fn proof_feed() -> Value {
        let mut feed: Value = serde_json::from_slice(CATALOG_FIXTURE).unwrap();
        let row = &mut feed["targets"][0];
        let repo = row["repository_url"].as_str().unwrap().to_owned();
        let head = "f".repeat(40);
        let timestamp = "2026-11-30T00:10:00Z";
        row["state"] = json!("source_conflict");
        row["proofs"] = json!([{
            "contributor":{"id":7,"login":"example-user","url":"https://github.com/example-user","agent":false},
            "pull_url":format!("{repo}/pull/4"),
            "proof_url":format!("{repo}/blob/{head}/lean/proofs/example/Solution.lean"),
            "receipt_url":format!("{repo}/releases/tag/paper-proof-pr-4-{head}"),
            "receipt_sha256":"1".repeat(64),
            "run_url":format!("{repo}/actions/runs/5"),
            "execution":{"run_id":5,"run_url":format!("{repo}/actions/runs/5")},
            "checked_at":timestamp,"outcome":"disproved","ranked":true,
            "original_receipt":{"schema":"mathesis.paper-contribution.v1","target":"example","kind":"written-result",
                "identity":{"head":head,"pull_request":4,"repository":"fixture-owner/example","contributor_id":7,
                    "contributor":"example-user","harness_revision":row["harness_revision"]},
                "source":{"sha256":row["source_blob_sha256"],"revision":"b".repeat(40),"locator":row["source_location"]},
                "receipt":{"verdict":"disproved","target_digest":row["target_sha256"],"checked_at":timestamp}},
            "original_plan_sha256":"2".repeat(64),"original_record_sha256":"3".repeat(64),"original_kernel_sha256":"4".repeat(64)
        }]);
        feed
    }

    #[test]
    fn joins_ci_evidence_by_exact_target_and_marks_written_negation_as_conflict() {
        let mut feed = proof_feed();
        let row = &mut feed["targets"][0];
        let original_harness = row["harness_revision"].clone();
        let proof = &mut row["proofs"][0];
        proof["github_user"] = json!({"id":7,"login":"example-user","type":"User"});
        proof["original_registry_revision"] = json!("6".repeat(40));
        proof["original_harness_revision"] = original_harness;
        proof["original_environment"] = json!({"historical_profile":"synthetic original"});
        let load = |value: &Value| parse(&serde_json::to_vec(value).unwrap());
        let parsed = load(&feed).unwrap();
        assert_eq!(parsed.targets[0].state, PaperTargetState::SourceConflict);
        assert!(!parsed.targets[0].proofs[0].ranked);
        assert_eq!(
            parsed.targets[0].proofs[0].ranking_eligibility,
            PaperProofEligibility::Unknown
        );
        let mut maintained = feed.clone();
        maintained["targets"][0]["harness_revision"] = json!("a".repeat(40));
        maintained["targets"][0]["proofs"][0]["library_url"] =
            json!("https://github.com/the-omega-institute/trureturing/pull/99");
        let historical = load(&maintained).unwrap();
        for field in [
            "github_user",
            "original_registry_revision",
            "original_harness_revision",
            "original_environment",
        ] {
            assert_eq!(
                serde_json::to_value(&historical.targets[0].proofs[0]).unwrap()[field],
                feed["targets"][0]["proofs"][0][field],
                "{field}"
            );
        }
        assert_eq!(
            historical.targets[0].proofs[0].original_receipt,
            parsed.targets[0].proofs[0].original_receipt
        );
        assert!(historical.targets[0].proofs[0].library_url.is_none());
        for (pointer, changed) in [
            ("/targets/0/state", json!("verified")),
            (
                "/targets/0/proofs/0/original_receipt/target",
                json!("other"),
            ),
            (
                "/targets/0/source_url",
                json!("https://example.invalid/draft"),
            ),
        ] {
            let mut invalid = feed.clone();
            *invalid.pointer_mut(pointer).unwrap() = changed;
            assert!(load(&invalid).is_err(), "{pointer}");
        }
    }
}
