//! In-memory implementations of every store, with the same revision and
//! uniqueness semantics as MongoDB. Used by tests in every layer and by the
//! `memory` storage mode for local work.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use tokio::sync::Mutex;

use crate::{
    CoreError, CoreResult,
    ids::{PersonId, RecordId, SubmissionId},
    judgement::ClaimJudgement,
    model::*,
    ports::*,
};

fn page<T: Clone>(
    items: &BTreeMap<String, T>,
    limit: u32,
    before: Option<String>,
    keep: impl Fn(&T) -> bool,
) -> Listing<T> {
    let mut out: Vec<(String, T)> = items
        .iter()
        .rev()
        .filter(|(id, _)| before.as_ref().is_none_or(|b| id.as_str() < b.as_str()))
        .filter(|(_, v)| keep(v))
        .take(limit as usize + 1)
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let next_before = if out.len() > limit as usize {
        out.pop();
        out.last().map(|(k, _)| k.clone())
    } else {
        None
    };
    Listing {
        items: out.into_iter().map(|(_, v)| v).collect(),
        next_before,
    }
}

/// The name shown for a person: the provider's name, else the email's local
/// part, else the subject.
pub fn display_name(identity: &VerifiedIdentity) -> String {
    identity
        .name
        .as_deref()
        .filter(|n| !n.trim().is_empty())
        .map(str::to_owned)
        .or_else(|| {
            identity
                .email
                .as_deref()
                .and_then(|e| e.split('@').next())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| identity.subject.to_string())
}

#[derive(Default)]
pub struct MemoryStores {
    pub(crate) workspace_environments: Mutex<BTreeMap<String, serde_json::Value>>,
    lean4human_results: Mutex<Lean4HumanResults>,
    pub(crate) preprint_preparations: Mutex<BTreeMap<String, PreprintPreparationRecord>>,
    pub(crate) workspaces: Mutex<BTreeMap<String, WorkspaceHistory>>,
    pub(crate) workspace_file_versions: Mutex<BTreeMap<(String, String), u32>>,
    pub(crate) projects: Mutex<BTreeMap<String, ResearchProject>>,
    pub(crate) exploration_runs: Mutex<BTreeMap<String, ExplorationRun>>,
    pub(crate) preprint_archives: Mutex<BTreeMap<String, PreprintArchives>>,
    pub(crate) preprints: Mutex<BTreeMap<String, PreprintRelease>>,
    materials: Mutex<MaterialsSidecar>,
    shared_requests: Mutex<SharedRequestsSnapshot>,
    paper_targets: Mutex<PaperTargetsSnapshot>,
    prepared_targets: Mutex<PreparedTargetsSnapshot>,
    source_readings: Mutex<BTreeMap<String, SourceReadingCache>>,
    request_discussion: Mutex<BTreeMap<String, RequestDiscussionComment>>,
    binding_admissions: Mutex<BTreeMap<PersonId, Vec<crate::model::BindingAdmission>>>,
    collected: Mutex<BTreeMap<String, CollectedVersion>>,
    resolutions: Mutex<BTreeMap<String, crate::app::resolution::Task>>,
    collected_problems: Mutex<BTreeMap<String, CollectedProblemVersion>>,
    deposits: Mutex<BTreeMap<String, LeanDeposit>>,
    cma_bindings: Mutex<BTreeMap<PersonId, CmaBinding>>,
    error_reports: Mutex<BTreeMap<String, ErrorReportFile>>,
    solving: Mutex<BTreeMap<String, SolveFile>>,
    agents: Mutex<BTreeMap<String, Entrant>>,
    people: Mutex<BTreeMap<String, Person>>,
    submissions: Mutex<BTreeMap<String, Submission>>,
    endorsements: Mutex<Vec<Endorsement>>,
    records: Mutex<BTreeMap<String, Record>>,
    sequences: Mutex<BTreeMap<i32, u64>>,
    blobs: Mutex<BTreeMap<String, Vec<u8>>>,
    queue: Mutex<BTreeSet<(String, String)>>,
    tasks: Mutex<BTreeMap<String, Task>>,
    contributions: Mutex<BTreeMap<String, Contribution>>,
    judgements: Mutex<Vec<ClaimJudgement>>,
    grants: Mutex<BTreeMap<PersonId, DonationGrant>>,
    referees: Mutex<BTreeMap<SubmissionId, RefereeFile>>,
}

impl MemoryStores {
    pub fn ports(self: &Arc<Self>, clock: Arc<dyn Clock>, reader: Arc<dyn PaperReader>) -> Ports {
        Ports {
            resolution_source: None,
            lean_text: None,
            knowledge_search: None,
            exploration: self.clone(),
            materials: self.clone(),
            archives: Arc::new(UnavailableArchiveRegistry),
            collected: self.clone(),
            collected_problems: self.clone(),
            deposits: self.clone(),
            cma_bindings: self.clone(),
            cma_setup: Arc::new(UnavailableCmaSetup),
            solving: self.clone(),
            verifier: Arc::new(UnavailableVerifier),
            clock,
            people: self.clone(),
            submissions: self.clone(),
            endorsements: self.clone(),
            records: self.clone(),
            blobs: self.clone(),
            reader,
            queue: self.clone(),
            tasks: self.clone(),
            contributions: self.clone(),
            judgements: self.clone(),
            grants: self.clone(),
            referees: self.clone(),
        }
    }

    /// Queued jobs, for tests.
    pub async fn queued(&self) -> Vec<(SubmissionId, JobKind)> {
        self.queue
            .lock()
            .await
            .iter()
            .filter_map(|(s, k)| {
                serde_json::from_str(k)
                    .ok()
                    .map(|k| (SubmissionId(s.clone()), k))
            })
            .collect()
    }

    pub async fn take_job(&self) -> Option<ReviewJob> {
        let mut queue = self.queue.lock().await;
        let first = queue.iter().next().cloned()?;
        queue.remove(&first);
        let kind = serde_json::from_str(&first.1).ok()?;
        Some(ReviewJob {
            submission: SubmissionId(first.0),
            kind,
            attempts: 0,
        })
    }
}

fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[async_trait]
impl PersonStore for MemoryStores {
    async fn bind_verified_github(&self, id: &PersonId, github: &GithubIdentity) -> CoreResult<()> {
        let mut all = self.people.lock().await;
        if all
            .values()
            .any(|p| &p.id != id && p.github.as_ref().is_some_and(|g| g.id == github.id))
        {
            return Err(CoreError::conflict(
                "GitHub account is already linked to another Mathesis account",
            ));
        }
        let p = all
            .get_mut(id.as_str())
            .ok_or_else(|| CoreError::not_found("person", id.as_str()))?;
        p.github = Some(github.clone());
        Ok(())
    }

    async fn upsert_sign_in(
        &self,
        identity: &VerifiedIdentity,
        at: DateTime<Utc>,
    ) -> CoreResult<Person> {
        let mut people = self.people.lock().await;
        let person = people
            .entry(identity.subject.0.clone())
            .or_insert_with(|| Person {
                id: identity.subject.clone(),
                display_name: String::new(),
                github: None,
                email: None,
                picture: None,
                orcid: None,
                affiliation: None,
                roles: BTreeSet::new(),
                created_at: at,
                last_seen_at: at,
            });
        person.display_name = display_name(identity);
        person.email = identity.email.clone();
        person.picture = identity.picture.clone();
        person.last_seen_at = at;
        Ok(person.clone())
    }

    async fn get(&self, id: &PersonId) -> CoreResult<Option<Person>> {
        Ok(self.people.lock().await.get(id.as_str()).cloned())
    }

    async fn list(&self, limit: u32, before: Option<String>) -> CoreResult<Listing<Person>> {
        Ok(page(&*self.people.lock().await, limit, before, |_| true))
    }

    async fn set_roles(&self, id: &PersonId, roles: &[Role]) -> CoreResult<Person> {
        let mut people = self.people.lock().await;
        let person = people
            .get_mut(id.as_str())
            .ok_or_else(|| CoreError::not_found("person", id.as_str()))?;
        person.roles = roles.iter().copied().collect();
        Ok(person.clone())
    }
}

macro_rules! replace_with_revision {
    ($map:expr, $key:expr, $item:expr, $expected:expr, $kind:literal) => {{
        let mut map = $map.lock().await;
        let stored = map
            .get_mut($key)
            .ok_or_else(|| CoreError::not_found($kind, $key.to_string()))?;
        if stored.revision != $expected {
            return Err(CoreError::StaleRevision {
                kind: $kind,
                id: $key.to_string(),
            });
        }
        *stored = $item.clone();
        stored.revision = $expected + 1;
        Ok(())
    }};
}

#[async_trait]
impl SubmissionStore for MemoryStores {
    async fn insert(&self, submission: &Submission) -> CoreResult<()> {
        let mut all = self.submissions.lock().await;
        if all.contains_key(submission.id.as_str())
            || submission.manuscript.as_ref().is_some_and(|m| {
                all.values().any(|s| {
                    s.manuscript
                        .as_ref()
                        .is_some_and(|other| other.key == m.key)
                })
            })
        {
            return Err(CoreError::conflict("submission already exists"));
        }
        all.insert(submission.id.0.clone(), submission.clone());
        Ok(())
    }

    async fn manuscript(&self, key: &str) -> CoreResult<Option<Submission>> {
        Ok(self
            .submissions
            .lock()
            .await
            .values()
            .find(|s| s.manuscript.as_ref().is_some_and(|m| m.key == key))
            .cloned())
    }

    async fn get(&self, id: &SubmissionId) -> CoreResult<Option<Submission>> {
        Ok(self.submissions.lock().await.get(id.as_str()).cloned())
    }

    async fn list(
        &self,
        filter: &SubmissionFilter,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<Submission>> {
        Ok(page(&*self.submissions.lock().await, limit, before, |s| {
            filter.involving.as_ref().is_none_or(|p| s.involves(p))
                && filter
                    .removed_from_work
                    .is_none_or(|removed| s.removed_from_work_at.is_some() == removed)
                && filter
                    .status
                    .as_deref()
                    .is_none_or(|st| s.status.name() == st)
        }))
    }

    async fn replace(&self, submission: &Submission, expected: u64) -> CoreResult<()> {
        replace_with_revision!(
            self.submissions,
            submission.id.as_str(),
            submission,
            expected,
            "submission"
        )
    }

    async fn active_count(&self, person: &PersonId) -> CoreResult<u32> {
        Ok(self
            .submissions
            .lock()
            .await
            .values()
            .filter(|s| &s.submitter == person && s.status.is_active())
            .count() as u32)
    }
}

#[async_trait]
impl EndorsementStore for MemoryStores {
    async fn insert(&self, endorsement: &Endorsement) -> CoreResult<()> {
        let mut all = self.endorsements.lock().await;
        if all
            .iter()
            .any(|e| e.submission == endorsement.submission && e.endorser == endorsement.endorser)
        {
            return Err(CoreError::conflict(
                "this endorser has already endorsed the paper",
            ));
        }
        all.push(endorsement.clone());
        Ok(())
    }

    async fn for_submission(&self, submission: &SubmissionId) -> CoreResult<Vec<Endorsement>> {
        Ok(self
            .endorsements
            .lock()
            .await
            .iter()
            .filter(|e| &e.submission == submission)
            .cloned()
            .collect())
    }
}

#[async_trait]
impl RecordStore for MemoryStores {
    async fn search_research(
        &self,
        search: &ResearchSearch,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<Record>> {
        let records = self.records.lock().await;
        let submissions = self.submissions.lock().await;
        Ok(page(&records, limit.clamp(1, 20), before, |r| {
            submissions
                .get(r.submission.as_str())
                .is_some_and(|s| search.matches_visible_record(r, s))
        }))
    }

    async fn search(
        &self,
        search: &PaperSearch,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<Record>> {
        Ok(page(&*self.records.lock().await, limit, before, |r| {
            search.matches_record(r)
        }))
    }
    async fn for_submission(&self, id: &SubmissionId) -> CoreResult<Option<Record>> {
        Ok(self
            .records
            .lock()
            .await
            .values()
            .find(|r| &r.submission == id)
            .cloned())
    }
    async fn next_sequence(&self, year: i32) -> CoreResult<u64> {
        let mut sequences = self.sequences.lock().await;
        let next = sequences.entry(year).or_insert(0);
        *next += 1;
        Ok(*next)
    }

    async fn insert(&self, record: &Record) -> CoreResult<()> {
        let mut records = self.records.lock().await;
        if records.contains_key(record.id.as_str())
            || records.values().any(|r| r.submission == record.submission)
        {
            return Err(CoreError::conflict(format!("record {} exists", record.id)));
        }
        records.insert(record.id.0.clone(), record.clone());
        Ok(())
    }

    async fn get(&self, id: &RecordId) -> CoreResult<Option<Record>> {
        Ok(self.records.lock().await.get(id.as_str()).cloned())
    }

    async fn list(&self, limit: u32, before: Option<String>) -> CoreResult<Listing<Record>> {
        Ok(page(&*self.records.lock().await, limit, before, |_| true))
    }
}

#[async_trait]
impl BlobStore for MemoryStores {
    async fn put(&self, bytes: &[u8], _content_type: &str) -> CoreResult<BlobRef> {
        let sha256 = sha256_hex(bytes);
        let id = crate::ids::new_uuid();
        self.blobs.lock().await.insert(id.clone(), bytes.to_vec());
        Ok(BlobRef {
            id,
            bytes: bytes.len() as u64,
            sha256,
        })
    }

    async fn get(&self, id: &str) -> CoreResult<Option<Vec<u8>>> {
        Ok(self.blobs.lock().await.get(id).cloned())
    }

    async fn discard(&self, id: &str) -> CoreResult<()> {
        self.blobs.lock().await.remove(id);
        Ok(())
    }
}

#[async_trait]
impl ReviewQueue for MemoryStores {
    async fn enqueue(&self, submission: &SubmissionId, kind: JobKind) -> CoreResult<()> {
        let kind =
            serde_json::to_string(&kind).map_err(|e| CoreError::Unavailable(e.to_string()))?;
        self.queue.lock().await.insert((submission.0.clone(), kind));
        Ok(())
    }
}

fn task_matches(task: &Task, filter: &TaskFilter) -> bool {
    filter.kind.is_none_or(|k| task.kind == k)
        && filter
            .status
            .as_deref()
            .is_none_or(|s| task.status.name() == s)
        && filter
            .submission
            .as_ref()
            .is_none_or(|s| &task.target.submission == s)
        && filter.holder.as_ref().is_none_or(
            |h| matches!(&task.status, TaskStatus::Leased { lease } if &lease.holder == h),
        )
}

pub(crate) fn contribution_state(status: &ContributionStatus) -> &'static str {
    match status {
        ContributionStatus::Submitted => "submitted",
        ContributionStatus::Verified { .. } => "verified",
        ContributionStatus::Rejected { .. } => "rejected",
    }
}

#[async_trait]
impl TaskStore for MemoryStores {
    async fn insert_if_absent(&self, task: &Task) -> CoreResult<bool> {
        let mut tasks = self.tasks.lock().await;
        if tasks.values().any(|t| t.dedupe_key == task.dedupe_key) {
            return Ok(false);
        }
        tasks.insert(task.id.clone(), task.clone());
        Ok(true)
    }

    async fn get(&self, id: &str) -> CoreResult<Option<Task>> {
        Ok(self.tasks.lock().await.get(id).cloned())
    }

    async fn list(
        &self,
        filter: &TaskFilter,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<Task>> {
        Ok(page(&*self.tasks.lock().await, limit, before, |t| {
            task_matches(t, filter)
        }))
    }

    async fn replace(&self, task: &Task, expected: u64) -> CoreResult<()> {
        replace_with_revision!(self.tasks, task.id.as_str(), task, expected, "task")
    }

    async fn active_leases(&self, holder: &PersonId, now: DateTime<Utc>) -> CoreResult<u32> {
        Ok(self
            .tasks
            .lock()
            .await
            .values()
            .filter(|t| matches!(&t.status, TaskStatus::Leased { lease } if &lease.holder == holder && lease.until > now))
            .count() as u32)
    }

    async fn expired_leases(&self, now: DateTime<Utc>, limit: u32) -> CoreResult<Vec<Task>> {
        Ok(self
            .tasks
            .lock()
            .await
            .values()
            .filter(|t| matches!(&t.status, TaskStatus::Leased { lease } if lease.until <= now))
            .take(limit as usize)
            .cloned()
            .collect())
    }
}

#[async_trait]
impl ContributionStore for MemoryStores {
    async fn insert(&self, contribution: &Contribution) -> CoreResult<()> {
        self.contributions
            .lock()
            .await
            .insert(contribution.id.clone(), contribution.clone());
        Ok(())
    }

    async fn get(&self, id: &str) -> CoreResult<Option<Contribution>> {
        Ok(self.contributions.lock().await.get(id).cloned())
    }

    async fn list(
        &self,
        filter: &ContributionFilter,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<Contribution>> {
        Ok(page(
            &*self.contributions.lock().await,
            limit,
            before,
            |c| {
                filter.task.as_ref().is_none_or(|t| &c.task == t)
                    && filter
                        .contributor
                        .as_ref()
                        .is_none_or(|p| &c.contributor == p)
                    && filter
                        .status
                        .as_deref()
                        .is_none_or(|s| contribution_state(&c.status) == s)
                    && filter.kind.is_none_or(|k| c.kind == k)
            },
        ))
    }

    async fn replace(&self, contribution: &Contribution, expected: u64) -> CoreResult<()> {
        replace_with_revision!(
            self.contributions,
            contribution.id.as_str(),
            contribution,
            expected,
            "contribution"
        )
    }

    async fn all_by(&self, contributor: Option<&PersonId>) -> CoreResult<Vec<Contribution>> {
        Ok(self
            .contributions
            .lock()
            .await
            .values()
            .filter(|c| contributor.is_none_or(|p| &c.contributor == p))
            .cloned()
            .collect())
    }
}

#[async_trait]
impl JudgementStore for MemoryStores {
    async fn insert(&self, judgement: &ClaimJudgement) -> CoreResult<()> {
        self.judgements.lock().await.push(judgement.clone());
        Ok(())
    }

    async fn for_submission(&self, submission: &SubmissionId) -> CoreResult<Vec<ClaimJudgement>> {
        Ok(self
            .judgements
            .lock()
            .await
            .iter()
            .filter(|j| &j.submission == submission)
            .cloned()
            .collect())
    }
}

#[async_trait]
impl RefereeStore for MemoryStores {
    async fn admit_binding_submission(
        &self,
        person: &PersonId,
        request: &str,
        at: DateTime<Utc>,
    ) -> CoreResult<()> {
        let mut all = self.binding_admissions.lock().await;
        let entries = all.entry(person.clone()).or_default();
        entries.retain(|e| e.at > at - chrono::Duration::days(1));
        if entries.iter().any(|e| e.request == request) {
            return Ok(());
        }
        if entries.len() >= 5 {
            return Err(CoreError::conflict(
                "daily binding contribution/challenge limit reached",
            ));
        }
        entries.push(crate::model::BindingAdmission {
            request: request.into(),
            at,
        });
        Ok(())
    }

    async fn binding_sources(
        &self,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<SubmissionId>> {
        let files = self.referees.lock().await;
        let mut items = files
            .values()
            .filter(|f| {
                !f.binding_boards.is_empty()
                    && before.as_ref().is_none_or(|b| f.id.as_str() < b.as_str())
            })
            .map(|f| f.id.clone())
            .collect::<Vec<_>>();
        items.sort_by(|a, b| b.cmp(a));
        let more = items.len() > limit as usize;
        items.truncate(limit as usize);
        let next_before = if more {
            items.last().map(ToString::to_string)
        } else {
            None
        };
        Ok(Listing { items, next_before })
    }

    async fn feedback_sources(
        &self,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<SubmissionId>> {
        let files = self.referees.lock().await;
        let mut items = files
            .values()
            .filter(|f| {
                !f.feedback_proposals.is_empty()
                    && before.as_ref().is_none_or(|b| f.id.as_str() < b.as_str())
            })
            .map(|f| f.id.clone())
            .collect::<Vec<_>>();
        items.sort_by(|a, b| b.cmp(a));
        let more = items.len() > limit as usize;
        items.truncate(limit as usize);
        let next_before = if more {
            items.last().map(ToString::to_string)
        } else {
            None
        };
        Ok(Listing { items, next_before })
    }

    async fn onprem_candidates(&self, now: i64) -> CoreResult<Vec<SubmissionId>> {
        Ok(self
            .referees
            .lock()
            .await
            .values()
            .filter(|f| f.onprem_until() > now)
            .map(|f| f.id.clone())
            .collect())
    }
    async fn interrupted_candidates(&self, limit: u32) -> CoreResult<Vec<SubmissionId>> {
        Ok(self
            .referees
            .lock()
            .await
            .values()
            .filter(|file| file.summary_index().iter().any(|s| s.interrupted))
            .take(limit as usize)
            .map(|file| file.id.clone())
            .collect())
    }

    async fn get(&self, submission: &SubmissionId) -> CoreResult<Option<RefereeFile>> {
        Ok(self.referees.lock().await.get(submission).cloned())
    }

    async fn insert(&self, file: &RefereeFile) -> CoreResult<()> {
        let mut files = self.referees.lock().await;
        if files.contains_key(&file.id) {
            return Err(CoreError::conflict("the paper already has a referee file"));
        }
        files.insert(file.id.clone(), file.clone());
        Ok(())
    }

    async fn replace(&self, file: &RefereeFile, expected: u64) -> CoreResult<()> {
        let mut files = self.referees.lock().await;
        let stored = files
            .get_mut(&file.id)
            .ok_or_else(|| CoreError::not_found("referee file", file.id.as_str()))?;
        if stored.revision != expected {
            return Err(CoreError::StaleRevision {
                kind: "referee file",
                id: file.id.to_string(),
            });
        }
        *stored = file.clone();
        stored.revision = expected + 1;
        Ok(())
    }
}

#[async_trait]
impl GrantStore for MemoryStores {
    async fn all_grants(&self) -> CoreResult<Vec<DonationGrant>> {
        Ok(self.grants.lock().await.values().cloned().collect())
    }
    async fn get(&self, donor: &PersonId) -> CoreResult<Option<DonationGrant>> {
        Ok(self.grants.lock().await.get(donor).cloned())
    }

    async fn insert(&self, grant: &DonationGrant) -> CoreResult<()> {
        let mut grants = self.grants.lock().await;
        if grants.contains_key(&grant.donor) {
            return Err(CoreError::conflict("a grant exists for this donor"));
        }
        grants.insert(grant.donor.clone(), grant.clone());
        Ok(())
    }

    async fn replace(&self, grant: &DonationGrant, expected: u64) -> CoreResult<()> {
        let mut grants = self.grants.lock().await;
        let stored = grants
            .get_mut(&grant.donor)
            .ok_or_else(|| CoreError::not_found("grant", grant.donor.as_str()))?;
        if stored.revision != expected {
            return Err(CoreError::StaleRevision {
                kind: "grant",
                id: grant.donor.to_string(),
            });
        }
        *stored = grant.clone();
        stored.revision = expected + 1;
        Ok(())
    }

    async fn active(&self) -> CoreResult<Vec<DonationGrant>> {
        Ok(self
            .grants
            .lock()
            .await
            .values()
            .filter(|g| g.status == GrantStatus::Active)
            .cloned()
            .collect())
    }
}

#[async_trait]
impl SolvingStore for MemoryStores {
    async fn list_formalization_candidates(
        &self,
        limit: u32,
        before: Option<String>,
        include_preparing: bool,
    ) -> CoreResult<Listing<SolveFile>> {
        Ok(page(&*self.solving.lock().await, limit, before, |f| {
            f.admitted || (include_preparing && f.collected.is_some())
        }))
    }
    async fn report_files(&self) -> CoreResult<Vec<ErrorReportFile>> {
        Ok(self.error_reports.lock().await.values().cloned().collect())
    }
    async fn insert_report_file(&self, file: &ErrorReportFile) -> CoreResult<()> {
        let mut files = self.error_reports.lock().await;
        if files.contains_key(&file.id) {
            return Err(CoreError::conflict("report file exists"));
        }
        files.insert(file.id.clone(), file.clone());
        Ok(())
    }
    async fn replace_report_file(&self, file: &ErrorReportFile, expected: u64) -> CoreResult<()> {
        let mut files = self.error_reports.lock().await;
        let stored = files
            .get_mut(&file.id)
            .ok_or_else(|| CoreError::not_found("report file", &file.id))?;
        if stored.revision != expected {
            return Err(CoreError::StaleRevision {
                kind: "report file",
                id: file.id.clone(),
            });
        }
        *stored = file.clone();
        Ok(())
    }

    async fn get(&self, id: &str) -> CoreResult<Option<SolveFile>> {
        Ok(self.solving.lock().await.get(id).cloned())
    }
    async fn all(&self) -> CoreResult<Vec<SolveFile>> {
        Ok(self.solving.lock().await.values().cloned().collect())
    }
    async fn insert(&self, file: &SolveFile) -> CoreResult<()> {
        let mut files = self.solving.lock().await;
        if files.contains_key(&file.id) {
            return Err(CoreError::conflict("solve file exists"));
        }
        files.insert(file.id.clone(), file.clone());
        Ok(())
    }
    async fn replace(&self, file: &SolveFile, expected: u64) -> CoreResult<()> {
        let mut files = self.solving.lock().await;
        let stored = files
            .get_mut(&file.id)
            .ok_or_else(|| CoreError::not_found("solve file", &file.id))?;
        if stored.revision != expected {
            return Err(CoreError::StaleRevision {
                kind: "solve file",
                id: file.id.clone(),
            });
        }
        *stored = file.clone();
        stored.revision = expected + 1;
        Ok(())
    }
    async fn agents(&self) -> CoreResult<Vec<Entrant>> {
        Ok(self.agents.lock().await.values().cloned().collect())
    }
    async fn insert_agent(&self, agent: &Entrant) -> CoreResult<()> {
        let mut agents = self.agents.lock().await;
        if agents.values().any(|a| a.name == agent.name) {
            return Err(CoreError::conflict("agent name exists"));
        }
        agents.insert(agent.id.clone(), agent.clone());
        Ok(())
    }
    async fn replace_agent(&self, agent: &Entrant, expected: u64) -> CoreResult<()> {
        let mut agents = self.agents.lock().await;
        if agents
            .values()
            .any(|a| a.id != agent.id && a.name == agent.name)
        {
            return Err(CoreError::conflict("agent name exists"));
        }
        let stored = agents
            .get_mut(&agent.id)
            .ok_or_else(|| CoreError::not_found("agent", &agent.id))?;
        if stored.revision != expected {
            return Err(CoreError::StaleRevision {
                kind: "agent",
                id: agent.id.clone(),
            });
        }
        *stored = agent.clone();
        stored.revision = expected + 1;
        Ok(())
    }
}

#[async_trait]
impl CmaBindingStore for MemoryStores {
    async fn get(&self, person: &PersonId) -> CoreResult<Option<CmaBinding>> {
        Ok(self.cma_bindings.lock().await.get(person).cloned())
    }
    async fn replace(&self, binding: &CmaBinding, expected: u64) -> CoreResult<()> {
        let mut bindings = self.cma_bindings.lock().await;
        let actual = bindings.get(&binding.person).map_or(0, |b| b.revision);
        if actual != expected {
            return Err(CoreError::StaleRevision {
                kind: "CMA binding",
                id: binding.person.to_string(),
            });
        }
        bindings.insert(binding.person.clone(), binding.clone());
        Ok(())
    }
}

#[async_trait]
impl LeanDepositStore for MemoryStores {
    async fn get(&self, id: &str) -> CoreResult<Option<LeanDeposit>> {
        Ok(self.deposits.lock().await.get(id).cloned())
    }
    async fn insert(&self, value: &LeanDeposit) -> CoreResult<()> {
        let mut data = self.deposits.lock().await;
        if data.contains_key(&value.id) {
            return Err(CoreError::conflict("deposit exists"));
        }
        data.insert(value.id.clone(), value.clone());
        Ok(())
    }
    async fn replace(&self, value: &LeanDeposit, expected: u64) -> CoreResult<()> {
        let mut data = self.deposits.lock().await;
        let previous = data
            .get(&value.id)
            .ok_or_else(|| CoreError::not_found("deposit", &value.id))?;
        if previous.revision != expected {
            return Err(CoreError::StaleRevision {
                kind: "deposit",
                id: value.id.clone(),
            });
        }
        data.insert(value.id.clone(), value.clone());
        Ok(())
    }
    async fn list(
        &self,
        owner: &PersonId,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<LeanDeposit>> {
        Ok(page(&*self.deposits.lock().await, limit, before, |d| {
            &d.owner == owner
        }))
    }
}

#[async_trait]
impl CollectedPaperStore for MemoryStores {
    async fn resolution(&self, key: &str) -> CoreResult<Option<crate::app::resolution::Task>> {
        Ok(self.resolutions.lock().await.get(key).cloned())
    }
    async fn resolution_candidate(
        &self,
        person: &crate::ids::PersonId,
        now: i64,
        resume: bool,
    ) -> CoreResult<Option<crate::app::resolution::Task>> {
        Ok(self
            .resolutions
            .lock()
            .await
            .values()
            .find(|r| r.available(person, now, resume))
            .cloned())
    }
    async fn save_resolution(
        &self,
        task: &crate::app::resolution::Task,
        expected: u32,
    ) -> CoreResult<bool> {
        let mut rows = self.resolutions.lock().await;
        if rows.get(&task.key).map_or(0, |r| r.revision) != expected {
            return Ok(false);
        }
        rows.insert(task.key.clone(), task.clone());
        Ok(true)
    }
    async fn attach_archive(
        &self,
        work: &str,
        version: u32,
        archive: &CollectedArchive,
    ) -> CoreResult<()> {
        let mut values = self.collected.lock().await;
        let saved = values
            .values_mut()
            .find(|v| v.delivery.work_id == work && v.delivery.version == version)
            .ok_or_else(|| CoreError::not_found("collected paper", work))?;
        if saved.pdf.sha256 != archive.pdf_sha256 || saved.source.sha256 != archive.source_sha256 {
            return Err(CoreError::conflict("archive file bindings differ"));
        }
        if let Some(existing) = &saved.archive {
            if existing.citation == archive.citation
                && existing.pdf_sha256 == archive.pdf_sha256
                && existing.source_sha256 == archive.source_sha256
            {
                return Ok(());
            }
            return Err(CoreError::conflict("archive citation already attached"));
        }
        saved.archive = Some(archive.clone());
        Ok(())
    }
    async fn save_source_index(
        &self,
        work: &str,
        version: u32,
        index: &CollectedSourceIndex,
        expected: u64,
    ) -> CoreResult<()> {
        let mut values = self.collected.lock().await;
        let saved = values
            .values_mut()
            .find(|v| v.delivery.work_id == work && v.delivery.version == version)
            .ok_or_else(|| CoreError::not_found("collected paper", work))?;
        if saved.source_index.as_ref().map_or(0, |v| v.revision) != expected
            || index.revision != expected + 1
            || index.source_sha256 != saved.source.sha256
        {
            return Err(CoreError::StaleRevision {
                kind: "collected source index",
                id: work.into(),
            });
        }
        saved.source_index = Some(index.clone());
        Ok(())
    }
    async fn search_research(
        &self,
        search: &ResearchSearch,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<CollectedVersion>> {
        let versions = self.collected.lock().await;
        let mut latest: BTreeMap<String, CollectedVersion> = BTreeMap::new();
        for v in versions.values() {
            let entry = latest
                .entry(v.delivery.work_id.clone())
                .or_insert_with(|| v.clone());
            if entry.delivery.version < v.delivery.version {
                *entry = v.clone();
            }
        }
        let by_id = latest.into_values().map(|v| (v.id.clone(), v)).collect();
        Ok(page(&by_id, limit.clamp(1, 20), before, |v| {
            v.matches_research(search)
        }))
    }
    async fn save_explanation(
        &self,
        work: &str,
        version: u32,
        value: &CollectedExplanation,
        expected: u64,
    ) -> CoreResult<()> {
        let mut values = self.collected.lock().await;
        let saved = values
            .values_mut()
            .find(|v| v.delivery.work_id == work && v.delivery.version == version)
            .ok_or_else(|| CoreError::not_found("collected paper", work))?;
        if saved.explanation.revision != expected || value.revision != expected + 1 {
            return Err(CoreError::StaleRevision {
                kind: "collected explanation",
                id: work.into(),
            });
        }
        saved.explanation = value.clone();
        Ok(())
    }
    async fn get(&self, work: &str, version: Option<u32>) -> CoreResult<Option<CollectedVersion>> {
        Ok(self
            .collected
            .lock()
            .await
            .values()
            .filter(|v| {
                v.delivery.work_id == work && version.is_none_or(|n| n == v.delivery.version)
            })
            .max_by_key(|v| v.delivery.version)
            .cloned())
    }
    async fn insert(&self, v: &CollectedVersion) -> CoreResult<()> {
        let mut versions = self.collected.lock().await;
        if versions.values().any(|c| {
            c.delivery.work_id == v.delivery.work_id
                && (c.delivery.version == v.delivery.version
                    || c.delivery.previous_version == v.delivery.previous_version)
        }) {
            return Err(CoreError::conflict(
                "published work/version or predecessor already exists",
            ));
        }
        versions.insert(v.id.clone(), v.clone());
        Ok(())
    }
    async fn list(
        &self,
        search: &PaperSearch,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<CollectedVersion>> {
        let versions = self.collected.lock().await;
        let mut latest: BTreeMap<String, CollectedVersion> = BTreeMap::new();
        for v in versions.values() {
            let entry = latest
                .entry(v.delivery.work_id.clone())
                .or_insert_with(|| v.clone());
            if entry.delivery.version < v.delivery.version {
                *entry = v.clone();
            }
        }
        let by_id = latest.into_values().map(|v| (v.id.clone(), v)).collect();
        Ok(page(&by_id, limit, before, |v| v.matches(search)))
    }
}

#[async_trait]
impl CollectedProblemStore for MemoryStores {
    async fn get(
        &self,
        problem: &str,
        version: Option<u32>,
    ) -> CoreResult<Option<CollectedProblemVersion>> {
        Ok(self
            .collected_problems
            .lock()
            .await
            .values()
            .filter(|v| {
                v.delivery.problem_id == problem && version.is_none_or(|n| n == v.delivery.version)
            })
            .max_by_key(|v| v.delivery.version)
            .cloned())
    }
    async fn get_by_key(&self, key: &str) -> CoreResult<Option<CollectedProblemVersion>> {
        Ok(self
            .collected_problems
            .lock()
            .await
            .values()
            .filter(|v| v.key == key)
            .max_by_key(|v| v.delivery.version)
            .cloned())
    }
    async fn insert(&self, v: &CollectedProblemVersion) -> CoreResult<()> {
        let mut versions = self.collected_problems.lock().await;
        // The four unique pairs of the MongoDB adapter: slug or library entry,
        // each with version or predecessor.
        if versions.values().any(|c| {
            (c.delivery.problem_id == v.delivery.problem_id || c.key == v.key)
                && (c.delivery.version == v.delivery.version
                    || c.delivery.previous_version == v.delivery.previous_version)
        }) {
            return Err(CoreError::conflict(
                "collected problem version, predecessor or library entry already exists",
            ));
        }
        versions.insert(v.id.clone(), v.clone());
        Ok(())
    }
    async fn attach_target_check(
        &self,
        problem: &str,
        version: u32,
        check: &CuratedTargetCheck,
    ) -> CoreResult<()> {
        let mut versions = self.collected_problems.lock().await;
        let saved = versions
            .values_mut()
            .find(|v| v.delivery.problem_id == problem && v.delivery.version == version)
            .ok_or_else(|| {
                CoreError::not_found("collected problem version", format!("{problem}:{version}"))
            })?;
        if saved.target_check.is_none() {
            saved.target_check = Some(check.clone());
        }
        Ok(())
    }
    async fn list(
        &self,
        limit: u32,
        before: Option<String>,
    ) -> CoreResult<Listing<CollectedProblemVersion>> {
        let versions = self.collected_problems.lock().await;
        let mut current: BTreeMap<String, CollectedProblemVersion> = BTreeMap::new();
        for v in versions.values() {
            let entry = current.entry(v.key.clone()).or_insert_with(|| v.clone());
            if entry.delivery.version < v.delivery.version {
                *entry = v.clone();
            }
        }
        Ok(page(&current, limit, before, |_| true))
    }
}

#[async_trait]
impl MaterialsStore for MemoryStores {
    async fn load_lean4human_results(&self) -> CoreResult<Lean4HumanResults> {
        Ok(self.lean4human_results.lock().await.clone())
    }
    async fn replace_lean4human_results(
        &self,
        state: &Lean4HumanResults,
        expected: u64,
    ) -> CoreResult<()> {
        let mut saved = self.lean4human_results.lock().await;
        if saved.revision != expected || state.revision != expected + 1 {
            return Err(CoreError::conflict("external result state changed"));
        }
        saved.validate_successor(state)?;
        *saved = state.clone();
        Ok(())
    }

    async fn source_reading(&self, key: &str) -> CoreResult<Option<SourceReadingCache>> {
        Ok(self.source_readings.lock().await.get(key).cloned())
    }
    async fn insert_source_reading(
        &self,
        reading: &SourceReadingCache,
    ) -> CoreResult<SourceReadingCache> {
        let mut saved = self.source_readings.lock().await;
        if let Some(existing) = saved.get(&reading.key) {
            if !existing.equivalent(reading) {
                return Err(CoreError::conflict("immutable source reading differs"));
            }
            return Ok(existing.clone());
        }
        saved.insert(reading.key.clone(), reading.clone());
        Ok(reading.clone())
    }
    async fn load_prepared_targets(&self) -> CoreResult<PreparedTargetsSnapshot> {
        Ok(self.prepared_targets.lock().await.clone())
    }
    async fn replace_prepared_targets(
        &self,
        snapshot: &PreparedTargetsSnapshot,
        expected: u64,
    ) -> CoreResult<()> {
        let mut saved = self.prepared_targets.lock().await;
        if snapshot.revision != expected + 1 {
            return Err(CoreError::invalid("invalid prepared target revision"));
        }
        if saved.revision != expected {
            return Err(CoreError::StaleRevision {
                kind: "prepared paper targets",
                id: "index".into(),
            });
        }
        *saved = snapshot.clone();
        Ok(())
    }
    async fn has_shared_request(&self, request: u64) -> CoreResult<bool> {
        Ok(self
            .shared_requests
            .lock()
            .await
            .requests
            .iter()
            .any(|r| r.number == request))
    }
    async fn request_discussion(
        &self,
        request: u64,
        before: Option<String>,
    ) -> CoreResult<Listing<RequestDiscussionComment>> {
        let rows: BTreeMap<_, _> = self
            .request_discussion
            .lock()
            .await
            .values()
            .filter(|c| c.request == request)
            .map(|c| (c.id.clone(), c.clone()))
            .collect();
        Ok(page(&rows, 50, before, |_| true))
    }
    async fn post_request_discussion(
        &self,
        key: &str,
        comment: &RequestDiscussionComment,
    ) -> CoreResult<RequestDiscussionComment> {
        let mut rows = self.request_discussion.lock().await;
        if let Some(saved) = rows.get(key) {
            if saved.body != comment.body {
                return Err(CoreError::conflict("discussion retry body changed"));
            }
            return Ok(saved.clone());
        }
        rows.insert(key.into(), comment.clone());
        Ok(comment.clone())
    }

    async fn load_shared_requests(&self) -> CoreResult<SharedRequestsSnapshot> {
        Ok(self.shared_requests.lock().await.clone())
    }
    async fn load_paper_targets(&self) -> CoreResult<PaperTargetsSnapshot> {
        Ok(self.paper_targets.lock().await.clone())
    }
    async fn replace_paper_targets(
        &self,
        snapshot: &PaperTargetsSnapshot,
        expected: u64,
    ) -> CoreResult<()> {
        let mut saved = self.paper_targets.lock().await;
        if snapshot.revision != expected + 1 || saved.revision != expected {
            return Err(CoreError::StaleRevision {
                kind: "paper proof targets",
                id: "index".into(),
            });
        }
        *saved = snapshot.clone();
        Ok(())
    }
    async fn replace_shared_requests(
        &self,
        snapshot: &SharedRequestsSnapshot,
        expected: u64,
    ) -> CoreResult<()> {
        let mut saved = self.shared_requests.lock().await;
        if snapshot.revision != expected + 1 || saved.revision != expected {
            return Err(CoreError::StaleRevision {
                kind: "shared formalization requests",
                id: "index".into(),
            });
        }
        *saved = snapshot.clone();
        Ok(())
    }
    async fn load_materials(&self) -> CoreResult<MaterialsSidecar> {
        Ok(self.materials.lock().await.clone())
    }
    async fn replace_materials(&self, sidecar: &MaterialsSidecar, expected: u64) -> CoreResult<()> {
        let mut saved = self.materials.lock().await;
        if sidecar.revision != expected + 1 {
            return Err(CoreError::invalid("invalid materials revision"));
        }
        if saved.revision != expected {
            return Err(CoreError::StaleRevision {
                kind: "paper materials",
                id: "index".into(),
            });
        }
        *saved = sidecar.clone();
        Ok(())
    }
}

mod exploration;
