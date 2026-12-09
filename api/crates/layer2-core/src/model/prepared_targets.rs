//! Source-bound preparation for Mathesis. No registry admission or proof receipt.
use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{CoreError, CoreResult};

pub const PREPARED_TARGETS_MAX_BYTES: usize = 32 * 1024 * 1024;
pub const PREPARED_TARGETS_MAX_ENTRIES: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreparedTargetStatus {
    Prepared,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreparedSourceKind {
    Collected,
    Record,
    Preprint,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PreparedTargetKind {
    WrittenResult,
    OpenQuestion,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreparedTargetPriority {
    StartHere,
    Next,
    Deep,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedTargetRepository {
    pub id: u64,
    pub origin: String,
    pub current: String,
    pub revision: String,
    pub tree: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedTargetSource {
    #[serde(
        default,
        deserialize_with = "deserialize_preprint_binding",
        skip_serializing_if = "Option::is_none"
    )]
    pub preprint: Option<super::PreprintSourceBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reading: Option<PreparedTargetSourceReading>,
    pub kind: PreparedSourceKind,
    pub url: String,
    pub path: String,
    pub revision: String,
    pub sha256: String,
    pub bytes: u64,
    pub locator: String,
    pub authors: Vec<String>,
    pub prior_credit: String,
}

fn deserialize_preprint_binding<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<super::PreprintSourceBinding>, D::Error> {
    // Absence uses the field default; an explicit null is not a valid binding.
    super::PreprintSourceBinding::deserialize(d).map(Some)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedTargetSourceReading {
    pub protocol: String,
    pub receipt_sha256: String,
    pub pdf_sha256: String,
    pub pdf_url: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedTargetReading {
    pub title: String,
    pub statement: String,
    pub motivation: String,
    pub credit: String,
    pub contribution: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedTargetLibrary {
    pub name: String,
    pub revision: String,
    pub roots: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedTargetEnvironment {
    pub lean_toolchain: String,
    pub mathlib_revision: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub libraries: Vec<PreparedTargetLibrary>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedTargetStatement {
    pub id: String,
    pub kind: PreparedTargetKind,
    pub sha256: String,
    pub lean: String,
    pub environment: PreparedTargetEnvironment,
    pub reading: BTreeMap<String, PreparedTargetReading>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedTargetDependency {
    pub entry_id: String,
    pub target_identity: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedTargetSelection {
    pub priority: PreparedTargetPriority,
    pub reason: BTreeMap<String, String>,
    pub dependencies: Vec<PreparedTargetDependency>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedTargetProvenance {
    pub whole_key: String,
    pub child_key: String,
    pub whole_proposal_sha256: String,
    pub whole_audit_sha256: String,
    pub proposal_sha256: String,
    pub audit_sha256: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedTargetPackage {
    pub path: String,
    pub sha256: String,
}

pub const PREPARED_TEMPLATE_SCHEMA: &str = "mathesis.formalization-target-template.v1";
pub const PREPARED_TEMPLATE_CHECKER: &str = "mathesis.target-elaboration.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreparedTemplateRole {
    MainResult,
    KeyLemma,
    OtherResult,
    OpenQuestion,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreparedTemplateStatus {
    AwaitingFormalization,
    Open,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedTemplateFields {
    pub definitions: String,
    pub domains: String,
    pub quantifiers: String,
    pub assumptions: String,
    pub conclusions: String,
    pub boundaries: String,
    pub nonvacuity: String,
    pub why_useful: String,
    pub prerequisites: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreparedTemplateCoverageState {
    New,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreparedTemplateCoverageScope {
    PaperRepositoryTargets,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreparedTemplateExternal {
    NotChecked,
    Checked,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedTemplateCoverage {
    pub state: PreparedTemplateCoverageState,
    pub checked: Vec<PreparedTemplateCoverageScope>,
    pub external: PreparedTemplateExternal,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comparison: Option<PreparedCoverageComparison>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PreparedCoverageRelation {
    Covered,
    Partial,
    NotFoundInScope,
    Undetermined,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedCoverageSource {
    pub name: String,
    pub repository: String,
    pub revision: String,
    pub source_url: String,
    pub license: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedCoverageDeclaration {
    pub name: String,
    pub url: String,
    pub source_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedCoverageComparison {
    pub relation: PreparedCoverageRelation,
    pub query_receipt_sha256: String,
    pub review_sha256: String,
    pub checked_at: DateTime<Utc>,
    pub sources: Vec<PreparedCoverageSource>,
    pub declarations: Vec<PreparedCoverageDeclaration>,
    pub limits: Vec<String>,
}
/// A statement-elaboration reading only; never a proof, admission or receipt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum PreparedTemplateLeanCheck {
    Passed {
        checker: String,
        target_sha256: String,
        closed_prop_guard: bool,
        checked_at: DateTime<Utc>,
    },
    Pending {},
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedTargetTemplate {
    pub schema: String,
    pub role: PreparedTemplateRole,
    pub status: PreparedTemplateStatus,
    pub fields: PreparedTemplateFields,
    pub coverage: PreparedTemplateCoverage,
    pub lean_check: PreparedTemplateLeanCheck,
}

impl PreparedTargetTemplate {
    fn validate(&self, kind: PreparedTargetKind, target_sha256: &str) -> CoreResult<()> {
        let open = kind == PreparedTargetKind::OpenQuestion;
        if self.schema != PREPARED_TEMPLATE_SCHEMA {
            return Err(CoreError::invalid("unsupported prepared target template"));
        }
        if (self.status == PreparedTemplateStatus::Open) != open
            || (self.role == PreparedTemplateRole::OpenQuestion) != open
        {
            return Err(CoreError::invalid(
                "prepared target template role or status contradicts target kind",
            ));
        }
        let f = &self.fields;
        if ![
            &f.definitions,
            &f.domains,
            &f.quantifiers,
            &f.assumptions,
            &f.conclusions,
            &f.boundaries,
            &f.nonvacuity,
            &f.why_useful,
            &f.prerequisites,
        ]
        .iter()
        .all(|v| text(v, 20_000))
        {
            return Err(CoreError::invalid("invalid prepared target template field"));
        }
        let checked = &self.coverage.checked;
        let unique: BTreeSet<_> = checked.iter().map(|c| *c as u8).collect();
        if checked.is_empty() || checked.len() > 8 || unique.len() != checked.len() {
            return Err(CoreError::invalid(
                "invalid prepared target template coverage",
            ));
        }
        if let Some(comparison) = &self.coverage.comparison {
            let valid_url = |value: &str| {
                url::Url::parse(value).is_ok_and(|u| {
                    u.scheme() == "https"
                        && u.host_str().is_some()
                        && u.username().is_empty()
                        && u.password().is_none()
                })
            };
            if self.coverage.external != PreparedTemplateExternal::Checked
                || !hex(&comparison.query_receipt_sha256, 64)
                || !hex(&comparison.review_sha256, 64)
                || comparison.sources.is_empty()
                || comparison.sources.len() > 4
                || comparison.declarations.len() > 100
                || comparison.limits.is_empty()
                || comparison.limits.len() > 20
                || !comparison.limits.iter().all(|l| text(l, 2000))
                || !comparison.sources.iter().all(|s| {
                    text(&s.name, 80)
                        && repository(&s.repository)
                        && hex(&s.revision, 40)
                        && valid_url(&s.source_url)
                        && text(&s.license, 500)
                })
                || !comparison.declarations.iter().all(|d| {
                    text(&d.name, 1000)
                        && valid_url(&d.url)
                        && hex(&d.source_sha256, 64)
                        && comparison.sources.iter().any(|s| {
                            d.url.starts_with(&format!(
                                "https://github.com/{}/blob/{}/",
                                s.repository, s.revision
                            ))
                        })
                })
                || (matches!(
                    comparison.relation,
                    PreparedCoverageRelation::Covered | PreparedCoverageRelation::Partial
                ) && comparison.declarations.is_empty())
            {
                return Err(CoreError::invalid(
                    "invalid source-bound coverage comparison",
                ));
            }
        }
        if let PreparedTemplateLeanCheck::Passed {
            checker,
            target_sha256: sha,
            closed_prop_guard,
            ..
        } = &self.lean_check
            && (checker != PREPARED_TEMPLATE_CHECKER || sha != target_sha256 || !closed_prop_guard)
        {
            return Err(CoreError::invalid(
                "prepared target template Lean check does not match its target",
            ));
        }
        Ok(())
    }
}

/// A public-safe whitelist. Raw audits, review letters and provider logs have no field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedPaperTarget {
    pub identity: String,
    pub status: PreparedTargetStatus,
    pub work: String,
    pub version: u32,
    pub archive_sha256: String,
    pub repository: PreparedTargetRepository,
    pub source: PreparedTargetSource,
    pub target: PreparedTargetStatement,
    pub selection: PreparedTargetSelection,
    pub provenance: PreparedTargetProvenance,
    pub package: PreparedTargetPackage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<PreparedTargetTemplate>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreparedTargetsSnapshot {
    pub revision: u64,
    pub observed_at: Option<DateTime<Utc>>,
    pub targets: Vec<PreparedPaperTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedTargetsIndex {
    pub schema: String,
    pub generated_at: DateTime<Utc>,
    pub targets: Vec<PreparedPaperTarget>,
}

fn hex(value: &str, size: usize) -> bool {
    value.len() == size
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn token(value: &str, size: usize) -> bool {
    !matches!(value, "" | "." | "..")
        && value.len() <= size
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}
fn repository(value: &str) -> bool {
    value
        .split_once('/')
        .is_some_and(|(a, b)| token(a, 100) && token(b, 100))
}
fn text(value: &str, size: usize) -> bool {
    !value.trim().is_empty()
        && value.len() <= size
        && !value
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t')
}
fn path(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 2048
        && !value.starts_with('/')
        && !value.contains(['\\', '\0', '\r', '\n', '?', '#'])
        && value.split('/').all(|p| !matches!(p, "" | "." | ".."))
}
fn target_identity(value: &str) -> bool {
    value
        .rsplit_once('/')
        .is_some_and(|(repo, id)| repository(repo) && token(id, 200))
}

impl PreparedPaperTarget {
    pub fn validate(&self) -> CoreResult<()> {
        let r = &self.repository;
        let s = &self.source;
        let t = &self.target;
        let p = &self.provenance;
        if s.kind == PreparedSourceKind::Preprint {
            let b = s
                .preprint
                .as_ref()
                .ok_or_else(|| CoreError::invalid("preprint binding is required"))?;
            b.validate()?;
            let p = &b.preparation;
            let prefix = format!("preprints/v{}/manuscript/", p.release.version);
            let relative = s
                .path
                .strip_prefix(&prefix)
                .ok_or_else(|| CoreError::invalid("preprint member/version differs"))?;
            let descriptor = if relative == "source.md" {
                Some(&p.manuscript)
            } else {
                p.media
                    .iter()
                    .find(|m| relative == format!("media/{}-{}", m.resource, m.version))
                    .map(|m| &m.file)
            }
            .ok_or_else(|| CoreError::invalid("unselected preprint member"))?;
            if s.reading.is_some()
                || self.work != p.release.id
                || u64::from(self.version) != p.release.version
                || self.archive_sha256 != p.source.sha256
                || serde_json::to_value(&s.authors).expect("authors") != b.release["authors"]
                || s.sha256 != descriptor.sha256
                || s.bytes != descriptor.bytes
                || r.origin != format!("mathesis-papers/paper-{}", p.release.paper)
                || !r.current.starts_with("mathesis-papers/")
            {
                return Err(CoreError::invalid(
                    "prepared preprint source/release/resource/author binding differs",
                ));
            }
        } else if s.preprint.is_some() {
            return Err(CoreError::invalid(
                "preprint binding on another source kind",
            ));
        }
        let valid = r.id > 0
            && r.id <= i64::MAX as u64
            && repository(&r.origin)
            && repository(&r.current)
            && hex(&r.revision, 40)
            && hex(&r.tree, 40)
            && self.identity == format!("{}/{}", r.origin, t.id)
            && token(&t.id, 200)
            && token(&self.work, 200)
            && self.version > 0
            && (s.kind != PreparedSourceKind::Record || self.work.starts_with("WP-"))
            && hex(&self.archive_sha256, 64)
            && hex(&s.revision, 40)
            && s.revision == r.revision
            && hex(&s.sha256, 64)
            && path(&s.path)
            && s.bytes > 0
            && s.bytes <= 4 * 1024 * 1024
            && s.reading.as_ref().is_none_or(|reading| {
                reading.protocol == super::PDF_READING_PROTOCOL
                    && hex(&reading.receipt_sha256, 64)
                    && hex(&reading.pdf_sha256, 64)
                    && text(&reading.pdf_url, 2000)
                    && s.path
                        == super::source_reading_path(
                            self.version,
                            &reading.receipt_sha256,
                            super::PDF_READING_TEXT_PATH,
                        )
            })
            && text(&s.locator, 4000)
            && text(&s.prior_credit, 20_000)
            && !s.authors.is_empty()
            && s.authors.len() <= 200
            && s.authors.iter().all(|a| text(a, 500))
            && hex(&t.sha256, 64)
            && text(&t.lean, 256 * 1024)
            && format!("{:x}", Sha256::digest(t.lean.as_bytes())) == t.sha256
            && t.reading.len() == 2
            && ["en", "zh"]
                .iter()
                .all(|lang| t.reading.contains_key(*lang))
            && t.reading.values().all(|v| {
                text(&v.title, 2000)
                    && text(&v.statement, 60_000)
                    && text(&v.motivation, 20_000)
                    && text(&v.credit, 20_000)
                    && text(&v.contribution, 20_000)
            })
            && self.selection.reason.len() == 2
            && ["en", "zh"].iter().all(|lang| {
                self.selection
                    .reason
                    .get(*lang)
                    .is_some_and(|v| text(v, 20_000))
            })
            && self.selection.dependencies.len() <= 1000
            && [
                &p.whole_key,
                &p.child_key,
                &p.whole_proposal_sha256,
                &p.whole_audit_sha256,
                &p.proposal_sha256,
                &p.audit_sha256,
                &self.package.sha256,
            ]
            .iter()
            .all(|v| hex(v, 64))
            && self.package.path
                == format!(
                    "prepared-paper-targets/{:x}.json",
                    Sha256::digest(self.identity.as_bytes())
                );
        if !valid {
            return Err(CoreError::invalid(
                "invalid prepared paper target bindings or bounds",
            ));
        }
        let url = url::Url::parse(&s.url)
            .map_err(|_| CoreError::invalid("invalid prepared source URL"))?;
        let source_tail = format!("/blob/{}/", s.revision);
        let expected_path = s
            .path
            .split('/')
            .map(|part| {
                url::form_urlencoded::byte_serialize(part.as_bytes())
                    .collect::<String>()
                    .replace('+', "%20")
            })
            .collect::<Vec<_>>()
            .join("/");
        if s.kind == PreparedSourceKind::Preprint
            && s.url
                != format!(
                    "https://github.com/{}{source_tail}{expected_path}",
                    r.current
                )
        {
            return Err(CoreError::invalid(
                "preprint source URL differs from current repository pin",
            ));
        }
        if ![&r.origin, &r.current]
            .iter()
            .any(|repo| s.url == format!("https://github.com/{repo}{source_tail}{expected_path}"))
            || url.as_str() != s.url
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(CoreError::invalid(
                "prepared source URL differs from exact source pin",
            ));
        }
        let e = &t.environment;
        let lean = e
            .lean_toolchain
            .strip_prefix("leanprover/lean4:v")
            .unwrap_or_default();
        if !token(lean, 80)
            || !hex(&e.mathlib_revision, 40)
            || e.libraries.len() > 8
            || e.libraries.iter().any(|l| {
                !token(&l.name, 64)
                    || !hex(&l.revision, 40)
                    || l.roots.is_empty()
                    || l.roots.len() > 16
                    || l.roots.iter().any(|v| !token(v, 200))
                    || l.url.as_ref().is_some_and(|u| {
                        url::Url::parse(u).map_or(true, |v| {
                            v.scheme() != "https"
                                || !v.username().is_empty()
                                || v.password().is_some()
                                || v.query().is_some()
                                || v.fragment().is_some()
                        })
                    })
            })
        {
            return Err(CoreError::invalid("invalid prepared Lean environment"));
        }
        let mut dependencies = BTreeSet::new();
        if self.selection.dependencies.iter().any(|d| {
            !token(&d.entry_id, 200)
                || !dependencies.insert(&d.entry_id)
                || d.target_identity
                    .as_ref()
                    .is_some_and(|id| !target_identity(id) || id == &self.identity)
        }) {
            return Err(CoreError::invalid("invalid prepared target dependency"));
        }
        if let Some(template) = &self.template {
            template.validate(t.kind, &t.sha256)?;
        }
        Ok(())
    }
}

pub fn parse_prepared_targets_index(bytes: &[u8]) -> CoreResult<PreparedTargetsIndex> {
    if bytes.len() > PREPARED_TARGETS_MAX_BYTES {
        return Err(CoreError::invalid(
            "prepared target index exceeds its size bound",
        ));
    }
    let feed: PreparedTargetsIndex = serde_json::from_slice(bytes)
        .map_err(|_| CoreError::invalid("invalid prepared target index JSON"))?;
    if feed.schema != "mathesis.prepared-paper-targets-index.v1"
        || feed.targets.len() > PREPARED_TARGETS_MAX_ENTRIES
    {
        return Err(CoreError::invalid("unsupported prepared target index"));
    }
    let mut identities = BTreeMap::new();
    for target in &feed.targets {
        target.validate()?;
        if identities.insert(target.identity.clone(), target).is_some() {
            return Err(CoreError::invalid("duplicate prepared target identity"));
        }
    }
    // Iterative topological check stays bounded even for a long hostile chain.
    let mut pending: BTreeMap<&str, usize> = identities.keys().map(|s| (s.as_str(), 0)).collect();
    let mut consumers = BTreeMap::<&str, Vec<&str>>::new();
    for row in &feed.targets {
        for dependency in row
            .selection
            .dependencies
            .iter()
            .filter_map(|d| d.target_identity.as_deref())
        {
            if identities.contains_key(dependency) {
                *pending
                    .get_mut(row.identity.as_str())
                    .expect("known identity") += 1;
                consumers
                    .entry(dependency)
                    .or_default()
                    .push(row.identity.as_str());
            }
        }
    }
    let mut ready: Vec<_> = pending
        .iter()
        .filter(|(_, n)| **n == 0)
        .map(|(id, _)| *id)
        .collect();
    let mut visited = 0;
    while let Some(id) = ready.pop() {
        visited += 1;
        for child in consumers.get(id).into_iter().flatten() {
            let n = pending.get_mut(child).expect("known dependent");
            *n -= 1;
            if *n == 0 {
                ready.push(child);
            }
        }
    }
    if visited != identities.len() {
        return Err(CoreError::invalid("cyclic prepared target dependencies"));
    }
    Ok(feed)
}
