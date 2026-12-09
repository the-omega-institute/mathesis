use super::App;
use crate::{CoreError, CoreResult, model::*};
use std::collections::BTreeMap;

impl App {
    pub async fn preprint_release_candidates(
        &self,
        c: &Caller,
        id: &str,
        limit: Option<u32>,
        before: Option<String>,
    ) -> CoreResult<serde_json::Value> {
        let p = self.research_project(c, id).await?;
        let artifacts = self.workspace_history(c, id, limit, before).await?;
        let items:Vec<_>=artifacts.items.into_iter().map(|a|serde_json::json!({"artifact":a.id,"text":a.text,"url":a.url,"file":a.file,"actor":a.actor,"agent_owner":a.agent_owner,"created_at":a.created_at})).collect();
        Ok(
            serde_json::json!({"revision":p.revision,"resources":p.resources,"workspace_artifacts":{"items":items,"next_before":artifacts.next_before},"publication_required":"owner_cookie_with_explicit_rights_and_license"}),
        )
    }

    pub async fn select_preprint_preparation(
        &self,
        c: &Caller,
        auth: AuthenticationMethod,
        id: &str,
        input: SelectPreprintPreparation,
    ) -> CoreResult<PreprintPreparationState> {
        let r = self.preprint_release(id).await?;
        let p = self.research_project(c, &r.paper).await?;
        if p.owner != c.person || auth != AuthenticationMethod::CookieSession {
            return Err(CoreError::forbidden(
                "source preparation requires the owner's browser session",
            ));
        }
        super::workspace::workspace_key(&input.request_key)?;
        let request_digest = super::workspace::workspace_digest(&input)?;
        if let Some(old) = self.ports.exploration.preprint_preparation(id).await? {
            return if old.authorized_by == c.person && old.request_digest == request_digest {
                Ok(old.state)
            } else {
                Err(CoreError::conflict(
                    "release already has an immutable source selection",
                ))
            };
        }
        if input.marker != PREPRINT_PREPARATION_MARKER
            || !input.self_contained
            || !input.rights_confirmed
            || input.license != r.license
            || input.release_sha256 != r.digest
            || !r
                .resources
                .iter()
                .any(|a| a.kind == "manuscript" && !a.text.trim().is_empty())
        {
            return Err(CoreError::invalid(
                "select a complete public manuscript, its exact license/rights and five original byte ranges",
            ));
        }
        let text = r.source_markdown();
        let descriptor = |url: String, bytes: &[u8]| PreprintArchiveFile {
            url,
            sha256: archive_sha256(bytes),
            bytes: bytes.len() as u64,
            license: r.license.clone(),
        };
        let mut members = BTreeMap::from([("source.md".into(), text.as_bytes().to_vec())]);
        let mut media = vec![];
        for a in &r.resources {
            if let Some(m) = &a.media {
                let (_, bytes) = self.preprint_media(id, &a.id, a.version).await?;
                members.insert(format!("media/{}-{}", a.id, a.version), bytes);
                media.push(PreprintArchiveMedia {
                    resource: a.id.clone(),
                    version: a.version,
                    file: PreprintArchiveFile {
                        url: format!(
                            "/api/v1/preprints/{id}/resources/{}/{}/file",
                            a.id, a.version
                        ),
                        sha256: m.blob.sha256.clone(),
                        bytes: m.blob.bytes,
                        license: r.license.clone(),
                    },
                });
            }
        }
        let archive = self
            .ports
            .reader
            .source_zip(&members)
            .map_err(CoreError::invalid)?;
        let mut selected = PreprintPreparationInput {
            schema: PREPRINT_PREPARATION_SCHEMA.into(),
            kind: "manuscript".into(),
            release: PreprintReleasePin {
                id: id.into(),
                paper: r.paper.clone(),
                version: r.version,
                sha256: r.digest.clone(),
            },
            source: descriptor(
                format!("/api/v1/preprints/{id}/preparation/source"),
                &archive,
            ),
            manuscript: descriptor(format!("/api/v1/preprints/{id}/source.md"), text.as_bytes()),
            media,
            context: input.context,
            selection: PreprintPreparationSelection {
                marker: input.marker,
                time: self
                    .ports
                    .clock
                    .now()
                    .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true),
                release_sha256: r.digest.clone(),
                package_sha256: String::new(),
            },
        };
        selected.selection.package_sha256 = selected.package_digest();
        selected.validate(&r)?;
        let extracted = self
            .ports
            .reader
            .complete_text_members(&archive)
            .map_err(CoreError::invalid)?;
        selected.validate_members(&archive, &extracted)?;
        let blob = self.ports.blobs.put(&archive, "application/zip").await?;
        let saved = PreprintPreparationRecord {
            id: id.into(),
            revision: 1,
            source: blob,
            request_digest: request_digest.clone(),
            authorized_by: c.person.clone(),
            state: PreprintPreparationState {
                schema: PREPRINT_PREPARATION_STATE.into(),
                input: selected,
                eligible: true,
            },
        };
        match self
            .ports
            .exploration
            .save_preprint_preparation(&saved, 0)
            .await
        {
            Ok(()) => Ok(saved.state),
            Err(e) => {
                // An uncertain write retains its candidate; only a checked different winner is discarded.
                if let Some(old) = self.ports.exploration.preprint_preparation(id).await? {
                    if old.source.id != saved.source.id {
                        self.ports.blobs.discard(&saved.source.id).await?;
                    }
                    if old.authorized_by == c.person && old.request_digest == request_digest {
                        return Ok(old.state);
                    }
                }
                Err(e)
            }
        }
    }
    pub async fn preprint_preparation(
        &self,
        id: &str,
    ) -> CoreResult<Option<PreprintPreparationState>> {
        self.preprint_release(id).await?;
        Ok(self
            .ports
            .exploration
            .preprint_preparation(id)
            .await?
            .map(|r| r.state))
    }
    pub async fn set_preprint_preparation_eligibility(
        &self,
        c: &Caller,
        auth: AuthenticationMethod,
        id: &str,
        input: SetPreprintPreparationEligibility,
    ) -> CoreResult<PreprintPreparationState> {
        let r = self.preprint_release(id).await?;
        let p = self.research_project(c, &r.paper).await?;
        if p.owner != c.person || auth != AuthenticationMethod::CookieSession {
            return Err(CoreError::forbidden(
                "source selection requires the owner's browser session",
            ));
        }
        let mut saved = self
            .ports
            .exploration
            .preprint_preparation(id)
            .await?
            .ok_or_else(|| CoreError::not_found("preprint preparation", id))?;
        if saved.state.input.selection.package_sha256 != input.package_sha256 {
            return Err(CoreError::conflict("source package differs"));
        }
        if saved.state.eligible != input.eligible {
            let expected = saved.revision;
            saved.revision += 1;
            saved.state.eligible = input.eligible;
            self.ports
                .exploration
                .save_preprint_preparation(&saved, expected)
                .await?;
        }
        Ok(saved.state)
    }
    /// Frozen accountability download remains available after preparation withdrawal.
    pub async fn preprint_preparation_source(&self, id: &str) -> CoreResult<Vec<u8>> {
        let r = self.preprint_release(id).await?;
        let saved = self
            .ports
            .exploration
            .preprint_preparation(id)
            .await?
            .ok_or_else(|| CoreError::not_found("preprint source", id))?;
        saved.state.input.validate(&r)?;
        let bytes = self
            .ports
            .blobs
            .get(&saved.source.id)
            .await?
            .ok_or_else(|| CoreError::Unavailable("frozen source ZIP missing".into()))?;
        if bytes.len() as u64 != saved.source.bytes
            || archive_sha256(&bytes) != saved.source.sha256
            || saved.source.sha256 != saved.state.input.source.sha256
        {
            return Err(CoreError::Unavailable(
                "frozen source ZIP checksum differs".into(),
            ));
        }
        Ok(bytes)
    }
    pub(super) async fn preprint_target_current(
        &self,
        target: &PreparedPaperTarget,
    ) -> CoreResult<bool> {
        if target.source.kind != PreparedSourceKind::Preprint {
            return Ok(target.source.preprint.is_none());
        }
        let Some(binding) = &target.source.preprint else {
            return Ok(false);
        };
        let Some(r) = self.ports.exploration.release(&target.work).await? else {
            return Ok(false);
        };
        let Some(saved) = self
            .ports
            .exploration
            .preprint_preparation(&target.work)
            .await?
        else {
            return Ok(false);
        };
        if !saved.state.eligible
            || saved.state.input != binding.preparation
            || preprint_public_release(&r) != binding.release
        {
            return Ok(false);
        }
        target.validate()?;
        let archive = self.preprint_preparation_source(&target.work).await?;
        let members = self
            .ports
            .reader
            .complete_text_members(&archive)
            .map_err(CoreError::Unavailable)?;
        binding.preparation.validate_members(&archive, &members)?;
        if members.get("source.md").map(Vec::as_slice) != Some(r.source_markdown().as_bytes()) {
            return Ok(false);
        }
        for m in &binding.preparation.media {
            if members
                .get(&format!("media/{}-{}", m.resource, m.version))
                .map(Vec::as_slice)
                != Some(
                    self.preprint_media(&r.id, &m.resource, m.version)
                        .await?
                        .1
                        .as_slice(),
                )
            {
                return Ok(false);
            }
        }
        let prefix = format!("preprints/v{}/manuscript/", target.version);
        Ok(target
            .source
            .path
            .strip_prefix(&prefix)
            .and_then(|p| members.get(p))
            .is_some_and(|b| {
                b.len() as u64 == target.source.bytes && archive_sha256(b) == target.source.sha256
            }))
    }
}
