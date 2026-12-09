use super::{MongoStore, from_document, unavailable};
use async_trait::async_trait;
use futures::TryStreamExt;
use mathesis_core::{
    CoreResult,
    ids::PersonId,
    model::*,
    ports::{ExplorationStore, Listing},
};
use mongodb::{
    IndexModel,
    bson::{Document, doc},
    options::IndexOptions,
};

const PREPARATIONS: &str = "preprint_preparations";
const PROJECTS: &str = "research_projects";
const RUNS: &str = "exploration_runs";
const ARCHIVES: &str = "preprint_archives";
const WORKSPACES: &str = "research_workspaces";
const RELEASES: &str = "preprint_releases";
pub(super) async fn ensure_indexes(s: &MongoStore) -> anyhow::Result<()> {
    let unique = |keys: Document| {
        IndexModel::builder()
            .keys(keys)
            .options(IndexOptions::builder().unique(true).build())
            .build()
    };
    let plain = |keys: Document| IndexModel::builder().keys(keys).build();
    s.raw("research_workspace_environments")
        .create_index(unique(doc! {"owner":1,"sandbox":1}))
        .await?;
    s.raw(PREPARATIONS)
        .create_index(unique(doc! {"id":1}))
        .await?;
    s.raw(WORKSPACES)
        .create_index(unique(doc! {"id":1}))
        .await?;
    for col in [
        "research_workspace_artifacts",
        "research_workspace_snapshots",
    ] {
        s.raw(col)
            .create_indexes([unique(doc! {"id":1}), plain(doc! {"project":1,"id":-1})])
            .await?;
    }
    s.raw(PROJECTS)
        .create_indexes([
            unique(doc! {"id":1}),
            plain(doc! {"owner":1,"id":-1}),
            plain(doc! {"members":1,"id":-1}),
        ])
        .await?;
    s.raw(RUNS)
        .create_indexes([
            unique(doc! {"id":1}),
            unique(doc! {"project":1,"request_key":1}),
            plain(doc! {"owner":1,"created_at":-1}),
            plain(doc! {"project":1,"id":-1}),
            plain(doc! {"state":1,"id":-1}),
        ])
        .await?;
    s.raw(ARCHIVES)
        .create_indexes([unique(doc! {"id":1})])
        .await?;
    s.raw(RELEASES)
        .create_indexes([
            unique(doc! {"id":1}),
            unique(doc! {"paper":1,"request_key":1}),
            unique(doc! {"paper":1,"version":1}),
        ])
        .await?;
    Ok(())
}
impl MongoStore {
    async fn workspace_refs(&self, project: &str, field: &str) -> CoreResult<Vec<String>> {
        let Some(h) = self
            .raw(WORKSPACES)
            .find_one(doc! {"id":project})
            .await
            .map_err(unavailable)?
        else {
            return Ok(vec![]);
        };
        if h.get_str("storage_format") != Ok("references-v1") {
            return Err(mathesis_core::CoreError::Unavailable(
                "unknown workspace storage format".into(),
            ));
        }
        mongodb::bson::from_bson(h.get(field).cloned().unwrap_or_default()).map_err(|_| {
            mathesis_core::CoreError::Unavailable("invalid workspace references".into())
        })
    }
    async fn exploration_one<T: serde::de::DeserializeOwned>(
        &self,
        col: &str,
        filter: Document,
    ) -> CoreResult<Option<T>> {
        self.raw(col)
            .find_one(filter)
            .await
            .map_err(unavailable)?
            .map(from_document)
            .transpose()
    }
    async fn exploration_page<T: serde::de::DeserializeOwned>(
        &self,
        col: &str,
        mut filter: Document,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<T>> {
        if let Some(before) = before {
            if let Ok(id) = filter.get_document_mut("id") {
                id.insert("$lt", before);
            } else {
                filter.insert("id", doc! {"$lt":before});
            }
        }
        let mut cursor = self
            .raw(col)
            .find(filter)
            .sort(doc! {"id":-1})
            .limit(i64::from(limit) + 1)
            .await
            .map_err(unavailable)?;
        let mut docs = Vec::new();
        while let Some(d) = cursor.try_next().await.map_err(unavailable)? {
            docs.push(d);
        }
        let next_before = if docs.len() > limit as usize {
            docs.pop();
            docs.last()
                .and_then(|d| d.get_str("id").ok())
                .map(str::to_owned)
        } else {
            None
        };
        Ok(Listing {
            items: docs
                .into_iter()
                .map(from_document)
                .collect::<CoreResult<_>>()?,
            next_before,
        })
    }
}
#[async_trait]
impl ExplorationStore for MongoStore {
    async fn claim_workspace_environment(
        &self,
        project: &str,
        run: &str,
        round: usize,
        e: &WorkspaceEnvironment,
    ) -> CoreResult<()> {
        let claim = doc! {"owner":&e.owner,"namespace":&e.namespace,"sandbox":&e.sandbox,"project":project,"run":run,"round":round as i64,"environment":mongodb::bson::to_bson(e).map_err(|_|mathesis_core::CoreError::Unavailable("invalid environment claim".into()))?};
        let col = self.raw("research_workspace_environments");
        let result = col.insert_one(claim.clone()).await;
        if result.is_ok() {
            return Ok(());
        }
        if col.find_one(claim).await.map_err(unavailable)?.is_some() {
            return Ok(());
        }
        Err(mathesis_core::CoreError::conflict(
            "provider environment already belongs to another workspace execution",
        ))
    }

    async fn preprint_preparation(
        &self,
        release: &str,
    ) -> CoreResult<Option<PreprintPreparationRecord>> {
        self.exploration_one(PREPARATIONS, doc! {"id":release})
            .await
    }
    async fn save_preprint_preparation(
        &self,
        r: &PreprintPreparationRecord,
        expected: u64,
    ) -> CoreResult<()> {
        if r.revision != expected + 1 {
            return Err(mathesis_core::CoreError::conflict(
                "preparation revision differs",
            ));
        }
        if let Some(old) = self.preprint_preparation(&r.id).await? {
            if old.revision != expected
                || old.state.input != r.state.input
                || old.source != r.source
                || old.request_digest != r.request_digest
                || old.authorized_by != r.authorized_by
            {
                return Err(mathesis_core::CoreError::conflict(
                    "preparation input is immutable",
                ));
            }
        } else if expected != 0 {
            return Err(mathesis_core::CoreError::conflict("preparation missing"));
        }
        if expected == 0 {
            self.insert(PREPARATIONS, r).await
        } else {
            self.replace_revision(PREPARATIONS, "preprint preparation", &r.id, r, expected)
                .await
        }
    }

    async fn preprint_archives(&self, paper: &str) -> CoreResult<PreprintArchives> {
        Ok(self
            .exploration_one(ARCHIVES, doc! {"id":paper})
            .await?
            .unwrap_or_else(|| PreprintArchives::empty(paper)))
    }
    async fn save_preprint_archives(
        &self,
        state: &PreprintArchives,
        expected: u64,
    ) -> CoreResult<()> {
        if serde_json::to_vec(state)
            .map_err(|_| mathesis_core::CoreError::invalid("invalid preprint archive sidecar"))?
            .len()
            > 8 * 1024 * 1024
        {
            return Err(mathesis_core::CoreError::invalid(
                "preprint archive sidecars exceed 8 MiB",
            ));
        }
        if expected == 0 {
            match self.insert(ARCHIVES, state).await {
                Ok(()) => Ok(()),
                Err(_) if self.preprint_archives(&state.id).await?.revision > 0 => {
                    Err(mathesis_core::CoreError::StaleRevision {
                        kind: "preprint archives",
                        id: state.id.clone(),
                    })
                }
                Err(e) => Err(e),
            }
        } else {
            self.replace_revision(ARCHIVES, "preprint archives", &state.id, state, expected)
                .await
        }
    }

    async fn workspace_revision(&self, project: &str) -> CoreResult<u64> {
        let Some(header) = self
            .raw(WORKSPACES)
            .find_one(doc! {"id":project})
            .await
            .map_err(unavailable)?
        else {
            return Ok(0);
        };
        header
            .get_i64("revision")
            .ok()
            .and_then(|r| u64::try_from(r).ok())
            .ok_or_else(|| {
                mathesis_core::CoreError::Unavailable("invalid workspace revision".into())
            })
    }
    async fn workspace_artifact_count(&self, project: &str) -> CoreResult<usize> {
        Ok(self.workspace_refs(project, "artifacts").await?.len())
    }
    async fn workspace_artifact(
        &self,
        project: &str,
        id: &str,
    ) -> CoreResult<Option<WorkspaceArtifact>> {
        if !self
            .workspace_refs(project, "artifacts")
            .await?
            .iter()
            .any(|a| a == id)
        {
            return Ok(None);
        }
        self.exploration_one(
            "research_workspace_artifacts",
            doc! {"project":project,"id":id},
        )
        .await
    }
    async fn workspace_artifacts(
        &self,
        project: &str,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<WorkspaceArtifact>> {
        let ids = self.workspace_refs(project, "artifacts").await?;
        self.exploration_page(
            "research_workspace_artifacts",
            doc! {"project":project,"id":{"$in":ids}},
            limit,
            before,
        )
        .await
    }
    async fn workspace_checkpoints(
        &self,
        project: &str,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<WorkspaceSnapshot>> {
        let ids = self.workspace_refs(project, "snapshots").await?;
        self.exploration_page(
            "research_workspace_snapshots",
            doc! {"project":project,"id":{"$in":ids}},
            limit,
            before,
        )
        .await
    }
    async fn workspace(&self, project: &str) -> CoreResult<WorkspaceHistory> {
        let Some(header) = self
            .raw(WORKSPACES)
            .find_one(doc! {"id":project})
            .await
            .map_err(unavailable)?
        else {
            return Ok(WorkspaceHistory::empty(project));
        };
        let revision = header.get_i64("revision").map_err(|_| {
            mathesis_core::CoreError::Unavailable("invalid workspace revision".into())
        })?;
        let artifacts: Vec<String> =
            mongodb::bson::from_bson(header.get("artifacts").cloned().unwrap_or_default())
                .map_err(|_| {
                    mathesis_core::CoreError::Unavailable(
                        "invalid workspace artifact references".into(),
                    )
                })?;
        let snapshots: Vec<String> =
            mongodb::bson::from_bson(header.get("snapshots").cloned().unwrap_or_default())
                .map_err(|_| {
                    mathesis_core::CoreError::Unavailable(
                        "invalid workspace snapshot references".into(),
                    )
                })?;
        let mut entries = Vec::new();
        let mut cursor = self
            .raw("research_workspace_artifacts")
            .find(doc! {"project":project,"id":{"$in":&artifacts}})
            .await
            .map_err(unavailable)?;
        while let Some(d) = cursor.try_next().await.map_err(unavailable)? {
            entries.push(from_document::<WorkspaceArtifact>(d)?);
        }
        let mut checkpoints = Vec::new();
        let mut cursor = self
            .raw("research_workspace_snapshots")
            .find(doc! {"project":project,"id":{"$in":&snapshots}})
            .await
            .map_err(unavailable)?;
        while let Some(d) = cursor.try_next().await.map_err(unavailable)? {
            checkpoints.push(from_document::<WorkspaceSnapshot>(d)?);
        }
        // Header ordering is the committed append order, independent of losing candidates.
        let mut entries: std::collections::BTreeMap<_, _> =
            entries.into_iter().map(|a| (a.id.clone(), a)).collect();
        let mut checkpoints: std::collections::BTreeMap<_, _> =
            checkpoints.into_iter().map(|a| (a.id.clone(), a)).collect();
        let artifacts = artifacts
            .into_iter()
            .map(|id| {
                entries.remove(&id).ok_or_else(|| {
                    mathesis_core::CoreError::Unavailable(
                        "committed workspace artifact missing".into(),
                    )
                })
            })
            .collect::<CoreResult<_>>()?;
        let snapshots = snapshots
            .into_iter()
            .map(|id| {
                checkpoints.remove(&id).ok_or_else(|| {
                    mathesis_core::CoreError::Unavailable(
                        "committed workspace snapshot missing".into(),
                    )
                })
            })
            .collect::<CoreResult<_>>()?;
        Ok(WorkspaceHistory {
            id: project.into(),
            revision: revision as u64,
            artifacts,
            snapshots,
        })
    }
    async fn save_workspace(&self, history: &WorkspaceHistory, expected: u64) -> CoreResult<()> {
        let old = self.workspace(&history.id).await?;
        if old.revision != expected {
            return Err(mathesis_core::CoreError::conflict(
                "workspace history changed",
            ));
        }
        crate::store::exploration::check_workspace_append(&old, history)?;
        // Persist immutable candidate first. Only the header CAS makes it visible.
        // One new metadata document per append avoids quadratic full-history copies.
        let (collection, id) = if let Some(a) = history.artifacts.get(old.artifacts.len()) {
            self.insert("research_workspace_artifacts", a).await?;
            ("research_workspace_artifacts", a.id.clone())
        } else {
            let a = &history.snapshots[old.snapshots.len()];
            self.insert("research_workspace_snapshots", a).await?;
            ("research_workspace_snapshots", a.id.clone())
        };
        let artifact_ids: Vec<_> = history.artifacts.iter().map(|a| a.id.as_str()).collect();
        let snapshot_ids: Vec<_> = history.snapshots.iter().map(|a| a.id.as_str()).collect();
        let header = doc! {"id":&history.id,"revision":history.revision as i64,"storage_format":"references-v1","artifacts":artifact_ids,"snapshots":snapshot_ids};
        let result = if expected == 0 {
            self.raw(WORKSPACES)
                .insert_one(header)
                .await
                .map(|_| ())
                .map_err(super::write_error)
        } else {
            self.raw(WORKSPACES)
                .replace_one(doc! {"id":&history.id,"revision":expected as i64}, header)
                .await
                .map_err(super::write_error)
                .and_then(|r| {
                    if r.matched_count == 1 {
                        Ok(())
                    } else {
                        Err(mathesis_core::CoreError::conflict(
                            "workspace history changed",
                        ))
                    }
                })
        };
        if matches!(result, Err(mathesis_core::CoreError::Conflict(_))) {
            let _ = self.raw(collection).delete_one(doc! {"id":id}).await;
        }
        // Unknown writes retain candidates; committed files and old versions are never deleted.
        result
    }
    async fn run_count(
        &self,
        owner: &PersonId,
        since: chrono::DateTime<chrono::Utc>,
    ) -> CoreResult<u64> {
        self.raw(RUNS).count_documents(doc!{"owner":owner.as_str(),"created_at":{"$gte":mongodb::bson::to_bson(&since).map_err(|_|mathesis_core::CoreError::Unavailable("invalid exploration query date".into()))?}}).await.map_err(unavailable)
    }
    async fn project(&self, id: &str) -> CoreResult<Option<ResearchProject>> {
        self.exploration_one(PROJECTS, doc! {"id":id}).await
    }
    async fn insert_project(&self, p: &ResearchProject) -> CoreResult<()> {
        self.insert(PROJECTS, p).await
    }
    async fn replace_project(&self, p: &ResearchProject, expected: u64) -> CoreResult<()> {
        self.replace_revision(PROJECTS, "research project", &p.id, p, expected)
            .await
    }
    async fn projects(
        &self,
        person: &PersonId,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<ResearchProject>> {
        self.exploration_page(PROJECTS,doc!{"$or":[{"owner":person.as_str()},{"$expr":{"$in":[person.as_str(),{"$map":{"input":{"$objectToArray":"$members"},"as":"member","in":"$$member.k"}}]}}]},limit,before).await
    }
    async fn run(&self, id: &str) -> CoreResult<Option<ExplorationRun>> {
        self.exploration_one(RUNS, doc! {"id":id}).await
    }
    async fn run_request(&self, project: &str, key: &str) -> CoreResult<Option<ExplorationRun>> {
        self.exploration_one(RUNS, doc! {"project":project,"request_key":key})
            .await
    }
    async fn insert_run(&self, r: &ExplorationRun) -> CoreResult<()> {
        self.insert(RUNS, r).await
    }
    async fn replace_run(&self, r: &ExplorationRun, expected: u64) -> CoreResult<()> {
        self.replace_revision(RUNS, "exploration run", &r.id, r, expected)
            .await
    }
    async fn runs(
        &self,
        project: &str,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<ExplorationRun>> {
        self.exploration_page(RUNS, doc! {"project":project}, limit, before)
            .await
    }
    async fn pending_runs(
        &self,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<ExplorationRun>> {
        self.exploration_page(
            RUNS,
            doc! {"$or":[{"state":{"$in":["queued","running"]}},{"state":"stopped","progress":{"$type":"object"},"progress.deleted":{"$ne":true}}]},
            limit,
            before,
        )
        .await
    }
    async fn release(&self, id: &str) -> CoreResult<Option<PreprintRelease>> {
        self.exploration_one(RELEASES, doc! {"id":id}).await
    }
    async fn release_request(&self, paper: &str, key: &str) -> CoreResult<Option<PreprintRelease>> {
        self.exploration_one(RELEASES, doc! {"paper":paper,"request_key":key})
            .await
    }
    async fn insert_release(&self, r: &PreprintRelease) -> CoreResult<()> {
        self.insert(RELEASES, r).await
    }
    async fn releases(
        &self,
        paper: Option<&str>,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<PreprintRelease>> {
        self.exploration_page(
            RELEASES,
            paper.map(|p| doc! {"paper":p}).unwrap_or_default(),
            limit,
            before,
        )
        .await
    }
}

fn check_workspace_append(old: &WorkspaceHistory, new: &WorkspaceHistory) -> CoreResult<()> {
    mathesis_core::model::validate_workspace_append(old, new)
}
