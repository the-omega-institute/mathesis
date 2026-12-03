use async_trait::async_trait;
use futures::TryStreamExt;
use mathesis_core::{
    CoreError, CoreResult,
    model::{
        MaterialsSidecar, PaperTargetsSnapshot, PreparedTargetsSnapshot, RequestDiscussionComment,
        SharedRequestsSnapshot, SourceReadingCache,
    },
    ports::{Listing, MaterialsStore},
};
use mongodb::bson::doc;

use super::{MongoStore, from_document, is_duplicate_key, to_document, unavailable};

const COLLECTION: &str = "paper_materials";
const ID: &str = "index";
const PAPER_TARGETS: &str = "paper-targets";

#[async_trait]
impl MaterialsStore for MongoStore {
    async fn source_reading(&self, key: &str) -> CoreResult<Option<SourceReadingCache>> {
        self.raw(COLLECTION)
            .find_one(doc! {"_id":format!("source-reading:{key}")})
            .await
            .map_err(unavailable)?
            .map(from_document)
            .transpose()
    }
    async fn insert_source_reading(
        &self,
        reading: &SourceReadingCache,
    ) -> CoreResult<SourceReadingCache> {
        let mut document = to_document(reading)?;
        document.insert("_id", format!("source-reading:{}", reading.key));
        match self.raw(COLLECTION).insert_one(document).await {
            Ok(_) => Ok(reading.clone()),
            Err(error) if is_duplicate_key(&error) => {
                let existing = self.source_reading(&reading.key).await?.ok_or_else(|| {
                    CoreError::Unavailable(
                        "source reading insert conflict could not be read".into(),
                    )
                })?;
                if !existing.equivalent(reading) {
                    return Err(CoreError::conflict("immutable source reading differs"));
                }
                Ok(existing)
            }
            Err(error) => Err(unavailable(error)),
        }
    }
    async fn load_prepared_targets(&self) -> CoreResult<PreparedTargetsSnapshot> {
        self.raw(COLLECTION)
            .find_one(doc! {"_id":"prepared-targets"})
            .await
            .map_err(unavailable)?
            .map(from_document)
            .transpose()
            .map(Option::unwrap_or_default)
    }
    async fn replace_prepared_targets(
        &self,
        snapshot: &PreparedTargetsSnapshot,
        expected: u64,
    ) -> CoreResult<()> {
        if snapshot.revision != expected + 1 {
            return Err(CoreError::invalid("invalid prepared target revision"));
        }
        let stale = || CoreError::StaleRevision {
            kind: "prepared paper targets",
            id: "prepared-targets".into(),
        };
        let mut document = to_document(snapshot)?;
        document.insert("_id", "prepared-targets");
        if expected == 0 {
            return self
                .raw(COLLECTION)
                .insert_one(document)
                .await
                .map(|_| ())
                .map_err(|e| {
                    if is_duplicate_key(&e) {
                        stale()
                    } else {
                        unavailable(e)
                    }
                });
        }
        let result = self
            .raw(COLLECTION)
            .replace_one(
                doc! {"_id":"prepared-targets","revision":expected as i64},
                document,
            )
            .await
            .map_err(unavailable)?;
        if result.matched_count != 1 {
            return Err(stale());
        }
        Ok(())
    }
    async fn load_paper_targets(&self) -> CoreResult<PaperTargetsSnapshot> {
        self.raw(COLLECTION)
            .find_one(doc! {"_id": PAPER_TARGETS})
            .await
            .map_err(unavailable)?
            .map(from_document)
            .transpose()
            .map(Option::unwrap_or_default)
    }

    async fn replace_paper_targets(
        &self,
        snapshot: &PaperTargetsSnapshot,
        expected: u64,
    ) -> CoreResult<()> {
        if snapshot.revision != expected + 1 {
            return Err(CoreError::invalid("invalid paper target revision"));
        }
        let stale = || CoreError::StaleRevision {
            kind: "paper proof targets",
            id: PAPER_TARGETS.into(),
        };
        let mut document = to_document(snapshot)?;
        document.insert("_id", PAPER_TARGETS);
        if expected == 0 {
            return self
                .raw(COLLECTION)
                .insert_one(document)
                .await
                .map(|_| ())
                .map_err(|e| {
                    if is_duplicate_key(&e) {
                        stale()
                    } else {
                        unavailable(e)
                    }
                });
        }
        let result = self
            .raw(COLLECTION)
            .replace_one(
                doc! {"_id": PAPER_TARGETS, "revision": expected as i64},
                document,
            )
            .await
            .map_err(unavailable)?;
        if result.matched_count != 1 {
            return Err(stale());
        }
        Ok(())
    }

    async fn has_shared_request(&self, request: u64) -> CoreResult<bool> {
        if request > i64::MAX as u64 {
            return Ok(false);
        }
        Ok(self
            .raw(COLLECTION)
            .find_one(doc! {"_id":"shared-requests", "requests.number":request as i64})
            .projection(doc! {"_id":1})
            .await
            .map_err(unavailable)?
            .is_some())
    }
    async fn request_discussion(
        &self,
        request: u64,
        before: Option<String>,
    ) -> CoreResult<Listing<RequestDiscussionComment>> {
        let mut filter = doc! {"request":request as i64};
        if let Some(before) = before {
            filter.insert("id", doc! {"$lt":before});
        }
        let docs = self
            .raw("request_discussion")
            .find(filter)
            .sort(doc! {"id":-1})
            .limit(51)
            .await
            .map_err(unavailable)?
            .try_collect::<Vec<_>>()
            .await
            .map_err(unavailable)?;
        let mut items: Vec<RequestDiscussionComment> = docs
            .into_iter()
            .map(from_document)
            .collect::<CoreResult<_>>()?;
        let next_before = if items.len() > 50 {
            items.pop();
            items.last().map(|c| c.id.clone())
        } else {
            None
        };
        Ok(Listing { items, next_before })
    }
    async fn post_request_discussion(
        &self,
        key: &str,
        comment: &RequestDiscussionComment,
    ) -> CoreResult<RequestDiscussionComment> {
        let mut doc = to_document(comment)?;
        doc.insert("_id", key);
        match self.raw("request_discussion").insert_one(doc).await {
            Ok(_) => Ok(comment.clone()),
            Err(e) if is_duplicate_key(&e) => {
                let saved: RequestDiscussionComment = from_document(
                    self.raw("request_discussion")
                        .find_one(doc! {"_id":key})
                        .await
                        .map_err(unavailable)?
                        .ok_or_else(|| CoreError::conflict("discussion retry missing"))?,
                )?;
                if saved.body != comment.body {
                    return Err(CoreError::conflict("discussion retry body changed"));
                }
                Ok(saved)
            }
            Err(e) => Err(unavailable(e)),
        }
    }

    async fn load_shared_requests(&self) -> CoreResult<SharedRequestsSnapshot> {
        self.raw(COLLECTION)
            .find_one(doc! {"_id":"shared-requests"})
            .await
            .map_err(unavailable)?
            .map(from_document)
            .transpose()
            .map(Option::unwrap_or_default)
    }
    async fn replace_shared_requests(
        &self,
        snapshot: &SharedRequestsSnapshot,
        expected: u64,
    ) -> CoreResult<()> {
        if snapshot.revision != expected + 1 {
            return Err(CoreError::invalid("invalid shared requests revision"));
        }
        let stale = || CoreError::StaleRevision {
            kind: "shared formalization requests",
            id: "index".into(),
        };
        let mut document = to_document(snapshot)?;
        document.insert("_id", "shared-requests");
        if expected == 0 {
            return self
                .raw(COLLECTION)
                .insert_one(document)
                .await
                .map(|_| ())
                .map_err(|e| {
                    if is_duplicate_key(&e) {
                        stale()
                    } else {
                        unavailable(e)
                    }
                });
        }
        let result = self
            .raw(COLLECTION)
            .replace_one(
                doc! {"_id":"shared-requests","revision":expected as i64},
                document,
            )
            .await
            .map_err(unavailable)?;
        if result.matched_count != 1 {
            return Err(stale());
        }
        Ok(())
    }
    async fn load_materials(&self) -> CoreResult<MaterialsSidecar> {
        self.raw(COLLECTION)
            .find_one(doc! {"_id": ID})
            .await
            .map_err(unavailable)?
            .map(from_document)
            .transpose()
            .map(Option::unwrap_or_default)
    }

    async fn replace_materials(&self, sidecar: &MaterialsSidecar, expected: u64) -> CoreResult<()> {
        if sidecar.revision != expected + 1 {
            return Err(CoreError::invalid("invalid materials revision"));
        }
        let stale = || CoreError::StaleRevision {
            kind: "paper materials",
            id: ID.into(),
        };
        let mut document = to_document(sidecar)?;
        document.insert("_id", ID);
        if expected == 0 {
            return self
                .raw(COLLECTION)
                .insert_one(document)
                .await
                .map(|_| ())
                .map_err(|e| {
                    if is_duplicate_key(&e) {
                        stale()
                    } else {
                        unavailable(e)
                    }
                });
        }
        let result = self
            .raw(COLLECTION)
            .replace_one(doc! {"_id":ID,"revision":expected as i64}, document)
            .await
            .map_err(unavailable)?;
        if result.matched_count != 1 {
            return Err(stale());
        }
        Ok(())
    }
}
