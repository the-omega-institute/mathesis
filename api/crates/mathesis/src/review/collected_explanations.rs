//! Public reading guides use the exact collected source, without manuscript admission.
use super::{
    LeasedJob,
    worker::{Failure, Worker},
};
use async_trait::async_trait;
use mathesis_core::{app::App, model::*, ports::JobLease};
use mathesis_review::{
    ReviewError, ReviewResult,
    advisor::AdvisorInput,
    cma::{RunState, RunStore},
    explanation::{admitted_prompt, collected_input},
};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{sync::Arc, time::Duration};

fn cleanup_pending(progress: &Value) -> bool {
    !progress.is_null()
        && RunState::deserialize(progress)
            .ok()
            .is_none_or(|s| !s.deleted && (s.agent_id.is_some() || s.create_intent.is_some()))
}

pub(super) fn delivered(value: &CollectedExplanation) -> bool {
    value.text.is_some() && !cleanup_pending(&value.progress)
}

pub(super) fn identity(id: &str) -> Option<(&str, u32)> {
    let (work, version) = id.strip_prefix("collected:")?.rsplit_once(':')?;
    Some((work, version.parse().ok()?))
}

// Public author names may reorder "Family, Given". Match the CLI on new
// guides, but retain a stored spelling when CMA already admitted those bytes.
fn public_names(input: &mut AdvisorInput, progress: &Value) {
    let public: Vec<_> = input
        .authors
        .iter()
        .map(|s| canonical_author_name(s).into_owned())
        .collect();
    if input.authors == public {
        return;
    }
    if let Some(digest) = progress["input"].as_str()
        && format!("{:x}", Sha256::digest(admitted_prompt(input, Some(digest)))) == digest
    {
        return;
    }
    input.authors = public;
}

struct CollectionRun {
    app: Arc<App>,
    jobs: Arc<dyn JobLease>,
    job: LeasedJob,
    caller: Caller,
    work: String,
    version: u32,
    key: String,
    revision: tokio::sync::Mutex<Option<u64>>,
}
impl CollectionRun {
    async fn read(&self) -> ReviewResult<CollectedVersion> {
        if !self
            .jobs
            .renew(&self.job)
            .await
            .map_err(|_| ReviewError::PersistenceFence)?
        {
            return Err(ReviewError::PersistenceFence);
        }
        self.app
            .collected_explanation_input(&self.caller, &self.work, self.version)
            .await
            .map_err(|_| ReviewError::PersistenceFence)
    }
}
#[async_trait]
impl RunStore for CollectionRun {
    fn key(&self) -> &str {
        &self.key
    }
    async fn active(&self) -> ReviewResult<bool> {
        Ok(self.read().await?.explanation.text.is_none())
    }
    async fn load(&self) -> ReviewResult<Option<Value>> {
        let value = self.read().await?.explanation;
        *self.revision.lock().await = Some(value.revision);
        Ok((!value.progress.is_null()).then_some(value.progress))
    }
    async fn save(&self, progress: Value) -> ReviewResult<()> {
        let mut value = self.read().await?.explanation;
        let mut expected = self.revision.lock().await;
        if expected.is_some_and(|r| r != value.revision) {
            return Err(ReviewError::PersistenceFence);
        }
        let revision = value.revision;
        value.revision += 1;
        value.progress = progress;
        self.app
            .save_collected_explanation(&self.caller, &self.work, self.version, value, revision)
            .await
            .map_err(|_| ReviewError::PersistenceFence)?;
        *expected = Some(revision + 1);
        Ok(())
    }
}

impl Worker {
    pub(super) async fn collected_explanation_job(&self, job: &LeasedJob) -> Result<bool, Failure> {
        let Some((work, version)) = identity(job.submission.as_str()) else {
            return Err(Failure::Permanent("invalid collection job identity".into()));
        };
        let paper = self
            .app
            .collected_explanation_input(&self.reviewer, work, version)
            .await?;
        if delivered(&paper.explanation) {
            return Ok(false);
        }
        let advisor = self
            .collection_advisor
            .as_ref()
            .ok_or_else(|| Failure::Transient("explanation service unavailable".into()))?;
        let store = CollectionRun {
            app: self.app.clone(),
            jobs: self.jobs.clone(),
            job: job.clone(),
            caller: self.reviewer.clone(),
            work: work.into(),
            version,
            key: format!("mathesis:collection-explanation:{}", paper.id),
            revision: tokio::sync::Mutex::new(None),
        };
        let result = if paper.explanation.text.is_none() {
            if let Some(client) = advisor.managed_client() {
                self.collection_admission(client, &store).await?;
            }
            let source = self.app.collected_file(work, version, "source").await?;
            let mut input = collected_input(
                paper.delivery.paper.title,
                paper.delivery.paper.abstract_text,
                paper
                    .delivery
                    .paper
                    .authors
                    .iter()
                    .map(|a| a.name.clone())
                    .collect(),
                crate::latex::source_text(&source.bytes, &source.filename)
                    .map_err(Failure::Permanent)?,
            );
            public_names(&mut input, &paper.explanation.progress);
            advisor.explain_with_store(&input, &store).await.map(Some)
        } else {
            Ok(None)
        };
        // Lost persistence ownership leaves the original admitted run to its next
        // lease holder. Never cancel that holder's conversation from stale work.
        if matches!(result, Err(ReviewError::PersistenceFence)) {
            return Err(super::worker::model_failure(ReviewError::PersistenceFence));
        }
        if let Ok(Some(output)) = &result {
            self.ensure_lease(job).await?;
            let mut explanation = self
                .app
                .collected_explanation_input(&self.reviewer, work, version)
                .await?
                .explanation;
            // An operator may have delivered the guide while the model was running.
            if explanation.text.is_none() {
                let expected = explanation.revision;
                explanation.revision += 1;
                explanation.text = Some(PlainLanguageText {
                    en: output.en.clone(),
                    zh: output.zh.clone(),
                });
                self.app
                    .save_collected_explanation(
                        &self.reviewer,
                        work,
                        version,
                        explanation,
                        expected,
                    )
                    .await?;
            }
        }
        // An already delivered guide can still own a stopping agent. Keep the same
        // job and conversation until actual deletion, including after worker restart.
        if let Some(client) = advisor.managed_client()
            && let Err(error) = client.cancel(&store).await
        {
            tracing::warn!(%error, "collection explanation cleanup remains owned");
        }
        let saved = store
            .read()
            .await
            .map_err(super::worker::model_failure)?
            .explanation;
        if cleanup_pending(&saved.progress) {
            self.jobs.defer(job, Duration::from_secs(30)).await?;
            return Ok(true);
        }
        // A late model error cannot invalidate an operator delivery.
        if saved.text.is_none() {
            result.map_err(super::worker::model_failure)?;
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_author_spelling_matches_new_guides_and_preserves_admitted_bytes() {
        let mut input = collected_input(
            "A note".into(),
            "An abstract".into(),
            vec!["Smith, Jane".into()],
            "Source".into(),
        );
        let digest = format!("{:x}", Sha256::digest(admitted_prompt(&input, None)));
        public_names(&mut input, &serde_json::json!({"input":digest}));
        assert_eq!(input.authors, ["Smith, Jane"]);
        public_names(&mut input, &Value::Null);
        assert_eq!(input.authors, ["Jane Smith"]);
        // Old worker prompts used the insertion order of serde_json::Value.
        let original = serde_json::json!({
            "kind": input.kind, "title": input.title, "abstract": input.abstract_text,
            "authors": input.authors, "statements": input.statements, "source": input.text,
        });
        assert!(admitted_prompt(&input, None).ends_with(&original.to_string()));
    }
}
