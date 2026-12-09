use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::App;
use crate::{CoreError, CoreResult, ids::RecordId, model::*, ports::Listing};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedTargetsQuery {
    pub q: Option<String>,
    pub work: Option<String>,
    pub version: Option<u32>,
    pub limit: Option<u32>,
    pub before: Option<String>,
    pub kind: Option<PreparedTargetKind>,
    pub priority: Option<PreparedTargetPriority>,
}

// Preserve order and exact names apart from the existing, conservative
// Family, Given spelling rule. This compares source metadata, not identities.
fn source_authors_match(left: &[String], right: &[String]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(a, b)| canonical_author_name(a) == canonical_author_name(b))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedTargetFingerprint {
    pub identity: String,
    /// Digest of the complete public entry, including metadata and evidence.
    pub sha256: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedTargetsSync {
    pub known: Vec<PreparedTargetFingerprint>,
}

#[derive(Debug, Serialize)]
pub struct PreparedTargetsExport {
    pub schema: &'static str,
    pub snapshot_sha256: String,
    pub entries: Vec<PreparedTargetFingerprint>,
    pub targets: Vec<PreparedPaperTarget>,
    pub removed: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PropositionTask {
    Formalize,
    Solve,
    Reference,
}

#[derive(Debug, Serialize)]
#[serde(tag = "origin", content = "entry", rename_all = "snake_case")]
pub enum PropositionData {
    PaperTarget(Box<PreparedPaperTarget>),
    ResearchProblem(Box<super::ResearchProblem>),
}

#[derive(Debug, Serialize)]
pub struct PropositionPacket {
    pub identity: String,
    pub source_version: Option<u32>,
    pub task: PropositionTask,
    pub data: PropositionData,
}

#[derive(Debug, Serialize)]
pub struct PropositionCatalog {
    pub schema: &'static str,
    pub snapshot_sha256: String,
    pub entries: Vec<PreparedTargetFingerprint>,
    pub propositions: Vec<PropositionPacket>,
    pub removed: Vec<String>,
}

fn known_inventory(known: PreparedTargetsSync, max: usize) -> CoreResult<BTreeMap<String, String>> {
    if known.known.len() > max {
        return Err(CoreError::invalid("sync inventory exceeds its bounds"));
    }
    let mut prior = BTreeMap::new();
    for entry in known.known {
        if entry.identity.is_empty()
            || entry.identity.len() > 2048
            || entry.identity.chars().any(char::is_control)
            || entry.sha256.len() != 64
            || !entry
                .sha256
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
            || prior.insert(entry.identity, entry.sha256).is_some()
        {
            return Err(CoreError::invalid("invalid or duplicate sync entry"));
        }
    }
    Ok(prior)
}

#[derive(Debug, Clone, Serialize)]
pub struct PreparedPaperSource {
    pub kind: PreparedSourceKind,
    pub work: String,
    pub version: u32,
    pub archive_sha256: String,
    pub title: String,
    pub authors: Vec<String>,
    pub msc: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdf: Option<ReadingFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdf_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reading: Option<PublicSourceReading>,
}
pub(super) struct Source {
    pub(super) public: PreparedPaperSource,
    pub(super) archive: BlobRef,
    pub(super) pdf: Option<BlobRef>,
    pub(super) filename: String,
}

impl App {
    /// Mongo owns one replaceable view. Invalid reads or CAS conflicts retain
    /// the previous snapshot; no manuscript, queue, admission or credit changes.
    pub async fn reconcile_prepared_targets_index(&self, bytes: &[u8]) -> CoreResult<usize> {
        let feed = parse_prepared_targets_index(bytes)?;
        let saved = self.ports.materials.load_prepared_targets().await?;
        self.retain_prepared_origins(&saved.targets).await?;
        if saved.observed_at.is_some_and(|at| at > feed.generated_at)
            || feed.generated_at > self.ports.clock.now() + chrono::Duration::minutes(5)
        {
            return Err(CoreError::conflict(
                "prepared target index timestamp is out of order",
            ));
        }
        let mut sources = BTreeMap::new();
        let mut members = BTreeMap::new();
        let mut readings = BTreeMap::new();
        let mut targets = Vec::new();
        for target in feed.targets {
            if target.source.kind == PreparedSourceKind::Preprint {
                if self.preprint_target_current(&target).await? {
                    targets.push(target);
                }
                continue;
            }

            let key = (target.work.clone(), target.version);
            if let std::collections::btree_map::Entry::Vacant(entry) = sources.entry(key.clone()) {
                entry.insert(
                    self.prepared_source(&target.work, Some(target.version))
                        .await?,
                );
            }
            let Some(source) = sources[&key].as_ref().filter(|s| {
                s.public.kind == target.source.kind
                    && s.archive.sha256 == target.archive_sha256
                    && source_authors_match(&s.public.authors, &target.source.authors)
            }) else {
                continue;
            };
            if let Some(binding) = &target.source.reading {
                if let std::collections::btree_map::Entry::Vacant(entry) =
                    readings.entry(key.clone())
                {
                    let reading = match self
                        .public_source_reading(&target.work, Some(target.version))
                        .await
                    {
                        Ok(reading) => Some(reading.receipt),
                        Err(CoreError::NotFound { .. }) => None,
                        Err(error) => return Err(error),
                    };
                    entry.insert(reading);
                }
                if let Some(reading) = &readings[&key] {
                    let expected = source_reading_path(
                        target.version,
                        &binding.receipt_sha256,
                        PDF_READING_TEXT_PATH,
                    );
                    if binding.protocol == PDF_READING_PROTOCOL
                        && binding.pdf_sha256 == reading.pdf.sha256
                        && binding.pdf_url == reading.pdf_url
                        && binding.receipt_sha256 == reading.sha256()?
                        && target.source.sha256 == reading.text.sha256
                        && target.source.bytes == reading.text.bytes
                        && target.source.path == expected
                    {
                        targets.push(target);
                    }
                }
                continue;
            }
            if let std::collections::btree_map::Entry::Vacant(entry) = members.entry(key.clone()) {
                let bytes = self
                    .ports
                    .blobs
                    .get(&source.archive.id)
                    .await?
                    .ok_or_else(|| {
                        CoreError::Unavailable("published source archive is missing".into())
                    })?;
                if bytes.len() as u64 != source.archive.bytes
                    || format!("{:x}", Sha256::digest(&bytes)) != source.archive.sha256
                {
                    return Err(CoreError::Unavailable(
                        "published source archive failed integrity check".into(),
                    ));
                }
                let extracted =
                    self.ports
                        .reader
                        .files(&bytes, &source.filename)
                        .map_err(|_| {
                            CoreError::Unavailable(
                                "published source members could not be read".into(),
                            )
                        })?;
                let raw_tex = extracted.len() == 1
                    && extracted
                        .values()
                        .next()
                        .is_some_and(|member| *member == bytes)
                    && !bytes.starts_with(b"%PDF-")
                    && !bytes.starts_with(b"PK")
                    && !bytes.starts_with(&[0x1f, 0x8b])
                    && bytes.get(257..262) != Some(b"ustar")
                    && !bytes.contains(&0)
                    && std::str::from_utf8(&bytes).is_ok_and(|text| {
                        text.contains("\\documentclass") || text.contains("\\begin{document}")
                    });
                let mut hashes = BTreeMap::new();
                for (path, bytes) in extracted {
                    if hashes
                        .insert(
                            path,
                            (bytes.len() as u64, format!("{:x}", Sha256::digest(&bytes))),
                        )
                        .is_some()
                    {
                        return Err(CoreError::invalid("duplicate published source member"));
                    }
                }
                if raw_tex {
                    // A lone TeX upload has no archive member name. Catalog's
                    // two published spellings refer to the exact upload bytes.
                    for name in ["main.tex", "manuscript.tex"] {
                        hashes.insert(
                            name.into(),
                            (source.archive.bytes, source.archive.sha256.clone()),
                        );
                    }
                }
                entry.insert(hashes);
            }
            let path = &target.source.path;
            let edition = format!("versions/v{}/manuscript/", target.version);
            let relative = if path.starts_with("versions/") {
                let Some(relative) = path.strip_prefix(&edition) else {
                    continue;
                };
                Some(relative)
            } else {
                path.strip_prefix("manuscript/")
            };
            if [Some(path.as_str()), relative]
                .into_iter()
                .flatten()
                .any(|p| {
                    members[&key].get(p).is_some_and(|(bytes, hash)| {
                        *bytes == target.source.bytes && hash == &target.source.sha256
                    })
                })
            {
                targets.push(target);
            }
        }
        targets.sort_by(|a, b| {
            a.selection
                .priority
                .cmp(&b.selection.priority)
                .then_with(|| a.identity.cmp(&b.identity))
        });
        let count = targets.len();
        if saved.observed_at == Some(feed.generated_at) && saved.targets != targets {
            return Err(CoreError::conflict(
                "prepared target index changed at the same timestamp",
            ));
        }
        if saved.observed_at != Some(feed.generated_at) || saved.targets != targets {
            self.ports
                .materials
                .replace_prepared_targets(
                    &PreparedTargetsSnapshot {
                        revision: saved.revision + 1,
                        observed_at: Some(feed.generated_at),
                        targets: targets.clone(),
                    },
                    saved.revision,
                )
                .await?;
        }
        self.retain_prepared_origins(&targets).await?;
        Ok(count)
    }

    pub async fn prepared_targets(
        &self,
        query: PreparedTargetsQuery,
    ) -> CoreResult<Listing<PreparedPaperTarget>> {
        let rows = self.prepared_target_rows(&query).await?;
        let start = match query.before {
            None => 0,
            Some(cursor) => {
                rows.iter()
                    .position(|r| r.identity == cursor)
                    .ok_or_else(|| {
                        CoreError::invalid("prepared target cursor is no longer current")
                    })?
                    + 1
            }
        };
        let limit = query.limit.unwrap_or(50).clamp(1, 100) as usize;
        let more = rows.len() > start.saturating_add(limit);
        let items: Vec<_> = rows.into_iter().skip(start).take(limit).collect();
        let next_before = if more {
            items.last().map(|r| r.identity.clone())
        } else {
            None
        };
        Ok(Listing { items, next_before })
    }

    /// One live, visibility-gated read. The caller can compare the complete
    /// fingerprint inventory to its cache; no history, model or job is created.
    pub async fn prepared_targets_export(
        &self,
        known: PreparedTargetsSync,
    ) -> CoreResult<PreparedTargetsExport> {
        let mut prior = known_inventory(known, PREPARED_TARGETS_MAX_ENTRIES)?;
        let rows = self
            .prepared_target_rows(&PreparedTargetsQuery::default())
            .await?;
        let mut entries = Vec::with_capacity(rows.len());
        let mut targets = Vec::new();
        for target in rows {
            let bytes = serde_json::to_vec(&target)
                .map_err(|_| CoreError::Unavailable("prepared target encoding failed".into()))?;
            let digest = format!("{:x}", Sha256::digest(bytes));
            if prior.remove(&target.identity).as_ref() != Some(&digest) {
                targets.push(target.clone());
            }
            entries.push(PreparedTargetFingerprint {
                identity: target.identity,
                sha256: digest,
            });
        }
        let inventory = serde_json::to_vec(&entries)
            .map_err(|_| CoreError::Unavailable("prepared inventory encoding failed".into()))?;
        Ok(PreparedTargetsExport {
            schema: "mathesis.prepared-targets-export.v1",
            snapshot_sha256: format!("{:x}", Sha256::digest(inventory)),
            entries,
            targets,
            removed: prior.into_keys().collect(),
        })
    }

    /// One consumption contract, preserving distinct original identities and
    /// task kinds. Related histories and closed/unclear problems stay reference
    /// data; neither a title match nor a source association merges propositions.
    pub async fn proposition_catalog(
        &self,
        known: PreparedTargetsSync,
    ) -> CoreResult<PropositionCatalog> {
        let mut prior = known_inventory(known, PREPARED_TARGETS_MAX_ENTRIES * 2)?;
        let mut packets = BTreeMap::new();
        for target in self
            .prepared_target_rows(&PreparedTargetsQuery::default())
            .await?
        {
            let identity = format!("prepared:{}", target.identity);
            let covered = target
                .template
                .as_ref()
                .and_then(|t| t.coverage.comparison.as_ref())
                .is_some_and(|c| c.relation == PreparedCoverageRelation::Covered);
            let task = if covered {
                PropositionTask::Reference
            } else {
                match target.target.kind {
                    PreparedTargetKind::WrittenResult => PropositionTask::Formalize,
                    PreparedTargetKind::OpenQuestion => PropositionTask::Solve,
                }
            };
            packets.insert(
                identity.clone(),
                PropositionPacket {
                    identity,
                    source_version: Some(target.version),
                    task,
                    data: PropositionData::PaperTarget(Box::new(target)),
                },
            );
        }
        for (id, problem) in self.problem_library(None, None).await? {
            let identity = format!("research:{id}");
            let task = if matches!(
                problem.summary.status,
                super::ResearchProblemStatus::CuratedOpen
                    | super::ResearchProblemStatus::CuratedPartiallyResolved
            ) {
                PropositionTask::Solve
            } else {
                PropositionTask::Reference
            };
            let source_version = problem.curated.as_ref().map(|p| p.version);
            packets.insert(
                identity.clone(),
                PropositionPacket {
                    identity,
                    source_version,
                    task,
                    data: PropositionData::ResearchProblem(Box::new(problem)),
                },
            );
        }
        if packets.len() > PREPARED_TARGETS_MAX_ENTRIES * 2 {
            return Err(CoreError::Unavailable(
                "proposition catalog exceeds export bounds".into(),
            ));
        }
        let mut entries = Vec::with_capacity(packets.len());
        let mut propositions = Vec::new();
        for (identity, packet) in packets {
            let bytes = serde_json::to_vec(&packet)
                .map_err(|_| CoreError::Unavailable("proposition encoding failed".into()))?;
            let digest = format!("{:x}", Sha256::digest(bytes));
            if prior.remove(&identity).as_ref() != Some(&digest) {
                propositions.push(packet);
            }
            entries.push(PreparedTargetFingerprint {
                identity,
                sha256: digest,
            });
        }
        let bytes = serde_json::to_vec(&entries)
            .map_err(|_| CoreError::Unavailable("proposition inventory encoding failed".into()))?;
        Ok(PropositionCatalog {
            schema: "mathesis.proposition-catalog.v1",
            snapshot_sha256: format!("{:x}", Sha256::digest(bytes)),
            entries,
            propositions,
            removed: prior.into_keys().collect(),
        })
    }

    async fn prepared_target_rows(
        &self,
        query: &PreparedTargetsQuery,
    ) -> CoreResult<Vec<PreparedPaperTarget>> {
        let search = query.q.as_deref().unwrap_or_default().trim().to_lowercase();
        if query
            .q
            .as_ref()
            .is_some_and(|q| q.chars().count() > 200 || q.chars().any(char::is_control))
        {
            return Err(CoreError::invalid(
                "prepared target search exceeds its bounds",
            ));
        }
        if query.version.is_some() && query.work.is_none() {
            return Err(CoreError::invalid("version filter requires a source work"));
        }
        let snapshot = self.ports.materials.load_prepared_targets().await?;
        let mut sources = BTreeMap::new();
        let mut rows = Vec::new();
        for target in snapshot.targets {
            if target.source.kind == PreparedSourceKind::Preprint {
                if query.work.as_ref().is_none_or(|w| w == &target.work)
                    && query.version.is_none_or(|v| v == target.version)
                    && query.kind.is_none_or(|k| k == target.target.kind)
                    && query
                        .priority
                        .is_none_or(|p| p == target.selection.priority)
                    && self.preprint_target_current(&target).await?
                    && (search.is_empty()
                        || target.target.reading.values().any(|r| {
                            [&r.title, &r.statement, &r.motivation]
                                .iter()
                                .any(|s| s.to_lowercase().contains(&search))
                        }))
                {
                    rows.push(target);
                }
                continue;
            }

            if query.work.as_ref().is_some_and(|w| w != &target.work)
                || query.version.is_some_and(|v| v != target.version)
                || query.kind.is_some_and(|kind| kind != target.target.kind)
                || query
                    .priority
                    .is_some_and(|priority| priority != target.selection.priority)
            {
                continue;
            }
            let key = (target.work.clone(), target.version);
            if let std::collections::btree_map::Entry::Vacant(entry) = sources.entry(key.clone()) {
                entry.insert(
                    self.prepared_source(&target.work, Some(target.version))
                        .await?,
                );
            }
            let Some(source) = sources[&key].as_ref() else {
                continue;
            };
            if source.public.kind == target.source.kind
                && source.archive.sha256 == target.archive_sha256
                && source_authors_match(&source.public.authors, &target.source.authors)
                && self.prepared_reading_current(source, &target).await?
                && (search.is_empty()
                    || target.target.reading.values().any(|reading| {
                        [&reading.title, &reading.statement, &reading.motivation]
                            .iter()
                            .any(|s| s.to_lowercase().contains(&search))
                    }))
            {
                rows.push(target);
            }
        }
        rows.sort_by(|a, b| {
            a.selection
                .priority
                .cmp(&b.selection.priority)
                .then_with(|| a.identity.cmp(&b.identity))
        });
        Ok(rows)
    }

    pub async fn prepared_target(&self, identity: &str) -> CoreResult<PreparedPaperTarget> {
        let snapshot = self.ports.materials.load_prepared_targets().await?;
        let target = snapshot
            .targets
            .into_iter()
            .find(|r| r.identity == identity)
            .ok_or_else(|| CoreError::not_found("prepared target", identity))?;
        if target.source.kind == PreparedSourceKind::Preprint {
            return if self.preprint_target_current(&target).await? {
                Ok(target)
            } else {
                Err(CoreError::not_found("prepared target", identity))
            };
        }
        let source = self
            .prepared_source(&target.work, Some(target.version))
            .await?;
        if source.as_ref().is_none_or(|s| {
            s.public.kind != target.source.kind
                || s.archive.sha256 != target.archive_sha256
                || !source_authors_match(&s.public.authors, &target.source.authors)
        }) {
            return Err(CoreError::not_found("prepared target", identity));
        }
        if let Some(source) = &source
            && !self.prepared_reading_current(source, &target).await?
        {
            return Err(CoreError::not_found("prepared target", identity));
        }
        Ok(target)
    }

    pub async fn prepared_paper_source(
        &self,
        work: &str,
        version: Option<u32>,
    ) -> CoreResult<PreparedPaperSource> {
        let source = self
            .prepared_source(work, version)
            .await?
            .ok_or_else(|| CoreError::not_found("public paper source", work))?;
        let mut public = source.public.clone();
        public.reading = self
            .cached_public_source_reading(&source)
            .await?
            .map(|reading| reading.receipt);
        Ok(public)
    }

    pub(super) async fn prepared_source(
        &self,
        work: &str,
        version: Option<u32>,
    ) -> CoreResult<Option<Source>> {
        if let Some(r) = self.ports.exploration.release(work).await? {
            let Some(preparation) = self.ports.exploration.preprint_preparation(work).await? else {
                return Ok(None);
            };
            if !preparation.state.eligible || version.is_some_and(|v| u64::from(v) != r.version) {
                return Ok(None);
            }
            preparation.state.input.validate(&r)?;
            let archive = self.preprint_preparation_source(work).await?;
            let members = self
                .ports
                .reader
                .complete_text_members(&archive)
                .map_err(CoreError::Unavailable)?;
            preparation
                .state
                .input
                .validate_members(&archive, &members)?;
            if members.get("source.md").map(Vec::as_slice) != Some(r.source_markdown().as_bytes()) {
                return Err(CoreError::Unavailable(
                    "original preprint source member differs".into(),
                ));
            }

            return Ok(Some(Source {
                public: PreparedPaperSource {
                    kind: PreparedSourceKind::Preprint,
                    work: work.into(),
                    version: u32::try_from(r.version).map_err(|_| {
                        CoreError::invalid("preprint version exceeds prepared protocol")
                    })?,
                    archive_sha256: preparation.source.sha256.clone(),
                    title: r.title,
                    authors: r.authors,
                    msc: vec![],
                    pdf: None,
                    pdf_url: None,
                    reading: None,
                },
                archive: preparation.source,
                pdf: None,
                filename: "source.zip".into(),
            }));
        }
        if work.starts_with("WP-") {
            let Some(record) = self.ports.records.get(&RecordId::from(work)).await? else {
                return Ok(None);
            };
            let Some(current) = self.ports.submissions.get(&record.submission).await? else {
                return Ok(None);
            };
            if current.purpose != SubmissionPurpose::Publication
                || current.analysis_visibility != Visibility::Public
                || !matches!(&current.status, SubmissionStatus::Accepted { record: id } if id == &record.id)
            {
                return Ok(None);
            }
            let accepted = match self.accepted(&record).await {
                Ok(p) => p,
                Err(CoreError::NotFound { .. }) => return Ok(None),
                Err(error) => return Err(error),
            };
            let (Some(v), Some(live)) = (accepted.current_version(), current.current_version())
            else {
                return Ok(None);
            };
            if version.is_some_and(|n| n != v.number)
                || live.number != v.number
                || live.archive.sha256 != v.archive.sha256
                || !v.archive_consent.as_ref().is_some_and(|c| {
                    c.marker == PUBLIC_ARCHIVE_CONSENT_VERSION
                        && c.version == v.number
                        && c.source_sha256 == v.archive.sha256
                })
            {
                return Ok(None);
            }
            return Ok(Some(Source {
                public: PreparedPaperSource {
                    kind: PreparedSourceKind::Record,
                    work: work.into(),
                    version: v.number,
                    archive_sha256: v.archive.sha256.clone(),
                    title: accepted.title.clone(),
                    authors: accepted.authors.iter().map(|a| a.name.clone()).collect(),
                    msc: accepted.msc.clone(),
                    pdf: v.pdf.as_ref().map(|pdf| ReadingFile {
                        bytes: pdf.bytes,
                        sha256: pdf.sha256.clone(),
                    }),
                    pdf_url: v
                        .pdf
                        .as_ref()
                        .map(|_| source_reading_pdf_url(work, v.number)),
                    reading: None,
                },
                archive: v.archive.clone(),
                pdf: v.pdf.clone(),
                filename: v.filename.clone(),
            }));
        }
        let Some(paper) = self.ports.collected.get(work, None).await? else {
            return Ok(None);
        };
        if version.is_some_and(|v| v != paper.delivery.version)
            || paper.delivery.paper.license != "CC-BY-4.0"
            || !paper.delivery.authorize_publication
        {
            return Ok(None);
        }
        Ok(Some(Source {
            public: PreparedPaperSource {
                kind: PreparedSourceKind::Collected,
                work: work.into(),
                version: paper.delivery.version,
                archive_sha256: paper.source.sha256.clone(),
                title: paper.delivery.paper.title,
                authors: paper
                    .delivery
                    .paper
                    .authors
                    .into_iter()
                    .map(|a| a.name)
                    .collect(),
                msc: paper.delivery.paper.msc,
                pdf: Some(ReadingFile {
                    bytes: paper.pdf.bytes,
                    sha256: paper.pdf.sha256.clone(),
                }),
                pdf_url: Some(source_reading_pdf_url(work, paper.delivery.version)),
                reading: None,
            },
            archive: paper.source,
            pdf: Some(paper.pdf),
            filename: format!("{work}.zip"),
        }))
    }
}
