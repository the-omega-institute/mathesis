//! Shared, I/O-free paper origin contract. Provider facts must be read by the
//! existing authenticated GitHub adapter; deserializing this packet is not authentication.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const PAPER_CONTINUITY_PATH: &str = "lean/repository-continuity.json";
pub const PAPER_CONTINUITY_SCHEMA: &str = "mathesis.paper-repository-continuity.v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaperRepositoryContinuity {
    pub schema: String,
    pub provider: String,
    pub repository_id: u64,
    pub origin_repository: String,
    pub current_repository: String,
    pub anchor_revision: String,
    pub anchor_registry_sha256: String,
    pub owner_pull_request: u64,
}

/// Original bytes and provider facts checked by the existing owner-admission
/// adapter. The catalog transports them to Core; this is no new state authority.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaperRepositoryLocation {
    pub continuity: PaperRepositoryContinuity,
    pub repository: Value,
    pub owner_pr: Value,
    pub owner_permission: Value,
    pub changed_files: Value,
    pub head_continuity: String,
    pub merged_continuity: String,
    pub anchor_registry: String,
    pub head_registry: String,
    pub checked_revision: String,
    pub comparison: Value,
}

fn hex(value: &str, len: usize) -> bool {
    value.len() == len && value.bytes().all(|b| b.is_ascii_hexdigit())
}
fn name(value: &str) -> bool {
    value.split_once('/').is_some_and(|(owner, repo)| {
        !owner.is_empty()
            && owner.len() <= 100
            && owner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !matches!(repo, "" | "." | "..")
            && repo.len() <= 100
            && repo
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    })
}
fn hash(bytes: &str) -> String {
    format!("{:x}", Sha256::digest(bytes.as_bytes()))
}

/// Read a route only after an exact admitted repository boundary. Route words
/// are also legal owner/repository names and may occur inside source paths.
/// Callers retain their URL syntax checks and validate continuity before use.
pub fn paper_repository_link_tail<'a>(
    url: &'a str,
    current_url: &str,
    continuity: Option<&PaperRepositoryContinuity>,
    route: &str,
) -> Option<&'a str> {
    let tail = |repository: &str| url.strip_prefix(repository)?.strip_prefix(route);
    tail(current_url).or_else(|| {
        let c = continuity?;
        [&c.origin_repository, &c.current_repository]
            .into_iter()
            .find_map(|name| tail(&format!("https://github.com/{name}")))
    })
}

impl PaperRepositoryContinuity {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema != PAPER_CONTINUITY_SCHEMA
            || self.provider != "github.com"
            || self.repository_id == 0
            || self.owner_pull_request == 0
            || !name(&self.origin_repository)
            || !name(&self.current_repository)
            || self.origin_repository == self.current_repository
            || self.origin_repository.split_once('/').map(|v| v.0)
                != self.current_repository.split_once('/').map(|v| v.0)
            || !hex(&self.anchor_revision, 40)
            || !hex(&self.anchor_registry_sha256, 64)
        {
            return Err("invalid same-GitHub-repository continuity contract".into());
        }
        Ok(())
    }

    /// Exact provider identity, never an alias or redirect comparison.
    pub fn validate_repository(&self, repository: &Value) -> Result<(), String> {
        self.validate()?;
        if repository["id"].as_u64() != Some(self.repository_id)
            || repository["full_name"]
                .as_str()
                .is_none_or(|name| !self.contains(name))
        {
            return Err("paper continuity differs from the current provider repository".into());
        }
        Ok(())
    }

    pub fn contains(&self, repository: &str) -> bool {
        repository == self.origin_repository || repository == self.current_repository
    }
}

impl PaperRepositoryLocation {
    /// Validate an exact owner maintenance admission. Adapter obligations:
    /// retrieve these facts directly from GitHub, read the named Git blobs,
    /// and request compare/{merge}...{checked_revision}. Never use PR input facts.
    pub fn validate(&self, current: &str, revision: &str) -> Result<(), String> {
        let c = &self.continuity;
        c.validate_repository(&self.repository)?;
        let pr = &self.owner_pr;
        let actor = &pr["merged_by"];
        let merge = pr["merge_commit_sha"].as_str().unwrap_or_default();
        let head = pr["head"]["sha"].as_str().unwrap_or_default();
        let registry: Value = serde_json::from_str(&self.anchor_registry)
            .map_err(|_| "invalid continuity anchor registry")?;
        let admitted: PaperRepositoryContinuity = serde_json::from_str(&self.head_continuity)
            .map_err(|_| "invalid admitted continuity bytes")?;
        let files = self.changed_files.as_array();
        if !c.contains(current)
            || self.repository["full_name"] != current
            || revision != self.checked_revision
            || !hex(revision, 40)
            || self.anchor_registry.len() > 32 * 1024 * 1024
            || self.head_continuity.len() > 16 * 1024
            || admitted != *c
            || self.head_continuity != self.merged_continuity
            || self.anchor_registry != self.head_registry
            || hash(&self.anchor_registry) != c.anchor_registry_sha256
            || registry["schema"] != "mathesis.paper-targets.v1"
            || registry["repository"] != c.origin_repository
            || pr["number"].as_u64() != Some(c.owner_pull_request)
            || pr["merged"] != true
            || pr["base"]["repo"]["id"].as_u64() != Some(c.repository_id)
            || pr["base"]["repo"]["full_name"] != current
            || pr["base"]["sha"] != c.anchor_revision
            || pr["base"]["ref"] != registry["branch"]
            || !registry["branch"].is_string()
            || self.repository["default_branch"] != registry["branch"]
            || !hex(merge, 40)
            || !hex(head, 40)
            || actor["type"] != "User"
            || actor["id"].as_u64().is_none_or(|id| id == 0)
            || actor["login"].as_str().is_none_or(|v| v.is_empty())
            || self.owner_permission["user"]["id"] != actor["id"]
            || self.owner_permission["user"]["login"] != actor["login"]
            || !matches!(
                self.owner_permission["permission"].as_str(),
                Some("admin" | "maintain")
            )
            || self.comparison["merge_base_commit"]["sha"] != merge
            || self.comparison["base_commit"]["sha"] != merge
            || self.comparison["url"]
                != format!("https://api.github.com/repos/{current}/compare/{merge}...{revision}")
            || !files.is_some_and(|files| {
                files.len() == 1
                    && files[0]["filename"] == PAPER_CONTINUITY_PATH
                    && files[0]["status"] == "added"
            })
        {
            return Err("paper continuity lacks exact protected owner admission or history".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FIXTURE: &str = include_str!("../../../../fixtures/paper-repository-continuity.json");

    #[test]
    fn route_words_keep_exact_repository_boundaries() {
        let cases: Value =
            serde_json::from_str(include_str!("../../../../fixtures/paper-route-links.json"))
                .unwrap();
        for pair in cases["repositories"].as_array().unwrap() {
            let mut c: PaperRepositoryContinuity =
                serde_json::from_str::<PaperRepositoryLocation>(FIXTURE)
                    .unwrap()
                    .continuity;
            c.origin_repository = pair[0].as_str().unwrap().into();
            c.current_repository = pair[1].as_str().unwrap().into();
            c.validate().unwrap();
            let current = format!("https://github.com/{}", c.current_repository);
            for route in [
                "/blob/",
                "/tree/",
                "/pull/",
                "/releases/tag/",
                "/actions/runs/",
            ] {
                for path in cases["source_paths"].as_array().unwrap() {
                    let tail = format!("{}/{path}", "b".repeat(40), path = path.as_str().unwrap());
                    let origin = format!("https://github.com/{}", c.origin_repository);
                    let legacy = format!("{origin}{route}{tail}");
                    assert_eq!(
                        paper_repository_link_tail(&legacy, &origin, None, route),
                        Some(tail.as_str())
                    );
                    for repo in [&origin, &current] {
                        let url = format!("{repo}{route}{tail}");
                        assert_eq!(
                            paper_repository_link_tail(&url, &current, Some(&c), route),
                            Some(tail.as_str())
                        );
                        assert_eq!(
                            paper_repository_link_tail(&url, &origin, Some(&c), route),
                            Some(tail.as_str())
                        );
                    }
                    assert!(paper_repository_link_tail(&legacy, &current, None, route).is_none());
                    for foreign in [
                        format!("{origin}-copy"),
                        format!("{current}-copy"),
                        format!("{current}/extra"),
                        "https://github.com/foreign/blob".into(),
                    ] {
                        let url = format!("{foreign}{route}{tail}");
                        assert!(
                            paper_repository_link_tail(&url, &current, Some(&c), route).is_none(),
                            "{url}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn exact_admission_is_repeatable_and_preserves_origin_bytes() {
        let packet: PaperRepositoryLocation = serde_json::from_str(FIXTURE).unwrap();
        let before = serde_json::to_value(&packet).unwrap();
        for _ in 0..2 {
            packet
                .validate(
                    &packet.continuity.current_repository,
                    &packet.checked_revision,
                )
                .unwrap();
        }
        assert_eq!(serde_json::to_value(&packet).unwrap(), before);
        assert!(packet.continuity.contains("fixture-owner/example"));
        assert!(!packet.continuity.contains("fixture-owner/copied-paper"));
        assert_ne!(
            packet.continuity.origin_repository,
            packet.continuity.current_repository
        );
    }

    #[test]
    fn copy_stale_provider_owner_scope_and_history_are_not_continuity() {
        let packet: Value = serde_json::from_str(FIXTURE).unwrap();
        let current = packet["continuity"]["current_repository"].as_str().unwrap();
        let revision = packet["checked_revision"].as_str().unwrap();
        for (path, changed) in [
            ("/continuity/provider", json!("gitlab.com")),
            ("/repository/id", json!(124)),
            ("/repository/full_name", json!("fixture-owner/copied-paper")),
            ("/repository/default_branch", json!("unprotected-branch")),
            ("/owner_pr/base/repo/id", json!(124)),
            ("/owner_pr/number", json!(18)),
            ("/owner_pr/base/sha", json!("e".repeat(40))),
            ("/owner_pr/merged", json!(false)),
            ("/owner_pr/merged_by/type", json!("Bot")),
            ("/owner_permission/permission", json!("write")),
            ("/owner_permission/user/id", json!(9)),
            ("/changed_files/0/status", json!("modified")),
            ("/changed_files/0/filename", json!("lean/targets.json")),
            ("/head_registry", json!("{}")),
            ("/anchor_registry", json!("{}")),
            ("/merged_continuity", json!("{}")),
            ("/checked_revision", json!("e".repeat(40))),
            ("/comparison/merge_base_commit/sha", json!("e".repeat(40))),
            ("/comparison/base_commit/sha", json!("e".repeat(40))),
            (
                "/comparison/url",
                json!("https://api.github.com/repos/foreign/copy/compare/old...stale"),
            ),
        ] {
            let mut invalid = packet.clone();
            *invalid.pointer_mut(path).unwrap() = changed;
            let invalid: PaperRepositoryLocation = serde_json::from_value(invalid).unwrap();
            assert!(invalid.validate(current, revision).is_err(), "{path}");
        }
        let mut extra_file: PaperRepositoryLocation =
            serde_json::from_value(packet.clone()).unwrap();
        extra_file
            .changed_files
            .as_array_mut()
            .unwrap()
            .push(json!({"filename":"source.tex","status":"modified"}));
        assert!(extra_file.validate(current, revision).is_err());
        let mut transfer: PaperRepositoryLocation = serde_json::from_value(packet).unwrap();
        transfer.continuity.current_repository = "another-owner/example".into();
        assert!(transfer.continuity.validate().is_err());
    }
}
