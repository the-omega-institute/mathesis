//! Selected-file transfer through the published CMA file API. No home enumeration.
//! The caller must admit an isolated environment and fence every transition.
use super::{Client, RunState, invalid};
use crate::{ReviewError, ReviewResult};
use async_trait::async_trait;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

pub const MAX_FILE: usize = 1024 * 1024; // Bounded by the existing 2 MiB JSON transport.
pub const MAX_CAPTURE: usize = 16 * 1024 * 1024;
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SelectedFile {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptureIntent {
    pub key: String,
    pub agent: String,
    pub response: String,
    pub root: String,
    pub files: Vec<SelectedFile>,
}
/// Implemented by the leased caller, with exact run/input/authorization binding.
/// Saving the intent and each verified file must be durable before returning.
#[async_trait]
pub trait CaptureStore: Send + Sync {
    async fn active(&self) -> ReviewResult<bool>;
    async fn intent(&self, intent: &CaptureIntent) -> ReviewResult<()>;
    async fn captured(&self, path: &str) -> ReviewResult<Option<SelectedFile>>;
    async fn save_file(&self, file: &SelectedFile, bytes: &[u8]) -> ReviewResult<()>;
    /// Atomically commit the complete manifest; never publish a partial checkpoint.
    async fn commit(&self, intent: &CaptureIntent) -> ReviewResult<()>;
    async fn failed(&self, reason: &str) -> ReviewResult<()>;
}
fn relative(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 512
        && path.split('/').all(|p| {
            !p.is_empty()
                && p != "."
                && p != ".."
                && !p.starts_with('.')
                && p.len() <= 128
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_ .".contains(&b))
                && !p.contains(' ')
        })
}
fn selected(intent: &CaptureIntent) -> ReviewResult<()> {
    if intent.agent.is_empty()
        || intent.response.is_empty()
        || !relative(&intent.root)
        || !intent.root.starts_with("mathesis-workspaces/")
        || intent.files.len() > 100
    {
        return Err(invalid("invalid selected-file capture intent"));
    }
    let mut total = 0;
    let mut seen = std::collections::BTreeSet::new();
    for f in &intent.files {
        if !relative(&f.path)
            || !seen.insert(&f.path)
            || f.bytes > MAX_FILE as u64
            || f.sha256.len() != 64
            || !f.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(invalid(
                "invalid selected file or file exceeds transfer bound",
            ));
        }
        total += f.bytes;
    }
    if total > MAX_CAPTURE as u64 {
        return Err(invalid("selected capture exceeds 16 MiB"));
    }
    Ok(())
}
async fn active(store: &dyn CaptureStore) -> ReviewResult<()> {
    if store.active().await? {
        Ok(())
    } else {
        Err(ReviewError::PersistenceFence)
    }
}
impl Client {
    async fn selected_read(
        &self,
        intent: &CaptureIntent,
        file: &SelectedFile,
    ) -> ReviewResult<Vec<u8>> {
        let path = format!("{}/{}", intent.root, file.path);
        let query = url_query(&path);
        let value = self
            .request(
                "GET",
                format!(
                    "api/v1/agents/{}/files/content?path={query}&max_bytes={MAX_FILE}",
                    intent.agent
                ),
                None,
                None,
            )
            .await?;
        let b = STANDARD
            .decode(
                value["content_base64"]
                    .as_str()
                    .ok_or_else(|| invalid("missing captured file bytes"))?,
            )
            .map_err(|_| invalid("invalid captured file encoding"))?;
        if value["path"] != path
            || value["size_bytes"] != file.bytes
            || value["sha256"] != file.sha256
            || b.len() as u64 != file.bytes
            || format!("{:x}", Sha256::digest(&b)) != file.sha256
        {
            return Err(invalid("selected file changed or checksum mismatch"));
        }
        Ok(b)
    }
    /// Called while the terminal agent still exists, before the carrier's cleanup.
    pub async fn capture_selected(
        &self,
        store: &dyn CaptureStore,
        intent: &CaptureIntent,
        state: &RunState,
    ) -> ReviewResult<()> {
        selected(intent)?;
        if state.agent_id.as_deref() != Some(&intent.agent)
            || state.response_id.as_deref() != Some(&intent.response)
            || state.answer.is_none()
            || state.failure.is_some()
            || state.deleted
        {
            return Err(invalid("capture does not match a live terminal response"));
        }
        active(store).await?;
        store.intent(intent).await?;
        for f in &intent.files {
            active(store).await?;
            if let Some(saved) = store.captured(&f.path).await? {
                if saved != *f {
                    return Err(invalid("capture retry changed selected bytes"));
                }
                continue;
            }
            let b = match self.selected_read(intent, f).await {
                Ok(b) => b,
                Err(e) => {
                    store.failed("Selected file capture failed; last committed checkpoint remains available.").await?;
                    return Err(e);
                }
            };
            active(store).await?;
            store.save_file(f, &b).await?;
        }
        active(store).await?;
        store.commit(intent).await
    }
    /// Create only explicitly selected ancestors, querying an unknown directory write
    /// before any replay. Never enumerate a home or follow an unselected tree.
    pub async fn prepare_selected_directories(
        &self,
        store: &dyn CaptureStore,
        intent: &CaptureIntent,
    ) -> ReviewResult<()> {
        selected(intent)?;
        active(store).await?;
        store.intent(intent).await?;
        let mut directories = std::collections::BTreeSet::new();
        for path in std::iter::once(intent.root.clone()).chain(
            intent
                .files
                .iter()
                .map(|f| format!("{}/{}", intent.root, f.path)),
        ) {
            let parts: Vec<_> = path.split('/').collect();
            let count = if path == intent.root {
                parts.len()
            } else {
                parts.len() - 1
            };
            for n in 1..=count {
                directories.insert(parts[..n].join("/"));
            }
        }
        for directory in directories {
            active(store).await?;
            let path = format!(
                "api/v1/agents/{}/files/tree?path={}",
                intent.agent,
                url_query(&directory)
            );
            match self.request("GET", path.clone(), None, None).await {
                Ok(v) if v["path"] == directory && v["entries"].is_array() => {}
                Err(ReviewError::Provider { status: 404, .. }) => {
                    active(store).await?;
                    self.request(
                        "POST",
                        format!("api/v1/agents/{}/files", intent.agent),
                        Some(json!({"path":directory,"directory":true,"content_base64":""})),
                        Some(format!(
                            "{}:mkdir:{:x}",
                            intent.key,
                            Sha256::digest(directory.as_bytes())
                        )),
                    )
                    .await?;
                    active(store).await?;
                    let v = self.request("GET", path, None, None).await?;
                    if v["path"] != directory || !v["entries"].is_array() {
                        return Err(invalid("selected directory readback mismatch"));
                    }
                }
                Ok(_) => return Err(invalid("selected directory readback mismatch")),
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
    /// Restore only committed selected bytes. No commands, installations or user code run.
    /// An unknown write reuses its key and exact body; readback can establish completion.
    pub async fn restore_selected(
        &self,
        store: &dyn CaptureStore,
        intent: &CaptureIntent,
        files: &[(SelectedFile, Vec<u8>)],
    ) -> ReviewResult<()> {
        selected(intent)?;
        active(store).await?;
        store.intent(intent).await?;
        if files.iter().map(|(f, _)| f).collect::<Vec<_>>()
            != intent.files.iter().collect::<Vec<_>>()
        {
            return Err(invalid("restore selection differs from committed snapshot"));
        }
        for (f, b) in files {
            if b.len() as u64 != f.bytes || format!("{:x}", Sha256::digest(b)) != f.sha256 {
                return Err(invalid("restore source checksum mismatch"));
            }
            active(store).await?;
            // Read first: this also recovers an unknown preceding write without a new mutation.
            match self.selected_read(intent, f).await {
                Ok(_) => {}
                Err(ReviewError::Provider { status: 404, .. }) => {
                    active(store).await?;
                    let body = json!({"path":format!("{}/{}",intent.root,f.path),"content_base64":STANDARD.encode(b),"expected_sha256":null,"directory":false});
                    self.request(
                        "POST",
                        format!("api/v1/agents/{}/files", intent.agent),
                        Some(body),
                        Some(format!(
                            "{}:restore:{:x}",
                            intent.key,
                            Sha256::digest(
                                serde_json::to_vec(&(
                                    &intent.agent,
                                    &intent.root,
                                    &f.path,
                                    &f.sha256
                                ))
                                .map_err(|_| invalid("invalid restore identity"))?
                            )
                        )),
                    )
                    .await?;
                    active(store).await?;
                    self.selected_read(intent, f).await?;
                }
                Err(e) => return Err(e),
            }
            active(store).await?;
            store.save_file(f, b).await?;
        }
        active(store).await?;
        store.commit(intent).await
    }
}
fn url_query(path: &str) -> String {
    path.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
