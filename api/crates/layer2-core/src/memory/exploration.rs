use super::*;

#[async_trait]
impl ExplorationStore for MemoryStores {
    async fn preprint_archives(&self, paper: &str) -> CoreResult<PreprintArchives> {
        Ok(self
            .preprint_archives
            .lock()
            .await
            .get(paper)
            .cloned()
            .unwrap_or_else(|| PreprintArchives::empty(paper)))
    }
    async fn save_preprint_archives(
        &self,
        state: &PreprintArchives,
        expected: u64,
    ) -> CoreResult<()> {
        let mut all = self.preprint_archives.lock().await;
        if all.get(&state.id).map_or(0, |s| s.revision) != expected {
            return Err(CoreError::StaleRevision {
                kind: "preprint archives",
                id: state.id.clone(),
            });
        }
        all.insert(state.id.clone(), state.clone());
        Ok(())
    }

    async fn run_count(&self, owner: &PersonId, since: DateTime<Utc>) -> CoreResult<u64> {
        Ok(self
            .exploration_runs
            .lock()
            .await
            .values()
            .filter(|r| &r.owner == owner && r.created_at >= since)
            .count() as u64)
    }
    async fn project(&self, id: &str) -> CoreResult<Option<ResearchProject>> {
        Ok(self.projects.lock().await.get(id).cloned())
    }
    async fn insert_project(&self, p: &ResearchProject) -> CoreResult<()> {
        let mut all = self.projects.lock().await;
        if all.contains_key(&p.id) {
            return Err(CoreError::conflict("project exists"));
        }
        all.insert(p.id.clone(), p.clone());
        Ok(())
    }
    async fn replace_project(&self, p: &ResearchProject, expected: u64) -> CoreResult<()> {
        replace_with_revision!(
            self.projects,
            p.id.as_str(),
            p,
            expected,
            "research project"
        )
    }
    async fn projects(
        &self,
        person: &PersonId,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<ResearchProject>> {
        Ok(page(&*self.projects.lock().await, limit, before, |p| {
            &p.owner == person || p.members.contains_key(person)
        }))
    }
    async fn run(&self, id: &str) -> CoreResult<Option<ExplorationRun>> {
        Ok(self.exploration_runs.lock().await.get(id).cloned())
    }
    async fn run_request(&self, project: &str, key: &str) -> CoreResult<Option<ExplorationRun>> {
        Ok(self
            .exploration_runs
            .lock()
            .await
            .values()
            .find(|r| r.project == project && r.request_key == key)
            .cloned())
    }
    async fn insert_run(&self, r: &ExplorationRun) -> CoreResult<()> {
        let mut all = self.exploration_runs.lock().await;
        if all.contains_key(&r.id)
            || all
                .values()
                .any(|v| v.project == r.project && v.request_key == r.request_key)
        {
            return Err(CoreError::conflict("run exists"));
        }
        all.insert(r.id.clone(), r.clone());
        Ok(())
    }
    async fn replace_run(&self, r: &ExplorationRun, expected: u64) -> CoreResult<()> {
        replace_with_revision!(
            self.exploration_runs,
            r.id.as_str(),
            r,
            expected,
            "exploration run"
        )
    }
    async fn runs(
        &self,
        project: &str,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<ExplorationRun>> {
        Ok(page(
            &*self.exploration_runs.lock().await,
            limit,
            before,
            |r| r.project == project,
        ))
    }
    async fn pending_runs(
        &self,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<ExplorationRun>> {
        Ok(page(
            &*self.exploration_runs.lock().await,
            limit,
            before,
            |r| {
                matches!(
                    r.state,
                    ExplorationState::Queued | ExplorationState::Running
                ) || (r.state == ExplorationState::Stopped
                    && !r.progress.is_null()
                    && r.progress["deleted"] != true)
            },
        ))
    }
    async fn release(&self, id: &str) -> CoreResult<Option<PreprintRelease>> {
        Ok(self.preprints.lock().await.get(id).cloned())
    }
    async fn release_request(&self, paper: &str, key: &str) -> CoreResult<Option<PreprintRelease>> {
        Ok(self
            .preprints
            .lock()
            .await
            .values()
            .find(|r| r.paper == paper && r.request_key == key)
            .cloned())
    }
    async fn insert_release(&self, r: &PreprintRelease) -> CoreResult<()> {
        let mut all = self.preprints.lock().await;
        if all.contains_key(&r.id)
            || all.values().any(|v| {
                v.paper == r.paper && (v.request_key == r.request_key || v.version == r.version)
            })
        {
            return Err(CoreError::conflict("release exists"));
        }
        all.insert(r.id.clone(), r.clone());
        Ok(())
    }
    async fn releases(
        &self,
        paper: Option<&str>,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<PreprintRelease>> {
        Ok(page(&*self.preprints.lock().await, limit, before, |r| {
            paper.is_none_or(|p| r.paper == p)
        }))
    }
}
