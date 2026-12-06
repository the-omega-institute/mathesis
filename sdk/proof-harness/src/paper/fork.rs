//! Read-only feedback for a fork commit, before a contribution PR exists.
use super::{
    Environment, Request, Result, Tree, check_environment_files, read_registry, submission_shard,
};
use mathesis_verifier::Checker;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    verification: Request,
    environment: Environment,
    environment_files: BTreeMap<String, String>,
}

pub fn input(
    repo: &Path,
    base_revision: &str,
    head_revision: &str,
    revision: &str,
) -> Result<Input> {
    let base = Tree::read(repo, base_revision)?;
    let head = Tree::read(repo, head_revision)?;
    let registry = read_registry(&base)?;
    if registry.harness_revision != revision
        || base.source(super::PROOF_WORKFLOW, 128 * 1024)?
            != super::install::gated_workflow(revision)
    {
        return Err("sync the fork with the upstream fork-precheck workflow and checker".into());
    }
    let ancestor = crate::merge_base(repo, base_revision, head_revision)?;
    let original = Tree::read(repo, &ancestor)?;
    let shard = submission_shard(
        &base,
        base_revision,
        &original,
        &head,
        ancestor == base_revision,
        registry,
        false,
    )?;
    Ok(Input {
        verification: shard.verification,
        environment: shard.environment,
        environment_files: shard.environment_files,
    })
}

pub async fn verify(input: &Input, checker: &Checker) -> Result<()> {
    check_environment_files(
        &checker.workspace,
        &input.environment,
        &input.environment_files,
    )?;
    let (receipt, comparison) =
        crate::verify_project(&input.verification, &input.environment, checker).await;
    if !crate::proof_receipt_matches(
        &input.verification,
        &input.environment,
        &receipt,
        comparison.as_ref(),
    ) {
        return Err(receipt.reason);
    }
    Ok(())
}
