use super::App;
use crate::ports::Listing;
use crate::{CoreError, CoreResult, model::*};
use sha2::{Digest, Sha256};

fn valid_login(login: &str) -> bool {
    !login.is_empty()
        && login.len() <= 100
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-[]".contains(&b))
}
fn valid_person(person: &RequestContributor) -> bool {
    person.id.is_none_or(|id| id > 0)
        && valid_login(&person.login)
        && person.url == format!("https://github.com/{}", person.login)
        && (!person.login.ends_with("[bot]") || person.agent)
}
fn safe_link(value: &str, prefix: &str) -> bool {
    value.len() <= 2048
        && value
            .strip_prefix(prefix)
            .is_some_and(|tail| !tail.is_empty())
        && !value
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "?<>\"".contains(c))
}
fn valid_revision(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit())
}
fn submitted_proof(value: &str) -> bool {
    let prefix = format!("https://github.com/{PROOF_REPOSITORY}/blob/");
    let Some(rest) = value.strip_prefix(&prefix) else {
        return false;
    };
    let parts: Vec<_> = rest.split('/').collect();
    parts.len() == 4
        && valid_revision(parts[0])
        && parts[1] == "proofs"
        && !parts[2].is_empty()
        && parts[2].len() <= 100
        && parts[2]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        && parts[3] == "Solution.lean"
}
fn valid_target(target: &PreparedRequestTarget) -> bool {
    let review = &target.review;
    !target.id.is_empty()
        && target.id.len() <= 100
        && target
            .id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        && valid_revision(&target.revision)
        && target.lean.len() <= 800_000
        && (target.lean.starts_with("import Mathlib\n")
            || target.lean.starts_with("import Mathlib."))
        && target.target_digest == format!("{:x}", Sha256::digest(target.lean.as_bytes()))
        && valid_toolchain(&target.toolchain)
        && safe_link(&target.source_url, "https://")
        && valid_login(&review.reviewer)
        && [
            &review.source_statement,
            &review.definitions,
            &review.hypotheses,
            &review.conclusion,
            &review.correspondence,
            &review.scope,
        ]
        .iter()
        .all(|s| !s.trim().is_empty() && s.len() <= 30_000)
}

fn valid_toolchain(toolchain: &str) -> bool {
    toolchain
        .split_once(", Mathlib ")
        .is_some_and(|(lean, mathlib)| {
            lean.starts_with("leanprover/lean4:v")
                && lean.len() < 100
                && !lean.chars().any(char::is_whitespace)
                && valid_revision(mathlib)
        })
}

impl App {
    pub async fn shared_formalization_requests(&self) -> CoreResult<SharedRequestsSnapshot> {
        let mut snapshot = self.ports.materials.load_shared_requests().await?;
        for row in &mut snapshot.requests {
            row.comments.retain(|c| !request_command_only(&c.body));
            if row.current_priority().is_none() {
                row.priority = None;
            }
        }
        snapshot.requests.sort_by(compare_shared_requests);
        Ok(snapshot)
    }

    pub async fn request_discussion(
        &self,
        request: u64,
        before: Option<String>,
    ) -> CoreResult<Listing<RequestDiscussionComment>> {
        if before
            .as_ref()
            .is_some_and(|s| s.len() > 40 || uuid::Uuid::parse_str(s).is_err())
        {
            return Err(CoreError::invalid("invalid discussion cursor"));
        }
        if !self.ports.materials.has_shared_request(request).await? {
            return Err(CoreError::not_found("shared request", request.to_string()));
        }
        self.ports
            .materials
            .request_discussion(request, before)
            .await
    }

    pub async fn post_request_discussion(
        &self,
        caller: &Caller,
        request: u64,
        input: NewRequestDiscussionComment,
    ) -> CoreResult<RequestDiscussionComment> {
        let person = self
            .ports
            .people
            .get(&caller.person)
            .await?
            .ok_or(CoreError::Unauthenticated)?;
        let body = input.body.trim();
        if body.is_empty()
            || body.len() > 20_000
            || body
                .chars()
                .any(|c| c.is_control() && !['\n', '\r', '\t'].contains(&c))
            || request_command_only(body)
        {
            return Err(CoreError::invalid(
                "write a mathematical discussion comment of 1–20000 UTF-8 bytes",
            ));
        }
        if uuid::Uuid::parse_str(&input.nonce).is_err() || input.nonce.len() != 36 {
            return Err(CoreError::invalid("invalid discussion retry nonce"));
        }
        if !self.ports.materials.has_shared_request(request).await? {
            return Err(CoreError::not_found("shared request", request.to_string()));
        }
        let key = format!(
            "{request}:{:x}",
            Sha256::digest(format!("{}\n{}", caller.person, input.nonce).as_bytes())
        );
        let comment = RequestDiscussionComment {
            id: crate::ids::new_uuid(),
            request,
            author: RequestDiscussionAuthor {
                person: person.id,
                display_name: person.display_name,
            },
            body: body.into(),
            created_at: self.ports.clock.now(),
        };
        self.ports
            .materials
            .post_request_discussion(&key, &comment)
            .await
    }

    pub async fn replace_shared_formalization_requests(
        &self,
        snapshot: &SharedRequestsSnapshot,
        expected: u64,
    ) -> CoreResult<()> {
        if snapshot.requests.len() > 10_000
            || snapshot
                .observed_at
                .is_none_or(|at| at > self.ports.clock.now() + chrono::Duration::minutes(5))
        {
            return Err(CoreError::invalid("invalid shared request snapshot"));
        }
        let mut seen = std::collections::BTreeSet::new();
        for request in &snapshot.requests {
            if request.number == 0
                || !seen.insert(request.number)
                || request.url
                    != format!(
                        "https://github.com/{REQUEST_REPOSITORY}/issues/{}",
                        request.number
                    )
                || !["open", "claimed", "merged", "closed"].contains(&request.state.as_str())
                || request.title.trim().is_empty()
                || request.title.len() > 1024
                || request.body.len() > 262_144
                || request.comments.len() > 10_000
                || !valid_login(&request.requested_by)
                || request.claimants.len() > 100
                || request.completions.len() > 100
                || request.claimants.iter().any(|p| !valid_person(p))
                || (request.state == "merged") == request.completions.is_empty()
                || (request.state == "claimed" && request.claimants.is_empty())
                || (request.state == "open" && !request.claimants.is_empty())
                || request
                    .paper_repository
                    .as_ref()
                    .is_some_and(|url| !safe_link(url, "https://github.com/mathesis-papers/"))
                || request.lean_source.as_ref().is_some_and(|url| {
                    !safe_link(
                        url,
                        "https://github.com/the-omega-institute/trureturing/blob/",
                    ) && !submitted_proof(url)
                })
                || (request.lean_source.as_deref().is_some_and(submitted_proof)
                    && request.contribution_target.is_some())
                || request.contribution_target.as_ref().is_some_and(|target| {
                    !valid_target(target) || !["open", "claimed"].contains(&request.state.as_str())
                })
                || request.admitted_target.as_ref().is_some_and(|binding| {
                    binding.request_source_digest != request.source_digest
                        || binding.request_source_digest.len() != 64
                        || !binding
                            .request_source_digest
                            .bytes()
                            .all(|b| b.is_ascii_hexdigit())
                        || binding.target_digest.len() != 64
                        || !binding.target_digest.bytes().all(|b| b.is_ascii_hexdigit())
                        || !safe_link(&binding.source_url, "https://")
                        || binding
                            .toolchain
                            .as_deref()
                            .is_some_and(|pin| !valid_toolchain(pin))
                        || request.contribution_target.as_ref().is_some_and(|target| {
                            target.request_source_digest.as_deref()
                                != Some(binding.request_source_digest.as_str())
                                || target.target_digest != binding.target_digest
                                || target.source_url != binding.source_url
                                || binding
                                    .toolchain
                                    .as_ref()
                                    .is_some_and(|pin| pin != &target.toolchain)
                        })
                })
            {
                return Err(CoreError::invalid(
                    "invalid canonical formalization request",
                ));
            }
            let mut comment_ids = std::collections::BTreeSet::new();
            for comment in &request.comments {
                if comment.id == 0
                    || !comment_ids.insert(comment.id)
                    || !valid_person(&comment.author)
                    || comment.body.len() > 262_144
                    || comment.updated_at < comment.created_at
                {
                    return Err(CoreError::invalid("invalid shared request comment"));
                }
            }
            for completion in &request.completions {
                let number = completion
                    .url
                    .strip_prefix("https://github.com/the-omega-institute/trureturing/pull/");
                if !number.is_some_and(|n| n.parse::<u64>().is_ok_and(|n| n > 0))
                    || !valid_person(&completion.contributor)
                    || (completion.ranked
                        && (completion
                            .contributor
                            .login
                            .eq_ignore_ascii_case(&request.requested_by)))
                    || snapshot
                        .observed_at
                        .is_some_and(|at| completion.merged_at > at)
                    || completion.revision.len() != 40
                    || !completion.revision.bytes().all(|b| b.is_ascii_hexdigit())
                    || completion.paper_export.as_ref().is_some_and(|origin| {
                        !origin.valid() || completion.ranked || completion.proof_origin.is_some()
                    })
                    || completion.proof_origin.as_ref().is_some_and(|origin| {
                        !origin
                            .url
                            .strip_prefix("https://github.com/mathesis-papers/contribute/pull/")
                            .is_some_and(|n| n.parse::<u64>().is_ok_and(|n| n > 0))
                            || !valid_revision(&origin.revision)
                            || !valid_person(&origin.integrator)
                            || origin.receipt_url != format!("https://github.com/{PROOF_REPOSITORY}/releases/tag/proof-pr-{}-{}",origin.url.rsplit('/').next().unwrap_or_default(),origin.revision)
                    })
                {
                    return Err(CoreError::invalid("invalid request completion evidence"));
                }
            }
        }
        self.ports
            .materials
            .replace_shared_requests(snapshot, expected)
            .await
    }
}
