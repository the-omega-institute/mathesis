use super::*;
use crate::ports::CollectedPaperStore;
use sha2::{Digest, Sha256};

pub(super) fn package(version: u32) -> (PreReviewedDelivery, Upload, Upload) {
    let pdf = Upload {
        filename: "note.pdf".into(),
        bytes: b"%PDF-reviewed".to_vec(),
    };
    let source = Upload {
        filename: "source.zip".into(),
        bytes: b"PK\x03\x04reviewed".to_vec(),
    };
    let delivery = serde_json::from_value(serde_json::json!({
        "schema": "mathesis.pre-reviewed-delivery.v1", "producer":"publisher", "work_id":"a-note",
        "version":version,"previous_version":(version>1).then_some(version-1),"authorize_publication":true,
        "paper":{"title":"A note", "abstract":"A bound on gaps", "authors":[{"name":"Original Author"}],
          "license":"CC-BY-4.0", "plain_language":{"en":"Original explanation.","zh":"原始介绍。"}},
        "review":{"verdict":"PASS", "pdf_sha256":format!("{:x}",Sha256::digest(&pdf.bytes)),
          "source_sha256":format!("{:x}",Sha256::digest(&source.bytes)),"record":{"private_evidence":"must not be exposed"}}
    })).unwrap();
    (delivery, pdf, source)
}

#[tokio::test]
async fn collection_queues_only_exposition_and_keeps_immutable_receipt_on_retry() {
    let mut w = World::new().await;
    w.app = App::with_internal_accounts(
        w.stores.ports(Arc::new(SystemClock), Arc::new(FakeReader)),
        Policy::default(),
        BTreeSet::from(["admin".into()]),
        20,
        BTreeSet::from(["publisher".into()]),
    );
    let owner = w.person("publisher", &[]).await;
    let reviewer = w.person("reviewer", &[Role::Reviewer]).await;
    let admin = w.person("admin", &[]).await;
    let deliver = || package(1);
    let (d, p, s) = deliver();
    let receipt = w.app.collect_pre_reviewed(&owner, d, p, s).await.unwrap();
    assert_eq!(
        w.stores.queued().await,
        vec![("collected:a-note:1".into(), JobKind::CollectedExplanation)]
    );
    let before = w.stores.get("a-note", Some(1)).await.unwrap().unwrap();
    assert!(
        w.app
            .collected_explanation_input(&owner, "a-note", 1)
            .await
            .is_err()
    );
    assert!(
        w.app
            .request_collected_explanation(&owner, "a-note", 1)
            .await
            .is_err()
    );
    let value = CollectedExplanation {
        revision: 1,
        text: Some(PlainLanguageText {
            en: "A complete reading guide.".into(),
            zh: "完整的论文解读。".into(),
        }),
        progress: serde_json::json!({"private_agent":"not public"}),
        ..Default::default()
    };
    assert!(
        w.app
            .save_collected_explanation(&owner, "a-note", 1, value.clone(), 0)
            .await
            .is_err()
    );
    w.app
        .save_collected_explanation(&reviewer, "a-note", 1, value.clone(), 0)
        .await
        .unwrap();
    assert!(matches!(
        w.app
            .save_collected_explanation(&reviewer, "a-note", 1, value.clone(), 0)
            .await,
        Err(CoreError::StaleRevision { .. })
    ));
    let (d, p, s) = deliver();
    let retry = w.app.collect_pre_reviewed(&owner, d, p, s).await.unwrap();
    assert_eq!(
        serde_json::to_value(receipt).unwrap(),
        serde_json::to_value(retry).unwrap()
    );
    let mut after = w.stores.get("a-note", Some(1)).await.unwrap().unwrap();
    assert_eq!(after.explanation, value);
    after.explanation = CollectedExplanation::default();
    assert_eq!(before, after);
    let public =
        serde_json::to_value(w.app.collected_paper("a-note", Some(1)).await.unwrap()).unwrap();
    assert_eq!(public["plain_language"]["en"], "A complete reading guide.");
    let public = public.to_string();
    assert!(!public.contains("private_evidence") && !public.contains("private_agent"));
    w.app
        .request_collected_explanation(&admin, "a-note", 1)
        .await
        .unwrap();
    let (d, p, s) = package(2);
    w.app.collect_pre_reviewed(&owner, d, p, s).await.unwrap();
    assert_eq!(
        w.app
            .collected_paper("a-note", None)
            .await
            .unwrap()
            .paper
            .plain_language
            .unwrap()
            .en,
        "Original explanation."
    );
    assert_eq!(
        w.app
            .collected_paper("a-note", Some(1))
            .await
            .unwrap()
            .paper
            .plain_language
            .unwrap()
            .en,
        "A complete reading guide."
    );
}

#[tokio::test]
async fn operator_guides_are_owner_and_source_bound_and_only_admin_can_replace_text() {
    let mut w = World::new().await;
    w.app = App::with_internal_accounts(
        w.stores.ports(Arc::new(SystemClock), Arc::new(FakeReader)),
        Policy::default(),
        BTreeSet::from(["admin".into()]),
        20,
        BTreeSet::from(["publisher".into(), "other".into()]),
    );
    let owner = w.person("publisher", &[]).await;
    let other = w.person("other", &[]).await;
    let ordinary = w.person("reader", &[]).await;
    let admin = w.person("admin", &[]).await;
    let (mut delivery, pdf, source) = package(1);
    delivery.paper.plain_language = None;
    let receipt = w
        .app
        .collect_pre_reviewed(&owner, delivery, pdf, source)
        .await
        .unwrap();
    // A legacy conversation still owns an agent when the operator delivers.
    let pending: CollectedExplanation = serde_json::from_value(serde_json::json!({
        "revision":1, "text":null, "progress":{"agent_id":"pending-cleanup"}
    }))
    .unwrap();
    assert!(pending.generator.is_none() && pending.prepared_at.is_none());
    w.stores
        .save_explanation("a-note", 1, &pending, 0)
        .await
        .unwrap();
    let before = w.stores.get("a-note", Some(1)).await.unwrap().unwrap();
    let queue = w.stores.queued().await;
    let mut input = NewCollectedExplanation {
        text: PlainLanguageText {
            en: "A guide to gaps.".into(),
            zh: "间隔问题导读。".into(),
        },
        source_sha256: receipt.source_sha256.clone(),
        generator: "codex gpt-6.1-sol high".into(),
    };
    for caller in [&ordinary, &other] {
        assert!(matches!(
            w.app
                .record_collected_explanation(caller, "a-note", 1, input.clone())
                .await,
            Err(CoreError::Forbidden(_))
        ));
    }
    let mut wrong = input.clone();
    wrong.source_sha256 = receipt.pdf_sha256;
    assert!(matches!(
        w.app
            .record_collected_explanation(&admin, "a-note", 1, wrong.clone())
            .await,
        Err(CoreError::Conflict(_))
    ));
    let public = w
        .app
        .record_collected_explanation(&owner, "a-note", 1, input.clone())
        .await
        .unwrap();
    assert_eq!(public.paper.plain_language.as_ref(), Some(&input.text));
    let stored = w.stores.get("a-note", Some(1)).await.unwrap().unwrap();
    assert_eq!(stored.explanation.revision, 2);
    assert_eq!(stored.explanation.progress, pending.progress);
    assert_eq!(
        stored.explanation.generator.as_ref(),
        Some(&input.generator)
    );
    assert!(stored.explanation.prepared_at.is_some());
    let list = w
        .app
        .collected_papers(Default::default(), None, None)
        .await
        .unwrap();
    for paper in [&public, &list.items[0]] {
        let json = serde_json::to_value(paper).unwrap();
        assert_eq!(
            json["plain_language"],
            serde_json::to_value(&input.text).unwrap()
        );
        for private in [
            "generator",
            "prepared_at",
            "pending-cleanup",
            "private_evidence",
        ] {
            assert!(!json.to_string().contains(private));
        }
    }
    input.generator = "another generator".into();
    w.app
        .record_collected_explanation(&owner, "a-note", 1, input.clone())
        .await
        .unwrap();
    assert_eq!(
        w.stores.get("a-note", Some(1)).await.unwrap().unwrap(),
        stored
    );
    assert!(matches!(
        w.app
            .record_collected_explanation(&owner, "a-note", 1, wrong)
            .await,
        Err(CoreError::Conflict(_))
    ));
    input.text.en = "A corrected guide.".into();
    assert!(matches!(
        w.app
            .record_collected_explanation(&owner, "a-note", 1, input.clone())
            .await,
        Err(CoreError::Conflict(_))
    ));
    w.app
        .record_collected_explanation(&admin, "a-note", 1, input.clone())
        .await
        .unwrap();
    let mut after = w.stores.get("a-note", Some(1)).await.unwrap().unwrap();
    assert_eq!(after.explanation.revision, 3);
    assert_eq!(after.explanation.text, Some(input.text));
    assert_eq!(after.explanation.generator, Some(input.generator));
    assert_eq!(after.explanation.progress, pending.progress);
    after.explanation = pending;
    assert_eq!(after, before);
    assert_eq!(w.stores.queued().await, queue);
}

#[tokio::test]
async fn operator_guide_validates_both_languages_and_preserves_inline_delivery_text() {
    let mut w = World::new().await;
    w.app = App::with_internal_accounts(
        w.stores.ports(Arc::new(SystemClock), Arc::new(FakeReader)),
        Policy::default(),
        BTreeSet::new(),
        20,
        BTreeSet::from(["publisher".into()]),
    );
    let owner = w.person("publisher", &[]).await;
    let (d, p, s) = package(1);
    let mut input = NewCollectedExplanation {
        text: d.paper.plain_language.clone().unwrap(),
        source_sha256: d.review.source_sha256.clone(),
        generator: "文".repeat(120),
    };
    w.app.collect_pre_reviewed(&owner, d, p, s).await.unwrap();
    let record = |input| {
        w.app
            .record_collected_explanation(&owner, "a-note", 1, input)
    };
    record(input.clone()).await.unwrap();
    for generator in [
        " ".into(),
        "a\nb".into(),
        "a\u{7f}".into(),
        "文".repeat(121),
        "a".repeat(120) + " ",
    ] {
        assert!(matches!(
            record(NewCollectedExplanation {
                generator,
                ..input.clone()
            })
            .await,
            Err(CoreError::Invalid(_))
        ));
    }
    input.text.zh = "Not translated".into();
    assert!(matches!(
        record(input.clone()).await,
        Err(CoreError::Invalid(_))
    ));
    input.text.zh = "不同的导读。".into();
    assert!(matches!(record(input).await, Err(CoreError::Conflict(_))));
    assert_eq!(
        w.stores
            .get("a-note", Some(1))
            .await
            .unwrap()
            .unwrap()
            .explanation,
        CollectedExplanation::default()
    );
}

#[tokio::test]
async fn collection_retry_repairs_exposition_queue_after_publication_was_saved() {
    use crate::ports::ReviewQueue;
    use std::sync::atomic::{AtomicBool, Ordering};
    struct FailOnce {
        stores: Arc<MemoryStores>,
        fail: AtomicBool,
    }
    #[async_trait::async_trait]
    impl ReviewQueue for FailOnce {
        async fn enqueue(&self, id: &crate::ids::SubmissionId, kind: JobKind) -> CoreResult<()> {
            if self.fail.swap(false, Ordering::SeqCst) {
                return Err(CoreError::Unavailable("queue unavailable".into()));
            }
            self.stores.enqueue(id, kind).await
        }
    }
    let mut w = World::new().await;
    let mut ports = w.stores.ports(Arc::new(SystemClock), Arc::new(FakeReader));
    ports.queue = Arc::new(FailOnce {
        stores: w.stores.clone(),
        fail: AtomicBool::new(true),
    });
    w.app = App::with_internal_accounts(
        ports,
        Policy::default(),
        BTreeSet::new(),
        20,
        BTreeSet::from(["publisher".into()]),
    );
    let owner = w.person("publisher", &[]).await;
    let (d, p, s) = package(1);
    assert!(matches!(
        w.app.collect_pre_reviewed(&owner, d, p, s).await,
        Err(CoreError::Unavailable(_))
    ));
    let saved = w.stores.get("a-note", Some(1)).await.unwrap().unwrap();
    assert!(w.app.collected_paper("a-note", Some(1)).await.is_ok());
    assert!(w.stores.queued().await.is_empty());
    let (d, p, s) = package(1);
    w.app.collect_pre_reviewed(&owner, d, p, s).await.unwrap();
    assert_eq!(
        w.stores.get("a-note", Some(1)).await.unwrap().unwrap(),
        saved
    );
    assert_eq!(
        w.stores.queued().await,
        vec![("collected:a-note:1".into(), JobKind::CollectedExplanation)]
    );
}

struct IndexedReader;
impl PaperReader for IndexedReader {
    fn read(&self, _bytes: &[u8], _filename: &str) -> Result<ReadPaper, String> {
        let mut read = FakeReader.read(b"", "t.tex")?;
        read.bibliography = Some(Bibliography {
            method: "latex_literal_citations_v1".into(),
            references: vec![BibliographicReference {
                key: "Earlier".into(),
                title: Some("An earlier theorem".into()),
                authors: vec!["Earlier Author".into()],
                year: Some("1901".into()),
                doi: Some("10.1234/OLD".into()),
                arxiv: None,
                url: None,
                source_location: "main.tex".into(),
                raw: "Earlier Author, An earlier theorem".into(),
                raw_truncated: false,
            }],
            limitations: vec!["Bounded source extraction".into()],
        });
        Ok(read)
    }
}

#[tokio::test]
async fn collected_graph_indexes_public_sources_and_credits_real_references_without_review() {
    let mut w = World::new().await;
    w.app = App::with_internal_accounts(
        w.stores
            .ports(Arc::new(SystemClock), Arc::new(IndexedReader)),
        Policy::default(),
        BTreeSet::from(["admin".into()]),
        20,
        BTreeSet::from(["publisher".into()]),
    );
    let owner = w.person("publisher", &[]).await;
    let admin = w.person("admin", &[]).await;
    let (delivery, pdf, source) = package(1);
    w.app
        .collect_pre_reviewed(&owner, delivery, pdf, source)
        .await
        .unwrap();
    let saved = w.stores.get("a-note", Some(1)).await.unwrap().unwrap();
    let graph = w
        .app
        .research_graph(ResearchGraphQuery {
            focus: Some("paper:a-note".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(graph.nodes.len(), 2);
    assert_eq!(graph.edges.len(), 1);
    assert_eq!(graph.edges[0].to, "doi:10.1234/old");
    assert_eq!(graph.edges[0].source_location, "main.tex");
    let paper = graph.nodes.iter().find(|n| n.id == "paper:a-note").unwrap();
    assert_eq!(paper.authors, ["Original Author"]);
    assert_eq!(paper.version, Some(1));
    assert_eq!(paper.record.as_ref().unwrap().as_str(), "a-note");
    assert!(
        !serde_json::to_string(&graph)
            .unwrap()
            .contains("private_evidence")
    );
    let queue = w.stores.queued().await;
    assert_eq!(
        queue,
        vec![("collected:a-note:1".into(), JobKind::CollectedExplanation),]
    );

    // A legacy publication remains a visible node before its references are indexed.
    let mut legacy = saved.clone();
    legacy.id = "legacy-version".into();
    legacy.delivery.work_id = "legacy-note".into();
    legacy.source_index = None;
    w.stores.insert(&legacy).await.unwrap();
    let unindexed = w
        .app
        .research_graph(ResearchGraphQuery {
            focus: Some("paper:legacy-note".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(unindexed.nodes.len(), 1);
    assert!(unindexed.edges.is_empty());
    assert!(unindexed.coverage[0].method.is_none());
    assert!(
        w.app
            .index_collected_paper(&owner, "legacy-note", 1)
            .await
            .is_err()
    );
    w.app
        .index_collected_paper(&admin, "legacy-note", 1)
        .await
        .unwrap();
    w.app
        .index_collected_paper(&admin, "legacy-note", 1)
        .await
        .unwrap();
    let mut after = w.stores.get("legacy-note", Some(1)).await.unwrap().unwrap();
    assert_eq!(after.source_index.as_ref().unwrap().revision, 1);
    after.source_index = None;
    assert_eq!(after, legacy);
    assert_eq!(w.stores.queued().await, queue);

    // Reference search and identifier focus select matches before pagination.
    let first = w
        .app
        .research_graph(ResearchGraphQuery {
            q: Some("Earlier Author".into()),
            limit: Some(1),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(first.edges.len(), 1);
    assert_eq!(first.coverage.len(), 1);
    let next = w
        .app
        .research_graph(ResearchGraphQuery {
            q: Some("Earlier Author".into()),
            limit: Some(1),
            before: first.next_before,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(next.edges.len(), 1);
    assert_eq!(next.coverage.len(), 1);
    assert_ne!(first.coverage[0].record, next.coverage[0].record);
    assert!(next.next_before.is_none());
    let focused = w
        .app
        .research_graph(ResearchGraphQuery {
            focus: Some("doi:10.1234/old".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(focused.edges.len(), 2);
    assert_eq!(focused.nodes.len(), 3);

    // A full ordinary-record page still offers the first collected page, once.
    let mut submission = w.submit(&owner, "t", false).await;
    let record = RecordId::from("WP-2026-0001");
    submission.claims = submission.extracted.clone();
    submission.status = SubmissionStatus::Accepted {
        record: record.clone(),
    };
    w.app.save(&mut submission).await.unwrap();
    crate::ports::RecordStore::insert(
        w.stores.as_ref(),
        &Record {
            id: record.clone(),
            publication: Some(Box::new(submission.clone())),
            kind: submission.kind,
            submission: submission.id.clone(),
            title: submission.title.clone(),
            authors: submission.authors.clone(),
            basis: AdmissionBasis::EscapeWitness,
            accepted_by: "synthetic-test".into(),
            accepted_at: chrono::Utc::now(),
        },
    )
    .await
    .unwrap();
    let mut before = None;
    let mut seen = BTreeSet::new();
    for expected in [1, 1, 1] {
        let page = w
            .app
            .research_graph(ResearchGraphQuery {
                limit: Some(1),
                before,
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(page.coverage.len(), expected);
        assert!(seen.insert(page.coverage[0].record.clone()));
        before = page.next_before;
    }
    assert!(before.is_none());
    assert_eq!(seen.len(), 3);
    assert!(seen.contains(&record));
}

struct KnowledgeReader;
impl PaperReader for KnowledgeReader {
    fn read(&self, bytes: &[u8], filename: &str) -> Result<ReadPaper, String> {
        let mut read = IndexedReader.read(bytes, filename)?;
        let base = read.statements[0].clone();
        let mut lemma = base.clone();
        lemma.kind = ClaimKind::Lemma;
        lemma.display_name = "Lemma".into();
        lemma.latex_label = Some("lem:base".into());
        let mut theorem = base.clone();
        theorem.title = Some("A named consequence".into());
        theorem.latex_label = Some("thm:main".into());
        theorem.references = vec!["lem:base".into(), "eq:unrelated".into(), "duplicate".into()];
        let mut duplicate = base.clone();
        duplicate.latex_label = Some("duplicate".into());
        read.statements = vec![lemma, theorem, duplicate.clone(), duplicate];
        Ok(read)
    }
}

#[tokio::test]
async fn collected_knowledge_has_exact_result_identity_but_no_invented_verification_or_credit() {
    let mut w = World::new().await;
    w.app = App::with_internal_accounts(
        w.stores
            .ports(Arc::new(SystemClock), Arc::new(KnowledgeReader)),
        Policy::default(),
        BTreeSet::from(["admin".into()]),
        20,
        BTreeSet::from(["publisher".into()]),
    );
    let owner = w.person("publisher", &[]).await;
    let admin = w.person("admin", &[]).await;
    let (delivery, pdf, source) = package(1);
    w.app
        .collect_pre_reviewed(&owner, delivery, pdf, source)
        .await
        .unwrap();
    let mut saved = w.stores.get("a-note", Some(1)).await.unwrap().unwrap();
    let original_queue = w.stores.queued().await;
    let knowledge = w.app.collected_knowledge("a-note", 1).await.unwrap();
    assert_eq!(knowledge.work, "a-note");
    assert_eq!(knowledge.version, 1);
    assert_eq!(knowledge.results.statements.len(), 4);
    assert_eq!(
        knowledge.results.statements[1].title.as_deref(),
        Some("A named consequence")
    );
    assert_eq!(
        knowledge.results.connections,
        [CollectedConnection {
            from: "s2".into(),
            to: "s1".into(),
            relation: CollectedRelation::ReferencesInManuscript
        }]
    );
    let public = serde_json::to_string(&knowledge).unwrap();
    assert!(
        !public.contains("private_evidence")
            && !public.contains("verified")
            && !public.contains("source_sha256")
    );
    assert!(
        w.app
            .formalization_leaderboard("all", "all")
            .await
            .unwrap()
            .is_empty()
    );
    assert!(w.app.collected_knowledge("a-note", 2).await.is_err());

    // A legacy bibliography index upgrades once, without touching the public delivery or queue.
    saved.id = "legacy-knowledge".into();
    saved.delivery.work_id = "legacy-knowledge".into();
    saved.source_index.as_mut().unwrap().results = None;
    w.stores.insert(&saved).await.unwrap();
    assert!(
        w.app
            .collected_knowledge("legacy-knowledge", 1)
            .await
            .unwrap()
            .results
            .statements
            .is_empty()
    );
    w.app
        .index_collected_paper(&admin, "legacy-knowledge", 1)
        .await
        .unwrap();
    w.app
        .index_collected_paper(&admin, "legacy-knowledge", 1)
        .await
        .unwrap();
    let mut after = w
        .stores
        .get("legacy-knowledge", Some(1))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(after.source_index.as_ref().unwrap().revision, 2);
    after.source_index = saved.source_index.clone();
    assert_eq!(after, saved);
    assert_eq!(w.stores.queued().await, original_queue);

    // Observations of other bytes cannot supply a public statement or connection.
    let mut stale = saved;
    stale.id = "stale-source".into();
    stale.delivery.work_id = "stale-source".into();
    stale.source_index = w
        .stores
        .get("a-note", Some(1))
        .await
        .unwrap()
        .unwrap()
        .source_index;
    stale.source_index.as_mut().unwrap().source_sha256 = "0".repeat(64);
    w.stores.insert(&stale).await.unwrap();
    assert!(
        w.app
            .collected_knowledge("stale-source", 1)
            .await
            .unwrap()
            .results
            .statements
            .is_empty()
    );
}

pub(super) struct PublishedArchive(pub(super) std::sync::atomic::AtomicUsize);
#[async_trait::async_trait]
impl crate::ports::ArchiveRegistry for PublishedArchive {
    async fn verify(
        &self,
        doi: &str,
        pdf: &BlobRef,
        source: &BlobRef,
    ) -> CoreResult<ArchiveCitation> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let (d, p, s) = package(1);
        assert_eq!(pdf.sha256, d.review.pdf_sha256);
        assert_eq!(source.sha256, d.review.source_sha256);
        assert_eq!(pdf.bytes, p.bytes.len() as u64);
        assert_eq!(source.bytes, s.bytes.len() as u64);
        if doi != "10.5281/zenodo.123" {
            return Err(CoreError::invalid("not this published manuscript"));
        }
        Ok(ArchiveCitation {
            doi: doi.into(),
            concept_doi: Some("10.5281/zenodo.122".into()),
        })
    }
}

#[tokio::test]
async fn outreach_archive_consent_is_private_versioned_and_retry_safe() {
    let mut w = World::new().await;
    let mut ports = w.stores.ports(Arc::new(SystemClock), Arc::new(FakeReader));
    ports.archives = Arc::new(PublishedArchive(std::sync::atomic::AtomicUsize::new(0)));
    w.app = App::with_internal_accounts(
        ports,
        Policy::default(),
        BTreeSet::new(),
        20,
        BTreeSet::from(["publisher".into()]),
    );
    let owner = w.person("publisher", &[]).await;
    let note = || {
        let (mut d, p, s) = package(1);
        d.producer = "trureturing-outreach".into();
        d.review.record["zenodo_consent"] = serde_json::json!("private-archive-grant");
        (d, p, s)
    };
    for bad in [
        serde_json::json!("  "),
        serde_json::json!(true),
        serde_json::Value::Null,
    ] {
        let (mut d, p, s) = note();
        d.review.record["zenodo_consent"] = bad;
        assert!(w.app.collect_pre_reviewed(&owner, d, p, s).await.is_err());
    }
    let (mut d, p, s) = note();
    d.paper.archive_doi = Some("10.5281/zenodo.123".into());
    assert!(w.app.collect_pre_reviewed(&owner, d, p, s).await.is_err());
    let (d, p, s) = note();
    let original = w.app.collect_pre_reviewed(&owner, d, p, s).await.unwrap();
    let public =
        serde_json::to_value(w.app.collected_paper("a-note", None).await.unwrap()).unwrap();
    assert!(!public.to_string().contains("private-archive-grant"));
    let marker = &public["outreach_archive"];
    assert_eq!(marker["marker"], "trureturing-outreach-zenodo-v1");
    assert_eq!(marker["pdf_sha256"], public["pdf"]["sha256"]);
    assert_eq!(marker["source_sha256"], public["source"]["sha256"]);
    assert_eq!(marker["authorized_at"], public["published_on"]);
    assert_eq!(
        w.app
            .collected_papers(Default::default(), None, None)
            .await
            .unwrap()
            .items[0]
            .outreach_archive
            .as_ref(),
        Some(marker)
    );
    let mut historical = w.stores.get("a-note", None).await.unwrap().unwrap();
    historical.outreach_archive_authorized = false;
    assert!(
        PublicCollectedPaper::from(&historical)
            .outreach_archive
            .is_none()
    );
    let next = || {
        let (mut d, mut p, s) = note();
        d.previous_version = Some(1);
        d.version = 3;
        p.bytes.push(1);
        d.review.pdf_sha256 = format!("{:x}", Sha256::digest(&p.bytes));
        (d, p, s)
    };
    let (d, p, s) = next();
    assert!(w.app.collect_pre_reviewed(&owner, d, p, s).await.is_err());
    let entry = ArchiveIndexEntry {
        kind: ArchiveIndexKind::Collected,
        id: "a-note".into(),
        version: 1,
        doi: "10.5281/zenodo.123".into(),
    };
    assert!(w.app.discover_archive_entry(&entry).await.unwrap());
    let (d, p, s) = note();
    let retry = w.app.collect_pre_reviewed(&owner, d, p, s).await.unwrap();
    assert_eq!(
        serde_json::to_value(original).unwrap(),
        serde_json::to_value(retry).unwrap()
    );
    let (mut d, p, s) = note();
    d.previous_version = Some(1);
    d.version = 2;
    assert!(w.app.collect_pre_reviewed(&owner, d, p, s).await.is_err());
    let (d, p, s) = next();
    w.app.collect_pre_reviewed(&owner, d, p, s).await.unwrap();
    let v = w.stores.get("a-note", Some(3)).await.unwrap().unwrap();
    let mut citation = ArchiveCitation {
        doi: "10.5281/zenodo.124".into(),
        concept_doi: Some("10.5281/zenodo.900".into()),
    };
    assert!(w.app.check_archive_lineage(&v, &citation).await.is_err());
    citation.concept_doi = Some("10.5281/zenodo.122".into());
    w.app.check_archive_lineage(&v, &citation).await.unwrap();
    citation.doi = entry.doi;
    assert!(w.app.check_archive_lineage(&v, &citation).await.is_err());
}

#[tokio::test]
async fn late_archive_is_owned_exact_version_set_once_and_preserves_delivery_receipt_and_queue() {
    let mut w = World::new().await;
    let registry = Arc::new(PublishedArchive(std::sync::atomic::AtomicUsize::new(0)));
    let mut ports = w.stores.ports(Arc::new(SystemClock), Arc::new(FakeReader));
    ports.archives = registry.clone();
    w.app = App::with_internal_accounts(
        ports,
        Policy::default(),
        BTreeSet::from(["admin".into()]),
        20,
        BTreeSet::from(["publisher".into(), "other-publisher".into()]),
    );
    let owner = w.person("publisher", &[]).await;
    let other = w.person("other-publisher", &[]).await;
    let reader = w.person("reader", &[]).await;
    let admin = w.person("admin", &[]).await;
    let (d, p, s) = package(1);
    let receipt = w.app.collect_pre_reviewed(&owner, d, p, s).await.unwrap();
    let saved = w.stores.get("a-note", Some(1)).await.unwrap().unwrap();
    let queue = w.stores.queued().await;
    let input = CollectedArchiveInput {
        doi: "10.5281/zenodo.123".into(),
        pdf_sha256: saved.pdf.sha256.clone(),
        source_sha256: saved.source.sha256.clone(),
    };
    for caller in [&other, &reader] {
        assert!(matches!(
            w.app
                .attach_collected_archive(caller, "a-note", 1, input.clone())
                .await,
            Err(CoreError::Forbidden(_))
        ));
    }
    let mut wrong = input.clone();
    wrong.pdf_sha256 = "0".repeat(64);
    assert!(
        w.app
            .attach_collected_archive(&owner, "a-note", 1, wrong)
            .await
            .is_err()
    );
    assert_eq!(registry.0.load(std::sync::atomic::Ordering::SeqCst), 0);
    let mut wrong = input.clone();
    wrong.doi = "10.5281/zenodo.999".into();
    assert!(
        w.app
            .attach_collected_archive(&owner, "a-note", 1, wrong)
            .await
            .is_err()
    );
    assert_eq!(
        w.stores.get("a-note", Some(1)).await.unwrap().unwrap(),
        saved
    );
    let public = w
        .app
        .attach_collected_archive(&owner, "a-note", 1, input.clone())
        .await
        .unwrap();
    assert_eq!(public.archive.as_ref().unwrap().doi, input.doi);
    assert_eq!(
        public.archive.as_ref().unwrap().concept_doi.as_deref(),
        Some("10.5281/zenodo.122")
    );
    let calls = registry.0.load(std::sync::atomic::Ordering::SeqCst);
    w.app
        .attach_collected_archive(&admin, "a-note", 1, input.clone())
        .await
        .unwrap();
    assert_eq!(registry.0.load(std::sync::atomic::Ordering::SeqCst), calls);
    let mut different = input;
    different.doi = "10.5281/zenodo.124".into();
    assert!(
        w.app
            .attach_collected_archive(&admin, "a-note", 1, different)
            .await
            .is_err()
    );
    let mut after = w.stores.get("a-note", Some(1)).await.unwrap().unwrap();
    after.archive = None;
    assert_eq!(after, saved);
    let (d, p, s) = package(1);
    assert_eq!(
        serde_json::to_value(w.app.collect_pre_reviewed(&owner, d, p, s).await.unwrap()).unwrap(),
        serde_json::to_value(receipt).unwrap()
    );
    assert_eq!(w.stores.queued().await, queue);
    let text = serde_json::to_string(&public).unwrap();
    assert!(
        !text.contains("archive_doi")
            && !text.contains("checked_at")
            && !text.contains("private_evidence")
    );
    let (d, p, s) = package(2);
    w.app.collect_pre_reviewed(&owner, d, p, s).await.unwrap();
    assert!(
        w.app
            .collected_paper("a-note", None)
            .await
            .unwrap()
            .archive
            .is_none()
    );
    assert!(
        w.app
            .collected_paper("a-note", Some(1))
            .await
            .unwrap()
            .archive
            .is_some()
    );
}

#[tokio::test]
async fn initial_published_archive_is_checked_before_storage_and_searchable_without_a_second_review()
 {
    let mut w = World::new().await;
    let registry = Arc::new(PublishedArchive(std::sync::atomic::AtomicUsize::new(0)));
    let mut ports = w.stores.ports(Arc::new(SystemClock), Arc::new(FakeReader));
    ports.archives = registry.clone();
    w.app = App::with_internal_accounts(
        ports,
        Policy::default(),
        BTreeSet::new(),
        20,
        BTreeSet::from(["publisher".into()]),
    );
    let owner = w.person("publisher", &[]).await;
    let (mut d, p, s) = package(1);
    // Absent metadata keeps the original serialized request (and historical retry digest).
    let old = serde_json::to_value(&d).unwrap();
    assert!(old["paper"].get("archive_doi").is_none());
    d.paper.archive_doi = Some("10.5281/zenodo.999".into());
    assert!(
        w.app
            .collect_pre_reviewed(&owner, d.clone(), package(1).1, package(1).2)
            .await
            .is_err()
    );
    assert!(w.stores.get("a-note", None).await.unwrap().is_none());
    assert!(w.stores.queued().await.is_empty());
    d.paper.archive_doi = Some("10.5281/zenodo.123".into());
    w.app
        .collect_pre_reviewed(&owner, d.clone(), package(1).1, package(1).2)
        .await
        .unwrap();
    w.app.collect_pre_reviewed(&owner, d, p, s).await.unwrap();
    assert_eq!(registry.0.load(std::sync::atomic::Ordering::SeqCst), 2);
    for doi in ["10.5281/zenodo.123", "10.5281/zenodo.122"] {
        let found = w
            .app
            .collected_papers(
                PaperSearch {
                    q: Some(doi.into()),
                    ..Default::default()
                },
                Some(10),
                None,
            )
            .await
            .unwrap();
        assert_eq!(found.items.len(), 1);
    }
    assert_eq!(
        w.stores.queued().await,
        vec![("collected:a-note:1".into(), JobKind::CollectedExplanation)]
    );
    // A corrupt/stale sidecar must not leak a DOI onto another source version.
    let mut saved = w.stores.get("a-note", None).await.unwrap().unwrap();
    saved.source.sha256 = "0".repeat(64);
    assert!(PublicCollectedPaper::from(&saved).archive.is_none());
}

#[tokio::test]
async fn collected_author_forms_share_one_search_and_one_public_name_without_changing_the_delivery()
{
    let mut w = World::new().await;
    w.app = App::with_internal_accounts(
        w.stores.ports(Arc::new(SystemClock), Arc::new(FakeReader)),
        Policy::default(),
        BTreeSet::new(),
        20,
        BTreeSet::from(["publisher".into()]),
    );
    let owner = w.person("publisher", &[]).await;
    let deliver = |work: &str, names: &[&str]| {
        let (mut d, p, s) = package(1);
        d.work_id = work.into();
        d.paper.authors = names
            .iter()
            .map(|name| serde_json::from_value(serde_json::json!({ "name": name })).unwrap())
            .collect();
        (d, p, s)
    };
    let works = [
        ("comma-note", vec!["Ma, Haobo", "Zhang, Wenlin"]),
        ("plain-note", vec!["Haobo Ma", "Wenlin Zhang"]),
        ("suffix-note", vec!["Smith, John, Jr."]),
        ("cjk-note", vec!["张文林"]),
    ];
    let mut receipts = vec![];
    for (work, names) in &works {
        let (d, p, s) = deliver(work, names);
        receipts.push(
            serde_json::to_value(w.app.collect_pre_reviewed(&owner, d, p, s).await.unwrap())
                .unwrap(),
        );
    }
    let found = async |name: &str| {
        let mut items = w
            .app
            .collected_papers(
                PaperSearch {
                    author: Some(name.into()),
                    ..Default::default()
                },
                None,
                None,
            )
            .await
            .unwrap()
            .items;
        items.sort_by(|a, b| a.id.cmp(&b.id));
        items
    };
    let ids = |items: &[PublicCollectedPaper]| -> Vec<String> {
        items.iter().map(|p| p.id.clone()).collect()
    };
    let names =
        |authors: &[Author]| -> Vec<String> { authors.iter().map(|a| a.name.clone()).collect() };
    let both = found("Haobo Ma").await;
    assert_eq!(ids(&both), ["comma-note", "plain-note"]);
    for query in ["Ma, Haobo", "haobo ma", "Zhang, Wenlin", "Wenlin Zhang"] {
        assert_eq!(ids(&found(query).await), ids(&both), "{query}");
    }
    assert!(found("John Smith").await.is_empty());
    assert_eq!(ids(&found("Smith, John").await), ["suffix-note"]);
    assert_eq!(ids(&found("文林").await), ["cjk-note"]);
    assert!(found("Ma Haobo").await.is_empty());
    // A name is matched within one author, never across two neighbours.
    assert!(found("Haobo Ma Wenlin").await.is_empty());
    // The free-text query takes a name in either written form as well.
    for q in ["Haobo Ma", "Ma, Haobo"] {
        let mut items = w
            .app
            .collected_papers(
                PaperSearch {
                    q: Some(q.into()),
                    ..Default::default()
                },
                None,
                None,
            )
            .await
            .unwrap()
            .items;
        items.sort_by(|a, b| a.id.cmp(&b.id));
        assert_eq!(ids(&items), ids(&both), "{q}");
    }

    for paper in &both {
        assert_eq!(names(&paper.paper.authors), ["Haobo Ma", "Wenlin Zhang"]);
    }
    let read = async |work: &str| {
        names(
            &w.app
                .collected_paper(work, Some(1))
                .await
                .unwrap()
                .paper
                .authors,
        )
    };
    assert_eq!(read("comma-note").await, ["Haobo Ma", "Wenlin Zhang"]);
    assert_eq!(read("suffix-note").await, ["Smith, John, Jr."]);
    assert_eq!(read("cjk-note").await, ["张文林"]);
    let graph = w
        .app
        .research_graph(ResearchGraphQuery {
            q: Some("Haobo Ma".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    let mut nodes: Vec<_> = graph
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.authors.join("; ")))
        .collect();
    nodes.sort();
    assert_eq!(
        nodes,
        [
            ("paper:comma-note", "Haobo Ma; Wenlin Zhang".to_owned()),
            ("paper:plain-note", "Haobo Ma; Wenlin Zhang".to_owned())
        ]
    );

    // The reviewed delivery, its digest and its replay are exactly as delivered.
    let saved = w.stores.get("comma-note", Some(1)).await.unwrap().unwrap();
    assert_eq!(
        names(&saved.delivery.paper.authors),
        ["Ma, Haobo", "Zhang, Wenlin"]
    );
    for ((work, names), receipt) in works.iter().zip(&receipts) {
        let before = w.stores.get(work, Some(1)).await.unwrap().unwrap();
        let (d, p, s) = deliver(work, names);
        assert_eq!(
            &serde_json::to_value(w.app.collect_pre_reviewed(&owner, d, p, s).await.unwrap())
                .unwrap(),
            receipt
        );
        assert_eq!(w.stores.get(work, Some(1)).await.unwrap().unwrap(), before);
    }
    // The other written form is a different delivery of an immutable version.
    let (d, p, s) = deliver("comma-note", &["Haobo Ma", "Wenlin Zhang"]);
    assert!(matches!(
        w.app.collect_pre_reviewed(&owner, d, p, s).await,
        Err(CoreError::Conflict(_))
    ));
}

#[tokio::test]
async fn internal_methodology_versions_are_immutable_public_history_without_private_reviews() {
    let mut w = World::new().await;
    w.app = App::with_internal_accounts(
        w.stores.ports(Arc::new(SystemClock), Arc::new(FakeReader)),
        Policy::default(),
        BTreeSet::from(["admin".into()]),
        20,
        BTreeSet::from(["publisher".into()]),
    );
    let owner = w.person("publisher", &[]).await;
    let outsider = w.person("outsider", &[Role::Admin]).await;
    for version in 1..=2 {
        let (mut d, pdf, source) = package(version);
        d.review.verdict = "INTERNAL_EDITORIAL".into();
        d.paper.kind = Some(SubmissionKind::Methodology);
        d.paper.repository_url = Some("https://github.com/mathesis-papers/protocol".into());
        d.paper.version_label = Some(format!("v{version}.0"));
        d.paper.changelog = Some(format!("Release {version}: checked protocol changes."));
        assert!(
            w.app
                .collect_pre_reviewed(
                    &outsider,
                    d.clone(),
                    Upload {
                        filename: pdf.filename.clone(),
                        bytes: pdf.bytes.clone()
                    },
                    Upload {
                        filename: source.filename.clone(),
                        bytes: source.bytes.clone()
                    }
                )
                .await
                .is_err()
        );
        let receipt = w
            .app
            .collect_pre_reviewed(
                &owner,
                d.clone(),
                Upload {
                    filename: pdf.filename.clone(),
                    bytes: pdf.bytes.clone(),
                },
                Upload {
                    filename: source.filename.clone(),
                    bytes: source.bytes.clone(),
                },
            )
            .await
            .unwrap();
        let retry = w
            .app
            .collect_pre_reviewed(
                &owner,
                d.clone(),
                Upload {
                    filename: pdf.filename.clone(),
                    bytes: pdf.bytes.clone(),
                },
                Upload {
                    filename: source.filename.clone(),
                    bytes: source.bytes.clone(),
                },
            )
            .await
            .unwrap();
        assert_eq!(
            serde_json::to_value(receipt).unwrap(),
            serde_json::to_value(retry).unwrap()
        );
        d.paper.changelog = Some("Changed under the same version".into());
        assert!(matches!(
            w.app.collect_pre_reviewed(&owner, d, pdf, source).await,
            Err(CoreError::Conflict(_))
        ));
    }
    for version in [None, Some(1)] {
        let public =
            serde_json::to_value(w.app.collected_paper("a-note", version).await.unwrap()).unwrap();
        assert_eq!(public["kind"], "methodology");
        assert_eq!(
            public["issues_url"],
            "https://github.com/mathesis-papers/protocol/issues"
        );
        assert_eq!(public["versions"].as_array().unwrap().len(), 2);
        assert_eq!(public["versions"][0]["version_label"], "v1.0");
        assert_eq!(
            public["versions"][1]["changelog"],
            "Release 2: checked protocol changes."
        );
        assert!(!public.to_string().contains("private_evidence"));
        assert!(public.get("review").is_none());
    }
    let list = w
        .app
        .collected_papers(
            PaperSearch {
                kind: Some(SubmissionKind::Methodology),
                ..Default::default()
            },
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(list.items.len(), 1);
    let math = w
        .app
        .collected_papers(
            PaperSearch {
                exclude_kind: Some(SubmissionKind::Methodology),
                ..Default::default()
            },
            None,
            None,
        )
        .await
        .unwrap();
    assert!(math.items.is_empty());
    assert!(
        w.stores
            .queued()
            .await
            .iter()
            .all(|(_, kind)| *kind == JobKind::CollectedExplanation)
    );
}
