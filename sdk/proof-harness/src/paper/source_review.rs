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

/// The producer and protected admission use the same byte/scope validator.
/// This prepares a maintenance candidate, never an authenticated admission.
pub fn prepare(
    registry: &Registry,
    id: &str,
    proposal: &Value,
    audit: &Value,
    original: &str,
) -> Result<Value> {
    registry.validate()?;
    if !crate::component(id) || registry.targets.contains_key(id) {
        return Err("choose a new paper target ID; existing targets are preserved".into());
    }
    let target = checked_target(proposal, State::Ready)?;
    let lean = proposal["target"]["lean"]
        .as_str()
        .ok_or("missing Lean target")?;
    let validation = validate_packets(
        (&registry.repository, &registry.environment),
        id,
        &target,
        lean,
        proposal,
        audit,
        original,
    )?;
    let mut candidate = registry.clone();
    candidate.targets.insert(id.into(), target);
    candidate.validate()?;
    Ok(
        serde_json::json!({"validation": validation, "registry": candidate,
        "admitted": false, "proof_credit": false}),
    )
}

/// Pure profile read from the same pins used by owner installation.
pub fn preparation_profile(name: &str) -> Result<Value> {
    let foundation = install::profile(name.parse()?)?;
    let file_sha256: BTreeMap<_, _> = foundation
        .files
        .iter()
        .map(|(path, bytes)| (path.clone(), digest(bytes)))
        .collect();
    Ok(
        serde_json::json!({"schema":"mathesis.paper-preparation-profile.v1","profile":name,"environment":foundation.environment,"files":foundation.files,"file_sha256":file_sha256}),
    )
}

/// Validate the exact proposed target and independent audit before any registry
/// installation. This operation has no owner, registry, readiness or credit.
pub fn prepare_independent(
    repository: &str,
    profile: &Value,
    id: &str,
    proposal: &Value,
    audit: &Value,
    original: &str,
) -> Result<Value> {
    if !repository_name(repository) || !crate::component(id) {
        return Err("invalid source preparation repository or target identity".into());
    }
    let name = profile["profile"]
        .as_str()
        .ok_or("missing pinned preparation profile")?;
    if *profile != preparation_profile(name)? {
        return Err("saved preparation profile differs from pinned checker files".into());
    }
    let environment: Environment =
        serde_json::from_value(profile["environment"].clone()).map_err(|e| e.to_string())?;
    let target = checked_target(proposal, State::Preparing)?;
    let lean = proposal["target"]["lean"]
        .as_str()
        .ok_or("missing Lean target")?;
    let validation = validate_packets(
        (repository, &environment),
        id,
        &target,
        lean,
        proposal,
        audit,
        original,
    )?;
    Ok(
        serde_json::json!({"validation":validation,"state":if audit["disposition"] == "supported" {"prepared"} else {"requires_source_revision"},"target_digest":target.target_digest,"admitted":false,"proof_credit":false}),
    )
}

fn checked_target(proposal: &Value, state: State) -> Result<Target> {
    let review: Review = serde_json::from_value(proposal["review_scope"].clone())
        .map_err(|e| format!("incomplete paper review scope: {e}"))?;
    if review.evidence.is_some() {
        return Err("preparation cannot supply owner admission evidence".into());
    }
    let reading = ["en", "zh"]
        .into_iter()
        .map(|locale| {
            let row = &proposal["reading"][locale];
            Ok((
                locale.to_owned(),
                Reading {
                    title: row["title"].as_str().ok_or("missing target title")?.into(),
                    statement: row["statement"]
                        .as_str()
                        .ok_or("missing target statement")?
                        .into(),
                    value: ["motivation", "contribution", "credit"]
                        .into_iter()
                        .map(|field| {
                            row[field]
                                .as_str()
                                .ok_or_else(|| "missing useful target reading".to_owned())
                        })
                        .collect::<Result<Vec<_>>>()?
                        .join("\n\n"),
                },
            ))
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    let target = Target {
        kind: serde_json::from_value(proposal["kind"].clone()).map_err(|e| e.to_string())?,
        state,
        source: serde_json::from_value(proposal["source"].clone()).map_err(|e| e.to_string())?,
        target_digest: proposal["target"]["target_digest"]
            .as_str()
            .ok_or("missing target digest")?
            .into(),
        reading,
        review: Some(review),
        request_alias: None,
    };
    target.validate()?;
    let lean = proposal["target"]["lean"]
        .as_str()
        .ok_or("missing Lean target")?;
    target.check_lean(lean)?;
    Ok(target)
}

fn validate_packets(
    origin: (&str, &Environment),
    id: &str,
    target: &Target,
    lean: &str,
    proposal: &Value,
    audit: &Value,
    original: &str,
) -> Result<Value> {
    let (repository, environment) = origin;
    let review = target
        .review
        .as_ref()
        .ok_or("missing independent source review")?;
    if proposal["schema"] != "mathesis.paper-target-proposal.v1"
        // Registry repository is semantic origin, including after a separately
        // authenticated same-repository location change. Never rewrite packets.
        || proposal["repository"] != repository
        || proposal["target_id"] != id
        || proposal["source"] != serde_json::to_value(&target.source).map_err(|e| e.to_string())?
        || proposal["kind"] != serde_json::to_value(&target.kind).map_err(|e| e.to_string())?
        || proposal["target"]["lean"] != lean
        || proposal["target"]["target_digest"] != target.target_digest
        || proposal["environment"]
            != serde_json::to_value(environment).map_err(|e| e.to_string())?
        || proposal["review_scope"] != scope(review)?
        || proposal["producer_operation"] != review.preparer
        || audit["reviewer_operation"] != review.reviewer
        || digest(original) != target.source.sha256
        || original.len() > SOURCE_CAP
    {
        return Err(
            "source review does not cover the exact manuscript, target, profile and review scope"
                .into(),
        );
    }
    let names = crate::preparation::source_names(proposal)?;
    if names.len() != 1 {
        return Err("paper source review must cover the exact original manuscript member".into());
    }
    crate::preparation::validate(
        proposal,
        audit,
        &BTreeMap::from([(names[0].clone(), original.to_owned())]),
    )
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
    if audit["disposition"] != "supported" {
        return Err("source audit requires revision before owner admission".into());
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
    validate_packets(
        (&registry.repository, &registry.environment),
        id,
        target,
        lean,
        &proposal,
        &audit,
        &original,
    )?;
    Ok(())
}

#[cfg(test)]
mod preflight_tests {
    use super::*;
    use serde_json::json;
    const ORIGINAL: &str = include_str!("../../tests/fixtures/paper/source.md");
    const LEAN: &str = include_str!("../../tests/fixtures/paper/add-zero.lean");

    fn fixture() -> (Registry, Value, Value) {
        let mut registry: Registry =
            serde_json::from_str(include_str!("../../tests/fixtures/paper/targets.json")).unwrap();
        let target = registry.targets.remove("add-zero").unwrap();
        registry.primary = None;
        let mut proposal = json!({"schema":"mathesis.paper-target-proposal.v1","repository":registry.repository,
            "target_id":"add-zero","source":target.source,"source_digest":target.source.sha256,"kind":target.kind,
            "producer_operation":"fixture-preparer","environment":registry.environment,
            "target":{"lean":LEAN,"state":"preparing","target_digest":digest(LEAN)},
            "review_scope":scope(target.review.as_ref().unwrap()).unwrap(),
            "sources":{"source.md":{"sha256":digest(ORIGINAL)}},
            "clauses":[{"id":"written","source":"source.md","excerpt":ORIGINAL,"lean_fragment":"wishpool_target_prop"}]});
        for locale in ["en", "zh"] {
            proposal["reading"][locale] = json!({"title":target.reading[locale].title,
                "statement":ORIGINAL,"motivation":ORIGINAL,"credit":ORIGINAL,"contribution":ORIGINAL});
        }
        let mut audit = json!({"schema":"mathesis.paper-target-audit.v1","repository":registry.repository,
            "target_id":"add-zero","source_digest":digest(ORIGINAL),"proposal_digest":digest(&crate::preparation::packed(&proposal).unwrap()),
            "reviewer_operation":"fixture-reviewer","disposition":"supported","omitted_source_clauses":[],
            "source_completeness_argument":ORIGINAL.repeat(2),"clauses":[{"clause":"written","verdict":"matches"}]});
        for field in [
            "quantifiers",
            "definitions",
            "hypotheses",
            "conclusion",
            "boundary_cases",
            "nonvacuity",
            "dependencies",
            "scope_and_credit",
        ] {
            audit["clauses"][0][field] = json!(ORIGINAL);
        }
        (registry, proposal, audit)
    }

    #[test]
    fn independently_prepared_target_has_pinned_source_and_profile_without_registry() {
        let (registry, proposal, audit) = fixture();
        let profile = preparation_profile("mathlib").unwrap();
        let result = prepare_independent(
            &registry.repository,
            &profile,
            "add-zero",
            &proposal,
            &audit,
            ORIGINAL,
        )
        .unwrap();
        assert_eq!(result["state"], "prepared");
        assert_eq!(result["target_digest"], digest(LEAN));
        assert_eq!(result["admitted"], false);
        assert_eq!(result["proof_credit"], false);
        assert!(result.get("registry").is_none());
        let mut altered = profile.clone();
        altered["files"]["lean-toolchain"] = json!("another toolchain");
        assert!(
            prepare_independent(
                &registry.repository,
                &altered,
                "add-zero",
                &proposal,
                &audit,
                ORIGINAL
            )
            .is_err()
        );
        assert!(
            prepare_independent(
                &registry.repository,
                &profile,
                "add-zero",
                &proposal,
                &audit,
                "modified source"
            )
            .is_err()
        );
    }

    #[test]
    fn preflight_is_repeatable_and_never_authenticates_an_owner_or_grants_credit() {
        let (registry, proposal, audit) = fixture();
        let first = prepare(&registry, "add-zero", &proposal, &audit, ORIGINAL).unwrap();
        assert_eq!(
            first,
            prepare(&registry, "add-zero", &proposal, &audit, ORIGINAL).unwrap()
        );
        assert_eq!(
            first["validation"]["state"],
            "awaiting_pinned_elaboration_and_owner_review"
        );
        assert_eq!(first["admitted"], false);
        assert_eq!(first["proof_credit"], false);
        assert!(first["registry"]["targets"]["add-zero"]["review"]["evidence"].is_null());
        let candidate: Registry = serde_json::from_value(first["registry"].clone()).unwrap();
        assert!(prepare(&candidate, "add-zero", &proposal, &audit, ORIGINAL).is_err());
    }

    #[test]
    fn drift_weakening_and_vacuity_cannot_reuse_the_original_audit() {
        let (registry, mut proposal, audit) = fixture();
        assert!(
            prepare(
                &registry,
                "add-zero",
                &proposal,
                &audit,
                &format!("{ORIGINAL} changed source")
            )
            .is_err()
        );
        for lean in [
            "import Mathlib\ndef wishpool_target_prop : Prop := True\n",
            "import Mathlib\ndef wishpool_target_prop : Prop := ∀ n : Nat, False → n + 0 = n\n",
        ] {
            proposal["target"]["lean"] = json!(lean);
            proposal["target"]["target_digest"] = json!(digest(lean));
            proposal["review_scope"]["target_digest"] = json!(digest(lean));
            assert!(prepare(&registry, "add-zero", &proposal, &audit, ORIGINAL).is_err());
        }
    }

    #[test]
    fn independent_audit_revision_and_missing_nonvacuity_are_explicit() {
        let (registry, proposal, mut audit) = fixture();
        audit["disposition"] = json!("revise");
        audit["clauses"][0]["verdict"] = json!("gap");
        audit["omitted_source_clauses"] = json!(["A source hypothesis needs correction."]);
        assert_eq!(
            prepare(&registry, "add-zero", &proposal, &audit, ORIGINAL).unwrap()["validation"]["state"],
            "requires_source_revision"
        );
        audit["clauses"][0]["nonvacuity"] = json!("");
        assert!(prepare(&registry, "add-zero", &proposal, &audit, ORIGINAL).is_err());
        let (_, _, mut audit) = fixture();
        audit["reviewer_operation"] = proposal["producer_operation"].clone();
        assert!(prepare(&registry, "add-zero", &proposal, &audit, ORIGINAL).is_err());
    }
}
