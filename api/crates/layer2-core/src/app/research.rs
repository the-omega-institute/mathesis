//! A separate projection: invited collaborators cannot read private referee data.
use super::{App, PaperFile, ReviewReport};
use crate::{CoreError, CoreResult, ids::SubmissionId, model::*};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize)]
pub struct ResearchView {
    pub submission: SubmissionId,
    pub title: String,
    pub revision: u64,
    pub version: u32,
    pub claims_revision: u64,
    pub source_sha256: String,
    /// Invitation explicitly shares the current mathematical question, not files or reports.
    pub statements: Vec<Claim>,
    pub statements_confirmed: bool,
    pub macros: BTreeMap<String, String>,
    pub can_manage: bool,
    pub can_contribute: bool,
    pub can_edit_all: bool,
    pub workspace: ResearchWorkspace,
    /// Never shared with workspace members, including editors.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewReport>,
}

impl App {
    /// Shared exports omit manuscripts and review data; private exports use
    /// exactly the author-safe projection, including when staff downloads them.
    pub async fn research_archive(
        &self,
        caller: &Caller,
        id: &SubmissionId,
        private: bool,
    ) -> CoreResult<PaperFile> {
        let mut view = self.research_workspace(caller, id).await?;
        if private && view.review.is_none() {
            return Err(CoreError::not_found("research archive", id.as_str()));
        }
        let mut files = BTreeMap::new();
        if private {
            let submission = self.submission(caller, id).await?;
            if submission.revision != view.revision {
                return Err(CoreError::conflict("workspace changed; retry the export"));
            }
            if submission
                .versions
                .iter()
                .map(|v| v.archive.bytes)
                .sum::<u64>()
                > 64 * 1024 * 1024
            {
                return Err(CoreError::conflict(
                    "research export exceeds 64 MB; download source versions separately",
                ));
            }
            for version in &submission.versions {
                let bytes = self
                    .ports
                    .blobs
                    .get(&version.archive.id)
                    .await?
                    .ok_or_else(|| CoreError::conflict("source archive is unavailable"))?;
                let filename: String = version
                    .filename
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
                    .collect();
                files.insert(
                    format!(
                        "private/source/v{}/{}",
                        version.number,
                        if filename.is_empty() {
                            "source"
                        } else {
                            &filename
                        }
                    ),
                    bytes,
                );
            }
            if let Some(review) = view.review.take() {
                files.insert("private/review.md".into(), review.markdown().into_bytes());
                files.insert(
                    "private/review.json".into(),
                    serde_json::to_vec_pretty(&review)
                        .map_err(|e| CoreError::invalid(e.to_string()))?,
                );
            }
            for (i, target) in submission.lean_statements.iter().enumerate() {
                files.insert(
                    format!("private/formalization/Target-{}.lean", i + 1),
                    target.lean.as_bytes().to_vec(),
                );
            }
        }
        view.review = None;
        view.workspace.settings.members.clear();
        files.insert(
            "research/workspace.json".into(),
            serde_json::to_vec_pretty(&view).map_err(|e| CoreError::invalid(e.to_string()))?,
        );
        for resource in &view.workspace.resources {
            files.insert(
                format!(
                    "research/resources/{}/v{}.md",
                    resource.id, resource.revision
                ),
                format!(
                    "# {}\n\n{}\n\nSource: {}\n\nBy: {} · source version {} · claims revision {}\n",
                    resource.title,
                    resource.body,
                    resource.url.as_deref().unwrap_or("none supplied"),
                    resource.updated_by,
                    resource.version,
                    resource.claims_revision
                )
                .into_bytes(),
            );
        }
        files.insert("README.md".into(), format!("# {}\n\nMathesis submission: {}\n\nSource version: {} · claims revision: {}\n\nSHA-256: {}\n\nResearch resources are attributed, versioned materials. External references are reported sources, not independently verified citations.\n\n{}\n", view.title, id, view.version, view.claims_revision, view.source_sha256, if private { "This archive includes PRIVATE manuscript sources and review data. Keep it in a private repository." } else { "This export includes shared workspace resources only. Check all resources are suitable for your repository audience before publishing." }).into_bytes());
        files.insert(".gitignore".into(), b"private/\n".to_vec());
        if files.values().map(|b| b.len()).sum::<usize>() > 64 * 1024 * 1024 {
            return Err(CoreError::conflict(
                "research export exceeds 64 MB; download source versions separately",
            ));
        }
        let bytes = self
            .ports
            .reader
            .bundle(&files)
            .map_err(CoreError::Invalid)?;
        Ok(PaperFile {
            content_type: "application/zip",
            filename: if private {
                "mathesis-private-research.zip"
            } else {
                "mathesis-shared-research.zip"
            }
            .into(),
            bytes,
        })
    }
    pub async fn research_workspace(
        &self,
        caller: &Caller,
        id: &SubmissionId,
    ) -> CoreResult<ResearchView> {
        let s = self.load(id).await?;
        let author = s.involves(&caller.person);
        let privileged = author || Self::is_staff(caller);
        let role = s
            .research
            .settings
            .members
            .iter()
            .find(|m| m.person == caller.person)
            .map(|m| m.role);
        if !privileged && role.is_none() {
            return Err(CoreError::not_found("research workspace", id.as_str()));
        }
        let version = s.current_version();
        let review = if privileged {
            Some(self.review_report(caller, id).await?)
        } else {
            None
        };
        if review.as_ref().is_some_and(|r| {
            r.version != version.map_or(0, |v| v.number)
                || r.claims_revision != s.claims_revision
                || r.source_sha256 != version.map_or("", |v| v.archive.sha256.as_str())
        }) {
            return Err(CoreError::conflict(
                "source changed; reload the research workspace",
            ));
        }
        let mut workspace = s.research.clone();
        // Only authors manage membership and the repository binding.
        if s.submitter != caller.person {
            workspace.settings.members.clear();
        }
        Ok(ResearchView {
            submission: s.id.clone(),
            title: s.title.clone(),
            revision: s.revision,
            version: version.map_or(0, |v| v.number),
            claims_revision: s.claims_revision,
            source_sha256: version.map_or_else(String::new, |v| v.archive.sha256.clone()),
            macros: version.map_or_else(BTreeMap::new, |v| v.macros.clone()),
            statements: if s.status == SubmissionStatus::Draft {
                s.extracted.clone()
            } else {
                s.claims.clone()
            },
            statements_confirmed: s.status != SubmissionStatus::Draft,
            can_manage: s.submitter == caller.person,
            can_contribute: author
                || matches!(role, Some(ResearchRole::Contributor | ResearchRole::Editor)),
            can_edit_all: author || role == Some(ResearchRole::Editor),
            workspace,
            review,
        })
    }

    pub async fn set_research_settings(
        &self,
        caller: &Caller,
        id: &SubmissionId,
        expected_revision: u64,
        mut settings: ResearchSettings,
    ) -> CoreResult<ResearchView> {
        let mut s = self.submission(caller, id).await?;
        Self::require_submitter(caller, &s)?;
        if s.revision != expected_revision {
            return Err(CoreError::conflict(
                "workspace changed; reload before saving",
            ));
        }
        if settings.members.len() > 50 {
            return Err(CoreError::invalid("invite at most 50 workspace members"));
        }
        let mut seen = BTreeSet::new();
        for member in &settings.members {
            if !seen.insert(&member.person)
                || self.ports.people.get(&member.person).await?.is_none()
            {
                return Err(CoreError::invalid(
                    "members must be distinct existing Mathesis accounts",
                ));
            }
        }
        settings.repository = settings.repository.filter(|r| !r.trim().is_empty());
        if let Some(repository) = &settings.repository {
            let path = repository
                .strip_prefix("https://github.com/")
                .ok_or_else(|| CoreError::invalid("use an HTTPS GitHub repository URL"))?;
            let parts: Vec<_> = path.trim_end_matches('/').split('/').collect();
            if parts.len() != 2
                || parts.iter().any(|s| {
                    s.is_empty()
                        || *s == "."
                        || *s == ".."
                        || !s
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                })
            {
                return Err(CoreError::invalid(
                    "repository URL must name github.com/owner/repository",
                ));
            }
        }
        s.research.settings = settings;
        self.save(&mut s).await?;
        self.research_workspace(caller, id).await
    }

    pub async fn save_research_resource(
        &self,
        caller: &Caller,
        id: &SubmissionId,
        input: ResearchResourceInput,
    ) -> CoreResult<ResearchView> {
        let permissions = self.research_workspace(caller, id).await?;
        if !permissions.can_contribute {
            return Err(CoreError::forbidden(
                "this workspace is read-only for your account",
            ));
        }
        let mut s = self.load(id).await?;
        // Recheck grants against the aggregate that will be revision-fenced on save.
        let role = s
            .research
            .settings
            .members
            .iter()
            .find(|m| m.person == caller.person)
            .map(|m| m.role);
        let author = s.involves(&caller.person);
        if !author && !matches!(role, Some(ResearchRole::Contributor | ResearchRole::Editor)) {
            return Err(CoreError::not_found("research workspace", id.as_str()));
        }
        if input.id.is_empty()
            || input.id.len() > 80
            || !input
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        {
            return Err(CoreError::invalid(
                "resource id must use 1–80 letters, digits, dashes or underscores",
            ));
        }
        require_text("resource title", &input.title, 1000)?;
        require_text("resource body", &input.body, 20_000)?;
        if let Some(url) = &input.url {
            Source {
                kind: SourceKind::Url,
                locator: url.clone(),
                year: None,
            }
            .validate()?;
        }
        let previous = s.research.resources.iter().rev().find(|r| r.id == input.id);
        if let Some(previous) = previous {
            if !author && role != Some(ResearchRole::Editor) && previous.creator != caller.person {
                return Err(CoreError::forbidden(
                    "contributors may revise only their own resources",
                ));
            }
            if previous.revision.checked_sub(1) == Some(input.expected_revision)
                && previous.updated_by == caller.person
                && previous.kind == input.kind
                && previous.title == input.title
                && previous.body == input.body
                && previous.url == input.url
            {
                return self.research_workspace(caller, id).await;
            }
        }
        if previous.map_or(0, |p| p.revision) != input.expected_revision {
            return Err(CoreError::conflict(
                "resource changed; reload before saving",
            ));
        }
        if s.research.resources.len() >= 500 {
            return Err(CoreError::conflict(
                "workspace has reached 500 resource revisions",
            ));
        }
        let creator = previous.map_or_else(|| caller.person.clone(), |p| p.creator.clone());
        if s.research
            .resources
            .iter()
            .map(|r| r.title.len() + r.body.len() + r.url.as_ref().map_or(0, String::len))
            .sum::<usize>()
            + input.title.len()
            + input.body.len()
            + input.url.as_ref().map_or(0, String::len)
            > 2 * 1024 * 1024
        {
            return Err(CoreError::conflict(
                "workspace resource history exceeds 2 MB",
            ));
        }
        s.research.resources.push(ResearchResource {
            id: input.id,
            kind: input.kind,
            title: input.title,
            body: input.body,
            url: input.url,
            revision: input.expected_revision + 1,
            creator,
            updated_by: caller.person.clone(),
            version: s.current_version().map_or(0, |v| v.number),
            claims_revision: s.claims_revision,
            at: self.ports.clock.now(),
        });
        self.save(&mut s).await?;
        self.research_workspace(caller, id).await
    }
}
