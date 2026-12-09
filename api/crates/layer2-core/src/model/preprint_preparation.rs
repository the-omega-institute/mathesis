//! Exact source-first wire contract. Pure validation; ZIP/transport stay behind ports.
use super::*;
use crate::{CoreError, CoreResult, ids::PersonId};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const PREPRINT_PREPARATION_SCHEMA: &str = "mathesis.preprint-preparation-input.v1";
pub const PREPRINT_PREPARATION_STATE: &str = "mathesis.preprint-preparation-state.v1";
pub const PREPRINT_PREPARATION_MARKER: &str = "preprint-source-preparation-2026-12-09";
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreprintContextAnchor {
    pub start: usize,
    pub end: usize,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreprintPreparationSelection {
    pub marker: String,
    pub time: String,
    pub release_sha256: String,
    pub package_sha256: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreprintPreparationInput {
    pub schema: String,
    pub kind: String,
    pub release: PreprintReleasePin,
    pub source: PreprintArchiveFile,
    pub manuscript: PreprintArchiveFile,
    pub media: Vec<PreprintArchiveMedia>,
    pub context: BTreeMap<String, PreprintContextAnchor>,
    pub selection: PreprintPreparationSelection,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreprintPreparationState {
    pub schema: String,
    pub input: PreprintPreparationInput,
    pub eligible: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreprintSourceBinding {
    pub release: Value,
    pub preparation: PreprintPreparationInput,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreprintPreparationRecord {
    pub id: String,
    pub revision: u64,
    pub state: PreprintPreparationState,
    pub source: BlobRef,
    pub request_digest: String,
    pub authorized_by: PersonId,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectPreprintPreparation {
    pub request_key: String,
    pub release_sha256: String,
    pub marker: String,
    pub context: BTreeMap<String, PreprintContextAnchor>,
    pub self_contained: bool,
    pub rights_confirmed: bool,
    pub license: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetPreprintPreparationEligibility {
    pub eligible: bool,
    pub package_sha256: String,
}
fn require(ok: bool, message: &str) -> CoreResult<()> {
    if ok {
        Ok(())
    } else {
        Err(CoreError::invalid(message))
    }
}
pub fn preprint_public_release(r: &PreprintRelease) -> Value {
    let mut v = r.manifest();
    v.as_object_mut().expect("manifest").remove("schema");
    v["id"] = json!(r.id);
    v["digest"] = json!(r.digest);
    v
}
impl PreprintSourceBinding {
    pub fn validate(&self) -> CoreResult<()> {
        let mut r = self.release.clone();
        let object = r
            .as_object()
            .ok_or_else(|| CoreError::invalid("missing preprint release"))?;
        let fields = [
            "id",
            "digest",
            "paper",
            "version",
            "title",
            "authors",
            "abstract_text",
            "statement",
            "resources",
            "license",
            "published_at",
            "source_revision",
            "rights_confirmed_at",
        ];
        require(
            object.len() == fields.len() && fields.iter().all(|k| object.contains_key(*k)),
            "unexpected preprint release fields",
        )?;
        r["request_key"] = json!("");
        r["request_digest"] = json!("");
        let r: PreprintRelease = serde_json::from_value(r)
            .map_err(|_| CoreError::invalid("invalid preprint release"))?;
        self.preparation.validate(&r)
    }
}
impl PreprintPreparationInput {
    pub fn package(&self) -> Value {
        json!({"schema":self.schema,"kind":self.kind,"release":self.release,"source":self.source,
            "manuscript":self.manuscript,"media":self.media,"context":self.context})
    }
    pub fn package_digest(&self) -> String {
        canonical_research_digest(&self.package())
    }
    pub fn validate(&self, r: &PreprintRelease) -> CoreResult<()> {
        let p = &self.release;
        let uuid = |v: &str| uuid::Uuid::parse_str(v).is_ok_and(|u| u.to_string() == v);
        require(
            self.schema == PREPRINT_PREPARATION_SCHEMA
                && self.kind == "manuscript"
                && uuid(&p.id)
                && uuid(&p.paper)
                && p.id == r.id
                && p.paper == r.paper
                && p.version == r.version
                && p.version > 0
                && p.sha256 == r.digest
                && r.content_digest() == r.digest
                && r.source_revision > 0
                && ["CC-BY-4.0", "CC0-1.0"].contains(&r.license.as_str())
                && self.selection.marker == PREPRINT_PREPARATION_MARKER
                && self.selection.release_sha256 == r.digest
                && self.selection.package_sha256 == self.package_digest(),
            "ineligible or changed preprint manuscript selection",
        )?;
        let selected = chrono::DateTime::parse_from_rfc3339(&self.selection.time)
            .map_err(|_| CoreError::invalid("missing selection time"))?;
        require(
            r.rights_confirmed_at <= r.published_at && selected >= r.published_at,
            "preprint selection time differs",
        )?;
        require(
            !r.authors.is_empty()
                && r.authors.len() <= 128
                && r.authors
                    .iter()
                    .all(|a| !a.trim().is_empty() && a.len() <= 500)
                && [&r.title, &r.abstract_text, &r.statement]
                    .iter()
                    .all(|s| !s.trim().is_empty()),
            "preprint manuscript context missing",
        )?;
        let file = |f: &PreprintArchiveFile, url: String| {
            require(
                f.url == url
                    && f.license == r.license
                    && f.bytes > 0
                    && f.bytes <= 32 * 1024 * 1024
                    && f.sha256.len() == 64
                    && f.sha256
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                "preprint preparation file binding differs",
            )
        };
        file(
            &self.source,
            format!("/api/v1/preprints/{}/preparation/source", r.id),
        )?;
        file(
            &self.manuscript,
            format!("/api/v1/preprints/{}/source.md", r.id),
        )?;
        let mut seen = BTreeSet::new();
        require(
            r.resources.len() <= 500
                && r.resources.iter().all(|a| {
                    uuid(&a.id)
                        && a.version > 0
                        && seen.insert((&a.id, a.version))
                        && matches!(a.rights, ResourceRights::Owned | ResourceRights::Permitted)
                }),
            "unauthorized or duplicate preprint resource",
        )?;
        require(
            self.media.len() == r.resources.iter().filter(|a| a.media.is_some()).count(),
            "selected media omitted or added",
        )?;
        let mut seen = BTreeSet::new();
        for m in &self.media {
            file(
                &m.file,
                format!(
                    "/api/v1/preprints/{}/resources/{}/{}/file",
                    r.id, m.resource, m.version
                ),
            )?;
            require(
                seen.insert((&m.resource, m.version))
                    && r.resources.iter().any(|a| {
                        a.id == m.resource
                            && a.version == m.version
                            && a.media.as_ref().is_some_and(|a| {
                                a.blob.sha256 == m.file.sha256 && a.blob.bytes == m.file.bytes
                            })
                    }),
                "preprint media/version differs",
            )?;
        }
        require(
            self.context.keys().map(String::as_str).eq([
                "argument",
                "boundary_cases",
                "main_result",
                "question",
                "references",
            ]),
            "all five original manuscript context ranges are required",
        )
    }
    pub fn validate_members(
        &self,
        archive: &[u8],
        members: &BTreeMap<String, Vec<u8>>,
    ) -> CoreResult<()> {
        require(
            archive.starts_with(b"PK")
                && archive.len() as u64 == self.source.bytes
                && archive_sha256(archive) == self.source.sha256,
            "preprint source ZIP changed",
        )?;
        let mut expected = BTreeMap::from([("source.md".to_owned(), &self.manuscript)]);
        for m in &self.media {
            expected.insert(format!("media/{}-{}", m.resource, m.version), &m.file);
        }
        require(
            members.len() == expected.len()
                && expected.iter().all(|(p, f)| {
                    members
                        .get(p)
                        .is_some_and(|b| b.len() as u64 == f.bytes && archive_sha256(b) == f.sha256)
                }),
            "ZIP adds, omits or changes selected bytes",
        )?;
        let text = std::str::from_utf8(&members["source.md"])
            .map_err(|_| CoreError::invalid("manuscript is not UTF-8"))?;
        require(
            text.len() >= 256 && text.lines().filter(|l| !l.trim().is_empty()).count() >= 8,
            "one-line notes lack complete manuscript context",
        )?;
        let mut ranges: Vec<(usize, usize)> = vec![];
        for a in self.context.values() {
            require(
                a.end > a.start
                    && a.end - a.start >= 16
                    && text
                        .get(a.start..a.end)
                        .is_some_and(|t| !t.trim().is_empty())
                    && ranges.iter().all(|(s, e)| a.end <= *s || a.start >= *e),
                "invalid, overlapping or empty manuscript context",
            )?;
            ranges.push((a.start, a.end));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pinned_native_input_is_strict_and_preserves_exact_package_digest() {
        let fixture: Value = serde_json::from_slice(include_bytes!(
            "../../../../fixtures/preprint-preparation-input.json"
        ))
        .unwrap();
        let binding = PreprintSourceBinding {
            release: fixture["release"].clone(),
            preparation: serde_json::from_value(fixture["input"].clone()).unwrap(),
        };
        binding.validate().unwrap();
        assert_eq!(
            binding.preparation.package_digest(),
            "192ee60e008990e394ce7ef492fe4dd619cd53ca159b6224273c6003438419a2"
        );
        let state: PreprintPreparationState =
            serde_json::from_value(fixture["state"].clone()).unwrap();
        assert_eq!(serde_json::to_value(&state).unwrap(), fixture["state"]);
        for field in ["private", "eligible", "consent"] {
            let mut input = fixture["input"].clone();
            input[field] = json!(true);
            assert!(serde_json::from_value::<PreprintPreparationInput>(input).is_err());
        }
        let mut changed = binding.clone();
        changed.preparation.media[0].version += 1;
        assert!(changed.validate().is_err());
        let mut changed = binding.clone();
        changed.release["authors"] = json!(["Haobo Ma", "Wenlin Zhang"]);
        assert!(changed.validate().is_err());
    }
}
