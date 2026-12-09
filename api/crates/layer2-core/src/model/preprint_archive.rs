//! Additive archive identities. Never part of the original preprint manifest.
use super::*;
use crate::{CoreError, CoreResult, ids::PersonId};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const PREPRINT_ARCHIVE_SCHEMA: &str = "mathesis.preprint-archive-input.v1";
pub const PREPRINT_ARCHIVE_CONSENT: &str = "preprint-permanent-archive-2026-12-09";
pub const PREPRINT_ARCHIVE_MAX_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreprintReleasePin {
    pub id: String,
    pub paper: String,
    pub version: u64,
    pub sha256: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreprintArchiveFile {
    pub url: String,
    pub sha256: String,
    pub bytes: u64,
    pub license: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreprintArchiveMedia {
    pub resource: String,
    pub version: u32,
    pub file: PreprintArchiveFile,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreprintArchivePackage {
    pub schema: String,
    pub kind: String,
    pub release: PreprintReleasePin,
    pub manuscript: PreprintArchiveFile,
    pub media: Vec<PreprintArchiveMedia>,
}
impl PreprintArchivePackage {
    pub fn digest(&self) -> String {
        canonical_research_digest(&serde_json::to_value(self).expect("archive package"))
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreprintArchiveConsent {
    pub marker: String,
    pub time: DateTime<Utc>,
    pub release_sha256: String,
    pub package_sha256: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreprintArchiveInput {
    #[serde(flatten)]
    pub package: PreprintArchivePackage,
    pub consent: PreprintArchiveConsent,
    pub doi: Option<String>,
    pub concept_doi: Option<String>,
}
// Reject unknown fields at the consumer boundary; serde flatten + deny_unknown_fields
// cannot express this directly on the internally grouped package.
impl<'de> Deserialize<'de> for PreprintArchiveInput {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            schema: String,
            kind: String,
            release: PreprintReleasePin,
            manuscript: PreprintArchiveFile,
            media: Vec<PreprintArchiveMedia>,
            consent: PreprintArchiveConsent,
            #[serde(default)]
            doi: Option<String>,
            #[serde(default)]
            concept_doi: Option<String>,
        }
        let w = Wire::deserialize(deserializer)?;
        Ok(Self {
            package: PreprintArchivePackage {
                schema: w.schema,
                kind: w.kind,
                release: w.release,
                manuscript: w.manuscript,
                media: w.media,
            },
            consent: w.consent,
            doi: w.doi,
            concept_doi: w.concept_doi,
        })
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreprintArchiveSelection {
    /// Exact public resources classified by the author as a self-contained manuscript.
    pub manuscript_resources: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreprintArchivePreview {
    pub package: PreprintArchivePackage,
    pub package_sha256: String,
    pub selection: PreprintArchiveSelection,
    pub authors: Vec<String>,
    pub title: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfirmPreprintArchive {
    pub request_key: String,
    pub selection: PreprintArchiveSelection,
    pub release_sha256: String,
    pub package_sha256: String,
    pub marker: String,
    pub self_contained: bool,
    pub rights_confirmed: bool,
    pub license: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreprintArchiveAuthorization {
    pub request: ConfirmPreprintArchive,
    pub authorized_by: PersonId,
    pub descriptor: PreprintArchiveInput,
}
/// One CAS domain per paper also prevents concurrent editions opening two concepts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreprintArchives {
    pub id: String,
    pub revision: u64,
    pub entries: BTreeMap<String, PreprintArchiveAuthorization>,
    pub concept_doi: Option<String>,
}
impl PreprintArchives {
    pub fn empty(paper: &str) -> Self {
        Self {
            id: paper.into(),
            revision: 0,
            entries: BTreeMap::new(),
            concept_doi: None,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreprintArchiveIndexEntry {
    pub kind: String,
    pub id: String,
    pub paper: String,
    pub version: u64,
    pub release_sha256: String,
    pub package_sha256: String,
    pub doi: String,
    pub concept_doi: String,
}
#[derive(Debug, Clone)]
pub struct PreprintArchiveVerification {
    pub doi: String,
    pub concept_doi: String,
    pub metadata: Value,
    pub files: BTreeMap<String, BlobRef>,
}

pub fn archive_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}
/// Catalog's canonical pretty JSON, with a final newline and sorted object keys.
pub fn preprint_archive_json(value: &Value) -> Vec<u8> {
    fn sorted(v: &Value) -> Value {
        match v {
            Value::Object(m) => {
                let mut keys: Vec<_> = m.keys().collect();
                keys.sort();
                let mut out = serde_json::Map::new();
                for k in keys {
                    out.insert(k.clone(), sorted(&m[k]));
                }
                Value::Object(out)
            }
            Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
            _ => v.clone(),
        }
    }
    let mut bytes = serde_json::to_vec_pretty(&sorted(value)).expect("JSON archive");
    bytes.push(b'\n');
    bytes
}
impl PreprintArchiveInput {
    /// Reconstruct every producer-owned byte identity without trusting the index.
    pub fn verification(
        &self,
        r: &PreprintRelease,
        doi: &str,
        concept: &str,
    ) -> CoreResult<PreprintArchiveVerification> {
        zenodo_record_id(doi)?;
        zenodo_record_id(concept)?;
        if doi == concept
            || self.package.release.sha256 != r.content_digest()
            || self.consent.package_sha256 != self.package.digest()
            || self.consent.release_sha256 != r.digest
            || self.consent.marker != PREPRINT_ARCHIVE_CONSENT
        {
            return Err(CoreError::invalid("archive identity or consent differs"));
        }
        let mut files = BTreeMap::new();
        let blob = |bytes: &[u8]| BlobRef {
            id: String::new(),
            bytes: bytes.len() as u64,
            sha256: archive_sha256(bytes),
        };
        files.insert(
            "source.md".into(),
            BlobRef {
                id: String::new(),
                bytes: self.package.manuscript.bytes,
                sha256: self.package.manuscript.sha256.clone(),
            },
        );
        for m in &self.package.media {
            files.insert(
                format!("media-{}-{}", m.resource, m.version),
                BlobRef {
                    id: String::new(),
                    bytes: m.file.bytes,
                    sha256: m.file.sha256.clone(),
                },
            );
        }
        files.insert(
            "release.json".into(),
            blob(&preprint_archive_json(&r.manifest())),
        );
        let identities: BTreeMap<_, _> = files
            .iter()
            .map(|(n, b)| (n.clone(), json!({"sha256":b.sha256,"bytes":b.bytes})))
            .collect();
        let identity = json!({"work":r.paper,"version":r.version,"release":self.package.release,"package_sha256":self.consent.package_sha256,"files":identities});
        let key = format!("preprint-archive-{}", canonical_research_digest(&identity));
        let html = r
            .abstract_text
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;");
        let metadata = json!({"metadata":{"title":r.title,"upload_type":"publication","publication_type":"preprint",
            "creators":r.authors.iter().map(|a|json!({"name":a})).collect::<Vec<_>>(),"description":format!("<p>{html}</p>"),
            "publication_date":r.published_at.format("%Y-%m-%d").to_string(),"version":r.version.to_string(),"access_right":"open",
            "license":r.license.to_ascii_lowercase(),"keywords":[key,format!("mathesis-preprint-{}",r.paper)],
            "related_identifiers":[{"identifier":format!("https://mathesis-omega-research.apps.chrono-ai.fun/preprints/{}",r.id),"relation":"isSupplementTo","scheme":"url"}]}});
        let manifest = json!({"schema":"mathesis.preprint-archive.v1","identity":identity,"release_manifest":r.manifest(),"package":self.package,"consent":self.consent,"metadata_sha256":archive_sha256(&preprint_archive_json(&metadata))});
        files.insert(
            "mathesis-archive.json".into(),
            blob(&preprint_archive_json(&manifest)),
        );
        Ok(PreprintArchiveVerification {
            doi: doi.into(),
            concept_doi: concept.into(),
            metadata,
            files,
        })
    }
}
