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
}
struct Source {
    public: PreparedPaperSource,
    archive: BlobRef,
    filename: String,
}

impl App {
    /// Mongo owns one replaceable view. Invalid reads or CAS conflicts retain
    /// the previous snapshot; no manuscript, queue, admission or credit changes.
    pub async fn reconcile_prepared_targets_index(&self, bytes: &[u8]) -> CoreResult<usize> {
        let feed = parse_prepared_targets_index(bytes)?;
        let saved = self.ports.materials.load_prepared_targets().await?;
        if saved.observed_at.is_some_and(|at| at > feed.generated_at)
            || feed.generated_at > self.ports.clock.now() + chrono::Duration::minutes(5)
        {
            return Err(CoreError::conflict(
                "prepared target index timestamp is out of order",
            ));
        }
        let mut sources = BTreeMap::new();
        let mut members = BTreeMap::new();
        let mut targets = Vec::new();
        for target in feed.targets {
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
                    && s.public.authors == target.source.authors
            }) else {
                continue;
            };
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
                        targets,
                    },
                    saved.revision,
                )
                .await?;
        }
        Ok(count)
    }

    pub async fn prepared_targets(
        &self,
        query: PreparedTargetsQuery,
    ) -> CoreResult<Listing<PreparedPaperTarget>> {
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
            if query.work.as_ref().is_some_and(|w| w != &target.work)
                || query.version.is_some_and(|v| v != target.version)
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
            if sources[&key].as_ref().is_some_and(|s| {
                s.public.kind == target.source.kind
                    && s.archive.sha256 == target.archive_sha256
                    && s.public.authors == target.source.authors
            }) && (search.is_empty()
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

    pub async fn prepared_target(&self, identity: &str) -> CoreResult<PreparedPaperTarget> {
        let snapshot = self.ports.materials.load_prepared_targets().await?;
        let target = snapshot
            .targets
            .into_iter()
            .find(|r| r.identity == identity)
            .ok_or_else(|| CoreError::not_found("prepared target", identity))?;
        let source = self
            .prepared_source(&target.work, Some(target.version))
            .await?;
        if source.as_ref().is_none_or(|s| {
            s.public.kind != target.source.kind
                || s.archive.sha256 != target.archive_sha256
                || s.public.authors != target.source.authors
        }) {
            return Err(CoreError::not_found("prepared target", identity));
        }
        Ok(target)
    }

    pub async fn prepared_paper_source(
        &self,
        work: &str,
        version: Option<u32>,
    ) -> CoreResult<PreparedPaperSource> {
        self.prepared_source(work, version)
            .await?
            .map(|s| s.public)
            .ok_or_else(|| CoreError::not_found("public paper source", work))
    }

    async fn prepared_source(
        &self,
        work: &str,
        version: Option<u32>,
    ) -> CoreResult<Option<Source>> {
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
                },
                archive: v.archive.clone(),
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
            },
            archive: paper.source,
            filename: format!("{work}.zip"),
        }))
    }
}
