//! Shared bounded preparation evidence contract for producer preflight and
//! protected admission. These checks fence evidence; they never prove semantics.
use super::{Result, reviewed_text};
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

pub fn validate(
    proposal: &Value,
    audit: &Value,
    opened: &BTreeMap<String, String>,
) -> Result<Value> {
    require(
        proposal["schema"] == "mathesis.target-proposal.v1"
            && audit["schema"] == "mathesis.target-audit.v1",
        "unsupported preparation contract",
    )?;
    let request = proposal["request"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("invalid request")?;
    require(
        packed(proposal)?.len() <= 512 * 1024 && packed(audit)?.len() <= 512 * 1024,
        "preparation artifact exceeds bound",
    )?;
    let source_digest = string(proposal, "source_digest")?;
    require(
        hex(source_digest, 64)
            && audit["request"] == proposal["request"]
            && audit["source_digest"] == proposal["source_digest"]
            && proposal["target"]["request"] == proposal["request"]
            && proposal["target"]["request_source_digest"] == proposal["source_digest"],
        "stale canonical input",
    )?;
    require(
        proposal["target_id"] == format!("request-{request}")
            && proposal["target"]["state"] == "preparing",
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
        .ok_or("incomplete source audit")?;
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
        || audit["source_completeness_argument"]
            .as_str()
            .is_none_or(|s| s.len() < 100)
    {
        return Err("source audit must account for the complete requested statement".into());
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
    for row in rows {
        if !["matches", "gap"].contains(&row["verdict"].as_str().unwrap_or_default())
            || (audit["disposition"] == "supported" && row["verdict"] != "matches")
            || [
                "quantifiers",
                "definitions",
                "hypotheses",
                "conclusion",
                "boundary_cases",
                "nonvacuity",
                "dependencies",
                "scope_and_credit",
            ]
            .iter()
            .any(|key| {
                row[key]
                    .as_str()
                    .is_none_or(|s| s.trim().len() < 30 || !reviewed_text(s))
            })
        {
            return Err("source audit lacks clause-level mathematical reasoning".into());
        }
    }
    Ok(
        json!({"state":"awaiting_pinned_elaboration_and_owner_review", "proposal_digest":digest(&packed(proposal)?), "audit_digest":digest(&packed(audit)?), "target_digest":proposal["target"]["target_digest"]}),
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
    fn fixture() -> (Value, Value, BTreeMap<String, String>) {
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
            "vacuity",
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
                "vacuity" => {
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
