//! Read the public catalog projection. The paper harness and catalog own proof validation.
use std::{collections::BTreeSet, sync::Arc, time::Duration};

use chrono::{DateTime, Utc};
use mathesis_core::{
    app::App,
    model::{
        PaperProofEligibility, PaperProofOutcome, PaperProofTarget, PaperTargetKind,
        PaperTargetState,
    },
};
use serde::Deserialize;
use tokio::sync::watch;

const MAX_BYTES: usize = 8 * 1024 * 1024;
const POLL: Duration = Duration::from_secs(300);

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

fn valid_elaboration(target: &PaperProofTarget, repository: &str) -> bool {
    let Some(evidence) = &target.elaboration else {
        return false;
    };
    let record = &evidence["record"];
    let elaboration = &evidence["original_elaboration"];
    let execution = &record["execution"];
    let run_id = execution["run_id"].as_u64().filter(|id| *id > 0);
    record["schema"] == "mathesis.paper-elaboration-evidence.v1"
        && record["repository"] == repository
        && record["revision"] == target.registry_revision
        && record["harness_revision"] == target.harness_revision
        && record["elaboration_sha256"]
            .as_str()
            .is_some_and(|v| hex(v, 64))
        && evidence["release_url"]
            == format!(
                "{}/releases/tag/paper-elaboration-{}",
                target.repository_url, target.registry_revision
            )
        && run_id.is_some_and(|id| {
            execution["run_url"] == format!("{}/actions/runs/{id}", target.repository_url)
        })
        && execution["run_attempt"].as_u64().is_some_and(|n| n > 0)
        && execution["workflow_id"].as_u64().is_some_and(|n| n > 0)
        && execution["artifact_digest"]
            .as_str()
            .and_then(|v| v.strip_prefix("sha256:"))
            .is_some_and(|v| hex(v, 64))
        && elaboration["schema"] == "mathesis.target-elaboration.v1"
        && elaboration["closed_prop_guard"] == true
        && elaboration["environment"] == target.environment
        && elaboration["environment_files"].is_object()
        && elaboration["targets"][&target.id].as_str() == target.target_sha256.as_deref()
        && elaboration["checked_at"]
            .as_str()
            .is_some_and(|at| at.parse::<DateTime<Utc>>().is_ok())
}

fn parse(bytes: &[u8]) -> Result<Feed, String> {
    let mut feed: Feed = serde_json::from_slice(bytes).map_err(|_| "invalid paper target feed")?;
    if feed.schema != "mathesis.paper-targets-index.v1" || feed.targets.len() > 10_000 {
        return Err("unsupported paper target feed or target count".into());
    }
    let mut identities = BTreeSet::new();
    let mut primary = BTreeSet::new();
    for target in &mut feed.targets {
        let repo = &target.repository_url;
        let name = repo
            .strip_prefix("https://github.com/")
            .ok_or("invalid paper repository")?;
        let (owner, slug) = name.split_once('/').ok_or("invalid paper repository")?;
        if !segment(owner)
            || !segment(slug)
            || !segment(&target.id)
            || target.identity != format!("{name}/{}", target.id)
            || !identities.insert(target.identity.to_ascii_lowercase())
            || target.primary && !primary.insert(name.to_ascii_lowercase())
            || target.work.is_empty()
            || target.version == 0
            || target.translations.get("en") != Some(&target.reading)
            || !target.translations.contains_key("zh")
            || !hex(&target.source_sha256, 64)
            || !hex(&target.source_blob_sha256, 64)
            || !hex(&target.registry_sha256, 64)
            || !hex(&target.registry_revision, 40)
            || !hex(&target.harness_revision, 40)
            || !repo_link(&target.source_url, repo, "/blob/")
            || !target
                .source_url
                .strip_prefix(&format!("{repo}/blob/"))
                .and_then(|value| value.split_once('/'))
                .is_some_and(|(rev, _)| hex(rev, 40))
            || target.target_url.as_deref().is_none_or(|url| {
                url != format!(
                    "{repo}/blob/{}/lean/targets/{}/Target.lean",
                    target.registry_revision, target.id
                )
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
                || !valid_elaboration(target, name))
        {
            return Err("ready paper target is missing its admitted participation links".into());
        }
        if !open {
            target.contribution_url = None;
        }
        let source_path = target
            .source_url
            .strip_prefix(&format!("{repo}/blob/"))
            .and_then(|value| value.split_once('/'))
            .ok_or("missing paper source revision")?;
        for proof in &mut target.proofs {
            let identity = &proof.original_receipt["identity"];
            let receipt = &proof.original_receipt["receipt"];
            let head = identity["head"].as_str().unwrap_or_default();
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
                || identity["repository"] != name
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
                || proof.pull_url != format!("{repo}/pull/{pull}")
                || proof.proof_url != format!("{repo}/blob/{head}/{solution}")
                || proof.receipt_url != format!("{repo}/releases/tag/paper-proof-pr-{pull}-{head}")
                || proof.run_url != format!("{repo}/actions/runs/{run}")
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

    const CATALOG_FIXTURE: &[u8] = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/paper-targets-catalog-feed.json"
    ));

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

    #[test]
    fn joins_ci_evidence_by_exact_target_and_marks_written_negation_as_conflict() {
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
