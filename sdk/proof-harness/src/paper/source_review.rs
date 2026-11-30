//! Original source-preparation artifacts. Authentication belongs to the
//! existing protected owner maintenance PR, checked by the catalog adapter.
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub proposal_sha256: String,
    pub audit_sha256: String,
    pub owner_pull_request: u64,
}

pub fn paths(id: &str) -> (String, String) {
    (
        format!("lean/preparation/{id}/proposal.json"),
        format!("lean/preparation/{id}/audit.json"),
    )
}

pub fn scope(review: &Review) -> Result<Value> {
    let mut value = serde_json::to_value(review).map_err(|e| e.to_string())?;
    value.as_object_mut().unwrap().remove("evidence");
    Ok(value)
}

pub(crate) fn check(
    tree: &Tree<'_>,
    registry: &Registry,
    id: &str,
    target: &Target,
    lean: &str,
) -> Result<()> {
    let review = target
        .review
        .as_ref()
        .ok_or("missing independent source review")?;
    let evidence = review.evidence.as_ref().ok_or(
        "preserve original preparation/audit artifacts and bind their protected owner maintenance PR",
    )?;
    let (proposal_path, audit_path) = paths(id);
    let proposal_bytes = tree.source(&proposal_path, 512 * 1024)?;
    let audit_bytes = tree.source(&audit_path, 512 * 1024)?;
    if evidence.owner_pull_request == 0
        || digest(&proposal_bytes) != evidence.proposal_sha256
        || digest(&audit_bytes) != evidence.audit_sha256
    {
        return Err("source review artifact identity differs".into());
    }
    let proposal: Value = json(&proposal_bytes)?;
    let audit: Value = json(&audit_bytes)?;
    if proposal["schema"] != "mathesis.paper-target-proposal.v1"
        || proposal["repository"] != registry.repository
        || proposal["target_id"] != id
        || proposal["source"] != serde_json::to_value(&target.source).map_err(|e| e.to_string())?
        || proposal["kind"] != serde_json::to_value(&target.kind).map_err(|e| e.to_string())?
        || proposal["target"]["lean"] != lean
        || proposal["target"]["target_digest"] != target.target_digest
        || proposal["environment"]
            != serde_json::to_value(&registry.environment).map_err(|e| e.to_string())?
        || proposal["review_scope"] != scope(review)?
        || proposal["producer_operation"] != review.preparer
        || audit["reviewer_operation"] != review.reviewer
        || audit["disposition"] != "supported"
    {
        return Err(
            "source review does not cover the exact manuscript, target, profile and review scope"
                .into(),
        );
    }
    let original = crate::git(
        tree.repo,
        &[
            "cat-file",
            "blob",
            &format!("{}:{}", target.source.revision, target.source.path),
        ],
        SOURCE_CAP,
    )?;
    let original = String::from_utf8(original).map_err(|_| "UTF-8 paper source is required")?;
    let names = crate::preparation::source_names(&proposal)?;
    if names.len() != 1 {
        return Err("paper source review must cover the exact original manuscript member".into());
    }
    crate::preparation::validate(
        &proposal,
        &audit,
        &BTreeMap::from([(names[0].clone(), original)]),
    )?;
    Ok(())
}
