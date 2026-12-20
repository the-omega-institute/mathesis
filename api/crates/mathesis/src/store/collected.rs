use super::{MongoStore, from_document, unavailable};
use async_trait::async_trait;
use futures::TryStreamExt;
use mathesis_core::{
    CoreResult,
    model::{CollectedVersion, PaperSearch},
    ports::{CollectedPaperStore, Listing},
};
use mathesis_core::{app::resolution::Task, ids::PersonId};
use mongodb::bson::doc;
const RESOLUTIONS: &str = "lean4human_resolution_notes";
pub(super) const COLLECTION: &str = "collected_papers";
#[async_trait]
impl CollectedPaperStore for MongoStore {
    async fn resolution(&self, key: &str) -> CoreResult<Option<Task>> {
        self.raw(RESOLUTIONS)
            .find_one(doc! {"_id":key})
            .await
            .map_err(unavailable)?
            .map(from_document)
            .transpose()
    }
    async fn resolution_candidate(
        &self,
        person: &PersonId,
        now: i64,
        resume: bool,
    ) -> CoreResult<Option<Task>> {
        let mut filter = doc! {"grant.writers":person.as_str(),"package":mongodb::bson::Bson::Null, "active":true};
        if resume {
            filter.extend(doc! {"writer":person.as_str(),"until":{"$gt":now}});
        } else {
            filter.extend(doc! {"until":{"$lte":now}});
        }
        self.raw(RESOLUTIONS)
            .find_one(filter)
            .sort(doc! {"_id":1})
            .await
            .map_err(unavailable)?
            .map(from_document)
            .transpose()
    }
    async fn save_resolution(&self, task: &Task, expected: u32) -> CoreResult<bool> {
        let row = super::to_document(task)?;
        if expected == 0 {
            return match self.raw(RESOLUTIONS).insert_one(row).await {
                Ok(_) => Ok(true),
                Err(e) if super::is_duplicate_key(&e) => Ok(false),
                Err(e) => Err(unavailable(e)),
            };
        }
        Ok(self
            .raw(RESOLUTIONS)
            .replace_one(doc! {"_id":&task.key,"revision":i64::from(expected)}, row)
            .await
            .map_err(unavailable)?
            .matched_count
            == 1)
    }
    async fn attach_archive(
        &self,
        work: &str,
        version: u32,
        archive: &mathesis_core::model::CollectedArchive,
    ) -> CoreResult<()> {
        let result = self.raw(COLLECTION).update_one(
            doc! {"delivery.work_id":work, "delivery.version":i64::from(version), "pdf.sha256":&archive.pdf_sha256, "source.sha256":&archive.source_sha256, "archive":mongodb::bson::Bson::Null},
            doc! {"$set":{"archive":super::to_document(archive)?}},
        ).await.map_err(unavailable)?;
        if result.matched_count != 1 {
            let saved = self
                .get(work, Some(version))
                .await?
                .ok_or_else(|| mathesis_core::CoreError::not_found("collected paper", work))?;
            if saved.archive.as_ref().is_some_and(|a| {
                a.citation == archive.citation
                    && a.pdf_sha256 == archive.pdf_sha256
                    && a.source_sha256 == archive.source_sha256
            }) {
                return Ok(());
            }
            return Err(mathesis_core::CoreError::conflict(
                "archive citation already attached or file bindings differ",
            ));
        }
        Ok(())
    }
    async fn save_source_index(
        &self,
        work: &str,
        version: u32,
        index: &mathesis_core::model::CollectedSourceIndex,
        expected: u64,
    ) -> CoreResult<()> {
        if index.revision != expected + 1 {
            return Err(mathesis_core::CoreError::invalid(
                "invalid source index revision",
            ));
        }
        let mut filter = doc! {"delivery.work_id":work, "delivery.version":i64::from(version), "source.sha256": &index.source_sha256};
        if expected == 0 {
            filter.insert(
                "$or",
                vec![
                    doc! {"source_index":mongodb::bson::Bson::Null},
                    doc! {"source_index.revision":0},
                    doc! {"source_index":{"$exists":false}},
                ],
            );
        } else {
            filter.insert("source_index.revision", expected as i64);
        }
        let result = self
            .raw(COLLECTION)
            .update_one(
                filter,
                doc! {"$set":{"source_index": super::to_document(index)?}},
            )
            .await
            .map_err(unavailable)?;
        if result.matched_count != 1 {
            return Err(mathesis_core::CoreError::StaleRevision {
                kind: "collected source index",
                id: work.into(),
            });
        }
        Ok(())
    }
    async fn search_research(
        &self,
        search: &mathesis_core::model::ResearchSearch,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<CollectedVersion>> {
        let limit = limit.clamp(1, 20) as usize;
        let mut pipeline = vec![
            doc! {"$sort":{"delivery.work_id":1,"delivery.version":-1}},
            doc! {"$group":{"_id":"$delivery.work_id","latest":{"$first":"$$ROOT"}}},
            doc! {"$replaceRoot":{"newRoot":"$latest"}},
        ];
        if let Some(before) = before {
            pipeline.push(doc! {"$match":{"id":{"$lt":before}}});
        }
        pipeline.push(doc! {"$sort":{"id":-1}});
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            let mut cursor = self
                .raw(COLLECTION)
                .aggregate(pipeline)
                .max_time(std::time::Duration::from_secs(10))
                .batch_size(20)
                .await
                .map_err(unavailable)?;
            let mut items: Vec<CollectedVersion> = vec![];
            while let Some(doc) = cursor.try_next().await.map_err(unavailable)? {
                let v: CollectedVersion = from_document(doc)?;
                if v.matches_research(search) {
                    items.push(v);
                }
                if items.len() > limit {
                    break;
                }
            }
            let next_before = if items.len() > limit {
                items.pop();
                items.last().map(|v| v.id.clone())
            } else {
                None
            };
            Ok(Listing { items, next_before })
        })
        .await
        .map_err(|_| {
            mathesis_core::CoreError::Unavailable(
                "collected research graph query exceeded its 10-second deadline".into(),
            )
        })?
    }
    async fn save_explanation(
        &self,
        work: &str,
        version: u32,
        value: &mathesis_core::model::CollectedExplanation,
        expected: u64,
    ) -> CoreResult<()> {
        if value.revision != expected + 1 {
            return Err(mathesis_core::CoreError::invalid(
                "invalid explanation revision",
            ));
        }
        let mut filter = doc! {"delivery.work_id":work, "delivery.version":i64::from(version)};
        if expected == 0 {
            filter.insert(
                "$or",
                vec![
                    doc! {"explanation.revision":0},
                    doc! {"explanation.revision":{"$exists":false}},
                ],
            );
        } else {
            filter.insert("explanation.revision", expected as i64);
        }
        let result = self
            .raw(COLLECTION)
            .update_one(
                filter,
                doc! {"$set":{"explanation":super::to_document(value)?}},
            )
            .await
            .map_err(unavailable)?;
        if result.matched_count != 1 {
            return Err(mathesis_core::CoreError::StaleRevision {
                kind: "collected explanation",
                id: work.into(),
            });
        }
        Ok(())
    }
    async fn get(&self, work: &str, version: Option<u32>) -> CoreResult<Option<CollectedVersion>> {
        let mut filter = doc! {"delivery.work_id": work};
        if let Some(v) = version {
            filter.insert("delivery.version", i64::from(v));
        }
        self.raw(COLLECTION)
            .find_one(filter)
            .sort(doc! {"delivery.version": -1})
            .await
            .map_err(unavailable)?
            .map(from_document)
            .transpose()
    }
    async fn insert(&self, v: &CollectedVersion) -> CoreResult<()> {
        self.insert(COLLECTION, v).await
    }
    async fn list(
        &self,
        search: &PaperSearch,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<CollectedVersion>> {
        let mut pipeline = vec![
            doc! {"$sort": {"delivery.work_id": 1, "delivery.version": -1}},
            doc! {"$group": {"_id": "$delivery.work_id", "latest": {"$first": "$$ROOT"}}},
            doc! {"$replaceRoot": {"newRoot": "$latest"}},
        ];
        if let Some(before) = before {
            pipeline.push(doc! {"$match": {"id": {"$lt": before}}});
        }
        pipeline.push(doc! {"$sort": {"id": -1}});
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            let mut cursor = self
                .raw(COLLECTION)
                .aggregate(pipeline)
                .max_time(std::time::Duration::from_secs(10))
                .batch_size(25)
                .await
                .map_err(unavailable)?;
            let mut items: Vec<CollectedVersion> = Vec::new();
            while let Some(doc) = cursor.try_next().await.map_err(unavailable)? {
                let v: CollectedVersion = from_document(doc)?;
                if v.matches(search) {
                    items.push(v);
                }
                if items.len() > limit as usize {
                    break;
                }
            }
            let next_before = if items.len() > limit as usize {
                items.pop();
                items.last().map(|v| v.id.clone())
            } else {
                None
            };
            Ok(Listing { items, next_before })
        })
        .await
        .map_err(|_| mathesis_core::CoreError::Unavailable("collection search timed out".into()))?
    }
}
