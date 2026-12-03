//! Mechanical readings of frozen public PDFs, independent of private reviews.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::BlobRef;
use crate::{CoreError, CoreResult};

pub const PDF_READING_PROTOCOL: &str = "mathesis.published-pdf-text.v1";
pub const PDF_READING_MAX_BYTES: usize = 4 * 1024 * 1024;
pub const PDF_READING_TEXT_PATH: &str = "source-reading.txt";
pub const PDF_READING_RECEIPT_PATH: &str = "source-reading.json";

pub fn source_reading_path(version: u32, receipt: &str, filename: &str) -> String {
    format!("derived/v{version}/{receipt}/{filename}")
}
pub fn source_reading_pdf_url(work: &str, version: u32) -> String {
    format!("/api/v1/prepared-targets/sources/{work}/pdf?version={version}")
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadingFile {
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdfExtractor {
    pub implementation: String,
    pub version: String,
    pub arguments: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadingPage {
    pub number: u32,
    pub start: u64,
    pub end: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicSourceReading {
    pub schema: String,
    pub protocol: String,
    pub basis: String,
    pub work: String,
    pub version: u32,
    pub archive_sha256: String,
    pub pdf: ReadingFile,
    pub pdf_url: String,
    pub text: ReadingFile,
    pub extractor: PdfExtractor,
    pub pages: Vec<ReadingPage>,
    pub limitations: Vec<String>,
}

/// The native PDF reader supplies only these observations, never a review.
pub struct PdfTextExtraction {
    pub text: String,
    pub extractor: PdfExtractor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicSourceReadingDocument {
    pub receipt: PublicSourceReading,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CachedSourceReading {
    pub receipt: PublicSourceReading,
    pub text: BlobRef,
}

/// None records that the complete original package is already readable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceReadingCache {
    pub key: String,
    pub reading: Option<CachedSourceReading>,
}

impl SourceReadingCache {
    pub fn equivalent(&self, other: &Self) -> bool {
        self.key == other.key
            && match (&self.reading, &other.reading) {
                (None, None) => true,
                (Some(a), Some(b)) => {
                    a.receipt == b.receipt
                        && a.text.sha256 == b.text.sha256
                        && a.text.bytes == b.text.bytes
                }
                _ => false,
            }
    }
}

pub fn source_reading_key(work: &str, version: u32, archive: &str, pdf: &str) -> String {
    digest(
        &serde_json::to_vec(&(PDF_READING_PROTOCOL, work, version, archive, pdf))
            .expect("source reading identity is serializable"),
    )
}

impl PublicSourceReading {
    pub fn validate_text(&self, text: &str) -> CoreResult<()> {
        let rebuilt = Self::from_extraction(
            &self.work,
            self.version,
            &self.archive_sha256,
            &BlobRef {
                id: String::new(),
                bytes: self.pdf.bytes,
                sha256: self.pdf.sha256.clone(),
            },
            &self.pdf_url,
            &PdfTextExtraction {
                text: text.into(),
                extractor: self.extractor.clone(),
            },
        )?;
        if &rebuilt != self {
            return Err(CoreError::invalid(
                "source reading receipt differs from exact text",
            ));
        }
        Ok(())
    }
    pub fn from_extraction(
        work: &str,
        version: u32,
        archive_sha256: &str,
        pdf: &BlobRef,
        pdf_url: &str,
        extraction: &PdfTextExtraction,
    ) -> CoreResult<Self> {
        let text = &extraction.text;
        if text.len() > PDF_READING_MAX_BYTES
            || text.chars().filter(|c| c.is_alphanumeric()).count() < 20
            || extraction.extractor.implementation != "pdftotext"
            || extraction.extractor.version.is_empty()
            || extraction.extractor.version.len() > 200
            || !extraction
                .extractor
                .version
                .starts_with("pdftotext version ")
            || extraction.extractor.version.chars().any(char::is_control)
            || extraction.extractor.arguments != ["-q", "-layout", "-enc", "UTF-8", "-l", "501"]
            || pdf_url != source_reading_pdf_url(work, version)
        {
            return Err(CoreError::invalid("invalid bounded public PDF reading"));
        }
        let mut pages = Vec::new();
        let mut start = 0;
        for (offset, byte) in text.bytes().enumerate() {
            if byte == 12 {
                pages.push(ReadingPage {
                    number: pages.len() as u32 + 1,
                    start: start as u64,
                    end: offset as u64,
                    sha256: digest(&text.as_bytes()[start..offset]),
                });
                start = offset + 1;
            }
        }
        if start < text.len() {
            pages.push(ReadingPage {
                number: pages.len() as u32 + 1,
                start: start as u64,
                end: text.len() as u64,
                sha256: digest(&text.as_bytes()[start..]),
            });
        }
        if pages.is_empty() || pages.len() > 500 {
            return Err(CoreError::invalid("public PDF reading exceeds 500 pages"));
        }
        Ok(Self {
            schema: "mathesis.paper-source-reading.v1".into(),
            protocol: PDF_READING_PROTOCOL.into(),
            basis: "published_pdf_text".into(),
            work: work.into(),
            version,
            archive_sha256: archive_sha256.into(),
            pdf: ReadingFile {
                bytes: pdf.bytes,
                sha256: pdf.sha256.clone(),
            },
            pdf_url: pdf_url.into(),
            text: ReadingFile {
                bytes: text.len() as u64,
                sha256: digest(text.as_bytes()),
            },
            extractor: extraction.extractor.clone(),
            pages,
            limitations: vec![
                "Derived from the frozen published PDF text layer. Mathematical symbols, reading order, figures and tables require comparison with that PDF; no OCR or mathematical verification was performed.".into(),
            ],
        })
    }

    pub fn canonical_bytes(&self) -> CoreResult<Vec<u8>> {
        fn sorted(value: serde_json::Value) -> serde_json::Value {
            match value {
                serde_json::Value::Object(object) => {
                    let ordered: std::collections::BTreeMap<_, _> = object.into_iter().collect();
                    serde_json::Value::Object(
                        ordered
                            .into_iter()
                            .map(|(key, value)| (key, sorted(value)))
                            .collect(),
                    )
                }
                serde_json::Value::Array(array) => {
                    serde_json::Value::Array(array.into_iter().map(sorted).collect())
                }
                value => value,
            }
        }
        let value = sorted(
            serde_json::to_value(self)
                .map_err(|_| CoreError::invalid("source reading receipt cannot be serialized"))?,
        );
        serde_json::to_vec(&value)
            .map_err(|_| CoreError::invalid("source reading receipt cannot be serialized"))
    }
    pub fn sha256(&self) -> CoreResult<String> {
        Ok(digest(&self.canonical_bytes()?))
    }
}
