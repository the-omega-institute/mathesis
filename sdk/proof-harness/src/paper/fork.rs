//! Read-only feedback for a fork commit, before a contribution PR exists.
use super::{
    Environment, Planning, Request, Result, Tree, UpstreamMode, check_workspace_files,
    file_digests, install, proof_foundation, read_registry, select_upstream, submission_shard,
    upstream,
};
use mathesis_verifier::Checker;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub(super) repository: String,
    upstream_mode: UpstreamMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) upstream: Option<upstream::Selection>,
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
    let repository = registry.repository.clone();
    let mut shard = submission_shard(
        &base,
        base_revision,
        &original,
        &head,
        ancestor == base_revision,
        registry,
        Planning::Ordinary,
    )?;
    select_upstream(&mut shard, None, upstream::resolve)?;
    Ok(Input {
        repository,
        upstream_mode: shard.upstream_mode.ok_or("missing fork upstream mode")?,
        upstream: shard.upstream,
        verification: shard.verification,
        environment: shard.environment,
        environment_files: shard.environment_files,
    })
}

impl Input {
    pub(super) fn foundation(&self) -> Result<install::Foundation> {
        let foundation = proof_foundation(
            &self.verification,
            &self.environment,
            Some(self.upstream_mode),
            self.upstream.as_ref(),
        )?;
        if file_digests(&foundation.files) != self.environment_files {
            return Err("fork proof environment differs from the selected foundation".into());
        }
        Ok(foundation)
    }
}

pub async fn verify(input: &Input, checker: &Checker) -> Result<()> {
    input.foundation()?;
    check_workspace_files(
        &checker.workspace,
        &input.environment,
        &input.environment_files,
    )?;
    let replay = super::replay_for(&input.repository);
    let (receipt, comparison, _) =
        crate::verify_project(&input.verification, &input.environment, checker, replay).await;
    if !crate::proof_receipt_matches(
        &input.verification,
        &input.environment,
        &receipt,
        comparison.as_ref(),
        replay,
    ) {
        return Err(receipt.reason);
    }
    Ok(())
}
