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

const PROJECTS: &str = "research_projects";
const RUNS: &str = "exploration_runs";
const ARCHIVES: &str = "preprint_archives";
const RELEASES: &str = "preprint_releases";
pub(super) async fn ensure_indexes(s: &MongoStore) -> anyhow::Result<()> {
    let unique = |keys: Document| {
        IndexModel::builder()
            .keys(keys)
            .options(IndexOptions::builder().unique(true).build())
            .build()
    };
    let plain = |keys: Document| IndexModel::builder().keys(keys).build();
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
            filter.insert("id", doc! {"$lt":before});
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
