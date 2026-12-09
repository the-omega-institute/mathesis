//! One private authority for append, file versioning and exact selected checkpoints.
use super::{App, clamp};
use crate::{CoreError, CoreResult, ids::new_uuid, model::*, ports::Listing};
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

pub(super) fn workspace_digest(value: &impl serde::Serialize) -> CoreResult<String> {
    Ok(format!(
        "{:x}",
        Sha256::digest(
            serde_json::to_vec(value).map_err(|_| CoreError::invalid("invalid workspace input"))?
        )
    ))
}
pub(super) fn workspace_key(key: &str) -> CoreResult<()> {
    if !(8..=100).contains(&key.len())
        || !key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
    {
        return Err(CoreError::invalid(
            "use a stable request key of 8–100 letters, digits, hyphens or underscores",
        ));
    }
    Ok(())
}
pub(super) fn workspace_command_id(actor: &str, scope: &str, key: &str) -> CoreResult<String> {
    let d = workspace_digest(&(actor, scope, key))?;
    // UUID-shaped stable identity; private creation has no external side effects.
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &d[..8],
        &d[8..12],
        &d[12..16],
        &d[16..20],
        &d[20..32]
    ))
}
fn history_budget(h: &WorkspaceHistory) -> CoreResult<()> {
    let file_bytes = h
        .artifacts
        .iter()
        .filter_map(|a| a.file.as_ref())
        .try_fold(0u64, |n, f| n.checked_add(f.blob.bytes))
        .unwrap_or(u64::MAX);
    if h.artifacts.len() > 10_000
        || h.snapshots.len() > 1_000
        || file_bytes > 1024 * 1024 * 1024
        || serde_json::to_vec(h)
            .map_err(|_| CoreError::invalid("invalid workspace history"))?
            .len()
            > 100 * 1024 * 1024
    {
        return Err(CoreError::conflict(
            "workspace quota reached (10,000 artifacts, 1,000 snapshots, 1 GiB versioned files, 100 MiB history)",
        ));
    }
    Ok(())
}
impl App {
    pub async fn workspace_history(
        &self,
        c: &Caller,
        project: &str,
        limit: Option<u32>,
        before: Option<String>,
    ) -> CoreResult<Listing<WorkspaceArtifact>> {
        self.research_project(c, project).await?;
        self.ports
            .exploration
            .workspace_artifacts(project, clamp(limit), before)
            .await
    }
    pub async fn workspace_artifact(
        &self,
        c: &Caller,
        project: &str,
        id: &str,
    ) -> CoreResult<WorkspaceArtifact> {
        self.research_project(c, project).await?;
        self.ports
            .exploration
            .workspace_artifact(project, id)
            .await?
            .ok_or_else(|| CoreError::not_found("workspace artifact", id))
    }
    pub async fn workspace_file(
        &self,
        c: &Caller,
        project: &str,
        id: &str,
    ) -> CoreResult<(WorkspaceFile, Vec<u8>)> {
        let a = self.workspace_artifact(c, project, id).await?;
        let f = a
            .file
            .ok_or_else(|| CoreError::not_found("workspace file", id))?;
        let b = self
            .ports
            .blobs
            .get(&f.blob.id)
            .await?
            .ok_or_else(|| CoreError::Unavailable("workspace file missing".into()))?;
        if b.len() as u64 != f.blob.bytes || format!("{:x}", Sha256::digest(&b)) != f.blob.sha256 {
            return Err(CoreError::Unavailable(
                "workspace file checksum mismatch".into(),
            ));
        }
        Ok((f, b))
    }
    pub async fn contribute_workspace(
        &self,
        c: &Caller,
        project: &str,
        input: WorkspaceContribution,
    ) -> CoreResult<WorkspaceArtifact> {
        workspace_key(&input.request_key)?;
        if input.text.len() > 100_000
            || input
                .text
                .chars()
                .any(|c| c.is_control() && !"\n\r\t".contains(c))
            || (input.text.trim().is_empty() && input.file.is_none() && input.url.is_none())
        {
            return Err(CoreError::invalid(
                "supply text, a link or a file; text is limited to 100,000 bytes",
            ));
        }
        if let Some(url) = &input.url {
            let u =
                url::Url::parse(url).map_err(|_| CoreError::invalid("invalid workspace link"))?;
            if url.len() > 2048
                || !["https", "http"].contains(&u.scheme())
                || !u.username().is_empty()
                || u.password().is_some()
            {
                return Err(CoreError::invalid(
                    "use an HTTP(S) link without credentials",
                ));
            }
        }
        let request_digest = workspace_digest(&input)?;
        let mut saved_file = None;
        let mut allocated = None;
        // Independent appends rebase only their append, never a user's file base version.
        for _ in 0..16 {
            let p = self.research_project(c, project).await?;
            if !p.can_contribute(c) {
                return Err(CoreError::forbidden("contributor access required"));
            }
            let mut h = self.ports.exploration.workspace(project).await?;
            if let Some(a) = h
                .artifacts
                .iter()
                .find(|a| a.actor == c.person && a.request_key == input.request_key)
            {
                return if a.request_digest == request_digest {
                    Ok(a.clone())
                } else {
                    Err(CoreError::conflict(
                        "request key already binds another contribution",
                    ))
                };
            }
            match &input.context {
                WorkspaceContext::Project => {}
                WorkspaceContext::Question { version }
                    if p.seed_history.iter().any(|s| s.version == *version) => {}
                WorkspaceContext::Resource { id, version }
                    if p.resources
                        .iter()
                        .any(|a| &a.id == id && a.version == *version) => {}
                WorkspaceContext::Artifact { id, selection }
                    if selection.as_ref().is_none_or(|s| s.len() <= 4000)
                        && h.artifacts.iter().any(|a| &a.id == id) => {}
                _ => {
                    return Err(CoreError::invalid(
                        "context must identify an accessible exact project, question, resource or artifact version",
                    ));
                }
            }
            if let Some(f) = &input.file {
                if !workspace_path(&f.path) {
                    return Err(CoreError::invalid("unsafe selected file path"));
                }
                let prior = h
                    .artifacts
                    .iter()
                    .filter_map(|a| a.file.as_ref())
                    .filter(|a| a.path == f.path)
                    .max_by_key(|f| f.version);
                if prior.map_or(0, |f| f.version) != f.base_version {
                    return Err(CoreError::conflict(
                        "file base version changed; read and merge before saving",
                    ));
                }
                if prior.is_some_and(|f| !p.can_edit(c) && f.creator != c.person) {
                    return Err(CoreError::forbidden(
                        "contributors may revise only their own files",
                    ));
                }
                if saved_file.is_none() {
                    if f.content_base64.len() > 42 * 1024 * 1024 {
                        return Err(CoreError::invalid("file exceeds 30 MiB"));
                    }
                    let bytes = STANDARD
                        .decode(&f.content_base64)
                        .map_err(|_| CoreError::invalid("invalid base64 file"))?;
                    if bytes.len() > 30 * 1024 * 1024 {
                        return Err(CoreError::invalid("file exceeds 30 MiB"));
                    }
                    let blob = self
                        .ports
                        .blobs
                        .put(&bytes, "application/octet-stream")
                        .await?;
                    allocated = Some(blob.id.clone());
                    saved_file = Some(WorkspaceFile {
                        path: f.path.clone(),
                        version: f
                            .base_version
                            .checked_add(1)
                            .ok_or_else(|| CoreError::invalid("file version exhausted"))?,
                        blob,
                        rights: f.rights,
                        creator: prior
                            .map(|f| f.creator.clone())
                            .unwrap_or_else(|| c.person.clone()),
                    });
                }
            }
            let agent_owner = self
                .ports
                .solving
                .agents()
                .await?
                .into_iter()
                .find(|a| a.id == c.person.as_str() && a.kind == EntrantKind::Agent)
                .and_then(|a| a.owner.map(|o| o.id));
            let a = WorkspaceArtifact {
                id: new_uuid(),
                project: project.into(),
                request_key: input.request_key.clone(),
                request_digest: request_digest.clone(),
                text: input.text.clone(),
                context: input.context.clone(),
                file: saved_file.clone(),
                url: input.url.clone(),
                actor: c.person.clone(),
                agent_owner,
                created_at: self.ports.clock.now(),
            };
            let expected = h.revision;
            h.revision += 1;
            h.artifacts.push(a.clone());
            if let Err(e) = history_budget(&h) {
                if let Some(id) = allocated.take() {
                    let _ = self.ports.blobs.discard(&id).await;
                }
                return Err(e);
            }
            match self.ports.exploration.save_workspace(&h, expected).await {
                Ok(()) => return Ok(a),
                Err(CoreError::Conflict(_) | CoreError::StaleRevision { .. }) => {
                    if let Some(id) = allocated.take() {
                        let _ = self.ports.blobs.discard(&id).await;
                    }
                    saved_file = None;
                    continue;
                }
                Err(e) => return Err(e), // uncertain writes retain candidates; offline collection owns reclamation.
            }
        }
        // A contention failure may leave an unreferenced candidate. Never delete an uncertain reference.
        let _ = allocated;
        Err(CoreError::conflict(
            "workspace is busy; retry this same key and body",
        ))
    }
    pub async fn workspace_snapshots(
        &self,
        c: &Caller,
        project: &str,
        limit: Option<u32>,
        before: Option<String>,
    ) -> CoreResult<Listing<WorkspaceSnapshot>> {
        self.research_project(c, project).await?;
        self.ports
            .exploration
            .workspace_checkpoints(project, clamp(limit), before)
            .await
    }
    pub async fn commit_workspace_snapshot(
        &self,
        c: &Caller,
        project: &str,
        input: NewWorkspaceSnapshot,
    ) -> CoreResult<WorkspaceSnapshot> {
        workspace_key(&input.request_key)?;
        let request_digest = workspace_digest(&input)?;
        if input.artifacts.len() > 100
            || input.artifacts.iter().collect::<BTreeSet<_>>().len() != input.artifacts.len()
        {
            return Err(CoreError::invalid(
                "select at most 100 distinct exact artifacts",
            ));
        }
        for _ in 0..16 {
            let p = self.research_project(c, project).await?;
            if !p.can_edit(c) {
                return Err(CoreError::forbidden("project editor required"));
            }
            let mut h = self.ports.exploration.workspace(project).await?;
            if let Some(s) = h
                .snapshots
                .iter()
                .find(|s| s.actor == c.person && s.request_key == input.request_key)
            {
                return if s.request_digest == request_digest {
                    Ok(s.clone())
                } else {
                    Err(CoreError::conflict("snapshot key binds another selection"))
                };
            }
            if p.revision != input.project_revision {
                return Err(CoreError::conflict(
                    "project changed before snapshot selection",
                ));
            }
            if input
                .parent
                .as_ref()
                .is_some_and(|id| !h.snapshots.iter().any(|s| &s.id == id))
            {
                return Err(CoreError::invalid("snapshot parent is not in this project"));
            }
            let mut files = vec![];
            let mut paths = BTreeSet::new();
            for id in &input.artifacts {
                let a = h
                    .artifacts
                    .iter()
                    .find(|a| &a.id == id)
                    .ok_or_else(|| CoreError::invalid("unknown selected artifact"))?;
                if let Some(f) = &a.file {
                    if !paths.insert(&f.path) {
                        return Err(CoreError::invalid(
                            "select only one version of each file path",
                        ));
                    }
                    files.push(f.clone());
                }
            }
            files.sort_by(|a, b| a.path.cmp(&b.path));
            if files.iter().map(|f| f.blob.bytes).sum::<u64>() > 64 * 1024 * 1024 {
                return Err(CoreError::invalid("snapshot files exceed 64 MiB"));
            }
            let digest = workspace_digest(&(
                "mathesis.workspace-snapshot.v1",
                project,
                p.revision,
                p.seed_revision,
                &input.artifacts,
                &files,
                &input.parent,
            ))?;
            let s = WorkspaceSnapshot {
                id: new_uuid(),
                project: project.into(),
                project_revision: p.revision,
                question_revision: p.seed_revision,
                request_key: input.request_key.clone(),
                request_digest: request_digest.clone(),
                artifacts: input.artifacts.clone(),
                files,
                parent: input.parent.clone(),
                digest,
                actor: c.person.clone(),
                created_at: self.ports.clock.now(),
            };
            let expected = h.revision;
            h.revision += 1;
            h.snapshots.push(s.clone());
            history_budget(&h)?;
            match self.ports.exploration.save_workspace(&h, expected).await {
                Ok(()) => return Ok(s),
                Err(CoreError::Conflict(_) | CoreError::StaleRevision { .. }) => continue,
                Err(e) => return Err(e),
            }
        }
        Err(CoreError::conflict(
            "workspace is busy; retry the same snapshot command",
        ))
    }
    pub async fn workspace_context(
        &self,
        c: &Caller,
        project: &str,
    ) -> CoreResult<WorkspaceContextView> {
        self.research_project(c, project).await?;
        self.selected_workspace_context(project).await
    }
    pub(super) async fn selected_workspace_context(
        &self,
        project: &str,
    ) -> CoreResult<WorkspaceContextView> {
        self.workspace_context_selection(project, None).await
    }
    pub(super) async fn workspace_context_selection(
        &self,
        project: &str,
        snapshot: Option<&str>,
    ) -> CoreResult<WorkspaceContextView> {
        let (total, mut selected) = if let Some(id) = snapshot {
            let h = self.ports.exploration.workspace(project).await?;
            let snapshot = h
                .snapshots
                .iter()
                .find(|s| s.id == id)
                .ok_or_else(|| CoreError::invalid("unknown input snapshot"))?;
            let ids = snapshot.artifacts.clone();
            let selected: Vec<_> = h
                .artifacts
                .into_iter()
                .filter(|a| ids.contains(&a.id))
                .collect();
            (selected.len(), selected)
        } else {
            let total = self
                .ports
                .exploration
                .workspace_artifact_count(project)
                .await?;
            let mut items = self
                .ports
                .exploration
                .workspace_artifacts(project, 20, None)
                .await?
                .items;
            items.reverse();
            (total, items)
        };
        let mut artifacts = vec![];
        let mut bytes = 0;
        for a in selected.drain(..).rev() {
            let size = serde_json::to_vec(&a)
                .map_err(|_| CoreError::invalid("invalid context"))?
                .len();
            if artifacts.len() >= 20 || bytes + size > 128 * 1024 {
                break;
            }
            bytes += size;
            artifacts.push(a);
        }
        artifacts.reverse();
        Ok(WorkspaceContextView{omitted_artifacts:total-artifacts.len(),artifacts,limits:vec!["Selected at most 20 recent artifacts and 128 KiB; older originals remain available in paginated history. Files are inventory only until isolated execution is admitted.".into()]})
    }
    /// Owner authorization is real, but no private bytes enter the shared operator sandbox.
    pub async fn request_workspace_execution(
        &self,
        c: &Caller,
        project: &str,
        input: NewWorkspaceExecution,
    ) -> CoreResult<WorkspaceExecutionView> {
        let p = self.research_project(c, project).await?;
        if p.owner != c.person {
            return Err(CoreError::forbidden(
                "only the owner authorizes workspace execution",
            ));
        }
        let h = self.ports.exploration.workspace(project).await?;
        let snapshot = h
            .snapshots
            .iter()
            .find(|s| s.id == input.snapshot)
            .ok_or_else(|| CoreError::invalid("select a committed snapshot in this project"))?;
        // Persist the admission gap before queue admission; no worker can race an unpinned request.
        let binding = serde_json::json!({"workspace_contract":1,"snapshot":input.snapshot,"snapshot_digest":snapshot.digest,"snapshot_question_revision":snapshot.question_revision,"status":"waiting_isolation","gap":"A provider environment with verified filesystem isolation for this project and renewable scoped authority is required. The configured operator report workspace is shared and is not admissible for private files."});
        let view = self
            .start_exploration_with_binding(c, project, input.exploration, Some(binding))
            .await?;
        Ok(WorkspaceExecutionView{run:view,snapshot:input.snapshot,status:"waiting_isolation".into(),prerequisite:"Project-isolated CMA sandbox/workspace, same-principal cross-project filesystem tests, scoped renewable authority and capture/restore readback are required before file admission.".into()})
    }
}
