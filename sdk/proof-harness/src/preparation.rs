//! Shared bounded preparation evidence contract for producer preflight and
//! protected admission. These checks fence evidence; they never prove semantics.
use super::{Result, reviewed_text};
use crate::paper::policy::{audit_completeness, audit_reason, audit_verdict};
use mathesis_verifier::digest;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub fn packed(value: &Value) -> Result<String> {
    Ok(format!(
        "{}\n",
        serde_json::to_string_pretty(value).map_err(|e| e.to_string())?
    ))
}
fn require(ok: bool, message: &str) -> Result<()> {
    if ok { Ok(()) } else { Err(message.into()) }
}
fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value[key]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("missing {key}"))
}
fn hex(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn source_names(proposal: &Value) -> Result<Vec<String>> {
    let sources = proposal["sources"]
        .as_object()
        .filter(|s| !s.is_empty() && s.len() <= 16)
        .ok_or("missing exact source documents")?;
    sources
        .keys()
        .map(|name| {
            require(
                name.len() <= 100
                    && name.split_once('.').is_some_and(|(stem, ext)| {
                        !stem.is_empty()
                            && stem
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                            && ["tex", "txt", "md"].contains(&ext)
                    }),
                "unsafe preparation source path",
            )?;
            Ok(name.clone())
        })
        .collect()
}

pub fn reading(proposal: &Value) -> Result<()> {
    for locale in ["en", "zh"] {
        for field in ["statement", "motivation", "credit", "contribution"] {
            require(
                proposal["reading"][locale][field]
                    .as_str()
                    .is_some_and(|s| s.trim().len() >= 20 && s.len() <= 30_000 && reviewed_text(s)),
                "missing complete bilingual mathematical reading",
            )?;
        }
    }
    Ok(())
}

/// Field errors start with a JSON Pointer relative to the submitted packet.
/// Other preparation failures have no corresponding request field.
pub fn diagnostic_path(diagnostic: &str) -> Option<&str> {
    let (path, _) = diagnostic.split_once(": ")?;
    path.starts_with("/audit/").then_some(path)
}

pub fn validate(
    proposal: &Value,
    audit: &Value,
    opened: &BTreeMap<String, String>,
) -> Result<Value> {
    let paper = proposal["schema"] == "mathesis.paper-target-proposal.v1";
    require(
        (proposal["schema"] == "mathesis.target-proposal.v1"
            && audit["schema"] == "mathesis.target-audit.v1")
            || (paper && audit["schema"] == "mathesis.paper-target-audit.v1"),
        "unsupported preparation contract",
    )?;
    require(
        packed(proposal)?.len() <= 512 * 1024 && packed(audit)?.len() <= 512 * 1024,
        "preparation artifact exceeds bound",
    )?;
    let source_digest = string(proposal, "source_digest")?;
    if paper {
        require(
            crate::paper::repository_name(string(proposal, "repository")?)
                && crate::component(string(proposal, "target_id")?)
                && proposal["request"].is_null()
                && audit["request"].is_null()
                && proposal["source"]["sha256"] == source_digest
                && audit["repository"] == proposal["repository"]
                && audit["target_id"] == proposal["target_id"],
            "stale paper preparation identity",
        )?;
    } else {
        let request = proposal["request"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or("invalid request")?;
        require(
            audit["request"] == proposal["request"]
                && proposal["target"]["request"] == proposal["request"]
                && proposal["target"]["request_source_digest"] == proposal["source_digest"]
                && proposal["target_id"] == format!("request-{request}"),
            "stale canonical input",
        )?;
    }
    require(
        hex(source_digest, 64) && audit["source_digest"] == proposal["source_digest"],
        "stale canonical input",
    )?;
    require(
        proposal["target"]["state"] == "preparing",
        "unsafe target ID or state",
    )?;
    let lean = string(&proposal["target"], "lean")?;
    require(
        lean.len() <= 800_000 && proposal["target"]["target_digest"] == digest(lean),
        "changed Lean proposition",
    )?;
    require(
        audit["proposal_digest"] == digest(&packed(proposal)?),
        "audit covers another proposal",
    )?;
    require(
        string(proposal, "producer_operation")? != string(audit, "reviewer_operation")?,
        "correspondence audit must be a separate operation",
    )?;
    require(
        ["supported", "revise"].contains(&string(audit, "disposition")?),
        "audit has no explicit disposition",
    )?;
    require(
        proposal["environment"]["lean_toolchain"] == "leanprover/lean4:v4.35.0"
            && proposal["environment"]["mathlib_revision"]
                == "56a005855ea17e0b0958f73ec801ae140b0a1679",
        "unsupported public profile",
    )?;
    reading(proposal)?;
    source_names(proposal)?;
    require(
        opened.values().all(|s| s.len() <= 2 * 1024 * 1024),
        "source exceeds bound",
    )?;
    let clauses = proposal["clauses"]
        .as_array()
        .filter(|c| !c.is_empty() && c.len() <= 128)
        .ok_or("missing source clauses")?;
    let rows = audit["clauses"]
        .as_array()
        .filter(|c| c.len() == clauses.len())
        .ok_or("/audit/clauses: provide one finding per proposal clause")?;
    let ids: BTreeSet<_> = clauses.iter().filter_map(|c| c["id"].as_str()).collect();
    if ids.len() != clauses.len()
        || ids.iter().any(|s| s.trim().is_empty())
        || rows
            .iter()
            .filter_map(|r| r["clause"].as_str())
            .collect::<BTreeSet<_>>()
            != ids
        || (audit["disposition"] == "supported"
            && audit["omitted_source_clauses"] != serde_json::json!([]))
    {
        return Err("source audit must account for the complete requested statement".into());
    }
    if !audit_completeness(
        audit["source_completeness_argument"]
            .as_str()
            .map_or(0, str::len),
    ) {
        return Err("/audit/source_completeness_argument: explain coverage of the complete statement in a string of at least 100 UTF-8 bytes".into());
    }
    let sources = proposal["sources"]
        .as_object()
        .filter(|s| !s.is_empty() && s.len() <= 16)
        .ok_or("missing exact source documents")?;
    if sources.keys().collect::<BTreeSet<_>>() != opened.keys().collect::<BTreeSet<_>>() {
        return Err("source set differs".into());
    }
    for (name, descriptor) in sources {
        let source = opened.get(name).ok_or("missing source bytes")?;
        if descriptor["sha256"].as_str() != Some(digest(source).as_str()) {
            return Err("source bytes differ".into());
        }
    }
    for clause in clauses {
        let source = clause["source"]
            .as_str()
            .and_then(|k| opened.get(k))
            .ok_or("missing clause source")?;
        if clause["excerpt"]
            .as_str()
            .is_none_or(|s| s.is_empty() || !source.contains(s))
            || clause["lean_fragment"]
                .as_str()
                .is_none_or(|s| s.is_empty() || !lean.contains(s))
        {
            return Err("source clause is not anchored to source and Lean bytes".into());
        }
    }
    let supported = audit["disposition"] == "supported";
    for (index, row) in rows.iter().enumerate() {
        if !audit_verdict(
            supported,
            row["verdict"] == "matches",
            row["verdict"] == "gap",
        ) {
            return Err(format!(
                "/audit/clauses/{index}/verdict: expected matches for supported, matches or gap for revise"
            ));
        }
        for key in [
            "quantifiers",
            "definitions",
            "hypotheses",
            "conclusion",
            "boundary_cases",
            "nonvacuity",
            "dependencies",
            "scope_and_credit",
        ] {
            let Some(reason) = row[key].as_str() else {
                return Err(format!(
                    "/audit/clauses/{index}/{key}: expected a string explaining the mathematical reasoning"
                ));
            };
            if !audit_reason(reason.trim().len(), reviewed_text(reason)) {
                return Err(format!(
                    "/audit/clauses/{index}/{key}: provide mathematical reasoning with at least 30 UTF-8 bytes after trimming, at most 30000 bytes before trimming and no NUL"
                ));
            }
        }
    }
    Ok(
        json!({"state":if audit["disposition"] == "supported" { "awaiting_pinned_elaboration_and_owner_review" } else { "requires_source_revision" }, "proposal_digest":digest(&packed(proposal)?), "audit_digest":digest(&packed(audit)?), "target_digest":proposal["target"]["target_digest"]}),
    )
}

pub fn request_markdown(value: &Value) -> Result<String> {
    require(
        value["schema"] == "mathesis.formalization-request.v1",
        "unsupported request contract",
    )?;
    let source = &value["source"];
    for key in [
        "url",
        "revision",
        "sha256",
        "locator",
        "authors",
        "prior_credit",
    ] {
        string(source, key)?;
    }
    require(
        hex(string(source, "sha256")?, 64),
        "source needs actual SHA-256",
    )?;
    string(value, "title")?;
    let mut parts = vec!["## Exact mathematical statement".to_owned()];
    for field in [
        "definitions",
        "domains",
        "quantifiers",
        "hypotheses",
        "conclusions",
        "boundary_cases",
    ] {
        let text = string(&value["statement"], field)?;
        let label = field.replace('_', " ");
        parts.push(format!("### {}{}", label[..1].to_uppercase(), &label[1..]));
        parts.push(text.into());
    }
    parts.extend([
        "## Why formalize it".into(),
        string(&value["value"], "why")?.into(),
        string(&value["value"], "proof_contribution")?.into(),
        "## Source and exact location".into(),
    ]);
    parts.push(
        source
            .as_object()
            .ok_or("invalid source")?
            .iter()
            .map(|(k, v)| {
                Ok(format!(
                    "- {k}: {}",
                    v.as_str().ok_or("invalid source field")?
                ))
            })
            .collect::<Result<Vec<_>>>()?
            .join("\n"),
    );
    parts.push("## Existing evidence and dependencies".into());
    require(value["evidence"].is_array(), "missing evidence array")?;
    parts.push(serde_json::to_string_pretty(&value["evidence"]).map_err(|e| e.to_string())?);
    for (key, heading) in [
        ("dependencies", ""),
        (
            "existing_requests",
            "## Existing canonical requests checked",
        ),
    ] {
        if !heading.is_empty() {
            parts.push(heading.into());
        }
        parts.push(
            value[key]
                .as_array()
                .ok_or("missing request comparison/dependencies")?
                .iter()
                .map(|v| {
                    v.as_str()
                        .ok_or_else(|| "invalid request comparison/dependency".into())
                })
                .collect::<Result<Vec<_>>>()?
                .join("\n"),
        );
    }
    parts.extend(["## Contribution route".into(), "Discuss and claim this canonical issue. A proof submission opens only after the complete fixed target passes separate source audit, pinned elaboration and protected maintainer review.".into(), "<!-- mathesis-formalization-request:v1 -->".into()]);
    let body = parts.join("\n\n");
    require(
        body.len() <= 60000,
        "request body exceeds bounded registration format",
    )?;
    Ok(body)
}

pub fn decide(input: &Value) -> Result<Value> {
    require(
        input["schema"] == "mathesis.preparation-check.v1",
        "unsupported preparation checker",
    )?;
    match string(input, "action")? {
        "paper-registry" => {
            let registry: crate::paper::Registry =
                serde_json::from_value(input["registry"].clone()).map_err(|e| e.to_string())?;
            registry.validate()?;
            Ok(json!({"validated":true}))
        }
        "paper-preparation-profile" => {
            crate::paper::source_review::preparation_profile(string(input, "profile")?)
        }
        "paper-validate-independent" => crate::paper::source_review::prepare_independent(
            string(input, "repository")?,
            &input["profile"],
            string(input, "target_id")?,
            &input["proposal"],
            &input["audit"],
            string(input, "source")?,
        ),
        "paper-validate" => {
            let registry: crate::paper::Registry =
                serde_json::from_value(input["registry"].clone()).map_err(|e| e.to_string())?;
            crate::paper::source_review::prepare(
                &registry,
                string(input, "target_id")?,
                &input["proposal"],
                &input["audit"],
                string(input, "source")?,
            )
        }
        "source-bindings" => Ok(
            json!({"bindings":mathesis_verifier::source_binding::resolve(
            &input["registry"], input.get("evidence").filter(|v| !v.is_null())
        )?}),
        ),
        "request" => Ok(json!({"body":request_markdown(&input["value"])?})),
        "reading" => {
            reading(&input["proposal"])?;
            Ok(json!({"validated":true}))
        }
        "priority" => {
            crate::priority::validate(
                &input["registry"],
                input.get("evidence").filter(|v| !v.is_null()),
                &input["priority"],
            )?;
            Ok(json!({"validated":true}))
        }
        "validate" => {
            let record = &input["record"];
            require(
                record["request_kind"] == "formalization" && record["state"] == "preparing",
                "not an unprepared proof request",
            )?;
            require(
                record["request"] == input["proposal"]["request"]
                    && record["source_digest"] == input["proposal"]["source_digest"],
                "stale canonical input",
            )?;
            let sources: BTreeMap<String, String> =
                serde_json::from_value(input["sources"].clone())
                    .map_err(|_| "invalid source byte transport")?;
            validate(&input["proposal"], &input["audit"], &sources)
        }
        _ => Err("unsupported preparation action".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn fixture() -> (Value, Value, BTreeMap<String, String>) {
        let source =
            "A bounded transport fixture; this is not mathematical correspondence evidence.";
        let lean = "import Mathlib\ndef wishpool_target_prop : Prop := True\n";
        let mut proposal = json!({"schema":"mathesis.target-proposal.v1", "request":1, "source_digest":"a".repeat(64), "target_id":"request-1", "producer_operation":"author-fixture", "target":{"state":"preparing", "request":1,"request_source_digest":"a".repeat(64),"lean":lean,"target_digest":digest(lean)}, "environment":{"lean_toolchain":"leanprover/lean4:v4.35.0", "mathlib_revision":"56a005855ea17e0b0958f73ec801ae140b0a1679"}, "sources":{"source.txt":{"sha256":digest(source)}}, "clauses":[{"id":"all","source":"source.txt","excerpt":source,"lean_fragment":"True"}]});
        for locale in ["en", "zh"] {
            for key in ["statement", "motivation", "credit", "contribution"] {
                proposal["reading"][locale][key] = source.into();
            }
        }
        let mut audit = json!({"schema":"mathesis.target-audit.v1", "request":1,"source_digest":"a".repeat(64),"proposal_digest":digest(&packed(&proposal).unwrap()),"reviewer_operation":"reviewer-fixture","disposition":"supported","omitted_source_clauses":[],"source_completeness_argument":source.repeat(2),"clauses":[{"clause":"all","verdict":"matches"}]});
        for key in [
            "quantifiers",
            "definitions",
            "hypotheses",
            "conclusion",
            "boundary_cases",
            "nonvacuity",
            "dependencies",
            "scope_and_credit",
        ] {
            audit["clauses"][0][key] = source.into();
        }
        (
            proposal,
            audit,
            BTreeMap::from([("source.txt".into(), source.into())]),
        )
    }
    #[test]
    fn audit_diagnostics_identify_the_submitted_field() {
        let (mut p, mut a, s) = fixture();
        let mut second = p["clauses"][0].clone();
        second["id"] = json!("second");
        p["clauses"].as_array_mut().unwrap().push(second);
        a["proposal_digest"] = digest(&packed(&p).unwrap()).into();
        a["clauses"][0]["clause"] = json!("second");
        let mut original = a["clauses"][0].clone();
        original["clause"] = json!("all");
        a["clauses"].as_array_mut().unwrap().push(original);
        for field in [
            "nonvacuity",
            "quantifiers",
            "definitions",
            "hypotheses",
            "conclusion",
            "boundary_cases",
            "dependencies",
            "scope_and_credit",
        ] {
            let mut bad = a.clone();
            let path = format!("/audit/clauses/1/{field}");
            bad["clauses"][1][field] = json!(format!("  {}ab ", "数".repeat(9)));
            let diagnostic = validate(&p, &bad, &s).unwrap_err();
            assert_eq!(
                diagnostic_path(&diagnostic),
                Some(path.as_str()),
                "{diagnostic}"
            );
            assert!(diagnostic.contains("30 UTF-8 bytes"));
            bad["clauses"][1][field] = json!("数".repeat(10));
            validate(&p, &bad, &s).unwrap();
            for invalid in ["x".repeat(30_001), format!("{}\0", "x".repeat(30))] {
                bad["clauses"][1][field] = json!(invalid);
                assert!(validate(&p, &bad, &s).unwrap_err().starts_with(&path));
            }
            bad["clauses"][1][field] = json!(42);
            assert!(validate(&p, &bad, &s).unwrap_err().starts_with(&path));
            bad["clauses"][1].as_object_mut().unwrap().remove(field);
            assert!(validate(&p, &bad, &s).unwrap_err().starts_with(&path));
        }
        a["source_completeness_argument"] = json!("x".repeat(99));
        assert!(
            validate(&p, &a, &s)
                .unwrap_err()
                .starts_with("/audit/source_completeness_argument")
        );
        a["source_completeness_argument"] = json!("x".repeat(100));
        validate(&p, &a, &s).unwrap();
        a["clauses"][0]["verdict"] = json!("gap");
        assert!(
            validate(&p, &a, &s)
                .unwrap_err()
                .starts_with("/audit/clauses/0/verdict")
        );
        assert_eq!(diagnostic_path("stale canonical input"), None);
    }

    #[test]
    fn producer_and_protected_admission_share_exact_source_and_audit_fences() {
        let (p, a, s) = fixture();
        assert_eq!(
            validate(&p, &a, &s).unwrap()["state"],
            "awaiting_pinned_elaboration_and_owner_review"
        );
        for mutation in [
            "source",
            "stale",
            "author",
            "unanchored",
            "omitted",
            "stale_target_digest",
            "reason",
            "unsupported",
            "duplicate",
        ] {
            let (mut p, mut a, mut s) = fixture();
            match mutation {
                "source" => s.get_mut("source.txt").unwrap().push('!'),
                "stale" => a["source_digest"] = "b".repeat(64).into(),
                "author" => a["reviewer_operation"] = p["producer_operation"].clone(),
                "unanchored" => {
                    p["clauses"][0]["excerpt"] = "invented source".into();
                    a["proposal_digest"] = digest(&packed(&p).unwrap()).into();
                }
                "omitted" => a["omitted_source_clauses"] = json!(["extra conclusion"]),
                "stale_target_digest" => {
                    p["target"]["lean"] =
                        "import Mathlib\ndef wishpool_target_prop : Prop := False → True".into()
                }
                "reason" => a["clauses"][0]["nonvacuity"] = "yes".into(),
                "unsupported" => a["clauses"][0]["verdict"] = "gap".into(),
                "duplicate" => {
                    let clause = p["clauses"][0].clone();
                    p["clauses"].as_array_mut().unwrap().push(clause);
                }
                _ => unreachable!(),
            }
            assert!(validate(&p, &a, &s).is_err(), "{mutation}");
        }
        let (p, mut a, s) = fixture();
        a["disposition"] = "revise".into();
        a["clauses"][0]["verdict"] = "gap".into();
        a["omitted_source_clauses"] = json!(["unresolved clause"]);
        assert!(validate(&p, &a, &s).is_ok());
    }
}

/// Stage already authored/audited source packets for the existing pinned
/// elaborator. Reads canonical GitHub issue JSON as data; caller owns freshness.
/// No registry, target admission, source review or proof receipt is created.
pub fn stage_candidate(
    packet: &std::path::Path,
    audit_file: &std::path::Path,
    canonical_file: &std::path::Path,
    environment_dir: &std::path::Path,
    destination: &std::path::Path,
) -> Result<()> {
    use std::fs;
    fn load(path: &std::path::Path, cap: usize) -> Result<Value> {
        let metadata = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
        require(
            metadata.is_file()
                && !metadata.file_type().is_symlink()
                && metadata.len() <= cap as u64,
            "unsafe or oversized candidate artifact",
        )?;
        serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())
    }
    let proposal = load(&packet.join("proposal.json"), 512 * 1024)?;
    let audit = load(audit_file, 512 * 1024)?;
    let canonical = load(canonical_file, 128 * 1024)?;
    require(
        canonical["state"] == "open"
            && canonical.get("pull_request").is_none()
            && canonical["number"] == proposal["request"]
            && canonical["title"]
                .as_str()
                .is_some_and(|s| s.starts_with("[Formalization]")),
        "candidate does not match an open canonical formalization issue",
    )?;
    let canonical_digest = mathesis_verifier::source_binding::canonical_digest(
        string(&canonical, "title")?,
        canonical["body"].as_str().ok_or("missing canonical body")?,
    );
    require(
        proposal["source_digest"] == canonical_digest,
        "candidate binds stale canonical issue bytes",
    )?;
    let mut sources = BTreeMap::new();
    for name in source_names(&proposal)? {
        let path = packet.join("sources").join(&name);
        let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        require(
            meta.is_file() && !meta.file_type().is_symlink() && meta.len() <= 2 * 1024 * 1024,
            "unsafe candidate source",
        )?;
        sources.insert(name, fs::read_to_string(path).map_err(|e| e.to_string())?);
    }
    validate(&proposal, &audit, &sources)?;
    require(
        audit["disposition"] == "supported",
        "source review requires revision; do not elaborate as supported candidate",
    )?;
    let environment = mathesis_verifier::Environment::read(environment_dir)?;
    require(
        environment.lean_toolchain == proposal["environment"]["lean_toolchain"]
            && environment.mathlib_revision == proposal["environment"]["mathlib_revision"]
            && environment.libraries.is_empty(),
        "candidate environment differs from protected Mathlib profile",
    )?;
    let mut files = BTreeMap::new();
    for name in crate::ENVIRONMENT_FILES {
        let source = fs::read_to_string(environment_dir.join(name)).map_err(|e| e.to_string())?;
        let expected = digest(&source);
        if let Some(recorded) = proposal["environment_files"].get(name) {
            require(
                *recorded == expected,
                "candidate environment-file binding differs",
            )?;
        }
        files.insert(name.to_string(), expected);
    }
    let lean = string(&proposal["target"], "lean")?;
    mathesis_verifier::validate_target(lean)?;
    require(
        !destination.exists(),
        "candidate staging destination must be absent",
    )?;
    fs::create_dir_all(destination).map_err(|e| e.to_string())?;
    let id = string(&proposal, "target_id")?;
    for (name, value) in [
        (
            "environment.json",
            serde_json::to_value(environment).map_err(|e| e.to_string())?,
        ),
        (
            "environment-files.json",
            serde_json::to_value(files).map_err(|e| e.to_string())?,
        ),
        (
            "candidate.json",
            json!({"schema":"mathesis.target-candidate.v1","target_id":id,"proposal_digest":digest(&packed(&proposal)?),"audit_digest":digest(&packed(&audit)?),"canonical_source_digest":canonical_digest,"state":"awaiting_pinned_elaboration_and_owner_review"}),
        ),
    ] {
        fs::write(destination.join(name), packed(&value)?).map_err(|e| e.to_string())?;
    }
    fs::write(destination.join(format!("{id}.lean")), lean).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod semantic_refusal_tests {
    use super::*;
    #[test]
    fn consistently_rehashed_semantic_mismatch_still_needs_source_review() {
        // This test models a real review refusal, not an English/Lean oracle.
        // All bytes/hashes are mutually consistent; the independent reviewer
        // records the omitted source conclusion and refuses supported status.
        let source = "For every natural number n, n + 0 = n. This requires the complete quantified equality, including zero.";
        for (lean, reason) in [
            (
                "import Mathlib\ndef wishpool_target_prop : Prop := False → True\n",
                "The added False antecedent makes the implication vacuous and omits the requested universal equality.",
            ),
            (
                "import Mathlib\ndef wishpool_target_prop : Prop := ∃ n : ℕ, n + 0 = n\n",
                "An existential witness weakens the requested universal quantifier; arbitrary natural n is omitted.",
            ),
            (
                "import Mathlib\ndef wishpool_target_prop : Prop := ∀ n : ℕ, 0 < n → n + 0 = n\n",
                "The positive-only restriction omits the source's zero boundary case, so the requested domain is incomplete.",
            ),
        ] {
            let mut p = json!({"schema":"mathesis.target-proposal.v1","request":1,"target_id":"request-1","source_digest":"a".repeat(64),"producer_operation":"author","target":{"request":1,"request_source_digest":"a".repeat(64),"state":"preparing","lean":lean,"target_digest":digest(lean)},"environment":{"lean_toolchain":"leanprover/lean4:v4.35.0","mathlib_revision":"56a005855ea17e0b0958f73ec801ae140b0a1679"},"sources":{"source.txt":{"sha256":digest(source)}},"clauses":[{"id":"whole","source":"source.txt","excerpt":source,"lean_fragment":"wishpool_target_prop"}]});
            for locale in ["en", "zh"] {
                for field in ["statement", "motivation", "credit", "contribution"] {
                    p["reading"][locale][field] = source.into();
                }
            }
            let mut a = json!({"schema":"mathesis.target-audit.v1","request":1,"source_digest":p["source_digest"],"proposal_digest":digest(&packed(&p).unwrap()),"reviewer_operation":"independent-review","disposition":"revise","omitted_source_clauses":["complete requested universal equality"],"source_completeness_argument":format!("The reviewer checked the complete source statement, definitions and boundary cases. {reason}"),"clauses":[{"clause":"whole","verdict":"gap"}]});
            for key in [
                "quantifiers",
                "definitions",
                "hypotheses",
                "conclusion",
                "boundary_cases",
                "nonvacuity",
                "dependencies",
                "scope_and_credit",
            ] {
                a["clauses"][0][key] = reason.into();
            }
            let decision = validate(
                &p,
                &a,
                &BTreeMap::from([("source.txt".into(), source.into())]),
            )
            .unwrap();
            assert_eq!(decision["state"], "requires_source_revision");
            a["disposition"] = "supported".into();
            assert!(
                validate(
                    &p,
                    &a,
                    &BTreeMap::from([("source.txt".into(), source.into())])
                )
                .is_err()
            );
        }
    }
}

#[cfg(test)]
mod staging_tests {
    use super::*;
    use std::fs;
    #[test]
    fn candidate_staging_fences_fresh_source_audit_and_environment_without_admission() {
        let (mut p, mut a, sources) = super::tests::fixture();
        let canonical = json!({"number":1,"title":"[Formalization] Synthetic statement","body":"Complete synthetic canonical source fixture.","state":"open"});
        let d = mathesis_verifier::source_binding::canonical_digest(
            canonical["title"].as_str().unwrap(),
            canonical["body"].as_str().unwrap(),
        );
        p["source_digest"] = d.clone().into();
        p["target"]["request_source_digest"] = d.clone().into();
        a["source_digest"] = d.into();
        a["proposal_digest"] = digest(&packed(&p).unwrap()).into();
        let t = tempfile::tempdir().unwrap();
        let packet = t.path().join("packet");
        let env = t.path().join("environment");
        fs::create_dir_all(packet.join("sources")).unwrap();
        fs::create_dir(&env).unwrap();
        fs::write(packet.join("proposal.json"), packed(&p).unwrap()).unwrap();
        for (name, source) in sources {
            fs::write(packet.join("sources").join(name), source).unwrap();
        }
        let audit = t.path().join("audit.json");
        let current = t.path().join("current.json");
        fs::write(&audit, packed(&a).unwrap()).unwrap();
        fs::write(&current, packed(&canonical).unwrap()).unwrap();
        let pins: Value =
            serde_json::from_str(include_str!("../../catalog/verifier-pins.json")).unwrap();
        fs::write(env.join("lean-toolchain"), "leanprover/lean4:v4.35.0\n").unwrap();
        fs::write(
            env.join("lakefile.toml"),
            pins["mathlib_lakefile"].as_str().unwrap(),
        )
        .unwrap();
        fs::write(
            env.join("lake-manifest.json"),
            packed(&pins["mathlib_manifest"]).unwrap(),
        )
        .unwrap();
        let out = t.path().join("staged");
        stage_candidate(&packet, &audit, &current, &env, &out).unwrap();
        assert_eq!(
            fs::read_to_string(out.join("request-1.lean")).unwrap(),
            p["target"]["lean"].as_str().unwrap()
        );
        assert!(!out.join("receipt.json").exists() && !out.join("targets.json").exists());
        assert!(stage_candidate(&packet, &audit, &current, &env, &out).is_err());
        let mut stale = canonical.clone();
        stale["body"] = "changed source".into();
        fs::write(&current, packed(&stale).unwrap()).unwrap();
        let missing = t.path().join("never-staged");
        assert!(stage_candidate(&packet, &audit, &current, &env, &missing).is_err());
        assert!(!missing.exists());
        fs::write(&current, packed(&canonical).unwrap()).unwrap();
        a["disposition"] = "revise".into();
        a["clauses"][0]["verdict"] = "gap".into();
        fs::write(&audit, packed(&a).unwrap()).unwrap();
        assert!(stage_candidate(&packet, &audit, &current, &env, &missing).is_err());
        assert!(!missing.exists());
    }
}
