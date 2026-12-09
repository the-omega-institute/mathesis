use super::{App, clamp};
use crate::{
    CoreError, CoreResult,
    ids::{PersonId, SubmissionId, new_uuid},
    model::*,
    ports::{JobKind, Listing},
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

fn digest(value: &impl serde::Serialize) -> CoreResult<String> {
    Ok(format!(
        "{:x}",
        Sha256::digest(
            serde_json::to_vec(value).map_err(|_| CoreError::invalid("invalid research input"))?
        )
    ))
}
fn text(value: &str, max: usize, label: &str) -> CoreResult<()> {
    if value.trim().is_empty()
        || value.len() > max
        || value
            .chars()
            .any(|c| c.is_control() && !"\n\r\t".contains(c))
    {
        return Err(CoreError::invalid(format!("invalid {label}")));
    }
    Ok(())
}
fn request_key(key: &str) -> CoreResult<()> {
    if !(8..=100).contains(&key.len())
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    {
        return Err(CoreError::invalid(
            "request_key must contain 8–100 letters, digits, hyphens or underscores",
        ));
    }
    Ok(())
}
fn revision(p: &ResearchProject, expected: u64) -> CoreResult<()> {
    if p.revision != expected {
        return Err(CoreError::StaleRevision {
            kind: "research project",
            id: p.id.clone(),
        });
    }
    Ok(())
}
pub fn exploration_job_id(run: &str) -> SubmissionId {
    SubmissionId(format!("exploration:{run}"))
}

impl App {
    pub async fn new_research_project(
        &self,
        caller: &Caller,
        input: NewResearchProject,
    ) -> CoreResult<ResearchProject> {
        let create_digest = input
            .request_key
            .as_ref()
            .map(|key| {
                super::workspace::workspace_key(key)?;
                super::workspace::workspace_digest(&input)
            })
            .transpose()?;
        let create_id = input
            .request_key
            .as_ref()
            .map(|key| {
                super::workspace::workspace_command_id(
                    caller.person.as_str(),
                    "project-create",
                    key,
                )
            })
            .transpose()?;
        if let Some(id) = &create_id
            && let Some(p) = self.ports.exploration.project(id).await?
        {
            if p.owner != caller.person {
                return Err(CoreError::not_found("research project", id));
            }
            return if p.create_digest == create_digest {
                Ok(p)
            } else {
                Err(CoreError::conflict(
                    "project request key binds different input",
                ))
            };
        }
        text(&input.seed, 20_000, "research question")?;
        if self.ports.people.get(&caller.person).await?.is_none() {
            return Err(CoreError::Unauthenticated);
        }
        let title = if input.title.trim().is_empty() {
            input.seed.trim().chars().take(100).collect()
        } else {
            input.title.trim().to_owned()
        };
        text(&title, 500, "title")?;
        let now = self.ports.clock.now();
        let p = ResearchProject {
            create_digest,
            id: create_id.unwrap_or_else(new_uuid),
            owner: caller.person.clone(),
            revision: 0,
            title: title.clone(),
            seed: input.seed.trim().into(),
            seed_revision: 1,
            seed_history: vec![ProjectSeedVersion {
                version: 1,
                title: title.clone(),
                seed: input.seed.trim().into(),
                editor: caller.person.clone(),
                created_at: now,
            }],
            members: BTreeMap::new(),
            resources: vec![],
            processing_allowed: false,
            authorization_generation: 0,
            active_run: None,
            repository_maintainers: vec![],
            repository_bindings: BTreeMap::new(),
            repository_grant_history: vec![],
            created_at: now,
            updated_at: now,
        };
        match self.ports.exploration.insert_project(&p).await {
            Ok(()) => Ok(p),
            Err(CoreError::Conflict(_)) if input.request_key.is_some() => {
                let existing = self.research_project(caller, &p.id).await?;
                if existing.create_digest == p.create_digest {
                    Ok(existing)
                } else {
                    Err(CoreError::conflict(
                        "project request key binds different input",
                    ))
                }
            }
            Err(error) => Err(error),
        }
    }
    pub async fn research_project(&self, caller: &Caller, id: &str) -> CoreResult<ResearchProject> {
        self.ports
            .exploration
            .project(id)
            .await?
            .filter(|p| p.can_read(caller))
            .ok_or_else(|| CoreError::not_found("research project", id))
    }
    pub async fn research_projects(
        &self,
        caller: &Caller,
        limit: Option<u32>,
        before: Option<String>,
    ) -> CoreResult<Listing<ResearchProject>> {
        self.ports
            .exploration
            .projects(&caller.person, clamp(limit), before)
            .await
    }
    async fn save_project(&self, p: &mut ResearchProject) -> CoreResult<()> {
        if p.resources.len() > 500
            || p.members.len() > 100
            || serde_json::to_vec(p)
                .map_err(|_| CoreError::invalid("invalid project"))?
                .len()
                > 2 * 1024 * 1024
        {
            return Err(CoreError::invalid(
                "project resource history exceeds its storage limit",
            ));
        }
        let expected = p.revision;
        p.revision += 1;
        p.updated_at = self.ports.clock.now();
        self.ports.exploration.replace_project(p, expected).await
    }
    pub async fn edit_research_project(
        &self,
        caller: &Caller,
        id: &str,
        input: EditResearchProject,
    ) -> CoreResult<ResearchProject> {
        let mut p = self.research_project(caller, id).await?;
        if !p.can_edit(caller) {
            return Err(CoreError::forbidden("project editor required"));
        }
        revision(&p, input.revision)?;
        text(&input.seed, 20_000, "research question")?;
        text(&input.title, 500, "title")?;
        if p.seed != input.seed.trim() || p.title != input.title.trim() {
            p.seed_revision += 1;
            p.seed_history.push(ProjectSeedVersion {
                version: p.seed_revision,
                title: input.title.trim().into(),
                seed: input.seed.trim().into(),
                editor: caller.person.clone(),
                created_at: self.ports.clock.now(),
            });
        }
        p.seed = input.seed.trim().into();
        p.title = input.title.trim().into();
        self.save_project(&mut p).await?;
        Ok(p)
    }
    pub async fn set_project_member(
        &self,
        caller: &Caller,
        id: &str,
        expected: u64,
        person: PersonId,
        role: Option<ProjectRole>,
    ) -> CoreResult<ResearchProject> {
        let mut p = self.research_project(caller, id).await?;
        if p.owner != caller.person {
            return Err(CoreError::forbidden("project owner required"));
        }
        revision(&p, expected)?;
        if person == p.owner {
            return Err(CoreError::invalid("the owner cannot be demoted"));
        }
        if self.ports.people.get(&person).await?.is_none() {
            return Err(CoreError::invalid("invite an existing Mathesis account"));
        }
        if let Some(role) = role {
            p.members.insert(person, role);
        } else {
            p.members.remove(&person);
        }
        self.save_project(&mut p).await?;
        Ok(p)
    }
    pub async fn add_project_resource(
        &self,
        caller: &Caller,
        id: &str,
        input: NewProjectResource,
    ) -> CoreResult<ResearchProject> {
        self.project_resource(caller, id, input, None).await
    }
    async fn project_resource(
        &self,
        caller: &Caller,
        id: &str,
        input: NewProjectResource,
        media: Option<ProjectMedia>,
    ) -> CoreResult<ResearchProject> {
        let mut p = self.research_project(caller, id).await?;
        revision(&p, input.revision)?;
        if !p.can_edit(caller) && p.members.get(&caller.person) != Some(&ProjectRole::Contributor) {
            return Err(CoreError::forbidden("contributor access required"));
        }
        text(&input.title, 500, "resource title")?;
        if ![
            "literature",
            "note",
            "manuscript",
            "formalization",
            "experiment",
            "media",
        ]
        .contains(&input.kind.as_str())
        {
            return Err(CoreError::invalid("unknown resource kind"));
        }
        if input.text.len() > 100_000 {
            return Err(CoreError::invalid("resource text exceeds 100,000 bytes"));
        }
        if let Some(url) = &input.url {
            let u = url::Url::parse(url).map_err(|_| CoreError::invalid("invalid resource URL"))?;
            if url.len() > 2048
                || !["https", "http"].contains(&u.scheme())
                || !u.username().is_empty()
                || u.password().is_some()
            {
                return Err(CoreError::invalid(
                    "use an HTTP(S) resource URL without credentials",
                ));
            }
        }
        let prior = if let Some(id) = &input.id {
            Some(
                p.resources
                    .iter()
                    .rev()
                    .find(|r| &r.id == id)
                    .ok_or_else(|| CoreError::not_found("resource", id))?
                    .clone(),
            )
        } else {
            None
        };
        if let Some(prior) = &prior
            && !p.can_edit(caller)
            && prior.creator != caller.person
        {
            return Err(CoreError::forbidden(
                "contributors can revise their own resources",
            ));
        }
        p.resources.push(ProjectResource {
            workspace: None,
            id: prior
                .as_ref()
                .map(|r| r.id.clone())
                .unwrap_or_else(new_uuid),
            version: prior.as_ref().map(|r| r.version + 1).unwrap_or(1),
            title: input.title.trim().into(),
            kind: input.kind,
            text: input.text,
            url: input.url,
            rights: input.rights,
            media: media.or_else(|| prior.as_ref().and_then(|r| r.media.clone())),
            creator: prior
                .as_ref()
                .map(|r| r.creator.clone())
                .unwrap_or_else(|| caller.person.clone()),
            editor: caller.person.clone(),
            created_at: self.ports.clock.now(),
        });
        self.save_project(&mut p).await?;
        Ok(p)
    }
    pub async fn add_project_media(
        &self,
        caller: &Caller,
        id: &str,
        input: NewProjectResource,
        filename: String,
        bytes: Vec<u8>,
    ) -> CoreResult<ResearchProject> {
        // Check access and input revision before allocating a blob.
        let p = self.research_project(caller, id).await?;
        revision(&p, input.revision)?;
        if !p.can_edit(caller) && p.members.get(&caller.person) != Some(&ProjectRole::Contributor) {
            return Err(CoreError::forbidden("contributor access required"));
        }
        if bytes.is_empty()
            || bytes.len() > 30 * 1024 * 1024
            || filename.is_empty()
            || filename.len() > 200
            || filename
                .chars()
                .any(|c| c.is_control() || "/\\".contains(c))
        {
            return Err(CoreError::invalid("invalid media file (maximum 30 MiB)"));
        }
        let content_type = passive_media_type(&bytes).to_owned();
        let blob = self.ports.blobs.put(&bytes, &content_type).await?;
        // Retain the blob on uncertain aggregate writes; never erase a potentially referenced file.
        self.project_resource(
            caller,
            id,
            input,
            Some(ProjectMedia {
                filename,
                content_type,
                blob,
            }),
        )
        .await
    }
    pub async fn project_media(
        &self,
        caller: &Caller,
        id: &str,
        resource: &str,
        version: u32,
    ) -> CoreResult<(ProjectMedia, Vec<u8>)> {
        let p = self.research_project(caller, id).await?;
        let media = p
            .resources
            .iter()
            .find(|r| r.id == resource && r.version == version)
            .and_then(|r| r.media.clone())
            .ok_or_else(|| CoreError::not_found("media", resource))?;
        let bytes = self
            .ports
            .blobs
            .get(&media.blob.id)
            .await?
            .ok_or_else(|| CoreError::not_found("media", resource))?;
        Ok((media, bytes))
    }
    pub(super) async fn save_exploration(&self, r: &mut ExplorationRun) -> CoreResult<()> {
        if serde_json::to_vec(r)
            .map_err(|_| CoreError::invalid("invalid exploration state"))?
            .len()
            > 14 * 1024 * 1024
        {
            return Err(CoreError::invalid("exploration state exceeds 14 MiB"));
        }
        let expected = r.revision;
        r.revision += 1;
        r.updated_at = self.ports.clock.now();
        self.ports.exploration.replace_run(r, expected).await
    }
    pub async fn start_exploration(
        &self,
        caller: &Caller,
        id: &str,
        input: NewExplorationRun,
    ) -> CoreResult<ExplorationRunView> {
        self.start_exploration_with_binding(caller, id, input, None)
            .await
    }
    pub(super) async fn start_exploration_with_binding(
        &self,
        caller: &Caller,
        id: &str,
        input: NewExplorationRun,
        binding: Option<serde_json::Value>,
    ) -> CoreResult<ExplorationRunView> {
        let mut p = self.research_project(caller, id).await?;
        if caller.person != p.owner {
            return Err(CoreError::forbidden(
                "only the owner authorizes research execution",
            ));
        }
        request_key(&input.request_key)?;
        if !(1..=5).contains(&input.rounds)
            || !(1..=60).contains(&input.minutes)
            || input.processing_request != AI_PROCESSING_REQUEST_VERSION
        {
            return Err(CoreError::invalid(
                "authorize 1–5 research rounds within 1–60 minutes using the current processing request",
            ));
        }
        if let Some(r) = self
            .ports
            .exploration
            .run_request(id, &input.request_key)
            .await?
        {
            if binding.as_ref().is_some_and(|b| {
                if b["workspace_contract"] == 1 {
                    r.provider_binding.as_ref().is_none_or(|old| {
                        [
                            "workspace_contract",
                            "snapshot",
                            "snapshot_digest",
                            "snapshot_question_revision",
                        ]
                        .iter()
                        .any(|key| old[*key] != b[*key])
                    })
                } else {
                    r.provider_binding.as_ref() != Some(b)
                }
            }) || (binding.is_none()
                && r.provider_binding
                    .as_ref()
                    .is_some_and(|b| b["workspace_contract"] == 1))
                || r.input.project_revision != input.revision
                || r.max_rounds != input.rounds
                || (r.deadline - r.created_at).num_minutes() != i64::from(input.minutes)
            {
                return Err(CoreError::conflict(
                    "request key already identifies different research inputs",
                ));
            }
            if p.active_run.as_deref() != Some(&r.id) && r.state == ExplorationState::Queued {
                revision(&p, input.revision)?;
                if r.authorization_generation != p.authorization_generation {
                    return Err(CoreError::conflict("research authorization changed"));
                }
                if let Some(active) = &p.active_run
                    && self
                        .ports
                        .exploration
                        .run(active)
                        .await?
                        .is_some_and(|r| r.state.active() && r.deadline > self.ports.clock.now())
                {
                    return Err(CoreError::conflict("another research run is active"));
                }
                p.active_run = Some(r.id.clone());
                p.processing_allowed = true;
                self.save_project(&mut p).await?;
            }
            if p.active_run.as_deref() == Some(&r.id) && r.state == ExplorationState::Queued {
                self.queue_exploration(&r.id).await?;
            }
            return Ok(r.into());
        }
        if self
            .ports
            .exploration
            .run_count(
                &p.owner,
                self.ports.clock.now() - chrono::Duration::hours(24),
            )
            .await?
            >= self.attempts_per_day as u64
        {
            return Err(CoreError::conflict(
                "the rolling 24-hour exploration request limit has been reached",
            ));
        }
        revision(&p, input.revision)?;
        if let Some(active) = &p.active_run
            && self
                .ports
                .exploration
                .run(active)
                .await?
                .is_some_and(|r| r.state.active() && r.deadline > self.ports.clock.now())
        {
            return Err(CoreError::conflict(
                "stop or finish the current exploration first",
            ));
        }
        // Empty/failed retries must not hide the latest useful research.
        let mut previous = Vec::new();
        let mut before = None;
        loop {
            let page = self.ports.exploration.runs(id, 20, before).await?;
            for run in page.items {
                if !run.rounds.is_empty() {
                    previous.push(run);
                }
                if previous.len() == 2 {
                    break;
                }
            }
            before = page.next_before;
            if previous.len() == 2 || before.is_none() {
                break;
            }
        }
        let mut latest = BTreeMap::new();
        for resource in &p.resources {
            latest.insert(resource.id.clone(), resource.clone());
        }
        let mut snapshot = ExplorationSnapshot {
            workspace_context: if binding.is_none() { None } else {
                let context = self.workspace_context_selection(id,binding.as_ref().and_then(|b|b["snapshot"].as_str())).await?;
                (!context.artifacts.is_empty()).then_some(context)
            },
            project_revision: p.revision,
            seed_revision: p.seed_revision,
            title: p.title.clone(),
            seed: p.seed.clone(),
            resources: latest.into_values().collect(),
            prior_findings: previous
                .into_iter()
                .filter(|r| !r.rounds.is_empty())
                .map(|r| PriorExploration {
                    run: r.id,
                    seed: r.input.seed,
                    seed_revision: r.input.seed_revision,
                    input_digest: r.input_digest,
                    rounds: r.rounds,
                })
                .collect(),
            history_limits: vec!["Context includes at most the two most recent runs with saved findings; older research remains in project history.".into()],
        };
        // Keep original rounds byte-for-byte. Omit older complete rounds when
        // bounded context cannot carry them, and name that omission explicitly.
        while serde_json::to_vec(&snapshot)
            .map_err(|_| CoreError::invalid("invalid snapshot"))?
            .len()
            > 511 * 1024
        {
            let Some(prior) = snapshot.prior_findings.last_mut() else {
                break;
            };
            prior.rounds.remove(0);
            if prior.rounds.is_empty() {
                snapshot.prior_findings.pop();
            }
            if snapshot.history_limits.len() == 1 {
                snapshot.history_limits.push("Older saved rounds were omitted to fit the context bound; this input is not the complete research history.".into());
            }
        }
        while serde_json::to_vec(&snapshot)
            .map_err(|_| CoreError::invalid("invalid snapshot"))?
            .len()
            > 511 * 1024
        {
            if snapshot
                .workspace_context
                .as_ref()
                .is_some_and(|c| !c.artifacts.is_empty())
            {
                let c = snapshot
                    .workspace_context
                    .as_mut()
                    .expect("selected context");
                c.artifacts.remove(0);
                c.omitted_artifacts += 1;
            } else {
                break;
            }
        }
        if serde_json::to_vec(&snapshot)
            .map_err(|_| CoreError::invalid("invalid snapshot"))?
            .len()
            > 512 * 1024
        {
            return Err(CoreError::invalid(
                "research input exceeds 512 KiB; shorten selected resource text",
            ));
        }
        let now = self.ports.clock.now();
        let r = ExplorationRun {
            id: new_uuid(),
            project: id.into(),
            owner: p.owner.clone(),
            revision: 0,
            request_key: input.request_key,
            processing_request: input.processing_request,
            authorization_generation: p.authorization_generation,
            input_digest: digest(&snapshot)?,
            input: snapshot,
            max_rounds: input.rounds,
            deadline: now + chrono::Duration::minutes(i64::from(input.minutes)),
            state: ExplorationState::Queued,
            reason: None,
            rounds: vec![],
            evidence: None,
            progress: serde_json::Value::Null,
            provider_binding: binding,
            provider_history: vec![],
            workspace_runtime: None,
            workspace_history: vec![],
            created_at: now,
            updated_at: now,
        };
        self.ports.exploration.insert_run(&r).await?;
        p.active_run = Some(r.id.clone());
        p.processing_allowed = true;
        self.save_project(&mut p).await?;
        self.queue_exploration(&r.id).await?;
        Ok(r.into())
    }
    async fn queue_exploration(&self, run: &str) -> CoreResult<()> {
        self.ports
            .queue
            .enqueue(&exploration_job_id(run), JobKind::Exploration)
            .await
    }
    pub async fn exploration_runs(
        &self,
        caller: &Caller,
        id: &str,
        limit: Option<u32>,
        before: Option<String>,
    ) -> CoreResult<Listing<ExplorationRunView>> {
        self.research_project(caller, id).await?;
        let page = self
            .ports
            .exploration
            .runs(id, clamp(limit), before)
            .await?;
        Ok(Listing {
            items: page.items.into_iter().map(Into::into).collect(),
            next_before: page.next_before,
        })
    }
    pub async fn control_exploration(
        &self,
        caller: &Caller,
        project: &str,
        id: &str,
        resume: bool,
    ) -> CoreResult<ExplorationRunView> {
        let mut p = self.research_project(caller, project).await?;
        if p.owner != caller.person {
            return Err(CoreError::forbidden("project owner required"));
        }
        let mut r = self
            .ports
            .exploration
            .run(id)
            .await?
            .filter(|r| r.project == project)
            .ok_or_else(|| CoreError::not_found("exploration run", id))?;
        if resume {
            if r.state != ExplorationState::Paused
                || r.deadline <= self.ports.clock.now()
                || r.authorization_generation != p.authorization_generation
                || p.active_run.as_deref() != Some(id)
            {
                return Err(CoreError::conflict(
                    "this run cannot resume; start a new bounded run",
                ));
            }
            r.state = ExplorationState::Queued;
            r.reason = None;
            self.save_exploration(&mut r).await?;
        } else if r.state.active() {
            // Revoke first; a failed run update cannot leave external calls authorized.
            if p.active_run.as_deref() == Some(id) {
                p.authorization_generation += 1;
                p.processing_allowed = false;
                self.save_project(&mut p).await?;
            }
            r.state = ExplorationState::Stopped;
            r.reason = Some("Stopped by the owner; in-flight work is being cancelled.".into());
            self.save_exploration(&mut r).await?;
        }
        self.queue_exploration(id).await?;
        Ok(r.into())
    }
    /// Internal provider access, never a web projection or a publication grant.
    pub async fn exploration_execution(
        &self,
        caller: &Caller,
        id: &str,
    ) -> CoreResult<(ResearchProject, ExplorationRun)> {
        caller.require(Role::Reviewer)?;
        let r = self
            .ports
            .exploration
            .run(id)
            .await?
            .ok_or_else(|| CoreError::not_found("exploration run", id))?;
        let p = self
            .ports
            .exploration
            .project(&r.project)
            .await?
            .ok_or_else(|| CoreError::not_found("research project", &r.project))?;
        Ok((p, r))
    }
    pub async fn bind_exploration_provider(
        &self,
        caller: &Caller,
        id: &str,
        binding: serde_json::Value,
    ) -> CoreResult<()> {
        let (p, mut r) = self.exploration_execution(caller, id).await?;
        if !exploration_authorized(&p, &r, self.ports.clock.now()) {
            return Err(CoreError::conflict(
                "research authorization is no longer active",
            ));
        }
        if r.provider_binding.is_none() {
            r.provider_binding = Some(binding);
            self.save_exploration(&mut r).await?;
        }
        Ok(())
    }
    pub async fn save_exploration_progress(
        &self,
        caller: &Caller,
        id: &str,
        round: usize,
        previous: &serde_json::Value,
        progress: serde_json::Value,
    ) -> CoreResult<()> {
        let (_, mut r) = self.exploration_execution(caller, id).await?;
        if r.rounds.len() != round || &r.progress != previous {
            return Err(CoreError::StaleRevision {
                kind: "exploration progress",
                id: id.into(),
            });
        }
        if serde_json::to_vec(&progress)
            .map_err(|_| CoreError::invalid("invalid provider state"))?
            .len()
            > 4 * 1024 * 1024
        {
            return Err(CoreError::invalid("provider state exceeds 4 MiB"));
        }
        r.progress = progress;
        self.save_exploration(&mut r).await
    }
    pub async fn save_exploration_evidence(
        &self,
        caller: &Caller,
        id: &str,
        evidence: ExplorationEvidence,
    ) -> CoreResult<()> {
        let (p, mut r) = self.exploration_execution(caller, id).await?;
        if !exploration_authorized(&p, &r, self.ports.clock.now()) {
            return Err(CoreError::conflict(
                "research authorization is no longer active",
            ));
        }
        if r.evidence.is_none() {
            r.evidence = Some(evidence);
            r.state = ExplorationState::Running;
            self.save_exploration(&mut r).await?;
        }
        Ok(())
    }
    pub async fn finish_exploration_round(
        &self,
        caller: &Caller,
        id: &str,
        expected_round: usize,
        mut round: ExplorationRound,
    ) -> CoreResult<bool> {
        let (p, mut r) = self.exploration_execution(caller, id).await?;
        if !p.processing_allowed
            || p.active_run.as_deref() != Some(id)
            || p.authorization_generation != r.authorization_generation
            || !matches!(
                r.state,
                ExplorationState::Queued | ExplorationState::Running
            )
        {
            return Err(CoreError::conflict(
                "research authorization is no longer active",
            ));
        }
        if r.rounds.len() != expected_round {
            return Err(CoreError::conflict("research round already advanced"));
        }
        text(&round.summary, 30_000, "research summary")?;
        if serde_json::to_vec(&round)
            .map_err(|_| CoreError::invalid("invalid research result"))?
            .len()
            > 100_000
            || round.assumptions.len() > 30
            || round.findings.len() > 30
            || round.next_steps.len() > 20
            || round.limits.len() > 30
        {
            return Err(CoreError::invalid("research result exceeds its limits"));
        }
        if r.rounds.len() >= r.max_rounds as usize {
            return Ok(false);
        }
        round.completed_at = Some(self.ports.clock.now());
        r.rounds.push(round);
        r.provider_history.push(std::mem::take(&mut r.progress));
        if let Some(runtime) = r.workspace_runtime.take() {
            r.workspace_history.push(runtime);
        }
        let budget_remains = r.rounds.len() < r.max_rounds as usize;
        let more = budget_remains && r.deadline > self.ports.clock.now();
        r.state = if more {
            ExplorationState::Running
        } else if budget_remains {
            r.reason = Some(
                "The time limit was reached; the completed in-flight result is retained.".into(),
            );
            ExplorationState::Paused
        } else {
            ExplorationState::Completed
        };
        self.save_exploration(&mut r).await?;
        Ok(more)
    }
    pub async fn pause_exploration(
        &self,
        caller: &Caller,
        id: &str,
        reason: &str,
    ) -> CoreResult<()> {
        let (_, mut r) = self.exploration_execution(caller, id).await?;
        if r.state == ExplorationState::Queued || r.state == ExplorationState::Running {
            r.state = ExplorationState::Paused;
            r.reason = Some(reason.into());
            self.save_exploration(&mut r).await?;
        }
        Ok(())
    }
    pub(crate) async fn reconcile_explorations(&self) -> CoreResult<()> {
        let mut before = None;
        loop {
            let page = self.ports.exploration.pending_runs(100, before).await?;
            for r in page.items {
                if let Some(p) = self.ports.exploration.project(&r.project).await?
                    && (p.active_run.as_deref() == Some(&r.id)
                        || r.state == ExplorationState::Stopped)
                {
                    self.queue_exploration(&r.id).await?;
                }
            }
            before = page.next_before;
            if before.is_none() {
                break;
            }
        }
        Ok(())
    }
    pub async fn publish_preprint(
        &self,
        caller: &Caller,
        authentication: AuthenticationMethod,
        id: &str,
        input: NewPreprintRelease,
    ) -> CoreResult<PreprintRelease> {
        let p = self.research_project(caller, id).await?;
        if p.owner != caller.person || authentication != AuthenticationMethod::CookieSession {
            return Err(CoreError::forbidden(
                "publication requires the owner's browser session",
            ));
        }
        request_key(&input.request_key)?;
        let request_digest = digest(&input)?;
        if let Some(r) = self
            .ports
            .exploration
            .release_request(id, &input.request_key)
            .await?
        {
            if r.request_digest != request_digest {
                return Err(CoreError::conflict(
                    "release request key already binds another public package",
                ));
            }
            return Ok(r);
        }
        revision(&p, input.revision)?;
        if !input.rights_confirmed
            || !["CC-BY-4.0", "CC0-1.0"].contains(&input.license.as_str())
            || input.authors.is_empty()
            || input.authors.len() > 100
        {
            return Err(CoreError::invalid(
                "confirm publication rights, authors and an offered public license",
            ));
        }
        for author in &input.authors {
            text(author, 300, "author name")?;
        }
        text(&input.abstract_text, 20_000, "abstract")?;
        if input
            .resource_versions
            .len()
            .saturating_add(input.research_rounds.len())
            .saturating_add(input.workspace_artifacts.len())
            > 100
        {
            return Err(CoreError::invalid(
                "select at most 100 resources and research rounds",
            ));
        }
        let mut seen = BTreeSet::new();
        let mut resources = Vec::new();
        for key in &input.resource_versions {
            if !seen.insert(key) {
                return Err(CoreError::invalid("duplicate release resource"));
            }
            let r = p
                .resources
                .iter()
                .find(|r| format!("{}@{}", r.id, r.version) == *key)
                .ok_or_else(|| CoreError::invalid("selected resource version does not exist"))?;
            if r.rights == ResourceRights::ReferenceOnly
                && (!r.text.is_empty() || r.media.is_some())
            {
                return Err(CoreError::invalid(
                    "reference-only material cannot be copied into a public release; add a citation-only resource",
                ));
            }
            resources.push(r.clone());
        }
        let workspace_revision = if input.workspace_artifacts.is_empty() {
            None
        } else {
            Some(self.ports.exploration.workspace_revision(id).await?)
        };
        let mut selected_artifacts = BTreeSet::new();
        let mut selected_paths = BTreeSet::new();
        for selection in &input.workspace_artifacts {
            if !selected_artifacts.insert(&selection.artifact) {
                return Err(CoreError::invalid("duplicate workspace artifact"));
            }
            text(&selection.title, 500, "selected artifact title")?;
            if ![
                "note",
                "manuscript",
                "literature",
                "formalization",
                "experiment",
                "media",
            ]
            .contains(&selection.kind.as_str())
            {
                return Err(CoreError::invalid(
                    "classify the selected workspace artifact explicitly",
                ));
            }
            let a = self
                .ports
                .exploration
                .workspace_artifact(id, &selection.artifact)
                .await?
                .filter(|a| a.project == id)
                .ok_or_else(|| {
                    CoreError::invalid("selected artifact is not committed in this project")
                })?;
            let mut body = a.text.clone();
            let (version, rights, creator, media, path) = if let Some(f) = &a.file {
                if selection.file_version != Some(f.version)
                    || selection.file_sha256.as_deref() != Some(&f.blob.sha256)
                    || selection.rights != f.rights
                    || !selected_paths.insert(f.path.clone())
                {
                    return Err(CoreError::conflict(
                        "selected file version, hash, rights or unique path differs",
                    ));
                }
                let bytes = self.ports.blobs.get(&f.blob.id).await?.ok_or_else(|| {
                    CoreError::Unavailable("selected workspace file missing".into())
                })?;
                if bytes.len() as u64 != f.blob.bytes || archive_sha256(&bytes) != f.blob.sha256 {
                    return Err(CoreError::Unavailable(
                        "selected workspace file checksum differs".into(),
                    ));
                }
                if selection.kind == "manuscript" {
                    body = String::from_utf8(bytes).map_err(|_| CoreError::invalid("manuscript file must be complete UTF-8 text; binary/PDF source preparation is unsupported"))?;
                }
                (
                    f.version,
                    f.rights,
                    f.creator.clone(),
                    Some(ProjectMedia {
                        filename: f.path.rsplit('/').next().unwrap_or("file").into(),
                        content_type: "application/octet-stream".into(),
                        blob: f.blob.clone(),
                    }),
                    Some(f.path.clone()),
                )
            } else {
                if selection.file_version.is_some() || selection.file_sha256.is_some() {
                    return Err(CoreError::invalid("text artifact has no file version"));
                }
                (1, selection.rights, a.actor.clone(), None, None)
            };
            if rights == ResourceRights::ReferenceOnly {
                return Err(CoreError::invalid(
                    "reference-only workspace material cannot be copied into a release",
                ));
            }
            resources.push(ProjectResource {
                workspace: Some(PublishedWorkspaceVersion {
                    project_revision: p.revision,
                    workspace_revision: workspace_revision.unwrap_or(0),
                    artifact: a.id.clone(),
                    path,
                    actor: a.actor.clone(),
                    agent_owner: a.agent_owner,
                }),
                id: a.id,
                version,
                title: selection.title.clone(),
                kind: selection.kind.clone(),
                text: body,
                url: a.url,
                rights,
                media,
                creator,
                editor: a.actor,
                created_at: a.created_at,
            });
        }
        if resources
            .iter()
            .filter(|r| r.workspace.is_some() && r.kind == "manuscript")
            .count()
            > 1
        {
            return Err(CoreError::invalid(
                "select one complete workspace manuscript; supporting files keep their own classification",
            ));
        }
        let media_bytes = resources
            .iter()
            .filter_map(|r| r.media.as_ref())
            .fold(0_u64, |sum, m| sum.saturating_add(m.blob.bytes));
        if media_bytes > 64 * 1024 * 1024 {
            return Err(CoreError::invalid("selected public media exceeds 64 MiB"));
        }
        for key in &input.research_rounds {
            if !seen.insert(key) {
                return Err(CoreError::invalid("duplicate research round"));
            }
            let (run, number) = key
                .rsplit_once('@')
                .ok_or_else(|| CoreError::invalid("invalid research round selector"))?;
            let number = number
                .parse::<usize>()
                .map_err(|_| CoreError::invalid("invalid research round number"))?;
            let run = self
                .ports
                .exploration
                .run(run)
                .await?
                .filter(|r| r.project == id)
                .ok_or_else(|| {
                    CoreError::invalid("selected research run does not belong to this project")
                })?;
            let round = number
                .checked_sub(1)
                .and_then(|n| run.rounds.get(n))
                .ok_or_else(|| CoreError::invalid("selected research round does not exist"))?;
            let mut body = format!(
                "AI-assisted research, question version {}.\n\n{}\n\n",
                run.input.seed_revision, round.summary
            );
            for (label, items) in [
                ("Assumptions", &round.assumptions),
                ("Findings", &round.findings),
                ("Next steps", &round.next_steps),
                ("Limits", &round.limits),
            ] {
                body.push_str(&format!("### {label}\n\n"));
                for item in items {
                    body.push_str(&format!("- {item}\n"));
                }
                body.push('\n');
            }
            body.push_str(&format!("Input snapshot: {}. This is model-assisted research, not an independent proof receipt.\n",run.input_digest));
            if let Some(evidence) = &run.evidence {
                body.push_str("\n### Retrieved citation metadata\n\nThese are retrieved metadata and source-index candidates, not opened full text, relevance or proof receipts. External abstracts and source excerpts are omitted.\n\n```json\n");
                body.push_str(
                    &serde_json::to_string_pretty(&evidence.citation_metadata())
                        .map_err(|_| CoreError::invalid("invalid citation metadata"))?,
                );
                body.push_str("\n```\n");
            }
            resources.push(ProjectResource {
                workspace: None,
                id: format!("research-{}", run.id),
                version: number as u32,
                title: format!("Research round {number}"),
                kind: "note".into(),
                text: body,
                url: None,
                rights: ResourceRights::Owned,
                media: None,
                creator: run.owner,
                editor: caller.person.clone(),
                created_at: round.completed_at.unwrap_or(run.created_at),
            });
        }
        if let Some(expected) = workspace_revision
            && self.ports.exploration.workspace_revision(id).await? != expected
        {
            return Err(CoreError::conflict(
                "workspace changed during exact public selection; inspect and retry",
            ));
        }
        let mut latest_version = 0;
        let mut before = None;
        loop {
            let page = self
                .ports
                .exploration
                .releases(Some(id), 100, before)
                .await?;
            latest_version =
                latest_version.max(page.items.iter().map(|r| r.version).max().unwrap_or(0));
            before = page.next_before;
            if before.is_none() {
                break;
            }
        }
        let version = latest_version
            .checked_add(1)
            .ok_or_else(|| CoreError::invalid("preprint version exhausted"))?;
        let now = self.ports.clock.now();
        let mut r = PreprintRelease {
            id: new_uuid(),
            paper: id.into(),
            version,
            request_key: input.request_key,
            request_digest,
            title: p.title,
            authors: input.authors,
            abstract_text: input.abstract_text,
            statement: p.seed,
            resources,
            license: input.license,
            digest: String::new(),
            published_at: now,
            source_revision: workspace_revision.unwrap_or(p.revision),
            rights_confirmed_at: now,
        };
        if serde_json::to_vec(&r)
            .map_err(|_| CoreError::invalid("invalid public release"))?
            .len()
            > 12 * 1024 * 1024
        {
            return Err(CoreError::invalid("public release metadata exceeds 12 MiB"));
        }
        r.digest = r.content_digest();
        self.ports.exploration.insert_release(&r).await?;
        Ok(r)
    }
    pub async fn preprint_release(&self, id: &str) -> CoreResult<PreprintRelease> {
        self.ports
            .exploration
            .release(id)
            .await?
            .ok_or_else(|| CoreError::not_found("preprint release", id))
    }
    pub async fn preprint_releases(
        &self,
        paper: Option<&str>,
        limit: Option<u32>,
        before: Option<String>,
    ) -> CoreResult<Listing<PreprintRelease>> {
        self.ports
            .exploration
            .releases(paper, clamp(limit), before)
            .await
    }
    pub async fn preprint_media(
        &self,
        id: &str,
        resource: &str,
        version: u32,
    ) -> CoreResult<(ProjectMedia, Vec<u8>)> {
        let release = self.preprint_release(id).await?;
        let media = release
            .resources
            .iter()
            .find(|r| r.id == resource && r.version == version)
            .and_then(|r| r.media.clone())
            .ok_or_else(|| CoreError::not_found("public media", resource))?;
        let bytes = self
            .ports
            .blobs
            .get(&media.blob.id)
            .await?
            .ok_or_else(|| CoreError::not_found("public media", resource))?;
        if bytes.len() as u64 != media.blob.bytes
            || format!("{:x}", Sha256::digest(&bytes)) != media.blob.sha256
        {
            return Err(CoreError::conflict(
                "public preprint media bytes differ from the frozen release",
            ));
        }
        Ok((media, bytes))
    }
}
pub fn exploration_authorized(
    p: &ResearchProject,
    r: &ExplorationRun,
    now: chrono::DateTime<chrono::Utc>,
) -> bool {
    p.processing_allowed
        && p.active_run.as_deref() == Some(&r.id)
        && p.authorization_generation == r.authorization_generation
        && matches!(
            r.state,
            ExplorationState::Queued | ExplorationState::Running
        )
        && r.deadline > now
        && r.rounds.len() < r.max_rounds as usize
}
/// Passive preview types come from bytes; active documents remain downloads.
pub fn passive_media_type(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "image/gif"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WAVE") {
        "audio/wav"
    } else if bytes.starts_with(b"OggS") {
        "audio/ogg"
    } else if bytes.starts_with(b"ID3") {
        "audio/mpeg"
    } else if bytes.get(4..8) == Some(b"ftyp") {
        "video/mp4"
    } else {
        "application/octet-stream"
    }
}

impl App {
    pub async fn set_project_repository_access(
        &self,
        caller: &Caller,
        id: &str,
        expected: u64,
        maintainers: Vec<PersonId>,
    ) -> CoreResult<ResearchProject> {
        let mut p = self.research_project(caller, id).await?;
        if p.owner != caller.person {
            return Err(CoreError::forbidden("project owner required"));
        }
        revision(&p, expected)?;
        if maintainers.len() > 50
            || maintainers.iter().collect::<BTreeSet<_>>().len() != maintainers.len()
        {
            return Err(CoreError::invalid("select at most 50 distinct maintainers"));
        }
        for person in &maintainers {
            if person != &p.owner && p.members.get(person) != Some(&ProjectRole::Editor) {
                return Err(CoreError::invalid(
                    "repository maintainers must be the owner or project editors",
                ));
            }
            if self
                .ports
                .people
                .get(person)
                .await?
                .and_then(|p| p.github)
                .is_none()
            {
                return Err(CoreError::conflict(
                    "A selected maintainer has no verified GitHub connection. Connect GitHub in NyxID and sign in again.",
                ));
            }
        }
        let mut bindings = BTreeMap::new();
        for person in &maintainers {
            let github = self
                .ports
                .people
                .get(person)
                .await?
                .and_then(|p| p.github)
                .ok_or_else(|| {
                    CoreError::conflict("GitHub identity changed; refresh and save again")
                })?;
            if !p.repository_grant_history.iter().any(|g| g.id == github.id) {
                p.repository_grant_history.push(github.clone());
            }
            bindings.insert(person.clone(), github);
        }
        p.repository_bindings = bindings;
        p.repository_maintainers = maintainers;
        self.save_project(&mut p).await?;
        Ok(p)
    }
    /// Publisher input is a desired access policy, not evidence that GitHub applied it.
    pub async fn preprint_repository_access(&self, id: &str) -> CoreResult<PublicRepositoryAccess> {
        let release = self.preprint_release(id).await?;
        let p = self
            .ports
            .exploration
            .project(&release.paper)
            .await?
            .ok_or_else(|| CoreError::not_found("paper repository", id))?;
        let mut maintainers = vec![];
        for person in &p.repository_maintainers {
            if (person == &p.owner || p.members.get(person) == Some(&ProjectRole::Editor))
                && let Some(identity) = p.repository_bindings.get(person)
                && self
                    .ports
                    .people
                    .get(person)
                    .await?
                    .and_then(|p| p.github)
                    .is_some_and(|current| current.id == identity.id)
            {
                maintainers.push(identity.clone());
            }
        }
        maintainers.sort_by_key(|g| g.id);
        maintainers.dedup_by_key(|g| g.id);
        Ok(PublicRepositoryAccess{paper:p.id,generation:p.revision,maintainers,managed_identities:p.repository_grant_history,public_access:"read_and_fork".into(),maintainer_access:"push_via_protected_branch".into(),contribution_policy:"Outside proposals grant no write, merge, release or proof credit. Public readers receive no write or merge rights. Maintainer grants are explicit; existing organization administrators retain their GitHub authority.".into()})
    }
}

impl App {
    pub async fn preprint_materials(&self, id: &str) -> CoreResult<Option<PaperMaterials>> {
        let release = self.preprint_release(id).await?;
        let version = u32::try_from(release.version).map_err(|_| {
            CoreError::invalid("preprint version exceeds the public materials protocol")
        })?;
        self.public_materials(MaterialsKind::Preprint, id, version)
            .await
    }
}
