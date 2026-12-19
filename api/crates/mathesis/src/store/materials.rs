use async_trait::async_trait;
use std::collections::BTreeSet;

use futures::TryStreamExt;
use mathesis_core::{
    CoreError, CoreResult,
    model::{
        BlobRef, Lean4HumanResults, MaterialsSidecar, PREPARED_TARGETS_MAX_ENTRIES,
        PaperTargetsSnapshot, PreparedPaperTarget, PreparedTargetsSnapshot,
        RequestDiscussionComment, SharedFormalizationRequest, SharedRequestsSnapshot,
        SourceReadingCache,
    },
    ports::{BlobStore, Listing, MaterialsStore},
};
use mongodb::bson::{Bson, Document, doc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{MongoStore, from_document, is_duplicate_key, to_document, unavailable};

const COLLECTION: &str = "paper_materials";
const ID: &str = "index";
const PAPER_TARGETS: &str = "paper-targets";
const SHARED_REQUESTS: &str = "shared-requests";
const SHARED_FORMAT: &str = "shared-requests-gridfs-json-v1";
const SHARED_CHUNKED: &str = "shared-requests-gridfs-json-v2";
const SHARED_ROWS: usize = 128;
const MAX_INVENTORY_BYTES: u64 = 256 * 1024 * 1024;
const SHARED_MAX_BYTES: usize = 64 * 1024 * 1024;
const PREPARED_TARGETS: &str = "prepared-targets";
const PREPARED_FORMAT: &str = "prepared-targets-gridfs-json-v1";
const PREPARED_MAX_BYTES: usize = 64 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct PreparedTargetsHeader {
    storage_format: String,
    revision: u64,
    observed_at: Option<chrono::DateTime<chrono::Utc>>,
    snapshot: BlobRef,
    identities: Vec<String>,
}

fn target_identities(targets: &[PreparedPaperTarget]) -> CoreResult<Vec<String>> {
    if targets.len() > PREPARED_TARGETS_MAX_ENTRIES {
        return Err(CoreError::invalid(
            "prepared target inventory exceeds its bound",
        ));
    }
    Ok(targets
        .iter()
        .map(|target| target.identity.clone())
        .collect())
}

#[derive(Serialize, Deserialize)]
struct SharedRequestsHeader {
    storage_format: String,
    revision: u64,
    observed_at: Option<chrono::DateTime<chrono::Utc>>,
    snapshot: BlobRef,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    remaining: Vec<BlobRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    manifest_sha256: Option<String>,
    request_numbers: Vec<i64>,
}

impl SharedRequestsHeader {
    fn present(doc: &Document) -> bool {
        [
            "storage_format",
            "snapshot",
            "remaining",
            "manifest_sha256",
            "request_numbers",
        ]
        .iter()
        .any(|key| doc.contains_key(*key))
    }
    fn parts(&self) -> impl Iterator<Item = &BlobRef> {
        std::iter::once(&self.snapshot).chain(&self.remaining)
    }
    fn digest(&self) -> String {
        let mut h = Sha256::new();
        for part in self.parts() {
            h.update(part.bytes.to_be_bytes());
            h.update(part.sha256.as_bytes());
        }
        format!("{:x}", h.finalize())
    }
    fn checked(document: Document) -> CoreResult<Self> {
        let invalid = || CoreError::Unavailable("invalid shared request manifest".into());
        if document.contains_key("requests") {
            return Err(invalid());
        }
        let header: Self = from_document(document)?;
        let valid = match header.storage_format.as_str() {
            SHARED_FORMAT => header.remaining.is_empty() && header.manifest_sha256.is_none(),
            SHARED_CHUNKED => {
                !header.remaining.is_empty()
                    && header.remaining.len() + 1
                        == header.request_numbers.len().div_ceil(SHARED_ROWS)
                    && header.manifest_sha256.as_ref() == Some(&header.digest())
            }
            _ => false,
        };
        if !valid
            || header.request_numbers.len() > 50_000
            || header.parts().any(|p| p.bytes > SHARED_MAX_BYTES as u64)
            || header.parts().map(|p| p.bytes).sum::<u64>() > MAX_INVENTORY_BYTES
        {
            return Err(invalid());
        }
        Ok(header)
    }
}

fn request_numbers(requests: &[SharedFormalizationRequest]) -> CoreResult<Vec<i64>> {
    if requests.len() > 50_000 {
        return Err(CoreError::invalid(
            "shared request inventory exceeds its bound",
        ));
    }
    let numbers: BTreeSet<i64> = requests
        .iter()
        .map(|request| {
            i64::try_from(request.number)
                .ok()
                .filter(|number| *number > 0)
                .ok_or_else(|| CoreError::invalid("invalid shared request number"))
        })
        .collect::<CoreResult<_>>()?;
    if numbers.len() != requests.len() {
        return Err(CoreError::invalid("duplicate shared request number"));
    }
    Ok(numbers.into_iter().collect())
}

impl MongoStore {
    async fn checked_request_bytes(&self, part: &BlobRef) -> CoreResult<Vec<u8>> {
        let bytes = self
            .get_blob_with_length(&part.id, Some(part.bytes))
            .await?
            .ok_or_else(|| CoreError::Unavailable("shared request snapshot missing".into()))?;
        if bytes.len() as u64 != part.bytes
            || format!("{:x}", Sha256::digest(&bytes)) != part.sha256
        {
            return Err(CoreError::Unavailable(
                "shared request snapshot checksum mismatch".into(),
            ));
        }
        Ok(bytes)
    }

    pub(super) async fn read_shared_requests_document(
        &self,
        document: Document,
    ) -> CoreResult<SharedRequestsSnapshot> {
        if !SharedRequestsHeader::present(&document) {
            return from_document(document);
        }
        let header = SharedRequestsHeader::checked(document)?;
        let mut requests = Vec::with_capacity(header.request_numbers.len());
        for part in header.parts() {
            let bytes = self.checked_request_bytes(part).await?;
            let mut rows: Vec<SharedFormalizationRequest> = serde_json::from_slice(&bytes)
                .map_err(|_| CoreError::Unavailable("invalid shared request snapshot".into()))?;
            if requests.len() + rows.len() > header.request_numbers.len() {
                return Err(CoreError::Unavailable(
                    "shared request count mismatch".into(),
                ));
            }
            requests.append(&mut rows);
        }
        if request_numbers(&requests)? != header.request_numbers {
            return Err(CoreError::Unavailable(
                "shared request snapshot index mismatch".into(),
            ));
        }
        Ok(SharedRequestsSnapshot {
            revision: header.revision,
            observed_at: header.observed_at,
            requests,
        })
    }
}

impl MongoStore {
    pub(super) async fn read_prepared_targets_document(
        &self,
        document: Document,
    ) -> CoreResult<PreparedTargetsSnapshot> {
        if !document.contains_key("storage_format") && !document.contains_key("snapshot") {
            return from_document(document);
        }
        if document.get_str("storage_format") != Ok(PREPARED_FORMAT)
            || document.contains_key("targets")
        {
            return Err(CoreError::Unavailable(
                "unknown prepared target storage format".into(),
            ));
        }
        let header: PreparedTargetsHeader = from_document(document)?;
        if header.snapshot.bytes > PREPARED_MAX_BYTES as u64 {
            return Err(CoreError::Unavailable(
                "prepared target snapshot exceeds its bound".into(),
            ));
        }
        let bytes = self
            .get_blob_with_length(&header.snapshot.id, Some(header.snapshot.bytes))
            .await?
            .ok_or_else(|| CoreError::Unavailable("prepared target snapshot missing".into()))?;
        if bytes.len() as u64 != header.snapshot.bytes
            || format!("{:x}", Sha256::digest(&bytes)) != header.snapshot.sha256
        {
            return Err(CoreError::Unavailable(
                "prepared target snapshot checksum mismatch".into(),
            ));
        }
        let targets: Vec<PreparedPaperTarget> = serde_json::from_slice(&bytes)
            .map_err(|_| CoreError::Unavailable("invalid prepared target snapshot".into()))?;
        if target_identities(&targets)? != header.identities {
            return Err(CoreError::Unavailable(
                "prepared target snapshot index mismatch".into(),
            ));
        }
        Ok(PreparedTargetsSnapshot {
            revision: header.revision,
            observed_at: header.observed_at,
            targets,
        })
    }
}

#[async_trait]
impl MaterialsStore for MongoStore {
    async fn load_lean4human_results(&self) -> CoreResult<Lean4HumanResults> {
        let Some(doc) = self
            .raw(COLLECTION)
            .find_one(doc! {"_id":"lean4human-results"})
            .await
            .map_err(unavailable)?
        else {
            return Ok(Lean4HumanResults::default());
        };
        let header: ExternalResultsHeader = from_document(doc)?;
        if header.storage_format != "lean4human-results-gridfs-json-v1"
            || header.snapshot.bytes > 128 * 1024 * 1024
        {
            return Err(CoreError::Unavailable(
                "invalid external result header".into(),
            ));
        }
        let bytes = self
            .get_blob_with_length(&header.snapshot.id, Some(header.snapshot.bytes))
            .await?
            .ok_or_else(|| CoreError::Unavailable("external result snapshot missing".into()))?;
        if bytes.len() as u64 != header.snapshot.bytes
            || mathesis_core::model::archive_sha256(&bytes) != header.snapshot.sha256
        {
            return Err(CoreError::Unavailable(
                "external result snapshot checksum differs".into(),
            ));
        }
        let state: Lean4HumanResults = serde_json::from_slice(&bytes)
            .map_err(|_| CoreError::Unavailable("invalid external result snapshot".into()))?;
        if state.revision != header.revision {
            return Err(CoreError::Unavailable(
                "external result revision differs".into(),
            ));
        }
        Ok(state)
    }
    async fn replace_lean4human_results(
        &self,
        state: &Lean4HumanResults,
        expected: u64,
    ) -> CoreResult<()> {
        if expected >= i64::MAX as u64 || state.revision != expected + 1 {
            return Err(CoreError::invalid("invalid external result revision"));
        }
        let stale = || CoreError::StaleRevision {
            kind: "external results",
            id: "lean4human-results".into(),
        };
        let current = self.load_lean4human_results().await?;
        if current.revision != expected {
            return Err(stale());
        }
        current.validate_successor(state)?;
        let bytes = serde_json::to_vec(state)
            .map_err(|_| CoreError::invalid("invalid external result snapshot"))?;
        if bytes.len() > 128 * 1024 * 1024 {
            return Err(CoreError::invalid(
                "external result history exceeds 128 MiB",
            ));
        }
        let blob = BlobStore::put(
            self,
            &bytes,
            "application/vnd.mathesis.external-results+json",
        )
        .await?;
        let mut doc = to_document(&ExternalResultsHeader {
            revision: state.revision,
            storage_format: "lean4human-results-gridfs-json-v1".into(),
            snapshot: blob,
        })?;
        doc.insert("_id", "lean4human-results");
        // Retain all prior GridFS snapshots and uncertain writes for offline collection.
        if expected == 0 {
            return self
                .raw(COLLECTION)
                .insert_one(doc)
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
                doc! {"_id":"lean4human-results","revision":expected as i64},
                doc,
            )
            .await
            .map_err(unavailable)?;
        if result.matched_count != 1 {
            return Err(stale());
        }
        Ok(())
    }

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
        let Some(document) = self
            .raw(COLLECTION)
            .find_one(doc! {"_id":PREPARED_TARGETS})
            .await
            .map_err(unavailable)?
        else {
            return Ok(PreparedTargetsSnapshot::default());
        };
        self.read_prepared_targets_document(document).await
    }
    async fn replace_prepared_targets(
        &self,
        snapshot: &PreparedTargetsSnapshot,
        expected: u64,
    ) -> CoreResult<()> {
        if expected >= i64::MAX as u64 || snapshot.revision != expected + 1 {
            return Err(CoreError::invalid("invalid prepared target revision"));
        }
        let stale = || CoreError::StaleRevision {
            kind: "prepared paper targets",
            id: "prepared-targets".into(),
        };
        let identities = target_identities(&snapshot.targets)?;
        // Store only the target inventory in GridFS; revision-only refreshes
        // reuse its immutable bytes.
        let bytes = serde_json::to_vec(&snapshot.targets)
            .map_err(|_| CoreError::Unavailable("encode prepared target snapshot".into()))?;
        if bytes.len() > PREPARED_MAX_BYTES {
            return Err(CoreError::invalid(
                "prepared target snapshot exceeds its bound",
            ));
        }
        let digest = format!("{:x}", Sha256::digest(&bytes));
        let current = self
            .raw(COLLECTION)
            .find_one(doc! {"_id":PREPARED_TARGETS})
            .await
            .map_err(unavailable)?;
        if current.as_ref().map(|doc| match doc.get("revision") {
            Some(Bson::Int32(revision)) => Some(i64::from(*revision)),
            Some(Bson::Int64(revision)) => Some(*revision),
            _ => None,
        }) != if expected == 0 {
            None
        } else {
            Some(Some(expected as i64))
        } {
            return Err(stale());
        }
        let previous = match current.as_ref() {
            Some(doc) if doc.contains_key("storage_format") || doc.contains_key("snapshot") => {
                if doc.get_str("storage_format") != Ok(PREPARED_FORMAT)
                    || doc.contains_key("targets")
                {
                    return Err(CoreError::Unavailable(
                        "unknown prepared target storage format".into(),
                    ));
                }
                Some(from_document::<PreparedTargetsHeader>(doc.clone())?)
            }
            _ => None,
        };
        let reference = if let Some(header) = previous.filter(|header| {
            header.snapshot.bytes == bytes.len() as u64 && header.snapshot.sha256 == digest
        }) {
            let saved = self
                .get_blob_with_length(&header.snapshot.id, Some(header.snapshot.bytes))
                .await?
                .ok_or_else(|| CoreError::Unavailable("prepared target snapshot missing".into()))?;
            if saved != bytes {
                return Err(CoreError::Unavailable(
                    "prepared target snapshot checksum mismatch".into(),
                ));
            }
            header.snapshot
        } else {
            BlobStore::put(
                self,
                &bytes,
                "application/vnd.mathesis.prepared-targets+json",
            )
            .await?
        };
        let mut document = to_document(&PreparedTargetsHeader {
            storage_format: PREPARED_FORMAT.into(),
            revision: snapshot.revision,
            observed_at: snapshot.observed_at,
            snapshot: reference,
            identities,
        })?;
        document.insert("_id", PREPARED_TARGETS);
        // Retain prior snapshots and candidates after ambiguous Mongo outcomes.
        // Ordinary offline GridFS collection handles unreferenced old files;
        // deleting here could remove a snapshot already held by a reader.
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
                doc! {"_id":PREPARED_TARGETS,"revision":expected as i64},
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
        if request == 0 || request > i64::MAX as u64 {
            return Ok(false);
        }
        // Discussion authorization must use the authenticated inventory too:
        // a forged index or a missing blob must not grant request membership.
        Ok(self
            .load_shared_requests()
            .await?
            .requests
            .iter()
            .any(|entry| entry.number == request))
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
        let Some(document) = self
            .raw(COLLECTION)
            .find_one(doc! {"_id":SHARED_REQUESTS})
            .await
            .map_err(unavailable)?
        else {
            return Ok(SharedRequestsSnapshot::default());
        };
        self.read_shared_requests_document(document).await
    }
    async fn replace_shared_requests(
        &self,
        snapshot: &SharedRequestsSnapshot,
        expected: u64,
    ) -> CoreResult<()> {
        if expected >= i64::MAX as u64 || snapshot.revision != expected + 1 {
            return Err(CoreError::invalid("invalid shared requests revision"));
        }
        let stale = || CoreError::StaleRevision {
            kind: "shared formalization requests",
            id: "index".into(),
        };
        let current = self
            .raw(COLLECTION)
            .find_one(doc! {"_id":SHARED_REQUESTS})
            .await
            .map_err(unavailable)?;
        if current.as_ref().map(|doc| match doc.get("revision") {
            Some(Bson::Int32(revision)) => Some(i64::from(*revision)),
            Some(Bson::Int64(revision)) => Some(*revision),
            _ => None,
        }) != if expected == 0 {
            None
        } else {
            Some(Some(expected as i64))
        } {
            return Err(stale());
        }
        let numbers = request_numbers(&snapshot.requests)?;
        let previous = current
            .filter(SharedRequestsHeader::present)
            .map(SharedRequestsHeader::checked)
            .transpose()?;
        let prior: std::collections::BTreeMap<_, _> = previous
            .iter()
            .flat_map(SharedRequestsHeader::parts)
            .map(|part| (part.sha256.as_str(), part))
            .collect();
        // Newest requests are prepended. Anchor chunks at the oldest end so
        // adding a request leaves all complete older chunks reusable.
        let requests = &snapshot.requests;
        let mut parts = Vec::new();
        let mut total = 0_u64;
        let groups = requests
            .rchunks(SHARED_ROWS)
            .rev()
            .chain(requests.is_empty().then_some(requests.as_slice()));
        for group in groups {
            let bytes = serde_json::to_vec(group)
                .map_err(|_| CoreError::Unavailable("encode shared request snapshot".into()))?;
            total += bytes.len() as u64;
            if bytes.len() > SHARED_MAX_BYTES || total > MAX_INVENTORY_BYTES {
                return Err(CoreError::invalid(
                    "shared request snapshot exceeds its bound",
                ));
            }
            let digest = format!("{:x}", Sha256::digest(&bytes));
            let part = if let Some(&saved) = prior.get(digest.as_str()) {
                if self.checked_request_bytes(saved).await? != bytes {
                    return Err(CoreError::Unavailable(
                        "shared request snapshot checksum mismatch".into(),
                    ));
                }
                saved.clone()
            } else {
                BlobStore::put(
                    self,
                    &bytes,
                    "application/vnd.mathesis.shared-requests+json",
                )
                .await?
            };
            parts.push(part);
        }
        let mut parts = parts.into_iter();
        let mut header = SharedRequestsHeader {
            storage_format: SHARED_FORMAT.into(),
            revision: snapshot.revision,
            observed_at: snapshot.observed_at,
            snapshot: parts
                .next()
                .ok_or_else(|| CoreError::invalid("missing request inventory"))?,
            remaining: parts.collect(),
            manifest_sha256: None,
            request_numbers: numbers,
        };
        if !header.remaining.is_empty() {
            header.storage_format = SHARED_CHUNKED.into();
            header.manifest_sha256 = Some(header.digest());
        }
        let mut document = to_document(&header)?;
        document.insert("_id", SHARED_REQUESTS);
        // Retain prior snapshots and candidates after ambiguous Mongo outcomes.
        // Ordinary offline GridFS collection handles unreferenced old files;
        // deleting here could remove a snapshot already held by a reader.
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
                doc! {"_id":SHARED_REQUESTS,"revision":expected as i64},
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

#[derive(Serialize, Deserialize)]
struct ExternalResultsHeader {
    revision: u64,
    storage_format: String,
    snapshot: BlobRef,
}
