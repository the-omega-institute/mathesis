//! Protected editorial metadata. This cannot grant readiness, proof or credit.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
type Result<T> = std::result::Result<T, String>;

pub const FILE: &str = "target-priorities.json";
pub const SCHEMA: &str = "mathesis.target-priorities.v1";
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bilingual<T> {
    pub en: T,
    pub zh: T,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    StartHere,
    Next,
    Deep,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub request: u64,
    pub target_digest: String,
    pub canonical_source_digest: String,
    pub priority: Tier,
    pub why: Bilingual<String>,
    pub dependencies: Vec<String>,
    pub prerequisites: Bilingual<Vec<String>>,
    pub effort: Bilingual<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Priorities {
    pub schema: String,
    pub targets: BTreeMap<String, Entry>,
}
fn component(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}
fn reviewed_text(s: &str) -> bool {
    !s.trim().is_empty()
        && s.len() <= 30_000
        && !s.contains('\0')
        && !matches!(
            s.trim().to_ascii_lowercase().as_str(),
            "todo"
                | "tbd"
                | "pending"
                | "unknown"
                | "n/a"
                | "..."
                | "…"
                | "not reviewed"
                | "to be determined"
                | "see above"
                | "see paper"
                | "see source"
                | "same as source"
        )
}
fn explanation(s: &str) -> bool {
    s.trim().chars().count() >= 8
        && s.len() <= 6000
        && reviewed_text(s)
        && !s.chars().any(|c| c.is_control() && c != '\n' && c != '\t')
}
fn digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub fn validate(registry: &Value, evidence: Option<&Value>, value: &Value) -> Result<Priorities> {
    if serde_json::to_vec(value).map_err(|e| e.to_string())?.len() > 4 * 1024 * 1024 {
        return Err("priority sidecar exceeds bound".into());
    }
    let parsed: Priorities = serde_json::from_value(value.clone())
        .map_err(|e| format!("invalid priority sidecar: {e}"))?;
    if parsed.schema != SCHEMA || parsed.targets.len() > 2000 {
        return Err("unsupported priority contract".into());
    }
    let targets = registry["targets"]
        .as_object()
        .ok_or("missing target registry")?;
    let bindings = crate::source_binding::resolve(registry, evidence)?;
    for (id, entry) in &parsed.targets {
        let target = targets.get(id).ok_or("orphan priority target")?;
        if !component(id)
            || entry.request == 0
            || target["request"] != entry.request
            || !digest(&entry.target_digest)
            || target["target_digest"] != entry.target_digest
            || !digest(&entry.canonical_source_digest)
            || bindings.get(id).and_then(|b| b.source_digest.as_deref())
                != Some(entry.canonical_source_digest.as_str())
        {
            return Err(format!("{id}: stale priority target/source identity"));
        }
        if [
            &entry.why.en,
            &entry.why.zh,
            &entry.effort.en,
            &entry.effort.zh,
        ]
        .iter()
        .any(|s| !explanation(s))
            || [&entry.prerequisites.en, &entry.prerequisites.zh]
                .iter()
                .any(|xs| xs.is_empty() || xs.len() > 16 || xs.iter().any(|s| !explanation(s)))
        {
            return Err(format!(
                "{id}: incomplete bilingual priority rationale/prerequisites/effort"
            ));
        }
        let deps: BTreeSet<_> = entry.dependencies.iter().collect();
        if deps.len() != entry.dependencies.len()
            || deps.len() > 32
            || deps
                .iter()
                .any(|d| d.as_str() == id || !component(d) || !targets.contains_key(d.as_str()))
        {
            return Err(format!("{id}: invalid priority dependencies"));
        }
    }
    fn visit<'a>(
        id: &'a str,
        p: &'a Priorities,
        active: &mut BTreeSet<&'a str>,
        done: &mut BTreeSet<&'a str>,
    ) -> Result<()> {
        if done.contains(id) {
            return Ok(());
        }
        if !active.insert(id) {
            return Err("cyclic priority dependencies".into());
        }
        if let Some(entry) = p.targets.get(id) {
            for dep in &entry.dependencies {
                visit(dep, p, active, done)?;
            }
        }
        active.remove(id);
        done.insert(id);
        Ok(())
    }
    let mut done = BTreeSet::new();
    for id in parsed.targets.keys() {
        visit(id, &parsed, &mut BTreeSet::new(), &mut done)?;
    }
    Ok(parsed)
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn fixture() -> (Value, Value) {
        let d = "a".repeat(64);
        let s = "b".repeat(64);
        (
            json!({"targets":{"request-1":{"request":1,"target_digest":d,"request_source_digest":s}}}),
            json!({"schema":SCHEMA,"targets":{"request-1":{"request":1,"target_digest":d,"canonical_source_digest":s,"priority":"start_here","why":{"en":"A specific source result unlocks this next argument.","zh":"此源命题为后续数学论证提供必要基础。"},"dependencies":[],"prerequisites":{"en":["Finite sets and basic Lean tactics"],"zh":["有限集合以及基本 Lean 策略知识"]},"effort":{"en":"One focused proof; API discovery may take longer.","zh":"一个独立证明；查找接口可能需要额外时间。"}}}}),
        )
    }
    #[test]
    fn strict_bound_sidecar_preserves_registry_and_refuses_stale_metadata() {
        let (r, p) = fixture();
        let before = r.clone();
        validate(&r, None, &p).unwrap();
        assert_eq!(r, before);
        for field in [
            "target_digest",
            "canonical_source_digest",
            "request",
            "priority",
            "unknown",
        ] {
            let mut bad = p.clone();
            bad["targets"]["request-1"][field] = json!("incorrect");
            assert!(validate(&r, None, &bad).is_err(), "{field}");
        }
        let mut bad = p.clone();
        bad["targets"]["request-1"]["dependencies"] = json!(["request-1"]);
        assert!(validate(&r, None, &bad).is_err());
        let mut bad = p;
        bad["targets"]["request-1"]["why"]["zh"] = json!("TODO");
        assert!(validate(&r, None, &bad).is_err());
    }

    #[test]
    fn legacy_priority_requires_the_unchanged_whole_record_source_binding() {
        let registry: Value = serde_json::from_str(include_str!(
            "../tests/fixtures/source-bindings/targets.json"
        ))
        .unwrap();
        let evidence: Value = serde_json::from_str(include_str!(
            "../tests/fixtures/source-bindings/source-bindings.json"
        ))
        .unwrap();
        let (_, mut sidecar) = fixture();
        let mut entry = sidecar["targets"]
            .as_object_mut()
            .unwrap()
            .remove("request-1")
            .unwrap();
        entry["request"] = registry["targets"]["request-97"]["request"].clone();
        entry["target_digest"] = registry["targets"]["request-97"]["target_digest"].clone();
        entry["canonical_source_digest"] =
            evidence["bindings"]["request-97"]["source_digest"].clone();
        sidecar["targets"]["request-97"] = entry;
        let original = (registry.clone(), evidence.clone(), sidecar.clone());
        validate(&registry, Some(&evidence), &sidecar).unwrap();
        assert_eq!(
            (registry.clone(), evidence.clone(), sidecar.clone()),
            original
        );
        assert!(validate(&registry, None, &sidecar).is_err());

        // An unchanged target digest cannot hide drift in its whole review or
        // environment. Priority never bypasses the existing legacy resolver.
        let mut changed = registry.clone();
        changed["targets"]["request-97"]["review"]["scope"] = json!("Changed source scope");
        assert!(validate(&changed, Some(&evidence), &sidecar).is_err());
        let mut changed = registry.clone();
        changed["environment"]["mathlib_revision"] = json!("f".repeat(40));
        assert!(validate(&changed, Some(&evidence), &sidecar).is_err());
        let mut changed = evidence.clone();
        changed["bindings"]["request-97"]["canonical_input"]["body"] =
            json!("A different complete source statement");
        assert!(validate(&registry, Some(&changed), &sidecar).is_err());
        let mut changed = evidence;
        changed["schema"] = json!("unsupported");
        assert!(validate(&registry, Some(&changed), &sidecar).is_err());
    }
}
