//! A single durable request per submission step. The member bridge only
//! returns untrusted output. The leased worker still owns completion.
use crate::{
    ReviewError, ReviewResult,
    cma::{MAX_JSON, RunStore, adapters::AgentTransport},
};
use async_trait::async_trait;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub struct Onprem {
    pub model: String,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn invalid(message: &str) -> ReviewError {
    ReviewError::Output(message.into())
}

#[async_trait]
impl AgentTransport for Onprem {
    fn engine(&self) -> &'static str {
        "onprem-codex"
    }
    fn model(&self) -> &str {
        &self.model
    }

    async fn answer(
        &self,
        store: &dyn RunStore,
        prompt: String,
        timeout: Duration,
    ) -> ReviewResult<String> {
        let step = store
            .submission_step()
            .ok_or_else(|| invalid("not a submission review"))?;
        let input = format!("{:x}", Sha256::digest(&prompt));
        if !(1..=3600).contains(&timeout.as_secs()) {
            return Err(invalid("invalid agent budget"));
        }
        let mut state = match store.load().await? {
            Some(s) => s,
            None => {
                if !store.active().await? {
                    return Err(ReviewError::PersistenceFence);
                }
                let deadline = now() + timeout.as_secs() - (timeout.as_secs() / 10).min(60);
                let state = json!({"carrier":"onprem-v1","step":step,"model":self.model,
                                "input":input,"deadline":deadline,"prompt":prompt});
                if state.to_string().len() > 4_100_000 {
                    return Err(invalid("on-prem input exceeds durable step bound"));
                }
                store.save(state.clone()).await?;
                state
            }
        };
        loop {
            if state["carrier"] != "onprem-v1"
                || state["step"] != step
                || state["model"] != self.model
                || state["input"] != input
            {
                return Err(invalid("saved agent identity or input differs"));
            }
            if !store.active().await? {
                return Err(ReviewError::PersistenceFence);
            }
            if let Some(answer) = state["answer"].as_str() {
                return Ok(answer.to_owned());
            }
            if state["failure"].is_string() {
                return Err(invalid("on-prem execution interrupted"));
            }
            if let Some(receipt) = state.get_mut("receipt").map(serde_json::Value::take) {
                let text = receipt
                    .as_str()
                    .filter(|t| !t.trim().is_empty() && t.len() <= MAX_JSON)
                    .ok_or_else(|| invalid("invalid on-prem receipt"))?;
                state["answer"] = json!(text);
                store.save(state).await?;
                return Ok(text.to_owned());
            }
            if state["deadline"].as_u64().unwrap_or_default() <= now()
                || state["interrupted"] == true
            {
                state["prompt"] = serde_json::Value::Null;
                state["failure"] = json!("on-prem execution interrupted");
                store.save(state).await?;
                return Err(invalid("on-prem execution interrupted"));
            }
            tokio::time::sleep(Duration::from_secs(10)).await;
            state = store.load().await?.ok_or(ReviewError::PersistenceFence)?;
        }
    }
}
