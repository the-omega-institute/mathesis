use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};

use super::App;
use crate::{
    CoreError, CoreResult,
    ids::{PersonId, RecordId},
    model::*,
};

struct PublicSource {
    archive: BlobRef,
    filename: String,
    title: String,
    authors: Vec<Author>,
    submitter: PersonId,
    collected: bool,
}

type PublicSources = BTreeMap<(String, u32), Option<PublicSource>>;

impl App {
    /// Install a previously decoded catalog projection as a single replaceable view.
    pub async fn replace_paper_target_projection(
        &self,
        observed_at: DateTime<Utc>,
        targets: Vec<PaperProofTarget>,
    ) -> CoreResult<()> {
        let saved = self.ports.materials.load_paper_targets().await?;
        if saved.observed_at.is_some_and(|at| at > observed_at)
            || observed_at > self.ports.clock.now() + chrono::Duration::minutes(5)
        {
            return Err(CoreError::conflict(
                "paper target projection timestamp is out of order",
            ));
        }
        let mut public_sources = BTreeMap::new();
        let mut files = BTreeMap::<_, BTreeMap<_, _>>::new();
        let mut admitted = Vec::new();
        for target in targets {
            if let Some(location) = &target.repository_location {
                let repository = target
                    .repository_url
                    .strip_prefix("https://github.com/")
                    .ok_or_else(|| CoreError::invalid("invalid paper repository location"))?;
                location
                    .validate(repository, &target.registry_revision)
                    .map_err(CoreError::invalid)?;
            }
            let source = self.target_source(&mut public_sources, &target).await?;
            let Some(source) = source
                .as_ref()
                .filter(|source| source.archive.sha256 == target.source_sha256)
            else {
                continue;
            };
            let Some(decoded) = source_path(&target) else {
                continue;
            };
            let edition_prefix = format!("versions/v{}/manuscript/", target.version);
            let relative = if decoded.starts_with("versions/") {
                let Some(relative) = decoded.strip_prefix(&edition_prefix) else {
                    continue;
                };
                Some(relative)
            } else {
                decoded.strip_prefix("manuscript/")
            };
            let members = match files.entry((target.work.clone(), target.version)) {
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry) => {
                    let bytes =
                        self.ports
                            .blobs
                            .get(&source.archive.id)
                            .await?
                            .ok_or_else(|| {
                                CoreError::Unavailable("published source archive is missing".into())
                            })?;
                    if bytes.len() as u64 != source.archive.bytes
                        || source.archive.sha256 != format!("{:x}", Sha256::digest(&bytes))
                    {
                        return Err(CoreError::Unavailable(
                            "published source archive failed its integrity check".into(),
                        ));
                    }
                    let members = self
                        .ports
                        .reader
                        .files(&bytes, &source.filename)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|(path, bytes)| (path, format!("{:x}", Sha256::digest(&bytes))))
                        .collect::<BTreeMap<_, _>>();
                    entry.insert(members)
                }
            };
            if [Some(decoded.as_str()), relative]
                .into_iter()
                .flatten()
                .any(|path| members.get(path) == Some(&target.source_blob_sha256))
            {
                admitted.push(target);
            }
        }
        if saved.observed_at == Some(observed_at) && saved.targets == admitted {
            return Ok(());
        }
        self.ports
            .materials
            .replace_paper_targets(
                &PaperTargetsSnapshot {
                    revision: saved.revision + 1,
                    observed_at: Some(observed_at),
                    targets: admitted,
                },
                saved.revision,
            )
            .await
    }

    /// The catalog establishes repository authorization and statement binding.
    /// Check Mathesis publication visibility on each read as well, including
    /// after an author changes the visibility of a previously accepted paper.
    pub async fn public_paper_targets(
        &self,
        work: Option<(&str, u32)>,
    ) -> CoreResult<PaperTargetsSnapshot> {
        let requests = self.ports.materials.load_shared_requests().await?;
        self.public_paper_targets_with_requests(work, &requests)
            .await
    }

    /// Use the same canonical read for alias, export and credit projection.
    pub async fn public_paper_targets_with_requests(
        &self,
        work: Option<(&str, u32)>,
        requests: &SharedRequestsSnapshot,
    ) -> CoreResult<PaperTargetsSnapshot> {
        let mut snapshot = self.ports.materials.load_paper_targets().await?;
        let mut public_sources = BTreeMap::new();
        let mut targets = Vec::new();
        for target in snapshot.targets {
            if work.is_some_and(|(id, version)| target.work != id || target.version != version) {
                continue;
            }
            let alias_request = if let Some(alias) = &target.request_alias {
                let Some(request) = requests.requests.iter().find(|request| {
                    request.number == alias.request && request.matches_paper_alias(&target)
                }) else {
                    // A stale explicit alias must not become an unrelated task.
                    continue;
                };
                Some(request)
            } else {
                None
            };
            let source = self.target_source(&mut public_sources, &target).await?;
            if let Some(source) = source
                .as_ref()
                .filter(|source| source.archive.sha256 == target.source_sha256)
            {
                let mut target = target;
                target.paper_title.clone_from(&source.title);
                target.authors = source
                    .authors
                    .iter()
                    .map(|author| author.name.clone())
                    .collect();
                let authors = self.paper_credit_authors(&target, source).await?;
                for proof in &mut target.proofs {
                    proof.ranking_eligibility = self
                        .paper_proof_eligibility(
                            proof,
                            source,
                            authors.as_ref(),
                            target.kind,
                            alias_request,
                        )
                        .await?;
                    proof.ranked = proof.ranking_eligibility == PaperProofEligibility::Eligible;
                    // The feed supplies original proof evidence; export links
                    // are resolved from canonical completion evidence below.
                    proof.library_url = None;
                }
                let export_urls: Vec<_> = target
                    .proofs
                    .iter()
                    .map(|proof| {
                        requests
                            .requests
                            .iter()
                            .filter(|request| request.matches_paper_export(&target))
                            .flat_map(|request| &request.completions)
                            .filter(|completion| {
                                completion
                                    .paper_export
                                    .as_ref()
                                    .is_some_and(|origin| origin.matches(proof))
                                    && proof.checked_at <= completion.merged_at
                            })
                            .min_by(|a, b| {
                                a.merged_at
                                    .cmp(&b.merged_at)
                                    .then_with(|| a.url.cmp(&b.url))
                            })
                            .map(|completion| completion.url.clone())
                    })
                    .collect();
                for (proof, url) in target.proofs.iter_mut().zip(export_urls) {
                    proof.library_url = url;
                }
                targets.push(target);
            }
        }
        snapshot.targets = targets;
        Ok(snapshot)
    }

    async fn paper_proof_eligibility(
        &self,
        proof: &PaperTargetProof,
        source: &PublicSource,
        authors: Option<&BTreeSet<PersonId>>,
        kind: PaperTargetKind,
        alias: Option<&SharedFormalizationRequest>,
    ) -> CoreResult<PaperProofEligibility> {
        use PaperProofEligibility::*;
        if (proof.outcome == PaperProofOutcome::Disproved && kind == PaperTargetKind::WrittenResult)
            || self
                .paper_credit_excluded_logins
                .contains(&proof.contributor.login.to_ascii_lowercase())
            || alias.is_some_and(|request| {
                proof
                    .contributor
                    .login
                    .eq_ignore_ascii_case(&request.requested_by)
            })
        {
            return Ok(Excluded);
        }
        let Some(entrant) = proof
            .contributor
            .id
            .and_then(|id| self.paper_credit_identities.contributors.get(&id))
        else {
            return Ok(Unknown);
        };
        // An agent's established owner is authoritative even if the GitHub
        // account presenting its proof is an ordinary User rather than a Bot.
        let agent = self
            .ports
            .solving
            .agents()
            .await?
            .into_iter()
            .find(|a| a.id == *entrant);
        let person = match agent {
            Some(agent) => {
                let Some(owner) = agent.owner else {
                    return Ok(Unknown);
                };
                owner.id
            }
            None if !proof.contributor.agent => PersonId::from(entrant.clone()),
            None => return Ok(Unknown),
        };
        if entrant == "wishpool-agent"
            || person.as_str() == "wishpool:venue"
            || self.is_internal_account(&person)
            || source.submitter == person
            || source
                .authors
                .iter()
                .any(|author| author.person.as_ref() == Some(&person))
            || authors.is_some_and(|people| people.contains(&person))
        {
            return Ok(Excluded);
        }
        if self.ports.people.get(&person).await?.is_none() || authors.is_none() {
            return Ok(Unknown);
        }
        Ok(Eligible)
    }

    /// The accepted submission supplies linked authors. Collected deliveries
    /// forbid account claims, so an operator can bind their complete author
    /// scope once to the exact immutable source edition.
    async fn paper_credit_authors(
        &self,
        target: &PaperProofTarget,
        source: &PublicSource,
    ) -> CoreResult<Option<BTreeSet<PersonId>>> {
        let people = if source.collected {
            let Some(scope) = self
                .paper_credit_identities
                .collected_authors
                .iter()
                .find(|scope| {
                    scope.work == target.work
                        && scope.version == target.version
                        && scope.source_sha256 == source.archive.sha256
                })
            else {
                return Ok(None);
            };
            if scope.people.len() != source.authors.len() {
                return Ok(None);
            }
            scope.people.clone()
        } else {
            let Some(people) = source
                .authors
                .iter()
                .map(|author| author.person.clone())
                .collect::<Option<BTreeSet<_>>>()
            else {
                return Ok(None);
            };
            people
        };
        for person in &people {
            if self.ports.people.get(person).await?.is_none() {
                return Ok(None);
            }
        }
        Ok(Some(people))
    }

    async fn target_source<'a>(
        &self,
        sources: &'a mut PublicSources,
        target: &PaperProofTarget,
    ) -> CoreResult<&'a Option<PublicSource>> {
        Ok(match sources.entry((target.work.clone(), target.version)) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => entry.insert(
                self.public_paper_target_source(&target.work, target.version)
                    .await?,
            ),
        })
    }

    async fn public_paper_target_source(
        &self,
        work: &str,
        version: u32,
    ) -> CoreResult<Option<PublicSource>> {
        if work.starts_with("WP-") {
            let Some(record) = self.ports.records.get(&RecordId::from(work)).await? else {
                return Ok(None);
            };
            let paper = match self.accepted(&record).await {
                Ok(paper) if paper.analysis_visibility == Visibility::Public => paper,
                Ok(_) | Err(CoreError::NotFound { .. }) => return Ok(None),
                Err(error) => return Err(error),
            };
            return Ok(paper
                .current_version()
                .filter(|v| v.number == version)
                .map(|v| PublicSource {
                    archive: v.archive.clone(),
                    filename: v.filename.clone(),
                    title: paper.title.clone(),
                    authors: paper.authors.clone(),
                    submitter: paper.submitter.clone(),
                    collected: false,
                }));
        }
        Ok(self
            .ports
            .collected
            .get(work, Some(version))
            .await?
            .map(|version| PublicSource {
                archive: version.source,
                filename: format!(
                    "{}-v{}.zip",
                    version.delivery.work_id, version.delivery.version
                ),
                title: version.delivery.paper.title,
                authors: version.delivery.paper.authors,
                submitter: version.owner,
                collected: true,
            }))
    }
}

fn source_path(target: &PaperProofTarget) -> Option<String> {
    let source_repository = target.source_url.split_once("/blob/")?.0;
    if source_repository != target.repository_url
        && !target.repository_location.as_ref().is_some_and(|location| {
            source_repository
                == format!(
                    "https://github.com/{}",
                    location.continuity.origin_repository
                )
        })
    {
        return None;
    }
    let (_, path) = target
        .source_url
        .strip_prefix(&format!("{source_repository}/blob/"))?
        .split_once('/')?;
    Some(
        path.split('/')
            .map(|segment| {
                // The catalog percent-encodes path components separately.
                url::form_urlencoded::parse(format!("p={segment}").as_bytes())
                    .next()
                    .map(|(_, value)| value.into_owned())
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join("/"),
    )
}
