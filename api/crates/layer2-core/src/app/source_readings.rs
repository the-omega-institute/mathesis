//! Cached mechanical PDF readings. Public routes cannot initiate extraction.
use sha2::{Digest, Sha256};

use super::{App, prepared_targets::Source};
use crate::{CoreError, CoreResult, model::*};

fn intact(bytes: &[u8], blob: &BlobRef) -> bool {
    bytes.len() as u64 == blob.bytes && format!("{:x}", Sha256::digest(bytes)) == blob.sha256
}
fn key(source: &Source) -> Option<String> {
    let pdf = source.pdf.as_ref()?;
    Some(source_reading_key(
        &source.public.work,
        source.public.version,
        &source.archive.sha256,
        &pdf.sha256,
    ))
}

impl App {
    /// Always serves the frozen public PDF, including to signed-in authors.
    pub async fn public_source_pdf(
        &self,
        work: &str,
        version: Option<u32>,
    ) -> CoreResult<super::PaperFile> {
        let source = self
            .prepared_source(work, version)
            .await?
            .ok_or_else(|| CoreError::not_found("public source PDF", work))?;
        let pdf = source
            .pdf
            .as_ref()
            .ok_or_else(|| CoreError::not_found("public source PDF", work))?;
        let bytes = self
            .ports
            .blobs
            .get(&pdf.id)
            .await?
            .ok_or_else(|| CoreError::Unavailable("frozen public PDF is missing".into()))?;
        if !intact(&bytes, pdf) {
            return Err(CoreError::Unavailable(
                "frozen public PDF failed integrity".into(),
            ));
        }
        if self
            .prepared_source(work, Some(source.public.version))
            .await?
            .is_none_or(|live| key(&live) != key(&source))
        {
            return Err(CoreError::not_found("public source PDF", work));
        }
        Ok(super::PaperFile {
            content_type: "application/pdf",
            filename: format!("{work}-v{}.pdf", source.public.version),
            bytes,
        })
    }
    pub(super) async fn prepared_reading_current(
        &self,
        source: &Source,
        target: &PreparedPaperTarget,
    ) -> CoreResult<bool> {
        let Some(binding) = &target.source.reading else {
            return Ok(true);
        };
        let Some(reading) = self.cached_public_source_reading(source).await? else {
            return Ok(false);
        };
        Ok(binding.protocol == PDF_READING_PROTOCOL
            && binding.pdf_sha256 == reading.receipt.pdf.sha256
            && binding.pdf_url == reading.receipt.pdf_url
            && binding.receipt_sha256 == reading.receipt.sha256()?
            && target.source.sha256 == reading.receipt.text.sha256
            && target.source.bytes == reading.receipt.text.bytes
            && target.source.path
                == source_reading_path(
                    target.version,
                    &binding.receipt_sha256,
                    PDF_READING_TEXT_PATH,
                ))
    }
    pub(super) async fn cached_public_source_reading(
        &self,
        source: &Source,
    ) -> CoreResult<Option<CachedSourceReading>> {
        let Some(cache_key) = key(source) else {
            return Ok(None);
        };
        let Some(pdf) = &source.pdf else {
            return Ok(None);
        };
        let Some(cache) = self.ports.materials.source_reading(&cache_key).await? else {
            return Ok(None);
        };
        let Some(reading) = cache.reading else {
            return Ok(None);
        };
        let receipt = &reading.receipt;
        if cache.key != cache_key
            || receipt.protocol != PDF_READING_PROTOCOL
            || receipt.work != source.public.work
            || receipt.version != source.public.version
            || receipt.archive_sha256 != source.archive.sha256
            || receipt.pdf.sha256 != pdf.sha256
            || receipt.pdf.bytes != pdf.bytes
            || Some(&receipt.pdf_url) != source.public.pdf_url.as_ref()
            || receipt.text.sha256 != reading.text.sha256
            || receipt.text.bytes != reading.text.bytes
        {
            return Err(CoreError::Unavailable(
                "cached public source reading identity differs".into(),
            ));
        }
        Ok(Some(reading))
    }

    /// Cached bytes only, with the same current public archive/consent gate.
    pub async fn public_source_reading(
        &self,
        work: &str,
        version: Option<u32>,
    ) -> CoreResult<PublicSourceReadingDocument> {
        let source = self
            .prepared_source(work, version)
            .await?
            .ok_or_else(|| CoreError::not_found("public source reading", work))?;
        let cached = self
            .cached_public_source_reading(&source)
            .await?
            .ok_or_else(|| CoreError::not_found("public source reading", work))?;
        let bytes = self
            .ports
            .blobs
            .get(&cached.text.id)
            .await?
            .ok_or_else(|| {
                CoreError::Unavailable("cached source reading text is missing".into())
            })?;
        if !intact(&bytes, &cached.text) || bytes.len() > PDF_READING_MAX_BYTES {
            return Err(CoreError::Unavailable(
                "cached source reading text failed integrity".into(),
            ));
        }
        let text = String::from_utf8(bytes)
            .map_err(|_| CoreError::Unavailable("cached source reading is not UTF-8".into()))?;
        let rebuilt = PublicSourceReading::from_extraction(
            work,
            source.public.version,
            &source.archive.sha256,
            source
                .pdf
                .as_ref()
                .ok_or_else(|| CoreError::not_found("public source reading", work))?,
            source.public.pdf_url.as_deref().unwrap_or_default(),
            &PdfTextExtraction {
                text: text.clone(),
                extractor: cached.receipt.extractor.clone(),
            },
        )?;
        if rebuilt != cached.receipt {
            return Err(CoreError::Unavailable(
                "cached source reading receipt differs from its text".into(),
            ));
        }
        // Visibility/version may change while blobs are being read.
        if self
            .prepared_source(work, Some(source.public.version))
            .await?
            .is_none_or(|live| key(&live) != key(&source))
        {
            return Err(CoreError::not_found("public source reading", work));
        }
        Ok(PublicSourceReadingDocument {
            receipt: cached.receipt,
            text,
        })
    }

    /// One bounded background attempt. No model, TeX compilation or remote write.
    pub async fn prepare_public_source_reading(&self, work: &str, version: u32) -> CoreResult<()> {
        let Some(source) = self.prepared_source(work, Some(version)).await? else {
            return Ok(());
        };
        let Some(cache_key) = key(&source) else {
            return Ok(());
        };
        let Some(pdf_ref) = source.pdf.as_ref() else {
            return Ok(());
        };
        if self
            .ports
            .materials
            .source_reading(&cache_key)
            .await?
            .is_some()
        {
            return Ok(());
        }
        let archive = self
            .ports
            .blobs
            .get(&source.archive.id)
            .await?
            .ok_or_else(|| CoreError::Unavailable("public source archive is missing".into()))?;
        if !intact(&archive, &source.archive) {
            return Err(CoreError::Unavailable(
                "public source archive failed integrity".into(),
            ));
        }
        let original_readable =
            self.ports
                .reader
                .complete_text_members(&archive)
                .is_ok_and(|files| {
                    !files.is_empty()
                        && files.len() <= 16
                        && files.values().map(Vec::len).sum::<usize>() <= 2 * 1024 * 1024
                        && files.values().all(|bytes| {
                            !bytes.is_empty()
                                && !bytes.starts_with(b"%PDF-")
                                && !bytes.contains(&0)
                                && std::str::from_utf8(bytes).is_ok()
                        })
                });
        let reading = if original_readable {
            None
        } else {
            let pdf =
                self.ports.blobs.get(&pdf_ref.id).await?.ok_or_else(|| {
                    CoreError::Unavailable("frozen published PDF is missing".into())
                })?;
            if !intact(&pdf, pdf_ref) {
                return Err(CoreError::Unavailable(
                    "frozen published PDF failed integrity".into(),
                ));
            }
            let extraction = self
                .ports
                .reader
                .public_pdf_text(pdf)
                .await
                .map_err(CoreError::Unavailable)?;
            let receipt = PublicSourceReading::from_extraction(
                work,
                version,
                &source.archive.sha256,
                pdf_ref,
                source.public.pdf_url.as_deref().unwrap_or_default(),
                &extraction,
            )?;
            let text = self
                .ports
                .blobs
                .put(extraction.text.as_bytes(), "text/plain; charset=utf-8")
                .await?;
            Some(CachedSourceReading { receipt, text })
        };
        if self
            .prepared_source(work, Some(version))
            .await?
            .is_none_or(|live| key(&live).as_ref() != Some(&cache_key))
        {
            if let Some(reading) = reading {
                self.ports.blobs.discard(&reading.text.id).await?;
            }
            return Ok(());
        }
        let proposed = SourceReadingCache {
            key: cache_key.clone(),
            reading,
        };
        let result = self.ports.materials.insert_source_reading(&proposed).await;
        // An ambiguous database write may have succeeded: delete only after a
        // read confirms that this fresh blob is not the cache's referenced blob.
        // An absent follow-up read cannot exclude a still-completing insert.
        if let Some(ours) = &proposed.reading {
            let observed = match &result {
                Ok(saved) => Ok(Some(saved.clone())),
                Err(_) => self.ports.materials.source_reading(&cache_key).await,
            };
            if observed.as_ref().is_ok_and(|saved| {
                saved.as_ref().is_some_and(|saved| {
                    saved
                        .reading
                        .as_ref()
                        .is_none_or(|r| r.text.id != ours.text.id)
                })
            }) {
                self.ports.blobs.discard(&ours.text.id).await?;
            }
        }
        result.map(|_| ())
    }

    /// Existing record/collection stores remain the discovery authority.
    pub async fn source_reading_candidates(&self) -> CoreResult<Vec<(String, u32)>> {
        let mut candidates = Vec::new();
        let mut before = None;
        loop {
            let page = self.ports.records.list(100, before).await?;
            for record in page.items {
                if let Some(source) = self.prepared_source(record.id.as_str(), None).await? {
                    if let Some(cache_key) = key(&source) {
                        if self
                            .ports
                            .materials
                            .source_reading(&cache_key)
                            .await?
                            .is_none()
                        {
                            candidates.push((source.public.work, source.public.version));
                        }
                    }
                }
            }
            before = page.next_before;
            if before.is_none() {
                break;
            }
        }
        let mut before = None;
        loop {
            let page = self
                .ports
                .collected
                .list(&PaperSearch::default(), 100, before)
                .await?;
            for paper in page.items {
                if let Some(source) = self
                    .prepared_source(&paper.delivery.work_id, Some(paper.delivery.version))
                    .await?
                {
                    if let Some(cache_key) = key(&source) {
                        if self
                            .ports
                            .materials
                            .source_reading(&cache_key)
                            .await?
                            .is_none()
                        {
                            candidates.push((source.public.work, source.public.version));
                        }
                    }
                }
            }
            before = page.next_before;
            if before.is_none() {
                break;
            }
        }
        Ok(candidates)
    }
}
