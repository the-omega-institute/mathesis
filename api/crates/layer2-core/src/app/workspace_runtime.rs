//! Lease holders use these commands; callers cannot nominate a provider agent.
use super::{
    App, exploration_authorized,
    workspace::{history_budget, workspace_digest},
};
use crate::{CoreError, CoreResult, model::*};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

impl App {
    async fn live_workspace_run(
        &self,
        c: &Caller,
        id: &str,
        round: usize,
    ) -> CoreResult<(ResearchProject, ExplorationRun)> {
        let (p, r) = self.exploration_execution(c, id).await?;
        if !exploration_authorized(&p, &r, self.ports.clock.now())
            || r.rounds.len() != round
            || r.provider_binding
                .as_ref()
                .is_none_or(|b| b["workspace_contract"] != 1)
        {
            return Err(CoreError::conflict(
                "workspace execution authority or round changed",
            ));
        }
        Ok((p, r))
    }
    pub async fn prepare_workspace_runtime(
        &self,
        c: &Caller,
        id: &str,
        round: usize,
        namespace: &str,
        profile: Value,
        profile_source: Value,
    ) -> CoreResult<WorkspaceRuntime> {
        let (_, mut r) = self.live_workspace_run(c, id, round).await?;
        if let Some(runtime) = r.workspace_runtime {
            if runtime.namespace != namespace || runtime.profile != profile {
                return Err(CoreError::conflict(
                    "original provider credential namespace/profile is required; uncertain operations cannot change authority",
                ));
            }
            return Ok(runtime);
        }
        if namespace.is_empty() || namespace.len() > 200 {
            return Err(CoreError::invalid("invalid provider namespace"));
        }
        let b = r.provider_binding.as_ref().unwrap();
        let source = r
            .workspace_history
            .iter()
            .rev()
            .find_map(|w| w.checkpoint.as_deref())
            .or_else(|| b["snapshot"].as_str())
            .ok_or_else(|| CoreError::invalid("missing workspace snapshot"))?;
        let h = self.ports.exploration.workspace(&r.project).await?;
        let s = h
            .snapshots
            .iter()
            .find(|s| s.id == source && s.project == r.project)
            .ok_or_else(|| CoreError::invalid("source snapshot does not belong to this project"))?;
        if r.workspace_history.is_empty() && b["snapshot_digest"] != s.digest {
            return Err(CoreError::conflict("workspace source digest changed"));
        }
        workspace_transfer_bounds(&s.files)?;
        let runtime = WorkspaceRuntime {
            round,
            namespace: namespace.into(),
            profile,
            profile_source,
            root: format!("mathesis-workspaces/{}/{}", r.id, round),
            source_snapshot: s.id.clone(),
            source_digest: s.digest.clone(),
            environment: None,
            restore_intent: None,
            restored: false,
            retired: false,
            capture_intent: None,
            capture_commit: None,
            captured: vec![],
            checkpoint: None,
            status: "provisioning".into(),
            gap: None,
        };
        r.workspace_runtime = Some(runtime.clone());
        self.save_exploration(&mut r).await?;
        Ok(runtime)
    }
    pub async fn save_workspace_runtime(
        &self,
        c: &Caller,
        id: &str,
        previous: &WorkspaceRuntime,
        next: WorkspaceRuntime,
    ) -> CoreResult<()> {
        let (_, mut r) = self.live_workspace_run(c, id, previous.round).await?;
        if serde_json::to_value(&r.workspace_runtime).ok()
            != serde_json::to_value(Some(previous)).ok()
        {
            return Err(CoreError::conflict("workspace runtime changed"));
        }
        if next.round != previous.round
            || next.namespace != previous.namespace
            || next.profile != previous.profile
            || next.profile_source != previous.profile_source
            || next.root != previous.root
            || next.source_snapshot != previous.source_snapshot
            || next.source_digest != previous.source_digest
            || serde_json::to_value(&next.capture_commit).ok()
                != serde_json::to_value(&previous.capture_commit).ok()
            || previous
                .environment
                .as_ref()
                .is_some_and(|e| next.environment.as_ref() != Some(e))
            || previous
                .restore_intent
                .as_ref()
                .is_some_and(|i| next.restore_intent.as_ref() != Some(i))
            || previous
                .capture_intent
                .as_ref()
                .is_some_and(|i| next.capture_intent.as_ref() != Some(i))
            || (previous.restored && !next.restored)
            || (previous.retired && !next.retired)
            || previous
                .checkpoint
                .as_ref()
                .is_some_and(|p| next.checkpoint.as_ref() != Some(p))
        {
            return Err(CoreError::conflict(
                "workspace execution cannot replace admitted identities",
            ));
        }
        if let Some(e) = &next.environment {
            let creation = &r.progress["create_intent"][1];
            if e.namespace != next.namespace
                || r.progress["agent_id"] != e.agent
                || r.progress["lifecycle_id"] != e.lifecycle
                || r.progress["create_intent"][0] != "api/v1/agents"
                || creation.get("workspace_id").is_some_and(|v| !v.is_null())
                || creation.get("sandbox_id").is_some_and(|v| !v.is_null())
            {
                return Err(CoreError::conflict(
                    "agent is not this run's fresh admitted creation",
                ));
            }
            self.ports
                .exploration
                .claim_workspace_environment(&r.project, id, next.round, e)
                .await?;
        }
        if next.captured.len() < previous.captured.len()
            || serde_json::to_value(&next.captured[..previous.captured.len()]).ok()
                != serde_json::to_value(&previous.captured).ok()
        {
            return Err(CoreError::conflict("captured receipts are append-only"));
        }
        for (intent, restore) in [(&next.restore_intent, true), (&next.capture_intent, false)] {
            if let Some(intent) = intent {
                let e = next
                    .environment
                    .as_ref()
                    .ok_or_else(|| CoreError::conflict("transfer environment missing"))?;
                let files: Vec<WorkspaceSelection> =
                    serde_json::from_value(intent["files"].clone())
                        .map_err(|_| CoreError::invalid("invalid selected manifest"))?;
                if intent["agent"] != e.agent
                    || intent["root"] != next.root
                    || files.len() > 100
                    || files
                        .iter()
                        .any(|f| !workspace_path(&f.path) || f.bytes > WORKSPACE_TRANSFER_FILE)
                    || files.iter().map(|f| f.bytes).sum::<u64>() > WORKSPACE_TRANSFER_TOTAL
                {
                    return Err(CoreError::invalid(
                        "transfer manifest exceeds its admitted namespace or bounds",
                    ));
                }
                if restore {
                    let h = self.ports.exploration.workspace(&r.project).await?;
                    let snapshot = h
                        .snapshots
                        .iter()
                        .find(|s| s.id == next.source_snapshot && s.digest == next.source_digest)
                        .ok_or_else(|| CoreError::conflict("restore source changed"))?;
                    let expected: Vec<_> = snapshot
                        .files
                        .iter()
                        .map(|f| WorkspaceSelection {
                            path: f.path.clone(),
                            bytes: f.blob.bytes,
                            sha256: f.blob.sha256.clone(),
                        })
                        .collect();
                    if files != expected {
                        return Err(CoreError::conflict(
                            "restore selection differs from exact snapshot",
                        ));
                    }
                } else if !next.restored
                    || intent["response"] != r.progress["response_id"]
                    || r.progress["answer"].is_null()
                    || !r.progress["failure"].is_null()
                {
                    return Err(CoreError::conflict(
                        "capture is not this run's admitted terminal response",
                    ));
                }
            }
        }
        if let Some(checkpoint) = &next.checkpoint {
            let h = self.ports.exploration.workspace(&r.project).await?;
            let s = h
                .snapshots
                .iter()
                .find(|s| {
                    &s.id == checkpoint
                        && s.provenance.as_ref().is_some_and(|p| {
                            p.run == id
                                && p.round == next.round
                                && p.authorization_generation == r.authorization_generation
                                && p.source_snapshot == next.source_snapshot
                                && p.source_digest == next.source_digest
                        })
                })
                .ok_or_else(|| {
                    CoreError::conflict("checkpoint is not this execution's committed manifest")
                })?;
            if s.files.len() != next.captured.len()
                || s.files.iter().any(|f| {
                    !next
                        .captured
                        .iter()
                        .any(|b| b.path == f.path && b.blob == f.blob)
                })
            {
                return Err(CoreError::conflict(
                    "checkpoint does not match captured bytes",
                ));
            }
        } else if next.status == "captured" {
            return Err(CoreError::conflict(
                "captured status requires a committed checkpoint",
            ));
        }
        workspace_transfer_bounds(&next.captured)?;
        let mut bounded = next.clone();
        bounded.capture_commit = None;
        if next.captured.len() > 100
            || serde_json::to_vec(&bounded)
                .map_err(|_| CoreError::invalid("invalid workspace runtime"))?
                .len()
                > 256 * 1024
        {
            return Err(CoreError::invalid("workspace runtime exceeds limits"));
        }
        r.workspace_runtime = Some(next);
        self.save_exploration(&mut r).await
    }
    /// Cleanup is allowed after revocation; it cannot change a checkpoint or dispatch research.
    pub async fn record_workspace_retired(
        &self,
        c: &Caller,
        id: &str,
        round: usize,
        environment: &WorkspaceEnvironment,
    ) -> CoreResult<()> {
        let (p, mut r) = self.exploration_execution(c, id).await?;
        let authorized = exploration_authorized(&p, &r, self.ports.clock.now());
        let w = r
            .workspace_runtime
            .as_mut()
            .filter(|w| w.round == round && w.environment.as_ref() == Some(environment))
            .ok_or_else(|| CoreError::conflict("cleanup environment mismatch"))?;
        w.retired = true;
        if w.checkpoint.is_some() {
            w.status = "captured".into();
            w.gap = None;
        }
        if !authorized && w.checkpoint.is_none() {
            w.status = if w.captured.is_empty() {
                "failed"
            } else {
                "partial"
            }
            .into();
            w.gap=Some("Execution authority ended before a complete checkpoint was committed. The prior snapshot and admitted partial receipts are retained.".into());
        }
        self.save_exploration(&mut r).await
    }
    pub async fn workspace_restore_files(
        &self,
        c: &Caller,
        id: &str,
        round: usize,
    ) -> CoreResult<Vec<(WorkspaceFile, Vec<u8>)>> {
        let (_, r) = self.live_workspace_run(c, id, round).await?;
        let w = r
            .workspace_runtime
            .ok_or_else(|| CoreError::conflict("workspace runtime is not admitted"))?;
        let h = self.ports.exploration.workspace(&r.project).await?;
        let s = h
            .snapshots
            .iter()
            .find(|s| s.id == w.source_snapshot && s.digest == w.source_digest)
            .ok_or_else(|| CoreError::conflict("restore source mismatch"))?;
        workspace_transfer_bounds(&s.files)?;
        let mut files = vec![];
        for f in &s.files {
            let bytes =
                self.ports.blobs.get(&f.blob.id).await?.ok_or_else(|| {
                    CoreError::Unavailable("selected workspace bytes missing".into())
                })?;
            if bytes.len() as u64 != f.blob.bytes
                || format!("{:x}", Sha256::digest(&bytes)) != f.blob.sha256
            {
                return Err(CoreError::Unavailable(
                    "selected workspace checksum mismatch".into(),
                ));
            }
            files.push((f.clone(), bytes));
        }
        Ok(files)
    }
    pub async fn save_workspace_capture_file(
        &self,
        c: &Caller,
        id: &str,
        round: usize,
        file: WorkspaceSelection,
        bytes: &[u8],
    ) -> CoreResult<()> {
        let (_, r) = self.live_workspace_run(c, id, round).await?;
        let mut w = r
            .workspace_runtime
            .clone()
            .ok_or_else(|| CoreError::conflict("workspace runtime missing"))?;
        if !workspace_path(&file.path)
            || file.bytes > WORKSPACE_TRANSFER_FILE
            || bytes.len() as u64 != file.bytes
            || format!("{:x}", Sha256::digest(bytes)) != file.sha256
        {
            return Err(CoreError::invalid("invalid selected capture bytes"));
        }
        let intent = w
            .capture_intent
            .as_ref()
            .ok_or_else(|| CoreError::conflict("capture intent missing"))?;
        if intent["files"]
            .as_array()
            .is_none_or(|a| !a.contains(&json!(file)))
        {
            return Err(CoreError::conflict("file is not in admitted capture"));
        }
        if let Some(saved) = w.captured.iter().find(|f| f.path == file.path) {
            return if saved.blob.bytes == file.bytes && saved.blob.sha256 == file.sha256 {
                Ok(())
            } else {
                Err(CoreError::conflict("captured file changed"))
            };
        }
        let source = self.workspace_restore_files(c, id, round).await?;
        let old = source
            .iter()
            .find(|(f, _)| f.path == file.path)
            .map(|(f, _)| f);
        let blob = self
            .ports
            .blobs
            .put(bytes, "application/octet-stream")
            .await?;
        let allocated = blob.id.clone();
        w.captured.push(WorkspaceFile {
            path: file.path,
            version: old.map_or(Ok(1), |f| {
                f.version
                    .checked_add(1)
                    .ok_or_else(|| CoreError::invalid("file version exhausted"))
            })?,
            blob,
            creator: old.map_or(r.owner.clone(), |f| f.creator.clone()),
            rights: old.map_or(ResourceRights::ReferenceOnly, |f| f.rights),
        });
        let result = self
            .save_workspace_runtime(c, id, &r.workspace_runtime.unwrap(), w)
            .await;
        if matches!(
            result,
            Err(CoreError::Conflict(_) | CoreError::StaleRevision { .. })
        ) {
            let _ = self.ports.blobs.discard(&allocated).await;
        }
        result
    }
    pub async fn commit_workspace_capture(
        &self,
        c: &Caller,
        id: &str,
        round: usize,
    ) -> CoreResult<String> {
        let (p, mut r) = self.live_workspace_run(c, id, round).await?;
        let w = r
            .workspace_runtime
            .clone()
            .ok_or_else(|| CoreError::conflict("workspace runtime missing"))?;
        let intent = w
            .capture_intent
            .as_ref()
            .ok_or_else(|| CoreError::conflict("capture intent missing"))?;
        let selected: Vec<WorkspaceSelection> = serde_json::from_value(intent["files"].clone())
            .map_err(|_| CoreError::invalid("invalid capture selection"))?;
        if selected.len() != w.captured.len()
            || selected.iter().any(|f| {
                !w.captured.iter().any(|b| {
                    b.path == f.path && b.blob.bytes == f.bytes && b.blob.sha256 == f.sha256
                })
            })
        {
            return Err(CoreError::conflict(
                "partial capture cannot become a checkpoint",
            ));
        }
        workspace_transfer_bounds(&w.captured)?;
        for file in &w.captured {
            let bytes = self.ports.blobs.get(&file.blob.id).await?.ok_or_else(|| {
                CoreError::Unavailable("captured file missing before checkpoint commit".into())
            })?;
            if bytes.len() as u64 != file.blob.bytes
                || format!("{:x}", Sha256::digest(&bytes)) != file.blob.sha256
            {
                return Err(CoreError::Unavailable(
                    "captured checksum changed before checkpoint commit".into(),
                ));
            }
        }
        let h = self.ports.exploration.workspace(&r.project).await?;
        let source = h
            .snapshots
            .iter()
            .find(|s| s.id == w.source_snapshot && s.digest == w.source_digest)
            .ok_or_else(|| CoreError::conflict("capture source missing"))?;
        let plan = if let Some(plan) = &w.capture_commit {
            plan.clone()
        } else {
            let mut files = w.captured.clone();
            for f in &mut files {
                let visible = h
                    .artifacts
                    .iter()
                    .filter_map(|a| a.file.as_ref())
                    .filter(|a| a.path == f.path)
                    .map(|f| f.version)
                    .max()
                    .unwrap_or(0);
                f.version = self
                    .ports
                    .exploration
                    .reserve_workspace_file_version(&r.project, &f.path, visible)
                    .await?;
            }
            let plan = capture_commit_plan(
                &r,
                &w,
                &c.person,
                p.revision,
                source,
                files,
                self.ports.clock.now(),
            )?;
            // Reserve before admission, then persist the WHOLE construction before
            // any candidate insert. Interruption before this CAS only wastes version
            // numbers; after it every lease replays these exact metadata bytes.
            self.live_workspace_run(c, id, round).await?;
            r.workspace_runtime.as_mut().unwrap().capture_commit = Some(plan.clone());
            self.save_exploration(&mut r).await?;
            plan
        };
        let expected_plan = capture_commit_plan(
            &r,
            &w,
            &c.person,
            plan.snapshot.project_revision,
            source,
            plan.snapshot.files.clone(),
            plan.snapshot.created_at,
        )?;
        if plan.snapshot.project_revision > p.revision
            || serde_json::to_value(&plan).ok() != serde_json::to_value(&expected_plan).ok()
        {
            return Err(CoreError::conflict("capture commit metadata changed"));
        }
        for _ in 0..256 {
            self.live_workspace_run(c, id, round).await?;
            let mut h = self.ports.exploration.workspace(&r.project).await?;
            if let Some(s) = h.snapshots.iter().find(|s| s.id == plan.snapshot.id) {
                return if serde_json::to_value(s).ok() == serde_json::to_value(&plan.snapshot).ok()
                {
                    Ok(s.id.clone())
                } else {
                    Err(CoreError::conflict("capture checkpoint conflict"))
                };
            }
            let mut appended = false;
            for artifact in &plan.artifacts {
                if let Some(a) = h.artifacts.iter().find(|a| a.id == artifact.id) {
                    if serde_json::to_value(a).ok() != serde_json::to_value(artifact).ok() {
                        return Err(CoreError::conflict("capture artifact identity conflict"));
                    }
                } else {
                    h.artifacts.push(artifact.clone());
                    appended = true;
                    break;
                }
            }
            let expected = h.revision;
            h.revision += 1;
            if !appended {
                h.snapshots.push(plan.snapshot.clone());
            }
            history_budget(&h)?;
            match self.ports.exploration.save_workspace(&h, expected).await {
                Ok(()) if !appended => return Ok(plan.snapshot.id.clone()),
                Ok(()) | Err(CoreError::Conflict(_) | CoreError::StaleRevision { .. }) => continue,
                Err(e) => return Err(e),
            }
        }
        Err(CoreError::conflict(
            "workspace checkpoint contention; retry original capture",
        ))
    }
}

/// All capture metadata is derived here, once from live state, then checked
/// against immutable runtime/source inputs on every replay. Only the admitted
/// version numbers and project revision come from the saved internal plan.
fn capture_commit_plan(
    r: &ExplorationRun,
    w: &WorkspaceRuntime,
    actor: &crate::ids::PersonId,
    project_revision: u64,
    source: &WorkspaceSnapshot,
    files: Vec<WorkspaceFile>,
    created_at: chrono::DateTime<chrono::Utc>,
) -> CoreResult<WorkspaceCaptureCommit> {
    if files.len() != w.captured.len()
        || files.iter().zip(&w.captured).any(|(f, captured)| {
            let mut expected = captured.clone();
            expected.version = f.version;
            f.version == 0 || serde_json::to_value(f).ok() != serde_json::to_value(expected).ok()
        })
    {
        return Err(CoreError::conflict(
            "capture plan differs from validated receipts",
        ));
    }
    let provenance = WorkspaceProvenance {
        run: r.id.clone(),
        round: w.round,
        authorization_generation: r.authorization_generation,
        source_snapshot: w.source_snapshot.clone(),
        source_digest: w.source_digest.clone(),
    };
    let key = format!("capture-{}-{}", r.id, w.round);
    let artifacts: Vec<_> = files
        .iter()
        .zip(&w.captured)
        .map(|(file, receipt)| {
            Ok(WorkspaceArtifact {
                id: super::workspace::workspace_command_id(&r.id, &key, &file.path)?,
                project: r.project.clone(),
                request_key: format!("{key}:{}", file.path),
                request_digest: workspace_digest(&(&r.id, w.round, receipt))?,
                text: "Selected output captured from an authorized private research turn.".into(),
                context: WorkspaceContext::Project,
                file: Some(file.clone()),
                url: None,
                actor: actor.clone(),
                agent_owner: None,
                created_at,
                provenance: Some(provenance.clone()),
            })
        })
        .collect::<CoreResult<_>>()?;
    let output_ids: Vec<_> = artifacts.iter().map(|a| a.id.clone()).collect();
    let digest = workspace_digest(&(
        "mathesis.workspace-snapshot.v1",
        &r.project,
        project_revision,
        source.question_revision,
        &output_ids,
        &files,
        &source.id,
        &provenance,
    ))?;
    let plan = WorkspaceCaptureCommit {
        artifacts,
        snapshot: WorkspaceSnapshot {
            id: super::workspace::workspace_command_id(&r.id, "checkpoint", &key)?,
            project: r.project.clone(),
            project_revision,
            question_revision: source.question_revision,
            request_key: key,
            request_digest: workspace_digest(&(
                "mathesis.workspace-capture.v1",
                &provenance,
                &w.capture_intent,
                &w.captured,
            ))?,
            artifacts: output_ids,
            files,
            parent: Some(source.id.clone()),
            digest,
            actor: actor.clone(),
            created_at,
            provenance: Some(provenance),
        },
    };
    if serde_json::to_vec(&plan)
        .map_err(|_| CoreError::invalid("invalid capture metadata"))?
        .len()
        > 768 * 1024
    {
        return Err(CoreError::invalid("capture commit metadata exceeds limits"));
    }
    Ok(plan)
}
