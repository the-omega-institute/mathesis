//! Read-only external progress. Never writes an Attempt, contribution or model job.
use super::App;
use crate::{CoreError, CoreResult, model::*};
use serde_json::{Value, json};

fn admitted_origin(target: &PreparedPaperTarget, origin: &Value) -> bool {
    let row = serde_json::to_value(target).expect("prepared target");
    [
        "identity",
        "work",
        "version",
        "archive_sha256",
        "source",
        "repository",
        "target",
    ]
    .iter()
    .all(|k| row[*k] == origin[*k])
        && row["package"]["sha256"] == origin["package_sha256"]
        && canonical_research_digest(&row) == origin["entry_fingerprint"]
}
impl App {
    pub(super) async fn retain_prepared_origins(
        &self,
        targets: &[PreparedPaperTarget],
    ) -> CoreResult<()> {
        for _ in 0..5 {
            let mut saved = self.ports.materials.load_lean4human_results().await?;
            let before = saved.clone();
            for target in targets {
                saved
                    .prepared
                    .entry(canonical_research_digest(
                        &serde_json::to_value(target).expect("target"),
                    ))
                    .or_insert_with(|| target.clone());
            }
            if saved == before {
                return Ok(());
            }
            saved.revision += 1;
            match self
                .ports
                .materials
                .replace_lean4human_results(&saved, before.revision)
                .await
            {
                Ok(()) => return Ok(()),
                Err(CoreError::StaleRevision { .. } | CoreError::Conflict(_)) => continue,
                Err(e) => return Err(e),
            }
        }
        Err(CoreError::conflict("external progress changed; retry"))
    }
    /// Admission requires an already source-joined preparation and exact native evidence.
    pub async fn admit_lean4human_delivery(
        &self,
        c: &Caller,
        auth: AuthenticationMethod,
        input: Lean4HumanDeliveryBinding,
    ) -> CoreResult<()> {
        c.require(Role::Admin)?;
        if auth != AuthenticationMethod::CookieSession {
            return Err(CoreError::forbidden(
                "delivery binding requires a staff browser session",
            ));
        }
        let url = url::Url::parse(&input.producer)
            .map_err(|_| CoreError::invalid("invalid result producer"))?;
        if url.scheme() != "https"
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(CoreError::invalid("result producer must be an HTTPS index"));
        }
        let mut saved = self.ports.materials.load_lean4human_results().await?;
        let fingerprint = input.origin["entry_fingerprint"]
            .as_str()
            .unwrap_or_default();
        if !saved
            .prepared
            .get(fingerprint)
            .is_some_and(|t| admitted_origin(t, &input.origin))
        {
            return Err(CoreError::conflict(
                "delivery origin is not a retained source-joined preparation",
            ));
        }
        // A report must have passed the native byte replay before it can be selected.
        if !saved.quarantine.values().any(|q| {
            q["producer"] == input.producer
                && q["entry"]["observation"]["origin"] == input.origin
                && q["entry"]["observation"]["receiver"] == input.receiver
        }) {
            return Err(CoreError::conflict(
                "inspect a saved exact native delivery report before admitting its binding",
            ));
        }
        let id = input.origin["identity"]
            .as_str()
            .ok_or_else(|| CoreError::invalid("missing original identity"))?
            .to_owned();
        if let Some(old) = saved.deliveries.get(&id) {
            return if old == &input {
                Ok(())
            } else {
                Err(CoreError::conflict(
                    "original delivery binding is immutable",
                ))
            };
        }
        let expected = saved.revision;
        saved.revision += 1;
        saved.deliveries.insert(id, input);
        self.ports
            .materials
            .replace_lean4human_results(&saved, expected)
            .await
    }
    pub async fn reconcile_lean4human_results(
        &self,
        producer: &str,
        bytes: &[u8],
    ) -> CoreResult<usize> {
        let rows = parse_lean4human_results_index(bytes)?;
        let mut saved = self.ports.materials.load_lean4human_results().await?;
        let before = saved.clone();
        let mut matched = 0;
        for row in rows {
            let observation = &row["observation"];
            let origin = &observation["origin"];
            let id = origin["identity"].as_str().expect("validated identity");
            let hash = row["observation_sha256"].as_str().expect("validated hash");
            let fingerprint = origin["entry_fingerprint"]
                .as_str()
                .expect("validated fingerprint");
            let known = saved
                .prepared
                .get(fingerprint)
                .is_some_and(|t| admitted_origin(t, origin));
            let bound = saved.deliveries.get(id).is_some_and(|b| {
                b.producer == producer
                    && b.origin == *origin
                    && b.receiver == observation["receiver"]
            });
            if !known || !bound {
                saved.quarantine.entry(format!("{id}/{hash}")).or_insert_with(||json!({"producer":producer,"entry":row,"reason":if !known {"unknown_or_mismatched_original_source"}else{"unadmitted_or_mismatched_delivery"}}));
                continue;
            }
            matched += 1;
            saved
                .observations
                .entry(format!("{id}/{hash}"))
                .or_insert_with(|| observation.clone());
            for proof in observation["proofs"].as_array().expect("validated proofs") {
                let key = format!(
                    "{id}/{}",
                    proof["proofSha"].as_str().expect("validated proof SHA")
                );
                // Retain the actual earlier attributed row if a later public read omits it.
                // No synthetic composite proof row or credit is created.
                if saved.proof_reports.get(&key).is_none_or(|old| {
                    old["proof"]["author"].is_null() || !proof["author"].is_null()
                }) {
                    saved.proof_reports.insert(
                        key,
                        json!({"identity":id,"proof":proof,"observation_sha256":hash}),
                    );
                }
            }
            let checked = row["last_checked_at"].as_i64().expect("validated time");
            if saved
                .latest
                .get(id)
                .is_none_or(|r| r.last_checked_at <= checked)
            {
                saved.latest.insert(
                    id.into(),
                    Lean4HumanReadState {
                        observation_sha256: hash.into(),
                        last_read_state: row["last_read_state"]
                            .as_str()
                            .expect("validated read state")
                            .into(),
                        last_checked_at: checked,
                    },
                );
            }
        }
        if saved != before {
            saved.revision += 1;
            self.ports
                .materials
                .replace_lean4human_results(&saved, before.revision)
                .await?;
        }
        Ok(matched)
    }
    pub async fn lean4human_result_quarantine(&self, c: &Caller) -> CoreResult<Vec<Value>> {
        c.require(Role::Admin)?;
        Ok(self
            .ports
            .materials
            .load_lean4human_results()
            .await?
            .quarantine
            .into_values()
            .collect())
    }
    pub async fn preprint_external_progress(&self, id: &str) -> CoreResult<Vec<Value>> {
        let r = self.preprint_release(id).await?;
        self.external_progress_for_work(&r.id).await
    }
    pub async fn project_external_progress(&self, c: &Caller, id: &str) -> CoreResult<Vec<Value>> {
        self.research_project(c, id).await?;
        let mut out = vec![];
        let mut before = None;
        loop {
            let page = self
                .ports
                .exploration
                .releases(Some(id), 100, before)
                .await?;
            for release in page.items {
                out.extend(self.external_progress_for_work(&release.id).await?);
            }
            before = page.next_before;
            if before.is_none() {
                break;
            }
        }
        Ok(out)
    }
    async fn external_progress_for_work(&self, work: &str) -> CoreResult<Vec<Value>> {
        let saved = self.ports.materials.load_lean4human_results().await?;
        let mut out = vec![];
        for (id, state) in &saved.latest {
            let Some(b) = saved
                .deliveries
                .get(id)
                .filter(|b| b.origin["work"] == work)
            else {
                continue;
            };
            let Some(observation) = saved
                .observations
                .get(&format!("{id}/{}", state.observation_sha256))
            else {
                continue;
            };
            // Keep the full exact response evidence and original author/proof links in the read.
            let reports: Vec<_> = saved
                .proof_reports
                .values()
                .filter(|p| p["identity"] == *id)
                .cloned()
                .collect();
            out.push(json!({"proof_reports":reports,"producer":b.producer,"observation_sha256":state.observation_sha256,"observation":observation,"last_read_state":state.last_read_state,"last_checked_at":state.last_checked_at,
                "limits":"Receiver public report; no archived kernel receipt is exposed by these APIs. A complete traversal is not an atomic receiver database snapshot."}));
        }
        Ok(out)
    }
}
