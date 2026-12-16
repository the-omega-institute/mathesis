//! Stateless source diagnostics and public candidate discovery.
use super::App;
use crate::{CoreError, CoreResult, model::Caller, ports::LeanTextRules};
use serde::Serialize;
use std::collections::BTreeMap;

const NOT_CHECKED: [&str; 3] = ["elaboration", "kernel", "axioms"];

#[derive(Debug, Serialize)]
pub struct TargetCheck {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub digest: String,
    pub bytes: usize,
    pub checked: [&'static str; 3],
    pub not_checked: [&'static str; 3],
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeclaredTheorem {
    Proved,
    Disproved,
}

#[derive(Debug, Serialize)]
pub struct SolutionCheck {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdict: Option<DeclaredTheorem>,
    pub checked: [&'static str; 3],
    pub not_checked: [&'static str; 3],
}

#[derive(Debug, Serialize)]
pub struct KnowledgeDeclaration {
    pub name: String,
    pub kind: String,
    pub statement_id: String,
    pub type_sha256: String,
    pub freeze_status: String,
}

#[derive(Debug, Serialize)]
pub struct KnowledgeHit {
    pub module_path: String,
    pub source_sha256: String,
    pub source_excerpt: String,
    pub excerpt_truncated: bool,
    pub declarations: Vec<KnowledgeDeclaration>,
    pub declarations_truncated: bool,
}

#[derive(Debug, Serialize)]
pub struct KnowledgeMatches {
    pub snapshot: String,
    pub index_revision: String,
    pub ranker: String,
    pub searched_modules: usize,
    pub omitted_modules: usize,
    pub matching_modules: usize,
    pub result_truncated: bool,
    pub hits: Vec<KnowledgeHit>,
}

#[derive(Debug, Serialize)]
pub struct SearchLimits {
    pub scope: &'static str,
    pub hit: &'static str,
    pub no_hit: &'static str,
}

#[derive(Debug, Serialize)]
pub struct KnowledgeResults {
    #[serde(flatten)]
    pub matches: KnowledgeMatches,
    pub limits: SearchLimits,
}

impl App {
    fn text_rules(&self, caller: Option<&Caller>) -> CoreResult<&dyn LeanTextRules> {
        caller.ok_or(CoreError::Unauthenticated)?;
        self.ports
            .lean_text
            .as_deref()
            .ok_or_else(|| CoreError::Unavailable("Lean text checks unavailable".into()))
    }

    pub fn check_lean_target(
        &self,
        caller: Option<&Caller>,
        target: &str,
    ) -> CoreResult<TargetCheck> {
        let rules = self.text_rules(caller)?;
        if target.len() > 800_000 {
            return Err(CoreError::invalid("target exceeds 800000 bytes"));
        }
        let (digest, result) = rules.target(target);
        Ok(TargetCheck {
            ok: result.is_ok(),
            reason: result.err(),
            digest,
            bytes: target.len(),
            checked: ["text_rules", "imports", "target_shape"],
            not_checked: NOT_CHECKED,
        })
    }

    pub fn check_lean_solution(
        &self,
        caller: Option<&Caller>,
        solution: &str,
        modules: &BTreeMap<String, String>,
    ) -> CoreResult<SolutionCheck> {
        let rules = self.text_rules(caller)?;
        if solution.len() > 1_048_576
            || modules.len() > 512
            || solution.len() + modules.values().map(String::len).sum::<usize>() > 8 * 1_048_576
        {
            return Err(CoreError::invalid(
                "at most 1 MiB for Solution.lean, 512 supporting modules and 8 MiB total source",
            ));
        }
        let (verdict, reason) = match rules.solution(solution, modules) {
            Ok(verdict) => (Some(verdict), None),
            Err(reason) => (None, Some(reason)),
        };
        Ok(SolutionCheck {
            ok: verdict.is_some(),
            reason,
            verdict,
            checked: ["text_rules", "imports", "solution_shape"],
            not_checked: NOT_CHECKED,
        })
    }

    pub async fn search_knowledge(
        &self,
        caller: Option<&Caller>,
        query: &str,
        limit: Option<usize>,
    ) -> CoreResult<KnowledgeResults> {
        caller.ok_or(CoreError::Unauthenticated)?;
        let limit = limit.unwrap_or(6);
        if query.len() > 30_000 || query.trim().is_empty() || !(1..=20).contains(&limit) {
            return Err(CoreError::invalid(
                "provide a nonempty query up to 30000 bytes and a limit from 1 to 20",
            ));
        }
        let index =
            self.ports.knowledge_search.as_deref().ok_or_else(|| {
                CoreError::Unavailable("knowledge index is not configured".into())
            })?;
        let matches = index.search(query, limit).await?;
        let mut results = KnowledgeResults {
            matches,
            limits: SearchLimits {
                scope: "Lexical ranking on one admitted index revision.",
                hit: "A hit does not establish semantic equivalence.",
                no_hit: "No hit does not establish novelty.",
            },
        };
        results.bound_response()?;
        Ok(results)
    }
}

impl KnowledgeResults {
    // Include escaping, declaration metadata and the envelope in the same
    // serialized byte budget as a single model-facing knowledge context.
    fn bound_response(&mut self) -> CoreResult<()> {
        const BUDGET: usize = 800_000;
        let hits = std::mem::take(&mut self.matches.hits);
        let mut remaining = BUDGET.checked_sub(json_size(self)).ok_or_else(|| {
            CoreError::Unavailable("knowledge identity exceeds response budget".into())
        })?;
        for mut hit in hits {
            let declarations = std::mem::take(&mut hit.declarations);
            let Some(space) = remaining.checked_sub(json_size(&hit) + 1) else {
                self.matches.result_truncated = true;
                break;
            };
            remaining = space;
            for declaration in declarations {
                let Some(space) = remaining.checked_sub(json_size(&declaration) + 1) else {
                    hit.declarations_truncated = true;
                    self.matches.result_truncated = true;
                    break;
                };
                remaining = space;
                hit.declarations.push(declaration);
            }
            self.matches.hits.push(hit);
        }
        Ok(())
    }
}

fn json_size(value: &impl Serialize) -> usize {
    serde_json::to_vec(value).expect("public search JSON").len()
}
