use super::{App, PaperFile, Upload, clamp};
use crate::{CoreError, CoreResult, model::*, ports::Listing};
use serde::Serialize;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize)]
pub struct CollectedFileLink {
    pub url: String,
    pub bytes: u64,
    pub sha256: String,
}
#[derive(Debug, Clone, Serialize)]
pub struct PublicCollectedPaper {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub staging: Option<super::resolution::Staging>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authorship: Option<super::resolution::Authorship>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub writing_credit: Option<super::resolution::WritingCredit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outreach_archive: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolution_archive: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub versions: Vec<PublicCollectedVersion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub materials: Option<PaperMaterials>,
    pub id: String,
    pub revision: String,
    pub previous_version: Option<String>,
    #[serde(flatten)]
    pub paper: CollectedMetadata,
    pub published_on: chrono::DateTime<chrono::Utc>,
    pub pdf: CollectedFileLink,
    pub source: CollectedFileLink,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archive: Option<ArchiveCitation>,
    /// One entry per `problems` entry, in order: its lasting problem page, or null on
    /// an earlier version once the work's current version no longer names that problem.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub problem_links: Vec<Option<super::ResearchProblemLink>>,
}
/// Bibliographic history only; producer review records never enter this projection.
#[derive(Debug, Clone, Serialize)]
pub struct PublicCollectedVersion {
    pub revision: String,
    pub published_on: chrono::DateTime<chrono::Utc>,
    pub pdf: CollectedFileLink,
    pub source: CollectedFileLink,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archive: Option<ArchiveCitation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changelog: Option<String>,
}
impl From<&CollectedVersion> for PublicCollectedVersion {
    fn from(v: &CollectedVersion) -> Self {
        let p = PublicCollectedPaper::from(v);
        Self {
            revision: p.revision,
            published_on: p.published_on,
            pdf: p.pdf,
            source: p.source,
            archive: p.archive,
            version_label: p.paper.version_label,
            changelog: p.paper.changelog,
        }
    }
}
impl From<&CollectedVersion> for PublicCollectedPaper {
    fn from(v: &CollectedVersion) -> Self {
        let d = &v.delivery;
        let file = |kind: &str, blob: &BlobRef| CollectedFileLink {
            url: format!(
                "/api/v1/collected-papers/{}/files/{kind}?version={}",
                d.work_id, d.version
            ),
            bytes: blob.bytes,
            sha256: blob.sha256.clone(),
        };
        let catalog =
            d.producer == "lean4human-paper" && v.owner.as_str() == super::resolution::CATALOG;
        let staging = catalog
            .then(|| serde_json::from_value(d.review.record["staging"].clone()).ok())
            .flatten();
        let consent = if staging.is_some() {
            "staging_zenodo_consent"
        } else {
            "zenodo_consent"
        };
        let archive_authorized = d.producer == "lean4human-paper"
            && d.paper.archive_doi.is_none()
            && d.version == 1
            && d.review.verdict == "INTERNAL_EDITORIAL"
            && d.authorize_publication
            && d.review.record[consent]
                .as_str()
                .is_some_and(|reference| !reference.trim().is_empty())
            && d.review.pdf_sha256 == v.pdf.sha256
            && d.review.source_sha256 == v.source.sha256;
        Self {
            versions: vec![],
            outreach_archive: (v.outreach_archive_authorized
                && matches!(d.outreach_archive_request(), Ok(true))
                && d.authorize_publication
                && d.review.pdf_sha256 == v.pdf.sha256
                && d.review.source_sha256 == v.source.sha256)
                .then(|| {
                    serde_json::json!({
                        "marker": "trureturing-outreach-zenodo-v1",
                        "version": d.version,
                        "previous_version": d.previous_version,
                        "pdf_sha256": v.pdf.sha256,
                        "source_sha256": v.source.sha256,
                        "authorized_at": v.published_on
                    })
                }),
            authorship: catalog
                .then(|| serde_json::from_value(d.review.record["authorship"].clone()).ok())
                .flatten(),
            writing_credit: catalog
                .then(|| serde_json::from_value(d.review.record["writing_credit"].clone()).ok())
                .flatten(),
            resolution_archive: archive_authorized.then(|| {
                serde_json::json!({
                    "marker": if staging.is_some() {"lean4human-staging-zenodo-v1"} else {"lean4human-zenodo-v1"},
                    "version": d.version,
                    "pdf_sha256": v.pdf.sha256,
                    "source_sha256": v.source.sha256,
                    "authorized_at": v.published_on
                })
            }),
            staging,
            materials: None,
            id: d.work_id.clone(),
            revision: d.version.to_string(),
            previous_version: d.previous_version.map(|v| v.to_string()),
            paper: CollectedMetadata {
                kind: Some(d.paper.effective_kind()),
                issues_url: d.paper.issues_url.clone().or_else(|| {
                    d.paper
                        .repository_url
                        .as_ref()
                        .map(|url| format!("{url}/issues"))
                }),
                archive_doi: None,
                authors: canonical_authors(&d.paper.authors),
                plain_language: v
                    .explanation
                    .text
                    .clone()
                    .or_else(|| d.paper.plain_language.clone()),
                ..d.paper.clone()
            },
            published_on: v.published_on,
            pdf: file("pdf", &v.pdf),
            source: file("source", &v.source),
            archive: v.archive_citation().cloned(),
            problem_links: super::problem_library::collected_problem_links(v)
                .into_iter()
                .map(Some)
                .collect(),
        }
    }
}
#[derive(Debug, Clone, Serialize)]
pub struct CollectionReceipt {
    pub schema: &'static str,
    pub status: &'static str,
    pub work_id: String,
    pub version: u32,
    pub public_path: String,
    pub pdf_sha256: String,
    pub source_sha256: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CollectedKnowledge {
    pub formalizations: Vec<super::CollectedProofView>,
    pub work: String,
    pub version: u32,
    #[serde(flatten)]
    pub results: CollectedResults,
    pub limitations: Vec<String>,
}
fn receipt(v: &CollectedVersion) -> CollectionReceipt {
    CollectionReceipt {
        schema: "mathesis.pre-reviewed-receipt.v1",
        status: "collected",
        work_id: v.delivery.work_id.clone(),
        version: v.delivery.version,
        public_path: format!(
            "/papers/{}?version={}",
            v.delivery.work_id, v.delivery.version
        ),
        pdf_sha256: v.pdf.sha256.clone(),
        source_sha256: v.source.sha256.clone(),
    }
}
impl App {
    /// A problem page lists a work at its current version. An earlier version therefore
    /// links only the problems that current version still names.
    async fn public_collected(&self, v: &CollectedVersion) -> CoreResult<PublicCollectedPaper> {
        let mut public = PublicCollectedPaper::from(v);
        let current = self.ports.collected.get(&v.delivery.work_id, None).await?;
        if current
            .as_ref()
            .is_some_and(|c| c.delivery.version == v.delivery.version)
        {
            public.materials = self
                .public_materials(
                    MaterialsKind::Collected,
                    &v.delivery.work_id,
                    v.delivery.version,
                )
                .await?;
        }
        // Follow the immutable predecessor chain from the current publication, even
        // when reading an old version. Version numbers need not be consecutive.
        let mut history = current.clone();
        while let Some(item) = history {
            public.versions.push(PublicCollectedVersion::from(&item));
            history = match item.delivery.previous_version {
                Some(previous) if previous < item.delivery.version => {
                    self.ports
                        .collected
                        .get(&item.delivery.work_id, Some(previous))
                        .await?
                }
                _ => None,
            };
        }
        public.versions.reverse();
        if public.problem_links.is_empty() {
            return Ok(public);
        }
        if let Some(current) = current.filter(|c| c.delivery.version != v.delivery.version) {
            let named = super::problem_library::collected_problem_links(&current);
            for link in &mut public.problem_links {
                if link.as_ref().is_some_and(|l| !named.contains(l)) {
                    *link = None;
                }
            }
        }
        Ok(public)
    }

    fn read_collected_index(
        &self,
        bytes: &[u8],
        sha256: &str,
        revision: u64,
    ) -> CollectedSourceIndex {
        let mut index = CollectedSourceIndex {
            results: Some(CollectedResults::default()),
            revision,
            source_sha256: sha256.into(),
            bibliography: None,
            limitations: vec![],
        };
        match self.ports.reader.read(bytes, "source.zip") {
            Ok(read) => {
                index.limitations = read
                    .warnings
                    .into_iter()
                    .take(10)
                    .map(|s| s.chars().take(1_000).collect())
                    .collect();
                let mut result = CollectedResults::default();
                let mut labels = std::collections::BTreeMap::<String, Vec<String>>::new();
                // Ambiguity anywhere in the source invalidates a label, even if its
                // other occurrence is omitted by the public reading bounds.
                for (position, statement) in read.statements.iter().enumerate() {
                    if let Some(label) = &statement.latex_label {
                        labels
                            .entry(label.clone())
                            .or_default()
                            .push(format!("s{}", position + 1));
                    }
                }
                let mut references = vec![];
                let mut bytes_used = 0;
                for (position, statement) in read.statements.into_iter().enumerate() {
                    // A prose review scope is not a formalization statement.
                    if statement.kind == ClaimKind::Contribution {
                        continue;
                    }
                    // Omit unsupported oversized entries; never truncate a mathematical statement.
                    if position >= 100
                        || statement.body.len() > 30_000
                        || statement.display_name.len() > 1_000
                        || statement.title.as_ref().is_some_and(|s| s.len() > 4_000)
                        || statement.section.as_ref().is_some_and(|s| s.len() > 4_000)
                        || bytes_used + statement.body.len() > 512 * 1024
                    {
                        index.limitations.push(
                            "Some statements exceeded the reading bounds; consult the manuscript."
                                .into(),
                        );
                        continue;
                    }
                    bytes_used += statement.body.len();
                    let id = format!("s{}", position + 1);
                    references.push((id.clone(), statement.references));
                    result.statements.push(CollectedStatement {
                        id,
                        kind: statement.kind,
                        name: statement.display_name,
                        title: statement.title,
                        statement: statement.body,
                        section: statement.section,
                    });
                }
                let admitted: std::collections::BTreeSet<_> =
                    result.statements.iter().map(|s| s.id.clone()).collect();
                for (from, targets) in references {
                    for target in targets {
                        if let Some(ids) = labels.get(&target)
                            && ids.len() == 1
                            && ids[0] != from
                            && admitted.contains(&ids[0])
                        {
                            result.connections.push(CollectedConnection {
                                from: from.clone(),
                                to: ids[0].clone(),
                                relation: CollectedRelation::ReferencesInManuscript,
                            });
                        }
                    }
                }
                if serde_json::to_vec(&read.macros).is_ok_and(|v| v.len() <= 64 * 1024) {
                    result.macros = read.macros;
                }
                index.results = Some(result);
                index.limitations.sort();
                index.limitations.dedup();
                if let Some(bibliography) = read.bibliography {
                    if bibliography.validate().is_ok() {
                        index.bibliography = Some(bibliography);
                    } else {
                        index.limitations.push("Source references exceeded the indexing bounds; consult the original paper.".into());
                    }
                }
            }
            Err(_) => index.limitations.push(
                "This source could not be indexed; consult the original paper's references.".into(),
            ),
        }
        index
    }

    /// Read already public source bytes only. No compile, model, review or proof job.
    pub async fn index_collected_paper(
        &self,
        caller: &Caller,
        work: &str,
        version: u32,
    ) -> CoreResult<()> {
        caller.require(Role::Admin)?;
        let saved = self
            .ports
            .collected
            .get(work, Some(version))
            .await?
            .ok_or_else(|| CoreError::not_found("collected paper", work))?;
        if saved.source_index.as_ref().is_some_and(|index| {
            index.source_sha256 == saved.source.sha256 && index.results.is_some()
        }) {
            return Ok(());
        }
        let bytes = self.collected_file(work, version, "source").await?.bytes;
        let expected = saved.source_index.as_ref().map_or(0, |i| i.revision);
        let index = self.read_collected_index(&bytes, &saved.source.sha256, expected + 1);
        self.ports
            .collected
            .save_source_index(work, version, &index, expected)
            .await
    }

    /// Public mathematical syntax from one immutable collected source, not a target approval.
    pub async fn collected_knowledge(
        &self,
        work: &str,
        version: u32,
    ) -> CoreResult<CollectedKnowledge> {
        let saved = self
            .ports
            .collected
            .get(work, Some(version))
            .await?
            .ok_or_else(|| CoreError::not_found("collected paper", work))?;
        let index = saved
            .source_index
            .as_ref()
            .filter(|i| i.source_sha256 == saved.source.sha256);
        let results = index.and_then(|i| i.results.clone()).unwrap_or_default();
        let mut limitations = index.map_or_else(Vec::new, |i| i.limitations.clone());
        if index.is_none_or(|i| i.results.is_none()) {
            limitations.push(
                "The mathematical statements of this source version have not been indexed.".into(),
            );
        }
        limitations.push("Connections are literal references in statements and attached proofs. They are not independently checked proof dependencies; unlabelled, indirect and deferred references may be missing.".into());
        let formalizations = if results.statements.is_empty() {
            vec![]
        } else {
            self.collected_proofs(work, version).await?
        };
        Ok(CollectedKnowledge {
            formalizations,
            work: work.into(),
            version,
            results,
            limitations,
        })
    }

    /// This explicit publication permission does not bypass ordinary submission policy.
    pub async fn collect_pre_reviewed(
        &self,
        caller: &Caller,
        delivery: PreReviewedDelivery,
        pdf: Upload,
        source: Upload,
    ) -> CoreResult<CollectionReceipt> {
        if delivery.producer == "lean4human-paper" {
            if !self.is_internal_account(&caller.person) {
                return Err(CoreError::forbidden("trusted collection operator required"));
            }
            if delivery.review.record.get("authorship").is_some()
                || delivery.review.record.get("staging").is_some()
                || delivery
                    .review
                    .record
                    .get("staging_zenodo_consent")
                    .is_some()
                || delivery.review.record.get("company_approval").is_some()
            {
                return Err(CoreError::invalid(
                    "only the fixed Catalog importer can attest resolution authorship",
                ));
            }
            delivery.validate()?;
            self.check_internal_resolution(&delivery).await?;
        } else if delivery
            .work_id
            .strip_prefix("lean4human-")
            .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(CoreError::invalid("reserved resolution identity"));
        }
        self.collect_edition(&caller.person, delivery, pdf, source)
            .await
    }

    pub(super) async fn collect_edition(
        &self,
        owner: &crate::ids::PersonId,
        delivery: PreReviewedDelivery,
        pdf: Upload,
        source: Upload,
    ) -> CoreResult<CollectionReceipt> {
        if !self.is_internal_account(owner) {
            return Err(CoreError::forbidden("trusted collection operator required"));
        }
        self.store_edition(owner, delivery, pdf, source).await
    }

    // Called only after internal operator or fixed Catalog source admission.
    pub(super) async fn store_edition(
        &self,
        owner: &crate::ids::PersonId,
        delivery: PreReviewedDelivery,
        pdf: Upload,
        source: Upload,
    ) -> CoreResult<CollectionReceipt> {
        delivery.validate()?;
        for (upload, expected, extension, magic) in [
            (
                &pdf,
                &delivery.review.pdf_sha256,
                ".pdf",
                b"%PDF-".as_slice(),
            ),
            (
                &source,
                &delivery.review.source_sha256,
                ".zip",
                b"PK\x03\x04".as_slice(),
            ),
        ] {
            if upload.filename.len() > 200
                || upload.filename.contains(['/', '\\'])
                || upload.filename.chars().any(char::is_control)
                || !upload.filename.to_lowercase().ends_with(extension)
                || !upload.bytes.starts_with(magic)
                || upload.bytes.len() > super::MAX_UPLOAD_BYTES
                || format!("{:x}", Sha256::digest(&upload.bytes)) != *expected
            {
                return Err(CoreError::invalid(
                    "reviewed PDF/source file identity, format or size does not match",
                ));
            }
        }
        let digest = format!(
            "{:x}",
            Sha256::digest(
                serde_json::to_vec(&(&delivery, &pdf.filename, &source.filename))
                    .expect("serializable delivery")
            )
        );
        if let Some(current) = self.ports.collected.get(&delivery.work_id, None).await? {
            if &current.owner != owner || current.delivery.producer != delivery.producer {
                return Err(CoreError::conflict(
                    "work identity belongs to a different collection operator",
                ));
            }
            if let Some(existing) = self
                .ports
                .collected
                .get(&delivery.work_id, Some(delivery.version))
                .await?
            {
                if existing.request_digest != digest {
                    return Err(CoreError::conflict(
                        "published versions are immutable; deliver a new version",
                    ));
                }
                self.enqueue_collected_explanation(&existing).await?;
                self.index_collected_formalizations(&existing).await?;
                return Ok(receipt(&existing));
            }
            if delivery.previous_version != Some(current.delivery.version) {
                return Err(CoreError::conflict(
                    "name the current published predecessor",
                ));
            }
            // Catalog discovers current editions. Keep the authorized edition
            // visible until its receipt is attached, including across retries.
            if (current.outreach_archive_authorized || delivery.outreach_archive_request()?)
                && current
                    .archive_citation()
                    .and_then(|c| c.concept_doi.as_ref())
                    .is_none()
            {
                return Err(CoreError::conflict(
                    "await the predecessor's verified archive DOI",
                ));
            }
            if delivery.outreach_archive_request()?
                && current.pdf.sha256 == delivery.review.pdf_sha256
                && current.source.sha256 == delivery.review.source_sha256
            {
                return Err(CoreError::conflict(
                    "retry the existing edition for unchanged archive files",
                ));
            }
        } else if delivery.previous_version.is_some() {
            return Err(CoreError::conflict(
                "first collected version cannot name a predecessor",
            ));
        }
        let outreach_archive_authorized = delivery.outreach_archive_request()?;
        let archive = if let Some(doi) = &delivery.paper.archive_doi {
            Some(
                self.check_collected_archive(
                    doi,
                    &BlobRef {
                        id: String::new(),
                        bytes: pdf.bytes.len() as u64,
                        sha256: delivery.review.pdf_sha256.clone(),
                    },
                    &BlobRef {
                        id: String::new(),
                        bytes: source.bytes.len() as u64,
                        sha256: delivery.review.source_sha256.clone(),
                    },
                )
                .await?,
            )
        } else {
            None
        };
        let pdf_ref = self.ports.blobs.put(&pdf.bytes, "application/pdf").await?;
        let source_ref = match self.ports.blobs.put(&source.bytes, "application/zip").await {
            Ok(v) => v,
            Err(e) => {
                let _ = self.ports.blobs.discard(&pdf_ref.id).await;
                return Err(e);
            }
        };
        let version = CollectedVersion {
            outreach_archive_authorized,
            archive,
            source_index: Some(self.read_collected_index(&source.bytes, &source_ref.sha256, 1)),
            explanation: CollectedExplanation::default(),
            id: uuid::Uuid::now_v7().to_string(),
            owner: owner.clone(),
            delivery,
            request_digest: digest,
            pdf: pdf_ref,
            source: source_ref,
            published_on: self.ports.clock.now(),
        };
        if let Err(error) = self.ports.collected.insert(&version).await {
            // Only a definitive uniqueness conflict proves our freshly allocated blobs
            // were not committed. A transport error may follow a successful write.
            if matches!(error, CoreError::Conflict(_)) {
                let _ = self.ports.blobs.discard(&version.pdf.id).await;
                let _ = self.ports.blobs.discard(&version.source.id).await;
                if let Some(saved) = self
                    .ports
                    .collected
                    .get(&version.delivery.work_id, Some(version.delivery.version))
                    .await?
                    && saved.owner == version.owner
                    && saved.request_digest == version.request_digest
                {
                    self.enqueue_collected_explanation(&saved).await?;
                    self.index_collected_formalizations(&saved).await?;
                    return Ok(receipt(&saved));
                }
            }
            return Err(error);
        }
        self.enqueue_collected_explanation(&version).await?;
        self.index_collected_formalizations(&version).await?;
        Ok(receipt(&version))
    }

    async fn check_collected_archive(
        &self,
        doi: &str,
        pdf: &BlobRef,
        source: &BlobRef,
    ) -> CoreResult<CollectedArchive> {
        zenodo_record_id(doi)?;
        let citation = self.ports.archives.verify(doi, pdf, source).await?;
        if citation.doi != doi
            || citation
                .concept_doi
                .as_ref()
                .is_some_and(|v| zenodo_record_id(v).is_err() || v == doi)
        {
            return Err(CoreError::invalid(
                "archive returned a different DOI identity",
            ));
        }
        Ok(CollectedArchive {
            citation,
            pdf_sha256: pdf.sha256.clone(),
            source_sha256: source.sha256.clone(),
            checked_at: self.ports.clock.now(),
        })
    }

    pub(super) async fn check_archive_lineage(
        &self,
        saved: &CollectedVersion,
        citation: &ArchiveCitation,
    ) -> CoreResult<()> {
        if !saved.outreach_archive_authorized {
            return Ok(());
        }
        if citation.concept_doi.is_none() {
            return Err(CoreError::invalid("missing Outreach archive concept DOI"));
        }
        if let Some(version) = saved.delivery.previous_version {
            let previous = self
                .ports
                .collected
                .get(&saved.delivery.work_id, Some(version))
                .await?;
            if !previous
                .as_ref()
                .and_then(CollectedVersion::archive_citation)
                .is_some_and(|p| p.concept_doi == citation.concept_doi && p.doi != citation.doi)
            {
                return Err(CoreError::conflict(
                    "archive does not continue the exact predecessor",
                ));
            }
        }
        Ok(())
    }

    /// Enrich one already public version without changing its delivery, receipt or queue.
    pub async fn attach_collected_archive(
        &self,
        caller: &Caller,
        work: &str,
        version: u32,
        input: CollectedArchiveInput,
    ) -> CoreResult<PublicCollectedPaper> {
        if !caller.has(Role::Admin) && !self.is_internal_account(&caller.person) {
            return Err(CoreError::forbidden(
                "trusted collection operator or administrator required",
            ));
        }
        let saved = self
            .ports
            .collected
            .get(work, Some(version))
            .await?
            .ok_or_else(|| CoreError::not_found("collected paper", work))?;
        if !caller.has(Role::Admin) && saved.owner != caller.person {
            return Err(CoreError::forbidden(
                "only this collection's owner can attach its archive",
            ));
        }
        if input.pdf_sha256 != saved.pdf.sha256 || input.source_sha256 != saved.source.sha256 {
            return Err(CoreError::conflict(
                "archive must name this exact reviewed PDF and source",
            ));
        }
        zenodo_record_id(&input.doi)?;
        if let Some(existing) = saved.archive_citation() {
            if existing.doi != input.doi {
                return Err(CoreError::conflict(
                    "this version already has a different archive DOI",
                ));
            }
            return self.public_collected(&saved).await;
        }
        let archive = self
            .check_collected_archive(&input.doi, &saved.pdf, &saved.source)
            .await?;
        self.check_archive_lineage(&saved, &archive.citation)
            .await?;
        self.ports
            .collected
            .attach_archive(work, version, &archive)
            .await?;
        self.collected_paper(work, Some(version)).await
    }

    async fn enqueue_collected_explanation(&self, v: &CollectedVersion) -> CoreResult<()> {
        if v.delivery.producer == "lean4human-paper" {
            return Ok(());
        }
        if v.explanation.text.is_none() {
            self.ports
                .queue
                .enqueue(
                    &crate::ids::SubmissionId(format!(
                        "collected:{}:{}",
                        v.delivery.work_id, v.delivery.version
                    )),
                    crate::ports::JobKind::CollectedExplanation,
                )
                .await?;
        }
        Ok(())
    }

    /// Backfill exposition of an already public exact version; never admits or re-reviews it.
    pub async fn request_collected_explanation(
        &self,
        caller: &Caller,
        work: &str,
        version: u32,
    ) -> CoreResult<PublicCollectedPaper> {
        caller.require(Role::Admin)?;
        let v = self
            .collected_explanation_input(caller, work, version)
            .await?;
        self.enqueue_collected_explanation(&v).await?;
        self.public_collected(&v).await
    }

    pub async fn collected_explanation_input(
        &self,
        caller: &Caller,
        work: &str,
        version: u32,
    ) -> CoreResult<CollectedVersion> {
        if !caller.has(Role::Admin) {
            caller.require(Role::Reviewer)?;
        }
        self.ports
            .collected
            .get(work, Some(version))
            .await?
            .ok_or_else(|| CoreError::not_found("collected paper", work))
    }

    /// Deliver a reading guide without taking ownership of a pending CMA conversation.
    pub async fn record_collected_explanation(
        &self,
        caller: &Caller,
        work: &str,
        version: u32,
        input: NewCollectedExplanation,
    ) -> CoreResult<PublicCollectedPaper> {
        let admin = caller.has(Role::Admin);
        if !admin && !self.is_internal_account(&caller.person) {
            return Err(CoreError::forbidden(
                "trusted collection operator or administrator required",
            ));
        }
        let mut saved = self
            .ports
            .collected
            .get(work, Some(version))
            .await?
            .ok_or_else(|| CoreError::not_found("collected paper", work))?;
        if !admin && saved.owner != caller.person {
            return Err(CoreError::forbidden(
                "only this collection's owner can supply a reading guide",
            ));
        }
        if input.source_sha256 != saved.source.sha256 {
            return Err(CoreError::conflict("the explanation source changed"));
        }
        input.validate()?;
        if let Some(existing) = saved.explanation.text.as_ref().or(saved
            .delivery
            .paper
            .plain_language
            .as_ref())
        {
            if existing == &input.text {
                return self.public_collected(&saved).await;
            }
            if !admin {
                return Err(CoreError::conflict(
                    "this version already has an explanation",
                ));
            }
        }
        let value = &mut saved.explanation;
        let expected = value.revision;
        value.revision = expected
            .checked_add(1)
            .ok_or_else(|| CoreError::conflict("explanation revision exhausted"))?;
        value.text = Some(input.text);
        value.generator = Some(input.generator);
        value.prepared_at = Some(self.ports.clock.now());
        self.persist_collected_explanation(work, version, value, expected)
            .await?;
        self.public_collected(&saved).await
    }

    /// Only the explanation sidecar changes. File bytes, review, authors and receipt stay immutable.
    pub async fn save_collected_explanation(
        &self,
        caller: &Caller,
        work: &str,
        version: u32,
        value: CollectedExplanation,
        expected: u64,
    ) -> CoreResult<()> {
        caller.require(Role::Reviewer)?;
        if let Some(text) = &value.text {
            text.validate()?;
        }
        self.persist_collected_explanation(work, version, &value, expected)
            .await
    }

    async fn persist_collected_explanation(
        &self,
        work: &str,
        version: u32,
        value: &CollectedExplanation,
        expected: u64,
    ) -> CoreResult<()> {
        if serde_json::to_vec(value)
            .map_err(|_| CoreError::invalid("invalid explanation"))?
            .len()
            > 2_000_000
        {
            return Err(CoreError::invalid("explanation state too large"));
        }
        self.ports
            .collected
            .save_explanation(work, version, value, expected)
            .await
    }
    pub async fn collected_paper(
        &self,
        id: &str,
        version: Option<u32>,
    ) -> CoreResult<PublicCollectedPaper> {
        let v = self
            .ports
            .collected
            .get(id, version)
            .await?
            .ok_or_else(|| CoreError::not_found("paper", id))?;
        self.public_collected(&v).await
    }
    pub async fn collected_papers(
        &self,
        mut search: PaperSearch,
        limit: Option<u32>,
        before: Option<String>,
    ) -> CoreResult<Listing<PublicCollectedPaper>> {
        search.validate()?;
        let listing = self
            .ports
            .collected
            .list(&search, clamp(limit), before)
            .await?;
        let materials = self.ports.materials.load_materials().await?;
        let items = listing
            .items
            .iter()
            .map(|v| {
                let mut public = PublicCollectedPaper::from(v);
                public.materials = materials
                    .entries
                    .iter()
                    .find(|e| {
                        e.kind == MaterialsKind::Collected
                            && e.id == v.delivery.work_id
                            && e.materials.version == v.delivery.version
                    })
                    .map(|e| e.materials.clone());
                public
            })
            .collect();
        Ok(Listing {
            items,
            next_before: listing.next_before,
        })
    }
    pub async fn collected_file(
        &self,
        id: &str,
        version: u32,
        kind: &str,
    ) -> CoreResult<PaperFile> {
        let v = self
            .ports
            .collected
            .get(id, Some(version))
            .await?
            .ok_or_else(|| CoreError::not_found("paper", id))?;
        let (blob, content_type, extension) = match kind {
            "pdf" => (&v.pdf, "application/pdf", "pdf"),
            "source" => (&v.source, "application/zip", "zip"),
            _ => return Err(CoreError::not_found("paper file", kind)),
        };
        let bytes = self
            .ports
            .blobs
            .get(&blob.id)
            .await?
            .ok_or_else(|| CoreError::not_found("paper file", id))?;
        if bytes.len() as u64 != blob.bytes
            || format!("{:x}", Sha256::digest(&bytes)) != blob.sha256
        {
            return Err(CoreError::Unavailable(
                "published file failed its integrity check".into(),
            ));
        }
        Ok(PaperFile {
            bytes,
            content_type,
            filename: format!("{id}-v{version}.{extension}"),
        })
    }
}
