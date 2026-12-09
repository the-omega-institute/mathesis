use super::App;
use crate::{CoreError, CoreResult, model::*};
use std::collections::BTreeSet;

impl App {
    async fn archive_package(
        &self,
        r: &PreprintRelease,
        selection: &PreprintArchiveSelection,
    ) -> CoreResult<PreprintArchivePackage> {
        if r.digest != r.content_digest()
            || !["CC-BY-4.0", "CC0-1.0"].contains(&r.license.as_str())
            || r.source_revision == 0
            || r.rights_confirmed_at > r.published_at
            || r.authors.is_empty()
            || r.authors.len() > 128
            || r.authors.iter().any(|a| a.trim().is_empty())
            || r.title.trim().is_empty()
            || r.abstract_text.trim().is_empty()
            || r.statement.trim().is_empty()
            || r.statement.len() > 512 * 1024
            || r.resources.len() > 500
        {
            return Err(CoreError::invalid(
                "release is not an eligible immutable manuscript",
            ));
        }
        let mut seen = BTreeSet::new();
        if selection.manuscript_resources.is_empty() || selection.manuscript_resources.len() > 100 {
            return Err(CoreError::invalid(
                "select the exact self-contained public manuscript resources",
            ));
        }
        for pin in &selection.manuscript_resources {
            if !seen.insert(pin)
                || !r.resources.iter().any(|a| {
                    format!("{}@{}", a.id, a.version) == *pin
                        && a.kind == "manuscript"
                        && !a.text.trim().is_empty()
                })
            {
                return Err(CoreError::invalid(
                    "manuscript selection must name nonempty manuscript text in this public release",
                ));
            }
        }
        let source = r.source_markdown();
        let mut total = source.len() as u64;
        let manuscript = PreprintArchiveFile {
            url: format!("/api/v1/preprints/{}/source.md", r.id),
            sha256: archive_sha256(source.as_bytes()),
            bytes: total,
            license: r.license.clone(),
        };
        let mut media = Vec::new();
        let mut resources = BTreeSet::new();
        for a in &r.resources {
            if !matches!(a.rights, ResourceRights::Owned | ResourceRights::Permitted)
                || !resources.insert((&a.id, a.version))
            {
                return Err(CoreError::invalid(
                    "every public resource needs owned or permitted permanent-deposit rights",
                ));
            }
            if let Some(m) = &a.media {
                if uuid::Uuid::parse_str(&a.id).is_err() || a.version == 0 || m.blob.bytes == 0 {
                    return Err(CoreError::invalid("invalid selected media identity"));
                }
                total = total.saturating_add(m.blob.bytes);
                if total > PREPRINT_ARCHIVE_MAX_BYTES {
                    return Err(CoreError::invalid("archive source and media exceed 64 MiB"));
                }
                let bytes = self
                    .ports
                    .blobs
                    .get(&m.blob.id)
                    .await?
                    .ok_or_else(|| CoreError::not_found("public media", &a.id))?;
                if bytes.len() as u64 != m.blob.bytes || archive_sha256(&bytes) != m.blob.sha256 {
                    return Err(CoreError::conflict("selected public media bytes changed"));
                }
                media.push(PreprintArchiveMedia {
                    resource: a.id.clone(),
                    version: a.version,
                    file: PreprintArchiveFile {
                        url: format!(
                            "/api/v1/preprints/{}/resources/{}/{}/file",
                            r.id, a.id, a.version
                        ),
                        sha256: m.blob.sha256.clone(),
                        bytes: m.blob.bytes,
                        license: r.license.clone(),
                    },
                });
            }
        }
        if total > PREPRINT_ARCHIVE_MAX_BYTES {
            return Err(CoreError::invalid("archive source and media exceed 64 MiB"));
        }
        Ok(PreprintArchivePackage {
            schema: PREPRINT_ARCHIVE_SCHEMA.into(),
            kind: "manuscript".into(),
            release: PreprintReleasePin {
                id: r.id.clone(),
                paper: r.paper.clone(),
                version: r.version,
                sha256: r.digest.clone(),
            },
            manuscript,
            media,
        })
    }
    /// Preparation inspects only this public release, under the existing parent ACL.
    pub async fn prepare_preprint_archive(
        &self,
        caller: &Caller,
        id: &str,
        selection: PreprintArchiveSelection,
    ) -> CoreResult<PreprintArchivePreview> {
        let r = self.preprint_release(id).await?;
        self.research_project(caller, &r.paper).await?;
        let package = self.archive_package(&r, &selection).await?;
        Ok(PreprintArchivePreview {
            package_sha256: package.digest(),
            package,
            selection,
            authors: r.authors,
            title: r.title,
        })
    }
    pub async fn confirm_preprint_archive(
        &self,
        caller: &Caller,
        auth: AuthenticationMethod,
        id: &str,
        input: ConfirmPreprintArchive,
    ) -> CoreResult<PreprintArchiveInput> {
        let r = self.preprint_release(id).await?;
        let p = self.research_project(caller, &r.paper).await?;
        if p.owner != caller.person || auth != AuthenticationMethod::CookieSession {
            return Err(CoreError::forbidden(
                "permanent archiving requires the owner's browser session",
            ));
        }
        if !(8..=100).contains(&input.request_key.len())
            || !input
                .request_key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        {
            return Err(CoreError::invalid("invalid archive request key"));
        }
        for _ in 0..5 {
            let mut state = self.ports.exploration.preprint_archives(&r.paper).await?;
            if let Some((release, old)) = state
                .entries
                .iter()
                .find(|(release, a)| **release == id || a.request.request_key == input.request_key)
            {
                if release == id && old.authorized_by == caller.person && old.request == input {
                    return Ok(old.descriptor.clone());
                }
                return Err(CoreError::conflict(
                    "archive release or request key already binds another authorization",
                ));
            }
            let package = self.archive_package(&r, &input.selection).await?;
            if !input.self_contained
                || !input.rights_confirmed
                || input.license != r.license
                || input.marker != PREPRINT_ARCHIVE_CONSENT
                || input.release_sha256 != r.digest
                || input.package_sha256 != package.digest()
            {
                return Err(CoreError::conflict(
                    "confirm the exact manuscript package, license and permanent-deposit rights",
                ));
            }
            let now = self.ports.clock.now();
            if now < r.published_at {
                return Err(CoreError::conflict(
                    "archive consent cannot predate publication",
                ));
            }
            let descriptor = PreprintArchiveInput {
                package,
                consent: PreprintArchiveConsent {
                    marker: input.marker.clone(),
                    time: now,
                    release_sha256: r.digest.clone(),
                    package_sha256: input.package_sha256.clone(),
                },
                doi: None,
                concept_doi: None,
            };
            state.entries.insert(
                id.into(),
                PreprintArchiveAuthorization {
                    request: input.clone(),
                    authorized_by: caller.person.clone(),
                    descriptor: descriptor.clone(),
                },
            );
            let expected = state.revision;
            state.revision += 1;
            match self
                .ports
                .exploration
                .save_preprint_archives(&state, expected)
                .await
            {
                Ok(()) => return Ok(descriptor),
                Err(CoreError::StaleRevision { .. }) => continue,
                Err(e) => return Err(e),
            }
        }
        Err(CoreError::conflict(
            "archive authorization changed concurrently; retry the same request",
        ))
    }
    pub async fn preprint_archive(&self, id: &str) -> CoreResult<Option<PreprintArchiveInput>> {
        let r = self.preprint_release(id).await?;
        let state = self.ports.exploration.preprint_archives(&r.paper).await?;
        let Some(a) = state.entries.get(id) else {
            return Ok(None);
        };
        // Public projection fails closed if stored bytes no longer satisfy the authorized package.
        match self.archive_package(&r, &a.request.selection).await {
            Ok(package) if package == a.descriptor.package => {}
            Err(CoreError::Unavailable(message)) => return Err(CoreError::Unavailable(message)),
            _ => return Ok(None),
        }
        Ok(Some(a.descriptor.clone()))
    }
    pub async fn discover_preprint_archive(
        &self,
        e: &PreprintArchiveIndexEntry,
    ) -> CoreResult<bool> {
        if e.kind != "preprint" {
            return Err(CoreError::invalid("invalid preprint archive index kind"));
        }
        let r = self.preprint_release(&e.id).await?;
        let Some(input) = self.preprint_archive(&e.id).await? else {
            return Ok(false);
        };
        if e.paper != r.paper
            || e.version != r.version
            || e.release_sha256 != r.digest
            || e.package_sha256 != input.consent.package_sha256
        {
            return Err(CoreError::conflict(
                "archive index does not join the authorized release/package",
            ));
        }
        if input.doi.is_some() {
            if input.doi.as_deref() == Some(&e.doi)
                && input.concept_doi.as_deref() == Some(&e.concept_doi)
            {
                return Ok(false);
            }
            return Err(CoreError::conflict(
                "verified preprint citation cannot be replaced",
            ));
        }
        let expected = input.verification(&r, &e.doi, &e.concept_doi)?;
        let citation = self.ports.archives.verify_preprint(&expected).await?;
        if citation.doi != e.doi || citation.concept_doi.as_deref() != Some(&e.concept_doi) {
            return Err(CoreError::conflict(
                "registry returned another version or concept",
            ));
        }
        for _ in 0..5 {
            let mut state = self.ports.exploration.preprint_archives(&r.paper).await?;
            if state
                .concept_doi
                .as_ref()
                .is_some_and(|c| c != &e.concept_doi)
            {
                return Err(CoreError::conflict(
                    "preprint concept lineage cannot be replaced",
                ));
            }
            if state
                .entries
                .iter()
                .any(|(id, a)| id != &e.id && a.descriptor.doi.as_deref() == Some(&e.doi))
            {
                return Err(CoreError::conflict(
                    "archive version DOI already belongs to another release",
                ));
            }
            let a = state
                .entries
                .get_mut(&e.id)
                .ok_or_else(|| CoreError::conflict("archive consent absent"))?;
            if a.descriptor.package != input.package || a.descriptor.consent != input.consent {
                return Err(CoreError::conflict("archive authorization changed"));
            }
            if let Some(doi) = &a.descriptor.doi {
                if doi == &e.doi && a.descriptor.concept_doi == citation.concept_doi {
                    return Ok(false);
                }
                return Err(CoreError::conflict("verified citation cannot be replaced"));
            }
            a.descriptor.doi = Some(citation.doi.clone());
            a.descriptor.concept_doi = citation.concept_doi.clone();
            state.concept_doi = citation.concept_doi.clone();
            let revision = state.revision;
            state.revision += 1;
            match self
                .ports
                .exploration
                .save_preprint_archives(&state, revision)
                .await
            {
                Ok(()) => return Ok(true),
                Err(CoreError::StaleRevision { .. }) => continue,
                Err(e) => return Err(e),
            }
        }
        Err(CoreError::conflict(
            "archive lineage changed concurrently; retry",
        ))
    }
}
