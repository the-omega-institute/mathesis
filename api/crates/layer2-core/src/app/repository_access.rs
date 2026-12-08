//! Author custody of existing platform-managed public paper repositories.
use super::App;
use crate::{
    CoreError, CoreResult,
    ids::{RecordId, SubmissionId},
    model::*,
};
use std::collections::{BTreeMap, BTreeSet};

impl App {
    pub async fn set_paper_repository_access(
        &self,
        caller: &Caller,
        id: &SubmissionId,
        input: RepositoryAccessUpdate,
    ) -> CoreResult<Submission> {
        let mut s = self.submission(caller, id).await?;
        if s.submitter != caller.person {
            return Err(CoreError::forbidden(
                "only the submitting author manages repository access",
            ));
        }
        if s.revision != input.revision {
            return Err(CoreError::StaleRevision {
                kind: "submission",
                id: id.to_string(),
            });
        }
        if input.maintainers.len() > 50
            || input.maintainers.iter().collect::<BTreeSet<_>>().len() != input.maintainers.len()
        {
            return Err(CoreError::invalid("select at most 50 distinct maintainers"));
        }
        let mut bindings = BTreeMap::new();
        let mut history = s.repository_access.history.clone();
        for person in &input.maintainers {
            if !s.involves(person) {
                return Err(CoreError::invalid(
                    "select only the submitting author or linked co-authors",
                ));
            }
            let github=self.ports.people.get(person).await?.and_then(|p|p.github).ok_or_else(||CoreError::conflict("A selected maintainer has no verified GitHub connection. Connect GitHub in NyxID and sign in again."))?;
            if !history.iter().any(|g| g.id == github.id) {
                history.push(github.clone());
            }
            bindings.insert(person.clone(), github);
        }
        if history.len() > 500 {
            return Err(CoreError::invalid(
                "repository authorization history exceeds its bounds",
            ));
        }
        s.repository_access = AuthorRepositoryAccess {
            generation: s.repository_access.generation + 1,
            maintainers: input.maintainers,
            bindings,
            history,
        };
        self.save(&mut s).await?;
        Ok(s)
    }
    /// A public permission plan contains only explicitly selected GitHub accounts.
    /// It survives later source privacy so the existing publisher can revoke its
    /// old grants without reading private manuscripts or newly inventing a repo.
    pub async fn paper_repository_access(
        &self,
        id: &RecordId,
    ) -> CoreResult<PublicRepositoryAccess> {
        let record = self
            .ports
            .records
            .get(id)
            .await?
            .ok_or_else(|| CoreError::not_found("paper repository", id.as_str()))?;
        let s = self.load(&record.submission).await?;
        let mut maintainers = Vec::new();
        for person in &s.repository_access.maintainers {
            if s.involves(person)
                && let Some(identity) = s.repository_access.bindings.get(person)
                && self
                    .ports
                    .people
                    .get(person)
                    .await?
                    .and_then(|p| p.github)
                    .is_some_and(|current| current.id == identity.id)
            {
                maintainers.push(identity.clone());
            }
        }
        maintainers.sort_by_key(|g| g.id);
        maintainers.dedup_by_key(|g| g.id);
        Ok(PublicRepositoryAccess{paper:id.to_string(),generation:s.repository_access.generation,maintainers,managed_identities:s.repository_access.history,public_access:"read_and_fork".into(),maintainer_access:"push_via_protected_branch".into(),contribution_policy:"Public proposals grant no write, merge, publication or proof credit. Explicit maintainer grants coexist with the platform's existing branch rules and organization administrator authority.".into()})
    }
}
