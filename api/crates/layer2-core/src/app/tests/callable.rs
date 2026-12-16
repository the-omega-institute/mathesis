use super::*;
use crate::ports::{KnowledgeSearch, LeanTextRules};
use std::collections::BTreeMap;

struct Rules;
impl LeanTextRules for Rules {
    fn target(&self, text: &str) -> (String, Result<(), String>) {
        (
            "a".repeat(64),
            if text == "valid" {
                Ok(())
            } else {
                Err("bad shape".into())
            },
        )
    }

    fn solution(
        &self,
        text: &str,
        _: &BTreeMap<String, String>,
    ) -> Result<DeclaredTheorem, String> {
        match text {
            "proof" => Ok(DeclaredTheorem::Proved),
            "disproof" => Ok(DeclaredTheorem::Disproved),
            _ => Err("bad solution".into()),
        }
    }
}

struct Index;
#[async_trait::async_trait]
impl KnowledgeSearch for Index {
    async fn search(&self, query: &str, limit: usize) -> CoreResult<KnowledgeMatches> {
        let names = ["alpha", "alphabet"];
        let matches = names.iter().filter(|name| name.contains(query)).count();
        let hits = names
            .into_iter()
            .filter(|name| name.contains(query))
            .take(limit)
            .map(|name| KnowledgeHit {
                module_path: format!("{name}.lean"),
                source_sha256: "sha256:source".into(),
                source_excerpt: if query == "alphabet" {
                    "\0".repeat(80_000)
                } else {
                    format!("theorem {name} : True := trivial")
                },
                declarations: vec![KnowledgeDeclaration {
                    name: if query == "alphabet" {
                        name.repeat(50_000)
                    } else {
                        name.into()
                    },
                    kind: "theorem".into(),
                    statement_id: "s".into(),
                    type_sha256: "t".into(),
                    freeze_status: "frozen".into(),
                }],
                excerpt_truncated: false,
                declarations_truncated: false,
            })
            .collect();
        Ok(KnowledgeMatches {
            snapshot: "pub".into(),
            index_revision: "revision".into(),
            ranker: "lexical".into(),
            searched_modules: 2,
            omitted_modules: 0,
            matching_modules: matches,
            hits,
            result_truncated: matches > limit,
        })
    }
}

fn fixture(index: bool) -> (Arc<App>, Caller) {
    let mut ports =
        Arc::new(MemoryStores::default()).ports(Arc::new(SystemClock), Arc::new(FakeReader));
    ports.lean_text = Some(Arc::new(Rules));
    if index {
        ports.knowledge_search = Some(Arc::new(Index));
    }
    (
        App::new(ports, Policy::default(), BTreeSet::new()),
        Caller {
            person: PersonId("reader".into()),
            roles: BTreeSet::new(),
        },
    )
}

#[test]
fn signed_in_text_checks_distinguish_refusal_from_input_errors() {
    let (app, user) = fixture(false);
    let caller = Some(&user);
    let empty = BTreeMap::new();
    assert_eq!(
        app.check_lean_target(None, "valid").unwrap_err(),
        CoreError::Unauthenticated
    );
    assert_eq!(
        app.check_lean_solution(None, "proof", &empty).unwrap_err(),
        CoreError::Unauthenticated
    );
    let target = app.check_lean_target(caller, "valid").unwrap();
    assert!(target.ok && target.reason.is_none());
    assert_eq!(target.digest, "a".repeat(64));
    assert_eq!(target.checked, ["text_rules", "imports", "target_shape"]);
    let bad = app.check_lean_target(caller, "∀").unwrap();
    assert!(!bad.ok);
    assert_eq!(bad.bytes, 3);
    assert_eq!(bad.reason.as_deref(), Some("bad shape"));
    assert_eq!(bad.digest, target.digest);
    for (text, expected) in [
        ("proof", DeclaredTheorem::Proved),
        ("disproof", DeclaredTheorem::Disproved),
    ] {
        let result = app.check_lean_solution(caller, text, &empty).unwrap();
        assert!(result.ok && result.reason.is_none());
        assert_eq!(result.verdict, Some(expected));
        assert_eq!(result.not_checked, ["elaboration", "kernel", "axioms"]);
        assert_eq!(target.not_checked, result.not_checked);
    }
    let bad = app.check_lean_solution(caller, "bad", &empty).unwrap();
    assert!(!bad.ok && bad.verdict.is_none());
    assert_eq!(bad.reason.as_deref(), Some("bad solution"));
    assert!(matches!(
        app.check_lean_target(caller, &"x".repeat(800_001)),
        Err(CoreError::Invalid(_))
    ));
    assert!(matches!(
        app.check_lean_solution(caller, &"x".repeat(1_048_577), &empty),
        Err(CoreError::Invalid(_))
    ));
    let many = (0..513).map(|n| (format!("M{n}"), "ok".into())).collect();
    let large = BTreeMap::from([("M".into(), "x".repeat(8 * 1_048_576))]);
    for modules in [many, large] {
        assert!(matches!(
            app.check_lean_solution(caller, "proof", &modules),
            Err(CoreError::Invalid(_))
        ));
    }
}

#[tokio::test]
async fn budget_counts_escaped_source_and_declaration_metadata() {
    let (app, user) = fixture(true);
    let result = app
        .search_knowledge(Some(&user), "alphabet", None)
        .await
        .unwrap();
    assert!(serde_json::to_vec(&result).unwrap().len() <= 800_000);
    assert!(result.matches.result_truncated);
    let hit = &result.matches.hits[0];
    assert!(hit.declarations.is_empty() && hit.declarations_truncated);
    assert_eq!(hit.source_excerpt.len(), 80_000);
}

#[tokio::test]
async fn search_is_scoped_to_the_available_public_index() {
    let (app, user) = fixture(true);
    let caller = Some(&user);
    assert_eq!(
        app.search_knowledge(None, "alpha", None).await.unwrap_err(),
        CoreError::Unauthenticated
    );
    assert!(matches!(
        fixture(false)
            .0
            .search_knowledge(caller, "alpha", None)
            .await,
        Err(CoreError::Unavailable(_))
    ));
    for (query, limit) in [(" ", 1), ("x", 0), ("x", 21), (&"x".repeat(30_001), 20)] {
        assert!(matches!(
            app.search_knowledge(caller, query, Some(limit)).await,
            Err(CoreError::Invalid(_))
        ));
    }
    let result = app
        .search_knowledge(caller, "alpha", Some(1))
        .await
        .unwrap();
    assert_eq!(result.matches.index_revision, "revision");
    assert_eq!(result.matches.ranker, "lexical");
    assert_eq!(result.matches.hits.len(), 1);
    assert!(result.matches.result_truncated);
    let hit = &result.matches.hits[0];
    assert_eq!(hit.module_path, "alpha.lean");
    assert_eq!(hit.declarations[0].name, "alpha");
    assert!(hit.source_excerpt.contains("theorem"));
    assert!(result.limits.hit.contains("semantic equivalence"));
    let miss = app.search_knowledge(caller, "absent", None).await.unwrap();
    assert!(miss.matches.hits.is_empty());
    assert!(miss.limits.no_hit.contains("novelty"));
}
