//! Trusted collection intake is distinct from independent venue acceptance.
use super::{
    Author, BlobRef, PaperSearch, PlainLanguageText, Source, SubmissionKind, require_text,
    validate_msc,
};
use crate::{CoreError, CoreResult, ids::PersonId};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollectedProblem {
    pub name: String,
    pub source: Source,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollectedLean {
    pub url: String,
    pub revision: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollectedMetadata {
    /// Historical collected works are notes, independently of the submission default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<SubmissionKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issues_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changelog: Option<String>,
    pub title: String,
    #[serde(rename = "abstract")]
    pub abstract_text: String,
    pub authors: Vec<Author>,
    pub license: String,
    /// Optional published archive identifier, independently checked before collection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive_doi: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plain_language: Option<PlainLanguageText>,
    #[serde(default)]
    pub msc: Vec<String>,
    #[serde(default)]
    pub problems: Vec<CollectedProblem>,
    #[serde(default)]
    pub lean: Option<CollectedLean>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollectionReview {
    pub verdict: String,
    pub pdf_sha256: String,
    pub source_sha256: String,
    /// Exact producer review evidence; never projected into a reader response.
    pub record: serde_json::Value,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreReviewedDelivery {
    pub schema: String,
    pub producer: String,
    pub work_id: String,
    pub version: u32,
    pub previous_version: Option<u32>,
    pub authorize_publication: bool,
    pub paper: CollectedMetadata,
    pub review: CollectionReview,
}
impl CollectedMetadata {
    pub fn effective_kind(&self) -> SubmissionKind {
        self.kind.unwrap_or(SubmissionKind::Note)
    }
}

/// Accept only literal public GitHub repository/issue paths. No URL normalization
/// may hide credentials, encoded separators, dot segments or a different host.
fn github_repository(url: &str, issues: bool) -> CoreResult<&str> {
    let path = url.strip_prefix("https://github.com/").unwrap_or_default();
    let parts: Vec<_> = path.split('/').collect();
    let slug = |s: &str, max: usize| {
        !s.is_empty()
            && s.len() <= max
            && s != "."
            && s != ".."
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    if parts.len() != if issues { 3 } else { 2 }
        || !slug(parts[0], 39)
        || !parts[0]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || parts[0].starts_with('-')
        || parts[0].ends_with('-')
        || parts[0].contains("--")
        || !slug(parts[1], 100)
        || (issues && parts[2] != "issues")
    {
        return Err(CoreError::invalid(
            "require a public HTTPS GitHub repository or /issues URL",
        ));
    }
    Ok(if issues {
        url.strip_suffix("/issues").unwrap()
    } else {
        url
    })
}

impl PreReviewedDelivery {
    pub(crate) fn outreach_archive_request(&self) -> CoreResult<bool> {
        if self.producer != "trureturing-outreach" {
            return Ok(false);
        }
        let Some(consent) = self.review.record.get("zenodo_consent") else {
            return Ok(false);
        };
        if self.paper.archive_doi.is_some()
            || consent
                .as_str()
                .is_none_or(|s| s.trim().is_empty() || s.chars().any(char::is_control))
        {
            return Err(CoreError::invalid(
                "supply either an existing DOI or a nonempty private archive authorization",
            ));
        }
        Ok(true)
    }

    pub fn validate(&self) -> CoreResult<()> {
        if self.schema != "mathesis.pre-reviewed-delivery.v1" || !self.authorize_publication {
            return Err(CoreError::invalid(
                "require pre-reviewed delivery schema and explicit publication authorization",
            ));
        }
        for value in [&self.producer, &self.work_id] {
            if value.is_empty()
                || value.len() > 160
                || !value
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            {
                return Err(CoreError::invalid(
                    "producer and work_id require lowercase ASCII slugs",
                ));
            }
        }
        // Ordinary venue records use WP- identifiers, so collection slugs cannot shadow them.
        if self.version == 0
            || self
                .previous_version
                .is_some_and(|v| v == 0 || v >= self.version)
        {
            return Err(CoreError::invalid(
                "version must advance its exact predecessor",
            ));
        }
        require_text("title", &self.paper.title, 1000)?;
        require_text("abstract", &self.paper.abstract_text, 20_000)?;
        super::paper::validate_authors(&self.paper.authors)?;
        if self.paper.authors.is_empty() || self.paper.authors.iter().any(|a| a.person.is_some()) {
            return Err(CoreError::invalid(
                "supply ordered authors without asserting Mathesis account ownership",
            ));
        }
        if self.paper.effective_kind() == SubmissionKind::Conjecture {
            return Err(CoreError::invalid(
                "collection accepts paper, note or methodology; conjectures use their own intake",
            ));
        }
        if let Some(url) = &self.paper.repository_url {
            github_repository(url, false)?;
        }
        if let Some(url) = &self.paper.issues_url {
            let repository = github_repository(url, true)?;
            if self
                .paper
                .repository_url
                .as_ref()
                .is_some_and(|r| r != repository)
            {
                return Err(CoreError::invalid(
                    "issues_url must belong to repository_url",
                ));
            }
        }
        if let Some(label) = &self.paper.version_label {
            require_text("version label", label, 64)?;
            if label.chars().count() > 64 {
                return Err(CoreError::invalid("version label exceeds 64 characters"));
            }
            if label.chars().any(char::is_control) {
                return Err(CoreError::invalid(
                    "version label contains control characters",
                ));
            }
        }
        if let Some(changelog) = &self.paper.changelog {
            require_text("changelog", changelog, 10_000)?;
            if changelog.chars().count() > 10_000 {
                return Err(CoreError::invalid("changelog exceeds 10000 characters"));
            }
        }
        validate_msc(&self.paper.msc)?;
        if self.paper.license != "CC-BY-4.0" {
            return Err(CoreError::invalid(
                "this collection channel requires CC-BY-4.0",
            ));
        }
        if let Some(text) = &self.paper.plain_language {
            text.validate()?;
        }
        if let Some(doi) = &self.paper.archive_doi {
            zenodo_record_id(doi)?;
        }
        if self.paper.problems.len() > 100 {
            return Err(CoreError::invalid("at most 100 source questions"));
        }
        for problem in &self.paper.problems {
            require_text("source question", &problem.name, 2000)?;
            problem.source.validate()?;
        }
        if let Some(lean) = &self.paper.lean {
            let commit = &lean.revision;
            let prefix = "https://github.com/";
            if commit.len() != 40
                || !commit.bytes().all(|c| c.is_ascii_hexdigit())
                || !lean.url.starts_with(prefix)
                || !lean.url.contains(&format!("/blob/{commit}/"))
                || !lean.url.split('#').next().unwrap_or("").ends_with(".lean")
            {
                return Err(CoreError::invalid(
                    "Lean evidence requires a public GitHub .lean file pinned to a full commit",
                ));
            }
            super::manuscript::public_link(&lean.url)?;
        }
        let r = &self.review;
        if !matches!(r.verdict.as_str(), "PASS" | "INTERNAL_EDITORIAL")
            || r.record.as_object().is_none_or(|v| v.is_empty())
            || [&r.pdf_sha256, &r.source_sha256].iter().any(|s| {
                s.len() != 64
                    || !s
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            })
        {
            return Err(CoreError::invalid(
                "require PASS or INTERNAL_EDITORIAL, exact lowercase SHA-256 file bindings and a nonempty review record",
            ));
        }
        if serde_json::to_vec(self)
            .map_err(|_| CoreError::invalid("invalid metadata"))?
            .len()
            > 128 * 1024
        {
            return Err(CoreError::invalid("collection metadata exceeds 128 KiB"));
        }
        Ok(())
    }
}
/// Immutable versions; the unique work/predecessor pair prevents concurrent forks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectedVersion {
    /// Set only at admission. Historical free-form review records grant no authority.
    #[serde(default)]
    pub outreach_archive_authorized: bool,
    pub id: String,
    pub owner: PersonId,
    pub delivery: PreReviewedDelivery,
    pub request_digest: String,
    pub pdf: BlobRef,
    pub source: BlobRef,
    pub published_on: DateTime<Utc>,
    /// Publication metadata may arrive after collection without replacing reviewed inputs.
    #[serde(default)]
    pub archive: Option<CollectedArchive>,
    /// Independently generated reading guide; never changes the reviewed delivery.
    #[serde(default)]
    pub explanation: CollectedExplanation,
    /// Deterministic source observations, independent of delivery and review.
    #[serde(default)]
    pub source_index: Option<CollectedSourceIndex>,
}

/// A published exact-version DOI; the concept DOI is kept separately.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveCitation {
    pub doi: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concept_doi: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectedArchive {
    pub citation: ArchiveCitation,
    pub pdf_sha256: String,
    pub source_sha256: String,
    pub checked_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollectedArchiveInput {
    pub doi: String,
    pub pdf_sha256: String,
    pub source_sha256: String,
}

/// This channel consumes production Zenodo publications, never draft reservations.
pub fn zenodo_record_id(doi: &str) -> CoreResult<u64> {
    let id = doi.strip_prefix("10.5281/zenodo.").unwrap_or_default();
    if id.is_empty() || id.starts_with('0') || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(CoreError::invalid(
            "supply the published version DOI as 10.5281/zenodo.<record>",
        ));
    }
    id.parse()
        .map_err(|_| CoreError::invalid("invalid Zenodo record identity"))
}

impl CollectedVersion {
    pub fn archive_citation(&self) -> Option<&ArchiveCitation> {
        self.archive
            .as_ref()
            .filter(|a| a.pdf_sha256 == self.pdf.sha256 && a.source_sha256 == self.source.sha256)
            .map(|a| &a.citation)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectedSourceIndex {
    pub revision: u64,
    pub source_sha256: String,
    pub bibliography: Option<super::Bibliography>,
    pub limitations: Vec<String>,
    #[serde(default)]
    pub results: Option<CollectedResults>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectedResults {
    pub statements: Vec<CollectedStatement>,
    pub connections: Vec<CollectedConnection>,
    pub macros: std::collections::BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectedStatement {
    /// Source-order identity within this exact source version, never a printed theorem number.
    pub id: String,
    pub kind: super::ClaimKind,
    pub name: String,
    pub title: Option<String>,
    pub statement: String,
    pub section: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectedConnection {
    pub from: String,
    pub to: String,
    pub relation: CollectedRelation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollectedRelation {
    ReferencesInManuscript,
}

impl CollectedVersion {
    pub fn graph_record(&self) -> crate::ids::RecordId {
        self.delivery.work_id.clone().into()
    }

    pub fn matches_research_paper(&self, search: &super::ResearchSearch) -> bool {
        match search {
            super::ResearchSearch::All => true,
            super::ResearchSearch::Identity(id) => {
                id == &format!("paper:{}", self.delivery.work_id)
                    || self.archive_citation().is_some_and(|a| {
                        id == &format!("doi:{}", a.doi.to_ascii_lowercase())
                            || a.concept_doi
                                .as_ref()
                                .is_some_and(|d| id == &format!("doi:{}", d.to_ascii_lowercase()))
                    })
            }
            super::ResearchSearch::Text(q) => {
                [&self.delivery.work_id, &self.delivery.paper.title]
                    .iter()
                    .any(|v| v.to_lowercase().contains(q))
                    || self
                        .delivery
                        .paper
                        .authors
                        .iter()
                        .any(|a| super::author_name_matches(&a.name, q))
            }
        }
    }

    pub fn indexed_bibliography(&self) -> Option<&super::Bibliography> {
        self.source_index
            .as_ref()
            .filter(|index| index.source_sha256 == self.source.sha256)
            .and_then(|index| index.bibliography.as_ref())
    }

    pub fn matches_research(&self, search: &super::ResearchSearch) -> bool {
        self.matches_research_paper(search)
            || self.indexed_bibliography().is_some_and(|b| {
                b.references.iter().any(|r| {
                    search.matches_reference(&self.graph_record(), self.delivery.version, r)
                })
            })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewCollectedExplanation {
    pub text: PlainLanguageText,
    pub source_sha256: String,
    pub generator: String,
}
impl NewCollectedExplanation {
    pub fn validate(&self) -> CoreResult<()> {
        self.text.validate()?;
        if self.generator.trim().is_empty()
            || self.generator.chars().count() > 120
            || self
                .generator
                .chars()
                .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        {
            return Err(CoreError::invalid(
                "generator requires 1 to 120 printable characters",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectedExplanation {
    pub revision: u64,
    pub text: Option<PlainLanguageText>,
    /// Operator-supplied provenance stays private, including on later CMA cleanup writes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prepared_at: Option<DateTime<Utc>>,
    /// Private, durable CMA conversation and cleanup state, omitted from public projections.
    pub progress: serde_json::Value,
}
impl CollectedVersion {
    pub fn matches(&self, q: &PaperSearch) -> bool {
        let p = &self.delivery.paper;
        if q.kind.is_some_and(|k| k != p.effective_kind())
            || q.exclude_kind == Some(p.effective_kind())
            || q.msc
                .as_ref()
                .is_some_and(|m| !p.msc.iter().any(|c| c.starts_with(&m.to_uppercase())))
        {
            return false;
        }
        if !q.matches_author(&p.authors) {
            return false;
        }
        let authors = p
            .authors
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        let text = format!(
            "{} {} {} {} {} {}",
            self.delivery.work_id,
            p.title,
            p.abstract_text,
            authors,
            p.problems
                .iter()
                .map(|p| format!("{} {}", p.name, p.source.locator))
                .collect::<Vec<_>>()
                .join(" "),
            self.archive_citation()
                .map(|a| format!("{} {}", a.doi, a.concept_doi.as_deref().unwrap_or_default()))
                .unwrap_or_default()
        )
        .to_lowercase();
        // A whole query may also be one author's name in its other written form.
        q.q.as_ref().is_none_or(|q| {
            q.split_whitespace()
                .all(|w| text.contains(&w.to_lowercase()))
                || p.authors
                    .iter()
                    .any(|a| super::author_name_matches(&a.name, q))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn delivery() -> PreReviewedDelivery {
        serde_json::from_value(serde_json::json!({
            "schema": "mathesis.pre-reviewed-delivery.v1",
            "producer": "outreach",
            "work_id": "gap-note",
            "version": 1,
            "previous_version": null,
            "authorize_publication": true,
            "paper": {
                "title": "A note on gaps",
                "abstract": "We prove a bound on gaps.",
                "authors": [{"name": "A. Author"}],
                "license": "CC-BY-4.0",
                "msc": ["11B"],
                "problems": [{"name": "The gap question", "source": {"kind": "arxiv", "locator": "2401.12345"}}],
                "lean": {"url": "https://github.com/example/project/blob/0123456789012345678901234567890123456789/Gap.lean", "revision": "0123456789012345678901234567890123456789"}
            },
            "review": {"verdict": "PASS", "pdf_sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "source_sha256": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", "record": {"checked": true}}
        })).unwrap()
    }

    #[test]
    fn additive_metadata_preserves_legacy_serialization_and_validates_boundaries() {
        let legacy = delivery();
        assert_eq!(legacy.paper.effective_kind(), SubmissionKind::Note);
        let json = serde_json::to_value(&legacy).unwrap();
        for key in [
            "kind",
            "repository_url",
            "issues_url",
            "version_label",
            "changelog",
        ] {
            assert!(json["paper"].get(key).is_none());
        }
        let mut value = legacy.clone();
        value.paper.kind = Some(SubmissionKind::Methodology);
        value.paper.msc.clear();
        value.review.verdict = "INTERNAL_EDITORIAL".into();
        value.paper.repository_url =
            Some("https://github.com/mathesis-papers/human-in-the-loop-automated-research".into());
        value.paper.version_label = Some("v1.0".into());
        value.paper.changelog = Some("Initial protocol and causal evaluation.".into());
        value.validate().unwrap();
        for url in [
            "http://github.com/a/b",
            "https://github.com/a/b?x",
            "https://github.com/a/b#x",
            "https://user@github.com/a/b",
            "https://github.com/a/..",
            "https://github.com/a/b/",
            "https://github.com/a/b%2fc",
            "https://github.com/á/b",
            "https://github.com/a/b/issues",
        ] {
            let mut invalid = value.clone();
            invalid.paper.repository_url = Some(url.into());
            assert!(invalid.validate().is_err(), "{url}");
        }
        value.paper.issues_url = Some("https://github.com/other/repo/issues".into());
        assert!(value.validate().is_err());
        value.paper.issues_url = None;
        for kind in [SubmissionKind::Paper, SubmissionKind::Note] {
            value.paper.kind = Some(kind);
            value.validate().unwrap();
        }
        value.paper.kind = Some(SubmissionKind::Conjecture);
        assert!(value.validate().is_err());
        value.paper.kind = Some(SubmissionKind::Methodology);
        value.paper.version_label = Some("x".repeat(65));
        assert!(value.validate().is_err());
        value.paper.version_label = None;
        value.paper.changelog = Some("x".repeat(10_001));
        assert!(value.validate().is_err());
        value.paper.changelog = None;
        value.review.pdf_sha256 = "A".repeat(64);
        assert!(value.validate().is_err());
        value.review.pdf_sha256 = "a".repeat(64);
        value.review.record = serde_json::json!({});
        assert!(value.validate().is_err());
    }

    #[test]
    fn trusted_delivery_requires_explicit_review_bindings() {
        let value = delivery();
        value.validate().unwrap();
        let mut changed = value.clone();
        changed.review.verdict = "PENDING".into();
        assert!(changed.validate().is_err());
    }

    #[test]
    fn collection_search_matches_title_author_and_source() {
        let d = delivery();
        let mut v = CollectedVersion {
            outreach_archive_authorized: false,
            archive: None,
            source_index: None,
            explanation: CollectedExplanation::default(),
            id: "id".into(),
            owner: PersonId::from("operator"),
            delivery: d,
            request_digest: "digest".into(),
            pdf: BlobRef {
                id: "pdf".into(),
                bytes: 1,
                sha256: "a".into(),
            },
            source: BlobRef {
                id: "source".into(),
                bytes: 1,
                sha256: "b".into(),
            },
            published_on: Utc::now(),
        };
        let mut q = PaperSearch {
            q: Some("gap-note 2401.12345".into()),
            ..Default::default()
        };
        q.validate().unwrap();
        assert!(v.matches(&q));
        q.kind = Some(SubmissionKind::Methodology);
        assert!(!v.matches(&q));
        v.delivery.paper.kind = Some(SubmissionKind::Methodology);
        assert!(v.matches(&q));
        q.exclude_kind = Some(SubmissionKind::Methodology);
        assert!(!v.matches(&q));
        q.exclude_kind = None;
        q.q = Some("unrelated".into());
        assert!(!v.matches(&q));
    }
}

/// Mutable proof work is stored in SolveFile, never in the immutable publication.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectedProof {
    /// Pinned when preparation starts, not changed under an admitted conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toolchain: Option<String>,
    /// Prepared libraries of the verifier, pinned together with the toolchain.
    /// Empty for work admitted without one; it then keeps its original prompts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub libraries: Vec<super::PreparedLibrary>,
    pub source_sha256: String,
    pub statement_sha256: String,
    pub requested_by: PersonId,
    pub target: Option<CollectedTarget>,
    pub proposal: Option<CollectedProofProposal>,
    pub faithfulness: Option<super::FaithfulnessCheck>,
    pub blocked: Option<String>,
    #[serde(default)]
    pub runs: std::collections::BTreeMap<String, serde_json::Value>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollectedProofProposal {
    pub lean: String,
    pub toolchain: String,
    pub reading: String,
    #[serde(default)]
    pub solution: String,
    #[serde(default)]
    pub modules: std::collections::BTreeMap<String, String>,
    /// Reused work retains its published origin; a new proof is credited separately.
    #[serde(default)]
    pub reused_from: Option<CollectedLean>,
    #[serde(default)]
    pub formalizers: Vec<String>,
    pub license: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectedTarget {
    pub lean: String,
    pub digest: String,
    pub toolchain: String,
    pub reading: String,
    pub confirmed_by: PersonId,
    pub confirmed_at: DateTime<Utc>,
}
