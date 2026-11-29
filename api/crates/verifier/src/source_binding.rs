//! Canonical-input identity for current target associations. This fences a
//! protected source review; it cannot establish mathematical correspondence.
use crate::digest;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const FILE: &str = "source-bindings.json";
pub const SCHEMA: &str = "mathesis.target-source-bindings.v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Binding {
    pub source_digest: Option<String>,
    pub gap: Option<String>,
}

impl Binding {
    pub fn matches(&self, title: &str, body: &str) -> bool {
        self.source_digest.as_deref() == Some(&canonical_digest(title, body))
    }
}

pub fn canonical_digest(title: &str, body: &str) -> String {
    digest(&format!("{title}\n{body}"))
}

/// Compact UTF-8 JSON, recursively sorted object keys, without a trailing LF.
/// This binds the entire admitted review/statement and environment, independent
/// of indentation, without rewriting their historical files.
pub fn record_digest(value: &Value) -> String {
    fn sorted(value: &Value) -> Value {
        match value {
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(key, value)| (key.clone(), sorted(value)))
                    .collect::<BTreeMap<_, _>>()
                    .into_iter()
                    .collect(),
            ),
            Value::Array(rows) => Value::Array(rows.iter().map(sorted).collect()),
            other => other.clone(),
        }
    }
    digest(&serde_json::to_string(&sorted(value)).expect("JSON value serializes"))
}

fn sha(value: &Value, len: usize) -> Option<&str> {
    value
        .as_str()
        .filter(|s| s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn reviewed(entry: &Value, target: &Value, environment: &Value) -> Option<String> {
    let input = &entry["canonical_input"];
    let title = input["title"].as_str().filter(|s| !s.is_empty())?;
    let body = input["body"].as_str()?;
    let source = sha(&entry["source_digest"], 64)?;
    let review = &entry["review"];
    let sources = review["sources"].as_array()?;
    if entry["request"] != target["request"]
        || entry["target_record_digest"] != record_digest(target)
        || entry["environment_digest"] != record_digest(environment)
        || source != canonical_digest(title, body)
        || sha(&entry["admitted_revision"], 40).is_none()
        || review["disposition"] != "matched"
        || review["reviewed_at"]
            .as_str()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .is_none()
        || [
            "scope_correspondence",
            "boundary_cases",
            "credit_and_limits",
        ]
        .iter()
        .any(|key| review[key].as_str().is_none_or(|s| s.trim().len() < 30))
        || review["reviewer"]
            .as_str()
            .is_none_or(|s| s.trim().is_empty())
        || sources.is_empty()
        || sources.len() > 16
        || sources.iter().any(|s| {
            sha(&s["sha256"], 64).is_none()
                || s["url"].as_str().is_none_or(|s| !s.starts_with("https://"))
                || s["locator"].as_str().is_none_or(|s| s.trim().is_empty())
        })
    {
        return None;
    }
    Some(source.to_owned())
}

/// Embedded bindings were admitted with their target's protected source audit.
/// Targets without one require an additional protected review of the *complete*
/// canonical input against the unchanged admitted target. Missing/invalid data
/// never acquires a current association; historical artifacts remain readable.
pub fn resolve(
    registry: &Value,
    evidence: Option<&Value>,
) -> Result<BTreeMap<String, Binding>, String> {
    let targets = registry["targets"]
        .as_object()
        .ok_or("missing target catalog")?;
    if targets.len() > 2000 {
        return Err("too many contribution targets".into());
    }
    let valid_document = evidence.is_some_and(|v| {
        v["schema"] == SCHEMA
            && v["bindings"].as_object().is_some_and(|m| m.len() <= 2000)
            && serde_json::to_vec(v).is_ok_and(|b| b.len() <= 8 * 1024 * 1024)
    });
    Ok(targets
        .iter()
        .map(|(id, target)| {
            let embedded = sha(&target["request_source_digest"], 64).map(str::to_owned);
            let entry = evidence.and_then(|v| v["bindings"].get(id));
            let reviewed = entry
                .filter(|_| valid_document)
                .and_then(|e| reviewed(e, target, &registry["environment"]));
            let has_embedded = target.get("request_source_digest").is_some();
            let source_digest = if entry.is_some() {
                reviewed.filter(|d| !has_embedded || embedded.as_ref() == Some(d))
            } else if evidence.is_some() && !valid_document {
                None
            } else {
                embedded
            };
            let gap = source_digest.is_none().then(|| {
                format!("No matching reviewed canonical-input binding supports {id}. Review the complete canonical title/body against its fixed admitted statement, original source and credit in protected maintenance. The historical target and any proof remain unchanged; they do not establish coverage of the current request.")
            });
            (id.clone(), Binding { source_digest, gap })
        })
        .collect())
}

/// Protected maintenance validates every supplied entry, including orphan IDs.
/// Consumers instead withhold the affected association when evidence is absent.
pub fn validate_evidence(registry: &Value, evidence: &Value) -> Result<(), String> {
    let resolved = resolve(registry, Some(evidence))?;
    let entries = evidence["bindings"]
        .as_object()
        .filter(|_| evidence["schema"] == SCHEMA)
        .ok_or("unsupported target source binding evidence")?;
    if entries
        .keys()
        .any(|id| resolved.get(id).is_none_or(|b| b.source_digest.is_none()))
    {
        return Err(
            "source binding evidence does not match the admitted target and environment".into(),
        );
    }
    Ok(())
}

pub fn validate_extension(
    registry: &Value,
    before: Option<&Value>,
    after: Option<&Value>,
) -> Result<(), String> {
    if let Some(before) = before {
        for (id, binding) in before["bindings"]
            .as_object()
            .ok_or("invalid source bindings")?
        {
            if after.and_then(|v| v["bindings"].get(id)) != Some(binding) {
                return Err("reviewed source bindings are immutable; revised statements require a new target".into());
            }
        }
    }
    if let Some(after) = after {
        validate_evidence(registry, after)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn actual() -> (Value, Value) {
        (
            serde_json::from_str(include_str!(
                "../tests/fixtures/source-bindings/targets.json"
            ))
            .unwrap(),
            serde_json::from_str(include_str!(
                "../tests/fixtures/source-bindings/source-bindings.json"
            ))
            .unwrap(),
        )
    }

    #[test]
    fn actual_legacy_inputs_need_reviewed_identity_and_edits_cannot_rebase_them() {
        let (registry, evidence) = actual();
        validate_evidence(&registry, &evidence).unwrap();
        let bound = resolve(&registry, Some(&evidence)).unwrap();
        let absent = resolve(&registry, None).unwrap();
        for (id, entry) in evidence["bindings"].as_object().unwrap() {
            assert!(
                registry["targets"][id]
                    .get("request_source_digest")
                    .is_none()
            );
            let title = entry["canonical_input"]["title"].as_str().unwrap();
            let body = entry["canonical_input"]["body"].as_str().unwrap();
            assert!(bound[id].matches(title, body), "{id}");
            assert!(!bound[id].matches(&format!("{title}; an extra conclusion"), body));
            assert!(!bound[id].matches(title, &format!("{body}\nAlso prove an extra conclusion.")));
            assert!(!absent[id].matches(title, body));
            assert!(absent[id].gap.as_ref().unwrap().contains("historical"));
            for field in [
                "source_digest",
                "target_record_digest",
                "environment_digest",
            ] {
                let mut changed = evidence.clone();
                changed["bindings"][id][field] = "f".repeat(64).into();
                assert!(
                    resolve(&registry, Some(&changed)).unwrap()[id]
                        .source_digest
                        .is_none(),
                    "{id}: {field}"
                );
                assert!(validate_evidence(&registry, &changed).is_err());
            }
            let mut changed = registry.clone();
            changed["targets"][id]["review"]["scope"] =
                "A different admitted mathematical scope".into();
            assert!(
                resolve(&changed, Some(&evidence)).unwrap()[id]
                    .source_digest
                    .is_none()
            );
            let mut changed = evidence.clone();
            changed["bindings"][id]["canonical_input"]["body"] = "Other input".into();
            assert!(
                resolve(&registry, Some(&changed)).unwrap()[id]
                    .source_digest
                    .is_none()
            );
            let mut changed = evidence.clone();
            changed["bindings"].as_object_mut().unwrap().remove(id);
            assert!(
                resolve(&registry, Some(&changed)).unwrap()[id]
                    .source_digest
                    .is_none()
            );
        }
        let mut orphan = evidence;
        orphan["bindings"]["request-99999"] = orphan["bindings"]["request-97"].clone();
        assert!(validate_evidence(&registry, &orphan).is_err());
    }

    #[test]
    fn current_563_embedded_binding_obeys_the_same_identity_rule_without_admission() {
        let proposal: Value = serde_json::from_str(include_str!(
            "../tests/fixtures/source-bindings/candidate-563.json"
        ))
        .unwrap();
        let registry = serde_json::json!({"targets":{"request-563":proposal["target"]},"environment":proposal["environment"]});
        let resolved = resolve(&registry, None).unwrap();
        assert_eq!(
            resolved["request-563"].source_digest.as_ref().unwrap(),
            proposal["source_digest"].as_str().unwrap()
        );
        assert_eq!(proposal["target"]["state"], "preparing");
        let mut missing = registry.clone();
        missing["targets"]["request-563"]
            .as_object_mut()
            .unwrap()
            .remove("request_source_digest");
        assert!(
            resolve(&missing, None).unwrap()["request-563"]
                .source_digest
                .is_none()
        );
        missing["targets"]["request-563"]["request_source_digest"] = "invalid".into();
        assert!(
            resolve(&missing, None).unwrap()["request-563"]
                .source_digest
                .is_none()
        );
        assert!(
            !resolve(&missing, Some(&serde_json::json!({}))).unwrap()["request-563"]
                .matches("changed", "input")
        );
    }

    #[test]
    fn association_maintenance_cannot_rewrite_reviewed_history_or_rebase_environment() {
        let (registry, evidence) = actual();
        validate_extension(&registry, None, Some(&evidence)).unwrap();
        validate_extension(&registry, Some(&evidence), Some(&evidence)).unwrap();
        assert!(validate_extension(&registry, Some(&evidence), None).is_err());
        let mut edited = evidence.clone();
        edited["bindings"]["request-97"]["review"]["scope_correspondence"] =
            "A changed interpretation of the original source statement".into();
        assert!(validate_extension(&registry, Some(&evidence), Some(&edited)).is_err());
        let mut registry = registry;
        registry["environment"]["mathlib_revision"] = "f".repeat(40).into();
        assert!(validate_evidence(&registry, &evidence).is_err());
    }
}
