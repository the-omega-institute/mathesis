//! Executing private selected-file workspaces on freshly provisioned CMA sandboxes.
use super::exploration::ExplorationStore;
use async_trait::async_trait;
use mathesis_core::model::*;
use mathesis_review::{
    ReviewError, ReviewResult,
    cma::{
        Client, RunState, RunStore,
        files::{CaptureIntent, CaptureStore, SelectedFile},
    },
};
use serde_json::{Value, json};

pub(super) struct WorkspaceTransfer<'a> {
    pub store: &'a ExplorationStore,
    pub restore: bool,
}
impl ExplorationStore {
    pub(super) async fn runtime(&self) -> ReviewResult<WorkspaceRuntime> {
        let (_, r) = self.read().await?;
        r.workspace_runtime
            .filter(|w| w.round == self.round)
            .ok_or(ReviewError::PersistenceFence)
    }
    pub(super) async fn update_runtime(
        &self,
        previous: &WorkspaceRuntime,
        next: WorkspaceRuntime,
    ) -> ReviewResult<()> {
        if !self.active().await? {
            return Err(ReviewError::PersistenceFence);
        }
        self.app
            .save_workspace_runtime(&self.caller, &self.run, previous, next)
            .await
            .map_err(|_| ReviewError::PersistenceFence)
    }
    pub(super) async fn restore(&self, client: &Client, state: &RunState) -> ReviewResult<()> {
        let mut w = self.runtime().await?;
        let agent = state
            .agent_id
            .as_deref()
            .ok_or(ReviewError::PersistenceFence)?;
        if let Some(e) = &w.environment {
            if e.agent != agent || state.lifecycle_id.as_deref() != Some(&e.lifecycle) {
                return Err(ReviewError::PersistenceFence);
            }
        } else {
            if !self.active().await? {
                return Err(ReviewError::PersistenceFence);
            }
            let detail = client
                .transport
                .request("GET", &format!("api/v1/agents/{agent}"), None, None)
                .await?
                .json()?;
            let (workspace, sandbox) = mathesis_review::cma::resources::agent_lineage(&detail)?;
            let facts = mathesis_review::cma::resources::workspace_facts(
                client.transport.as_ref(),
                &workspace,
            )
            .await?;
            if facts.workspace_status != "ready"
                || facts.sandbox_status != "active"
                || sandbox != facts.sandbox_id
            {
                return Err(ReviewError::Output(
                    "fresh workspace/sandbox lineage is not ready".into(),
                ));
            }
            let mut next = w.clone();
            next.environment = Some(WorkspaceEnvironment {
                namespace: w.namespace.clone(),
                owner: facts.owner,
                sandbox: facts.sandbox_id,
                workspace,
                agent: agent.into(),
                lifecycle: state
                    .lifecycle_id
                    .clone()
                    .ok_or(ReviewError::PersistenceFence)?,
            });
            // Layer 2 claims the sandbox before *any* file access. A shared operator
            // legitimately owns multiple agents; provider ACL denial is not the test.
            self.update_runtime(&w, next.clone()).await?;
            w = next;
        }
        if w.restored {
            return Ok(());
        }
        let files = self
            .app
            .workspace_restore_files(&self.caller, &self.run, self.round)
            .await
            .map_err(|_| ReviewError::PersistenceFence)?;
        let files: Vec<_> = files
            .into_iter()
            .map(|(f, b)| {
                (
                    SelectedFile {
                        path: f.path,
                        bytes: f.blob.bytes,
                        sha256: f.blob.sha256,
                    },
                    b,
                )
            })
            .collect();
        let intent = CaptureIntent {
            key: format!("{}:restore", self.key),
            agent: agent.into(),
            response: "before-research-input".into(),
            root: w.root,
            files: files.iter().map(|(f, _)| f.clone()).collect(),
        };
        let transfer = WorkspaceTransfer {
            store: self,
            restore: true,
        };
        client
            .prepare_selected_directories(&transfer, &intent)
            .await?;
        client.restore_selected(&transfer, &intent, &files).await
    }
    pub(super) async fn retire(&self, client: &Client, state: &RunState) -> ReviewResult<()> {
        let w = self.runtime().await?;
        let Some(e) = w.environment else {
            return Ok(());
        };
        if w.retired {
            return Ok(());
        }
        if !state.deleted {
            return Err(ReviewError::Transport(
                "workspace agent cleanup is pending under its original identity".into(),
            ));
        }
        let path = format!("api/v1/sandboxes/{}", e.sandbox);
        self.read().await?;
        let retired = match client.transport.request("GET", &path, None, None).await {
            Ok(reply) => reply.json()?["status"] == "retired",
            Err(ReviewError::Provider { status: 404, .. }) => true,
            Err(error) => return Err(error),
        };
        if !retired {
            self.read().await?;
            client
                .transport
                .request(
                    "DELETE",
                    &path,
                    None,
                    Some(&format!("{}:retire-sandbox", self.key)),
                )
                .await?
                .json()?;
            self.read().await?;
            let retired = match client.transport.request("GET", &path, None, None).await {
                Ok(reply) => reply.json()?["status"] == "retired",
                Err(ReviewError::Provider { status: 404, .. }) => true,
                Err(error) => return Err(error),
            };
            if !retired {
                return Err(ReviewError::Transport(
                    "owned workspace sandbox retirement pending; original receipt retained".into(),
                ));
            }
        }
        self.read().await?;
        self.app
            .record_workspace_retired(&self.caller, &self.run, self.round, &e)
            .await
            .map_err(|_| ReviewError::PersistenceFence)
    }
    pub(super) async fn capture(&self, client: &Client, state: &RunState) -> ReviewResult<()> {
        let w = self.runtime().await?;
        if w.checkpoint.is_some() || w.status == "partial" || w.status == "failed" {
            return Ok(());
        }
        let result = async {
            let answer: Value = serde_json::from_str(state.answer.as_deref().unwrap_or(""))
                .map_err(|_| ReviewError::Output("invalid workspace terminal manifest".into()))?;
            let files: Vec<SelectedFile> =
                serde_json::from_value(answer["workspace_files"].clone()).map_err(|_| {
                    ReviewError::Output(
                        "workspace answer omitted its selected file manifest".into(),
                    )
                })?;
            if files.iter().any(|f| !workspace_path(&f.path)) {
                return Err(ReviewError::Output("unsafe workspace output path".into()));
            }
            let e = w
                .environment
                .as_ref()
                .ok_or(ReviewError::PersistenceFence)?;
            if state.agent_id.as_deref() != Some(&e.agent) || !w.restored {
                return Err(ReviewError::PersistenceFence);
            }
            let intent = CaptureIntent {
                key: format!("{}:capture", self.key),
                agent: e.agent.clone(),
                response: state
                    .response_id
                    .clone()
                    .ok_or(ReviewError::PersistenceFence)?,
                root: w.root.clone(),
                files,
            };
            client
                .capture_selected(
                    &WorkspaceTransfer {
                        store: self,
                        restore: false,
                    },
                    &intent,
                    state,
                )
                .await
        }
        .await;
        match result {
            Err(ReviewError::PersistenceFence) => Err(ReviewError::PersistenceFence),
            Err(_) => {
                let previous = self.runtime().await?;
                let mut next = previous.clone();
                next.status = "partial".into();
                next.gap=Some("Selected output capture did not complete. The prior committed snapshot remains the restore source; no complete checkpoint was promoted.".into());
                self.update_runtime(&previous, next).await
            }
            Ok(()) => Ok(()),
        }
    }
}
#[async_trait]
impl CaptureStore for WorkspaceTransfer<'_> {
    async fn active(&self) -> ReviewResult<bool> {
        self.store.active().await
    }
    async fn intent(&self, intent: &CaptureIntent) -> ReviewResult<()> {
        let w = self.store.runtime().await?;
        let e = w
            .environment
            .as_ref()
            .ok_or(ReviewError::PersistenceFence)?;
        if intent.agent != e.agent || intent.root != w.root {
            return Err(ReviewError::PersistenceFence);
        }
        let value = json!(intent);
        let old = if self.restore {
            &w.restore_intent
        } else {
            &w.capture_intent
        };
        if let Some(old) = old {
            return if old == &value {
                Ok(())
            } else {
                Err(ReviewError::PersistenceFence)
            };
        }
        let mut next = w.clone();
        if self.restore {
            next.restore_intent = Some(value);
            next.status = "restoring".into();
        } else {
            next.capture_intent = Some(value);
            next.status = "capturing".into();
        }
        self.store.update_runtime(&w, next).await
    }
    async fn captured(&self, path: &str) -> ReviewResult<Option<SelectedFile>> {
        if self.restore {
            return Ok(None);
        }
        let w = self.store.runtime().await?;
        Ok(w.captured
            .iter()
            .find(|f| f.path == path)
            .map(|f| SelectedFile {
                path: f.path.clone(),
                bytes: f.blob.bytes,
                sha256: f.blob.sha256.clone(),
            }))
    }
    async fn save_file(&self, file: &SelectedFile, bytes: &[u8]) -> ReviewResult<()> {
        if self.restore {
            return Ok(());
        }
        if !self.store.active().await? {
            return Err(ReviewError::PersistenceFence);
        }
        self.store
            .app
            .save_workspace_capture_file(
                &self.store.caller,
                &self.store.run,
                self.store.round,
                WorkspaceSelection {
                    path: file.path.clone(),
                    bytes: file.bytes,
                    sha256: file.sha256.clone(),
                },
                bytes,
            )
            .await
            .map_err(capture_error)
    }
    async fn commit(&self, _: &CaptureIntent) -> ReviewResult<()> {
        let mut previous = self.store.runtime().await?;
        let mut next = previous.clone();
        if self.restore {
            next.restored = true;
            next.status = "running".into();
        } else {
            if !self.store.active().await? {
                return Err(ReviewError::PersistenceFence);
            }
            let checkpoint = self
                .store
                .app
                .commit_workspace_capture(&self.store.caller, &self.store.run, self.store.round)
                .await
                .map_err(capture_error)?;
            // Core may have admitted the immutable commit plan while appending.
            // Rejoin that exact runtime before the checkpoint acknowledgement.
            previous = self.store.runtime().await?;
            next = previous.clone();
            next.checkpoint = Some(checkpoint);
            next.status = "captured".into();
        }
        self.store.update_runtime(&previous, next).await
    }
    async fn failed(&self, _: &str) -> ReviewResult<()> {
        let previous = self.store.runtime().await?;
        let mut next = previous.clone();
        next.status = "partial".into();
        next.gap = Some("Capture incomplete; prior committed checkpoint retained.".into());
        self.store.update_runtime(&previous, next).await
    }
}

fn capture_error(error: mathesis_core::CoreError) -> ReviewError {
    match error {
        // An uncertain storage write must retain the original capture and agent
        // for lease recovery, rather than settle as partial and clean them up.
        mathesis_core::CoreError::StaleRevision { .. }
        | mathesis_core::CoreError::Unavailable(_) => ReviewError::PersistenceFence,
        mathesis_core::CoreError::Conflict(ref reason) if !reason.contains("quota") => {
            ReviewError::PersistenceFence
        }
        _ => ReviewError::Output("Selected file persistence did not complete within its storage limits; prior checkpoint retained".into()),
    }
}
