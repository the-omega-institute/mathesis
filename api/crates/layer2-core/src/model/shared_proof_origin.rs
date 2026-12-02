//! Fixed provider identity of the shared contribution intake after its transfer.
use serde_json::Value;

pub const PROOF_ORIGIN_REPOSITORY: &str = "mathesis-papers/contribute";
pub const PROOF_REPOSITORY: &str = "the-omega-institute/mathesis-contribute";
pub const PROOF_REPOSITORY_ID: u64 = 1475848738;

pub fn shared_proof_name(name: &str) -> bool {
    [PROOF_ORIGIN_REPOSITORY, PROOF_REPOSITORY].contains(&name)
}

pub fn shared_proof_provider(repository: &Value) -> bool {
    repository["id"] == PROOF_REPOSITORY_ID
        && repository["full_name"]
            .as_str()
            .is_some_and(shared_proof_name)
}

/// Parse only the two names of this one intake. Callers verify provider evidence.
pub fn shared_proof_url(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://github.com/")?;
    [PROOF_ORIGIN_REPOSITORY, PROOF_REPOSITORY]
        .into_iter()
        .find_map(|name| {
            rest.strip_prefix(name)?
                .strip_prefix('/')
                .map(|path| (name, path))
        })
}
