use super::*;
use crate::ports::{BlobStore, CollectedPaperStore, MaterialsStore};
use std::sync::atomic::{AtomicUsize, Ordering};

struct ReadingReader(Arc<AtomicUsize>);
#[async_trait::async_trait]
impl PaperReader for ReadingReader {
    fn read(&self, bytes: &[u8], filename: &str) -> Result<ReadPaper, String> {
        FakeReader.read(bytes, filename)
    }
    async fn public_pdf_text(&self, _bytes: Vec<u8>) -> Result<PdfTextExtraction, String> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(PdfTextExtraction {
            text: "Theorem 1. Every even integer is divisible by two.\n\u{c}Proof. By definition of even.\n\u{c}".into(),
            extractor: PdfExtractor {
                implementation: "pdftotext".into(),
                version: "pdftotext version test".into(),
                arguments: ["-q", "-layout", "-enc", "UTF-8", "-l", "501"].map(str::to_owned).to_vec(),
            },
        })
    }
}

async fn world() -> (World, Caller, Arc<AtomicUsize>) {
    let mut w = World::new().await;
    let calls = Arc::new(AtomicUsize::new(0));
    w.app = App::with_internal_accounts(
        w.stores.ports(
            Arc::new(SystemClock),
            Arc::new(ReadingReader(calls.clone())),
        ),
        Policy::default(),
        BTreeSet::new(),
        20,
        BTreeSet::from(["publisher".into()]),
    );
    let publisher = w.person("publisher", &[]).await;
    let (delivery, pdf, source) = super::collected::package(1);
    w.app
        .collect_pre_reviewed(&publisher, delivery, pdf, source)
        .await
        .unwrap();
    (w, publisher, calls)
}

#[tokio::test]
async fn public_get_reads_cache_only_and_a_new_edition_hides_the_old_reading() {
    let (w, publisher, calls) = world().await;
    assert!(matches!(
        w.app.public_source_reading("a-note", Some(1)).await,
        Err(CoreError::NotFound { .. })
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let queued = w.stores.queued().await;
    w.app
        .prepare_public_source_reading("a-note", 1)
        .await
        .unwrap();
    let document = w
        .app
        .public_source_reading("a-note", Some(1))
        .await
        .unwrap();
    assert_eq!(document.receipt.basis, "published_pdf_text");
    assert_eq!(document.receipt.pages.len(), 2);
    assert_eq!(document.receipt.pages[0].start, 0);
    let end = document.receipt.pages[0].end as usize;
    assert_eq!(&document.text.as_bytes()[end..end + 1], b"\x0c");
    assert_eq!(document.receipt.pages[1].start, end as u64 + 1);
    assert_eq!(
        w.app
            .prepared_paper_source("a-note", Some(1))
            .await
            .unwrap()
            .reading,
        Some(document.receipt)
    );
    w.app
        .prepare_public_source_reading("a-note", 1)
        .await
        .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(w.stores.queued().await, queued);
    let (delivery, pdf, source) = super::collected::package(2);
    w.app
        .collect_pre_reviewed(&publisher, delivery, pdf, source)
        .await
        .unwrap();
    assert!(matches!(
        w.app.public_source_reading("a-note", Some(1)).await,
        Err(CoreError::NotFound { .. })
    ));
}

#[tokio::test]
async fn a_prepared_derivative_joins_the_core_reading_not_model_supplied_text() {
    let (w, _, _) = world().await;
    w.app
        .prepare_public_source_reading("a-note", 1)
        .await
        .unwrap();
    let reading = w
        .app
        .public_source_reading("a-note", Some(1))
        .await
        .unwrap();
    let receipt_hash = reading.receipt.sha256().unwrap();
    let mut feed: serde_json::Value = serde_json::from_slice(include_bytes!(
        "../../../../../fixtures/prepared-paper-targets-index.json"
    ))
    .unwrap();
    let row = &mut feed["targets"][0];
    row["archive_sha256"] = reading.receipt.archive_sha256.clone().into();
    let path = source_reading_path(1, &receipt_hash, PDF_READING_TEXT_PATH);
    row["source"]["path"] = path.clone().into();
    row["source"]["url"] = format!(
        "https://github.com/{}/blob/{}/{path}",
        row["repository"]["origin"].as_str().unwrap(),
        row["source"]["revision"].as_str().unwrap()
    )
    .into();
    row["source"]["sha256"] = reading.receipt.text.sha256.clone().into();
    row["source"]["bytes"] = reading.receipt.text.bytes.into();
    row["source"]["reading"] = serde_json::json!({"protocol":PDF_READING_PROTOCOL,"receipt_sha256":receipt_hash,"pdf_sha256":reading.receipt.pdf.sha256,"pdf_url":reading.receipt.pdf_url});
    assert_eq!(
        w.app
            .reconcile_prepared_targets_index(&serde_json::to_vec(&feed).unwrap())
            .await
            .unwrap(),
        1
    );
    feed["generated_at"] = "2026-12-02T00:01:00Z".into();
    feed["targets"][0]["source"]["sha256"] = "a".repeat(64).into();
    assert_eq!(
        w.app
            .reconcile_prepared_targets_index(&serde_json::to_vec(&feed).unwrap())
            .await
            .unwrap(),
        0
    );
    let saved = CollectedPaperStore::get(w.stores.as_ref(), "a-note", Some(1))
        .await
        .unwrap()
        .unwrap();
    let cache_key = source_reading_key("a-note", 1, &saved.source.sha256, &saved.pdf.sha256);
    let cache = w.stores.source_reading(&cache_key).await.unwrap().unwrap();
    let mut changed = cache.clone();
    changed.reading.as_mut().unwrap().receipt.pdf.sha256 = "b".repeat(64);
    assert!(w.stores.insert_source_reading(&changed).await.is_err());
    assert_eq!(
        w.stores.source_reading(&cache_key).await.unwrap(),
        Some(cache)
    );
    let snapshot = w.stores.load_prepared_targets().await.unwrap();
    let cached = w.stores.source_reading(&cache_key).await.unwrap().unwrap();
    w.stores
        .discard(&cached.reading.unwrap().text.id)
        .await
        .unwrap();
    feed["generated_at"] = "2026-12-02T00:02:00Z".into();
    feed["targets"][0]["source"]["sha256"] = reading.receipt.text.sha256.into();
    assert!(matches!(
        w.app
            .reconcile_prepared_targets_index(&serde_json::to_vec(&feed).unwrap())
            .await,
        Err(CoreError::Unavailable(_))
    ));
    assert_eq!(w.stores.load_prepared_targets().await.unwrap(), snapshot);
}

#[tokio::test]
async fn the_original_pdf_link_serves_frozen_bytes_even_after_an_author_recompile() {
    use crate::ports::{RecordStore, SubmissionStore};
    let w = World::new().await;
    let author = w.person("author", &[]).await;
    let submitted = w.submit(&author, "t", false).await;
    let mut paper = submitted.clone();
    let record = RecordId::from("WP-2026-0007");
    let frozen = w
        .stores
        .put(b"%PDF frozen publication", "application/pdf")
        .await
        .unwrap();
    let version = paper.versions.last_mut().unwrap();
    version.pdf = Some(frozen);
    version.archive_consent = Some(ArchiveConsent {
        marker: PUBLIC_ARCHIVE_CONSENT_VERSION.into(),
        version: version.number,
        source_sha256: version.archive.sha256.clone(),
        at: chrono::Utc::now(),
    });
    paper.status = SubmissionStatus::Accepted {
        record: record.clone(),
    };
    paper.analysis_visibility = Visibility::Public;
    paper.revision += 1;
    SubmissionStore::replace(w.stores.as_ref(), &paper, submitted.revision)
        .await
        .unwrap();
    RecordStore::insert(
        w.stores.as_ref(),
        &Record {
            kind: paper.kind,
            id: record.clone(),
            publication: Some(Box::new(paper.clone())),
            submission: paper.id.clone(),
            title: paper.title.clone(),
            authors: paper.authors.clone(),
            basis: AdmissionBasis::EscapeWitness,
            accepted_by: author.person.clone(),
            accepted_at: chrono::Utc::now(),
        },
    )
    .await
    .unwrap();
    let previous = paper.revision;
    paper.versions.last_mut().unwrap().pdf = Some(
        w.stores
            .put(b"%PDF later author preview", "application/pdf")
            .await
            .unwrap(),
    );
    paper.revision += 1;
    SubmissionStore::replace(w.stores.as_ref(), &paper, previous)
        .await
        .unwrap();
    assert_eq!(
        w.app
            .paper_file(Some(&author), &paper.id, Some(1), true)
            .await
            .unwrap()
            .bytes,
        b"%PDF later author preview"
    );
    assert_eq!(
        w.app
            .public_source_pdf(record.as_str(), Some(1))
            .await
            .unwrap()
            .bytes,
        b"%PDF frozen publication"
    );
    assert_eq!(
        w.app
            .prepared_paper_source(record.as_str(), Some(1))
            .await
            .unwrap()
            .pdf_url
            .as_deref(),
        Some("/api/v1/prepared-targets/sources/WP-2026-0007/pdf?version=1")
    );
    let previous = paper.revision;
    paper.analysis_visibility = Visibility::Private;
    paper.revision += 1;
    SubmissionStore::replace(w.stores.as_ref(), &paper, previous)
        .await
        .unwrap();
    assert!(matches!(
        w.app.public_source_pdf(record.as_str(), Some(1)).await,
        Err(CoreError::NotFound { .. })
    ));
}
