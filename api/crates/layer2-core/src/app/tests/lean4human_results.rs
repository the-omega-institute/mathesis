use super::prepared_targets::{SourceReader, encoded, fixture};
use super::*;
use crate::ports::{MaterialsStore, SolvingStore};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

const PRODUCER: &str = "https://papers.trureturing.org/lean4human-results-index.json";
const ORIGINAL_BASELINE: &str = "1111111111111111111111111111111111111111";

/// The collected paper `a-note` v1 and an administrator. `prepare` also imports the
/// fixture's source-joined preparation, which retains its origin for late results.
async fn world(prepare: bool) -> (World, Caller, PreparedPaperTarget) {
    let mut w = World::new().await;
    w.app = App::with_internal_accounts(
        w.stores
            .ports(Arc::new(SystemClock), Arc::new(SourceReader)),
        Policy::default(),
        BTreeSet::from(["admin".into()]),
        20,
        BTreeSet::from(["publisher".into()]),
    );
    let publisher = w.person("publisher", &[]).await;
    let admin = w.person("admin", &[]).await;
    let (delivery, pdf, source) = super::collected::package(1);
    w.app
        .collect_pre_reviewed(&publisher, delivery, pdf, source)
        .await
        .unwrap();
    let feed = fixture();
    if prepare {
        assert_eq!(
            w.app
                .reconcile_prepared_targets_index(&encoded(&feed))
                .await
                .unwrap(),
            1
        );
    }
    let target = serde_json::from_value(feed["targets"][0].clone()).unwrap();
    (w, admin, target)
}

fn evidence(url: &str, value: Vec<u8>) -> Value {
    json!({"url":url,"sha256":archive_sha256(&value),"bytes":value.len(),"base64":STANDARD.encode(value)})
}

/// One producer entry for `target` whose public response bytes replay to the receiver
/// binding at `baseline`. It passes the same byte-replay validator the worker applies.
fn result_feed(target: &PreparedPaperTarget, baseline: &str, proved: bool) -> Value {
    let mut f: Value = serde_json::from_slice(
        &STANDARD
            .decode(
                include_str!("../../../../../fixtures/lean4human-results-index.json.base64").trim(),
            )
            .unwrap(),
    )
    .unwrap();
    let o = &mut f["entries"][0]["observation"];
    let row = serde_json::to_value(target).unwrap();
    for field in [
        "identity",
        "work",
        "version",
        "archive_sha256",
        "source",
        "repository",
        "target",
    ] {
        o["origin"][field] = row[field].clone();
    }
    o["origin"]["package_sha256"] = row["package"]["sha256"].clone();
    o["origin"]["entry_fingerprint"] = json!(canonical_research_digest(&row));
    let h = archive_sha256(target.identity.as_bytes());
    let mut key = h.as_bytes()[..32].to_vec();
    key[12] = b'8';
    key[16] = b'8';
    let h = String::from_utf8(key).unwrap();
    o["origin"]["idempotency_key"] = json!(format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    ));
    let request = json!({"leanStatement":target.target.lean,"targetRegistration":{"authors":target.source.authors},"source":"Exact public source"});
    let bytes = encoded(&request);
    o["origin"]["request_sha256"] = json!(archive_sha256(&bytes));
    o["origin"]["request_base64"] = json!(STANDARD.encode(bytes));
    let receipt = json!({"id":o["origin"]["publication_id"],"problemId":o["receiver"]["problem_id"],"publishedBy":o["origin"]["subject"],"content":request,"stage":"ready","repository":{"id":o["receiver"]["repository_id"]}});
    let bytes = encoded(&receipt);
    o["origin"]["publication_receipt"] =
        json!({"sha256":archive_sha256(&bytes),"base64":STANDARD.encode(bytes)});
    o["receiver"]["target_sha256"] = json!(target.target.sha256);
    o["receiver"]["environment"] = json!(target.target.environment);
    o["receiver"]["baseline_sha"] = json!(baseline);
    let problem = o["receiver"]["problem_id"].as_str().unwrap();
    let repo = o["receiver"]["repository_url"].as_str().unwrap();
    let api = format!("https://lean4human.org/api/v1/problems/{problem}");
    let raw = format!("https://raw.githubusercontent.com/lean4human/{problem}/{baseline}");
    let status = if proved { "proved" } else { "unproved" };
    let proofs = if proved {
        json!([{"verdict":"proved","proofSha":"9".repeat(40),"proofUrl":format!("{repo}/commit/{}","9".repeat(40)),"runId":"42","runAttempt":1,"runUrl":format!("{repo}/actions/runs/42/attempts/1"),"pullRequestNumber":"7","pullRequestUrl":format!("{repo}/pull/7"),"author":{"githubId":"1234","login":"OriginalSolver"}}])
    } else {
        json!([])
    };
    let p = json!({"problemId":problem,"status":status,"leanStatement":target.target.lean,"repository":{"id":o["receiver"]["repository_id"],"url":repo},"target":{"id":"proposition","digest":target.target.sha256,"baselineSha":baseline,"sourcePath":"lean/targets/proposition/Target.lean","proofPath":"lean/proofs/proposition/Solution.lean"}});
    let registry = json!({"environment":target.target.environment,"targets":{"proposition":{"target_digest":target.target.sha256,"state":"ready"}}});
    o["evidence"] = json!([
        evidence(&api, encoded(&p)),
        evidence(&format!("{raw}/lean/targets.json"), encoded(&registry)),
        evidence(
            &format!("{raw}/lean/targets/proposition/Target.lean"),
            target.target.lean.as_bytes().to_vec()
        ),
        evidence(
            &format!("{api}/proofs"),
            encoded(&json!({"status":status,"proofs":proofs,"nextCursor":null}))
        ),
        evidence(&api, encoded(&p))
    ]);
    o["proofs"] = proofs;
    o["reported_status"] = json!(status);
    f["entries"][0]["observation_sha256"] =
        json!(canonical_research_digest(&f["entries"][0]["observation"]));
    f["entries"][0]["last_checked_at"] = json!(1000 + i64::from(proved));
    parse_lean4human_results_index(&encoded(&f)).unwrap();
    f
}

fn binding(feed: &Value) -> Lean4HumanDeliveryBinding {
    let o = &feed["entries"][0]["observation"];
    Lean4HumanDeliveryBinding {
        producer: PRODUCER.into(),
        origin: o["origin"].clone(),
        receiver: o["receiver"].clone(),
    }
}

#[tokio::test]
async fn configured_producer_binds_an_exactly_matching_retained_preparation_once() {
    let (w, admin, target) = world(true).await;
    let queued = w.stores.queued().await;
    let feed = result_feed(&target, ORIGINAL_BASELINE, false);
    let hash = feed["entries"][0]["observation_sha256"].as_str().unwrap();
    assert_eq!(
        w.app
            .reconcile_lean4human_results(PRODUCER, &encoded(&feed))
            .await
            .unwrap(),
        1
    );
    let saved = w.stores.load_lean4human_results().await.unwrap();
    assert_eq!(saved.deliveries[&target.identity], binding(&feed));
    assert_eq!(
        saved.automatic_deliveries[&target.identity].observation_sha256,
        hash
    );
    assert!(saved.quarantine.is_empty());
    assert!(
        w.app
            .lean4human_result_quarantine(&admin)
            .await
            .unwrap()
            .is_empty()
    );
    // The same report is inert: no second binding, marker, observation or revision.
    w.app
        .reconcile_lean4human_results(PRODUCER, &encoded(&feed))
        .await
        .unwrap();
    assert_eq!(w.stores.load_lean4human_results().await.unwrap(), saved);

    let progress = w
        .app
        .prepared_source_external_progress("a-note", None)
        .await
        .unwrap();
    assert_eq!(progress.len(), 1);
    let row = &progress[0];
    assert_eq!(row["producer"], PRODUCER);
    assert_eq!(row["delivery_binding"]["admission"], "automatic");
    assert_eq!(row["delivery_binding"]["observation_sha256"], hash);
    assert_eq!(row["observation"]["origin"]["identity"], target.identity);
    assert_eq!(
        row["observation"]["receiver"]["problem_id"],
        "L4H-20261209-120000-ABCD-ResultFixture"
    );
    assert_eq!(row["observation"]["reported_status"], "unproved");
    // A binding is an external-delivery identity, never proof admission or credit.
    assert_eq!(
        row["observation"]["evidence_kind"],
        "receiver_public_report"
    );
    assert!(row["observation"]["kernel_receipt"].is_null());
    assert_eq!(row["observation"]["mathesis_proof_admission"], false);
    assert_eq!(row["observation"]["mathesis_credit"], false);

    // A later proved report of the same binding is matched with its native attribution.
    let proved = result_feed(&target, ORIGINAL_BASELINE, true);
    assert_eq!(
        w.app
            .reconcile_lean4human_results(PRODUCER, &encoded(&proved))
            .await
            .unwrap(),
        1
    );
    let progress = w
        .app
        .prepared_source_external_progress("a-note", Some(1))
        .await
        .unwrap();
    assert_eq!(progress.len(), 1);
    assert_eq!(progress[0]["observation"]["reported_status"], "proved");
    assert_eq!(
        progress[0]["proof_reports"][0]["proof"]["author"]["login"],
        "OriginalSolver"
    );
    assert_eq!(progress[0]["delivery_binding"]["admission"], "automatic");
    let after = w.stores.load_lean4human_results().await.unwrap();
    assert_eq!(after.deliveries, saved.deliveries);
    assert_eq!(after.automatic_deliveries, saved.automatic_deliveries);
    // No job, Lean attempt or paper-owned proof target follows from any of this.
    assert_eq!(w.stores.queued().await, queued);
    assert!(w.stores.all().await.unwrap().is_empty());
    assert!(
        w.stores
            .load_paper_targets()
            .await
            .unwrap()
            .targets
            .is_empty()
    );
}

#[tokio::test]
async fn a_later_report_with_another_receiver_or_producer_never_replaces_the_binding() {
    let (w, admin, target) = world(true).await;
    let feed = result_feed(&target, ORIGINAL_BASELINE, false);
    w.app
        .reconcile_lean4human_results(PRODUCER, &encoded(&feed))
        .await
        .unwrap();
    let saved = w.stores.load_lean4human_results().await.unwrap();
    let progress = w
        .app
        .prepared_source_external_progress("a-note", None)
        .await
        .unwrap();

    let moved = result_feed(&target, &"2".repeat(40), true);
    assert_ne!(
        moved["entries"][0]["observation"]["receiver"],
        feed["entries"][0]["observation"]["receiver"]
    );
    assert_eq!(
        w.app
            .reconcile_lean4human_results(PRODUCER, &encoded(&moved))
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        w.app
            .reconcile_lean4human_results(
                "https://other.example/lean4human-results-index.json",
                &encoded(&feed)
            )
            .await
            .unwrap(),
        0
    );
    let after = w.stores.load_lean4human_results().await.unwrap();
    assert_eq!(after.deliveries, saved.deliveries);
    assert_eq!(after.automatic_deliveries, saved.automatic_deliveries);
    assert_eq!(after.observations, saved.observations);
    assert_eq!(after.latest, saved.latest);
    assert!(after.proof_reports.is_empty());
    let quarantine = w.app.lean4human_result_quarantine(&admin).await.unwrap();
    assert_eq!(quarantine.len(), 2);
    assert!(
        quarantine
            .iter()
            .all(|q| q["reason"] == "unadmitted_or_mismatched_delivery")
    );
    assert_eq!(
        w.app
            .prepared_source_external_progress("a-note", None)
            .await
            .unwrap(),
        progress
    );
    // Staff cannot replace the saved binding with the quarantined one either.
    assert!(matches!(
        w.app
            .admit_lean4human_delivery(&admin, AuthenticationMethod::CookieSession, binding(&moved))
            .await,
        Err(CoreError::Conflict(_))
    ));
    assert_eq!(w.stores.load_lean4human_results().await.unwrap(), after);
}

#[tokio::test]
async fn unknown_or_mismatched_origins_and_unconfigured_producers_stay_quarantined() {
    // No source-joined preparation retains this origin.
    let (w, admin, target) = world(false).await;
    let feed = result_feed(&target, ORIGINAL_BASELINE, false);
    assert_eq!(
        w.app
            .reconcile_lean4human_results(PRODUCER, &encoded(&feed))
            .await
            .unwrap(),
        0
    );
    let saved = w.stores.load_lean4human_results().await.unwrap();
    assert!(saved.deliveries.is_empty() && saved.automatic_deliveries.is_empty());
    assert!(saved.observations.is_empty() && saved.latest.is_empty());
    let quarantine = w.app.lean4human_result_quarantine(&admin).await.unwrap();
    assert_eq!(quarantine.len(), 1);
    assert_eq!(
        quarantine[0]["reason"],
        "unknown_or_mismatched_original_source"
    );
    assert!(
        w.app
            .prepared_source_external_progress("a-note", None)
            .await
            .unwrap()
            .is_empty()
    );

    // A retained preparation whose reported origin differs in one field is not bound.
    let (w, admin, target) = world(true).await;
    let mut mismatch = result_feed(&target, ORIGINAL_BASELINE, false);
    mismatch["entries"][0]["observation"]["origin"]["package_sha256"] = json!("0".repeat(64));
    mismatch["entries"][0]["observation_sha256"] = json!(canonical_research_digest(
        &mismatch["entries"][0]["observation"]
    ));
    assert_eq!(
        w.app
            .reconcile_lean4human_results(PRODUCER, &encoded(&mismatch))
            .await
            .unwrap(),
        0
    );
    // A producer that is not an HTTPS index creates no binding for a known origin.
    let feed = result_feed(&target, ORIGINAL_BASELINE, false);
    assert_eq!(
        w.app
            .reconcile_lean4human_results("http://papers.example/index.json", &encoded(&feed))
            .await
            .unwrap(),
        0
    );
    let saved = w.stores.load_lean4human_results().await.unwrap();
    assert!(saved.deliveries.is_empty() && saved.automatic_deliveries.is_empty());
    let mut reasons: Vec<_> = w
        .app
        .lean4human_result_quarantine(&admin)
        .await
        .unwrap()
        .into_iter()
        .map(|q| q["reason"].as_str().unwrap().to_owned())
        .collect();
    reasons.sort();
    assert_eq!(
        reasons,
        [
            "unadmitted_or_mismatched_delivery",
            "unknown_or_mismatched_original_source"
        ]
    );
}

#[tokio::test]
async fn staff_admission_equal_to_an_automatic_binding_is_idempotent() {
    let (w, admin, target) = world(true).await;
    let viewer = w.person("viewer", &[]).await;
    let feed = result_feed(&target, ORIGINAL_BASELINE, false);
    w.app
        .reconcile_lean4human_results(PRODUCER, &encoded(&feed))
        .await
        .unwrap();
    let saved = w.stores.load_lean4human_results().await.unwrap();
    assert!(saved.quarantine.is_empty());
    // The report was never quarantined; an equal staff admission is still accepted.
    for _ in 0..2 {
        w.app
            .admit_lean4human_delivery(&admin, AuthenticationMethod::CookieSession, binding(&feed))
            .await
            .unwrap();
    }
    assert_eq!(w.stores.load_lean4human_results().await.unwrap(), saved);
    assert!(
        saved
            .automatic_deliveries
            .contains_key(target.identity.as_str())
    );
    // The route keeps its administrator and browser-session requirements.
    assert!(matches!(
        w.app
            .admit_lean4human_delivery(&admin, AuthenticationMethod::Bearer, binding(&feed))
            .await,
        Err(CoreError::Forbidden(_))
    ));
    assert!(
        w.app
            .admit_lean4human_delivery(&viewer, AuthenticationMethod::CookieSession, binding(&feed))
            .await
            .is_err()
    );
    assert!(w.app.lean4human_result_quarantine(&viewer).await.is_err());
    let mut other = binding(&feed);
    other.receiver["baseline_sha"] = json!("2".repeat(40));
    assert!(matches!(
        w.app
            .admit_lean4human_delivery(&admin, AuthenticationMethod::CookieSession, other)
            .await,
        Err(CoreError::Conflict(_))
    ));
    assert_eq!(w.stores.load_lean4human_results().await.unwrap(), saved);
}

#[tokio::test]
async fn histories_saved_before_automatic_binding_load_and_keep_staff_admission() {
    let (w, admin, target) = world(true).await;
    let feed = result_feed(&target, ORIGINAL_BASELINE, false);
    let entry = &feed["entries"][0];
    let hash = entry["observation_sha256"].as_str().unwrap();
    // The stored shape before this field existed: a quarantined validated report of
    // a retained preparation, with no `automatic_deliveries` key.
    let current = w.stores.load_lean4human_results().await.unwrap();
    let mut old = serde_json::to_value(&current).unwrap();
    assert!(
        old.as_object_mut()
            .unwrap()
            .remove("automatic_deliveries")
            .is_some()
    );
    old["revision"] = json!(current.revision + 1);
    old["quarantine"][format!("{}/{hash}", target.identity)] =
        json!({"producer":PRODUCER,"entry":entry,"reason":"unadmitted_or_mismatched_delivery"});
    let old: Lean4HumanResults = serde_json::from_value(old).unwrap();
    assert!(old.automatic_deliveries.is_empty());
    w.stores
        .replace_lean4human_results(&old, current.revision)
        .await
        .unwrap();

    w.app
        .admit_lean4human_delivery(&admin, AuthenticationMethod::CookieSession, binding(&feed))
        .await
        .unwrap();
    assert_eq!(
        w.app
            .reconcile_lean4human_results(PRODUCER, &encoded(&feed))
            .await
            .unwrap(),
        1
    );
    let saved = w.stores.load_lean4human_results().await.unwrap();
    assert_eq!(saved.deliveries[&target.identity], binding(&feed));
    assert!(saved.automatic_deliveries.is_empty());
    let progress = w
        .app
        .prepared_source_external_progress("a-note", None)
        .await
        .unwrap();
    assert_eq!(
        progress[0]["delivery_binding"],
        json!({"admission":"staff"})
    );

    // The automatic marker is written only together with a new binding.
    let mut relabelled = saved.clone();
    relabelled.revision += 1;
    relabelled.automatic_deliveries.insert(
        target.identity.clone(),
        Lean4HumanAutomaticBinding {
            observation_sha256: hash.into(),
            bound_at: chrono::Utc::now(),
        },
    );
    assert!(
        w.stores
            .replace_lean4human_results(&relabelled, saved.revision)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn source_progress_read_repeats_the_public_source_gate() {
    let (w, _, target) = world(true).await;
    let feed = result_feed(&target, ORIGINAL_BASELINE, false);
    w.app
        .reconcile_lean4human_results(PRODUCER, &encoded(&feed))
        .await
        .unwrap();
    for (work, version) in [("missing", None), ("a-note", Some(2))] {
        assert!(matches!(
            w.app.prepared_source_external_progress(work, version).await,
            Err(CoreError::NotFound { .. })
        ));
    }
    // A later edition: the pinned old version is no longer the current public source,
    // and the original delivery stays attached to the version it was made for.
    let publisher = w.person("publisher", &[]).await;
    let (delivery, pdf, source) = super::collected::package(2);
    w.app
        .collect_pre_reviewed(&publisher, delivery, pdf, source)
        .await
        .unwrap();
    assert!(matches!(
        w.app
            .prepared_source_external_progress("a-note", Some(1))
            .await,
        Err(CoreError::NotFound { .. })
    ));
    assert!(
        w.app
            .prepared_source_external_progress("a-note", Some(2))
            .await
            .unwrap()
            .is_empty()
    );
    let rows = w
        .app
        .prepared_source_external_progress("a-note", None)
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["observation"]["origin"]["version"], 1);
}
