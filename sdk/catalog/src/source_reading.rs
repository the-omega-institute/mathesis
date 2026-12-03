//! Official cached PDF text is a derivative, never an original archive member.
use super::*;

pub fn validate(
    document: &Value,
    work: &str,
    version: u64,
    archive: &str,
    pdf: &str,
) -> Result<(Vec<u8>, Vec<u8>)> {
    let reading: mathesis_core::model::PublicSourceReadingDocument =
        serde_json::from_value(document.clone())?;
    let receipt = &reading.receipt;
    if receipt.work != work
        || u64::from(receipt.version) != version
        || receipt.archive_sha256 != archive
        || receipt.pdf.sha256 != pdf
        || receipt.pdf.bytes == 0
    {
        return Err(msg("official PDF source reading identity differs"));
    }
    receipt
        .validate_text(&reading.text)
        .map_err(|error| msg(error.to_string()))?;
    Ok((
        receipt
            .canonical_bytes()
            .map_err(|error| msg(error.to_string()))?,
        reading.text.into_bytes(),
    ))
}

/// Missing cache never prevents archiving the original public manuscript.
pub(super) fn acquire(
    client: &Client,
    base: &str,
    work: &str,
    version: u64,
    root: &Path,
    report: &Value,
) -> Result<Option<Value>> {
    if !root.join("manuscript").is_dir()
        || !root.join("source.archive").is_file()
        || !root.join("paper.pdf").is_file()
        || report["source_sha256"].as_str().is_none()
        || report["pdf_sha256"].as_str().is_none()
    {
        return Ok(None);
    }
    let public_url = format!(
        "{}/api/v1/prepared-targets/sources/{work}?version={version}",
        normalize_base(base)
    );
    let Ok(advertised) = get_json(client, &public_url) else {
        return Ok(None);
    };
    if !advertised["reading"].is_object() {
        return Ok(None);
    }
    let url = format!(
        "{}/api/v1/prepared-targets/sources/{work}/reading?version={version}",
        normalize_base(base)
    );
    let Ok(bytes) = request_bytes(client, &url) else {
        return Ok(None);
    };
    if bytes.len() > 32 * 1024 * 1024 {
        return Ok(None);
    }
    let Ok(document) = serde_json::from_slice::<Value>(&bytes) else {
        return Ok(None);
    };
    let Ok((receipt, text)) = validate(
        &document,
        work,
        version,
        report["source_sha256"].as_str().unwrap_or_default(),
        report["pdf_sha256"].as_str().unwrap_or_default(),
    ) else {
        return Ok(None);
    };
    let public_url = format!(
        "{}/api/v1/prepared-targets/sources/{work}?version={version}",
        normalize_base(base)
    );
    let Ok(public) = get_json(client, &public_url) else {
        return Ok(None);
    };
    if public["work"] != work
        || public["version"] != version
        || public["archive_sha256"] != report["source_sha256"]
        || public["pdf"]["sha256"] != report["pdf_sha256"]
        || public["reading"] != document["receipt"]
    {
        return Ok(None);
    }
    if public["pdf"] != document["receipt"]["pdf"]
        || document["receipt"]["pdf"]["bytes"] != report["pdf_bytes"]
    {
        return Ok(None);
    }
    let directory = root
        .join("derived")
        .join(format!("v{version}"))
        .join(sha256(&receipt));
    fs::create_dir_all(&directory)?;
    fs::write(directory.join("source-reading.json"), receipt)?;
    fs::write(directory.join("source-reading.txt"), text)?;
    Ok(Some(document["receipt"].clone()))
}

/// Keep derivatives outside every paper projection and immutable edition copy.
pub(super) fn render_current(frozen: &Path, output: &Path, work: &Work) -> Result<()> {
    let report = frozen.join("fetch.json");
    if !report.is_file() {
        return Ok(());
    }
    let report = read_json(&report)?;
    let Some(raw) = report.get("source_reading") else {
        return Ok(());
    };
    let receipt: mathesis_core::model::PublicSourceReading = serde_json::from_value(raw.clone())?;
    if receipt.work != work.work
        || Some(i64::from(receipt.version)) != work.current_version
        || Some(receipt.archive_sha256.as_str())
            != work.source.as_ref().and_then(|s| s["sha256"].as_str())
        || Some(receipt.pdf.sha256.as_str()) != work.pdf.as_ref().and_then(|p| p["sha256"].as_str())
    {
        return Err(msg("staged reading differs from current source work"));
    }
    let relative = PathBuf::from("derived")
        .join(format!("v{}", receipt.version))
        .join(receipt.sha256().map_err(|error| msg(error.to_string()))?);
    let source = frozen.join(&relative);
    let text = fs::read_to_string(source.join("source-reading.txt"))?;
    receipt
        .validate_text(&text)
        .map_err(|error| msg(error.to_string()))?;
    let bytes = receipt
        .canonical_bytes()
        .map_err(|error| msg(error.to_string()))?;
    if fs::read(source.join("source-reading.json"))? != bytes {
        return Err(msg("staged reading receipt bytes differ"));
    }
    let destination = output
        .join("source-readings")
        .join(work_dir_name(&work.work)?)
        .join(relative);
    fs::create_dir_all(&destination)?;
    fs::write(destination.join("source-reading.json"), bytes)?;
    fs::write(destination.join("source-reading.txt"), text)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mathesis_core::model::*;

    #[test]
    fn official_receipt_is_bound_to_pdf_archive_text_and_page_bytes() {
        let text = "Theorem 1. Every even integer is divisible by two. α\n\u{c}Proof. By the definition of even.\n\u{c}";
        let pdf = BlobRef {
            id: "internal-blob-id".into(),
            bytes: 200,
            sha256: "b".repeat(64),
        };
        let receipt = PublicSourceReading::from_extraction(
            "WP-2026-0007",
            1,
            &"a".repeat(64),
            &pdf,
            "/api/v1/prepared-targets/sources/WP-2026-0007/pdf?version=1",
            &PdfTextExtraction {
                text: text.into(),
                extractor: PdfExtractor {
                    implementation: "pdftotext".into(),
                    version: "pdftotext version test".into(),
                    arguments: ["-q", "-layout", "-enc", "UTF-8", "-l", "501"]
                        .map(str::to_owned)
                        .to_vec(),
                },
            },
        )
        .unwrap();
        let mut document = serde_json::to_value(PublicSourceReadingDocument {
            receipt: receipt.clone(),
            text: text.into(),
        })
        .unwrap();
        let (bytes, original) =
            validate(&document, "WP-2026-0007", 1, &"a".repeat(64), &pdf.sha256).unwrap();
        assert_eq!(bytes, receipt.canonical_bytes().unwrap());
        assert_eq!(sha256(&bytes), receipt.sha256().unwrap());
        assert_eq!(original, text.as_bytes());
        assert!(validate(&document, "WP-2026-0007", 2, &"a".repeat(64), &pdf.sha256).is_err());
        assert!(validate(&document, "WP-2026-0007", 1, &"c".repeat(64), &pdf.sha256).is_err());
        document["receipt"]["pages"][0]["end"] = 1.into();
        assert!(validate(&document, "WP-2026-0007", 1, &"a".repeat(64), &pdf.sha256).is_err());
        document["receipt"] = serde_json::to_value(receipt).unwrap();
        document["text"] =
            "A different model-generated mathematical statement is not the PDF reading.".into();
        assert!(validate(&document, "WP-2026-0007", 1, &"a".repeat(64), &pdf.sha256).is_err());
        document["receipt"]["private_review"] = "never part of a public reading".into();
        assert!(validate(&document, "WP-2026-0007", 1, &"a".repeat(64), &pdf.sha256).is_err());
    }

    #[test]
    fn missing_sources_and_unavailable_official_cache_leave_publication_available() {
        let root = tempfile::tempdir().unwrap();
        let client = http_client().unwrap();
        assert!(
            acquire(
                &client,
                "invalid-no-request",
                "fixture",
                1,
                root.path(),
                &json!({})
            )
            .unwrap()
            .is_none()
        );
        fs::create_dir(root.path().join("manuscript")).unwrap();
        fs::write(
            root.path().join("manuscript/main.tex"),
            b"A complete UTF-8 source manuscript.",
        )
        .unwrap();
        fs::write(root.path().join("paper.pdf"), b"%PDF-original").unwrap();
        fs::write(root.path().join("source.archive"), b"original source").unwrap();
        assert!(
            acquire(
                &client,
                "invalid-no-request",
                "fixture",
                1,
                root.path(),
                &json!({"source_sha256":"a".repeat(64),"pdf_sha256":"b".repeat(64)})
            )
            .unwrap()
            .is_none()
        );
    }

    #[test]
    fn a_late_pdf_reading_does_not_change_any_immutable_paper_projection() {
        let root = tempfile::tempdir().unwrap();
        let snapshot = root.path().join("snapshot");
        let before = root.path().join("before");
        let after = root.path().join("after");
        let work = "pdf-work";
        let pdf = b"%PDF-frozen public manuscript";
        let archive = b"%PDF-original uploaded manuscript";
        write_json(
            &snapshot.join("snapshot.json"),
            &json!({"schema_version":"1","generator_version":GENERATOR_VERSION,"api_base":"https://site","captured_at":"2026-12-02T00:00:00Z","listings":{},"collected_works":1,"accepted_records":0,"directory_nodes":0}),
        )
        .unwrap();
        write_json(
            &snapshot.join("raw/formalization.json"),
            &json!({"schema":"mathesis.formalization-snapshot.v1","pins":formalization::pins().unwrap(),"targets":[],"bundles":[],"curated":[],"leaderboards":{"formalizations":[],"conjectures":[]}}),
        )
        .unwrap();
        write_json(
            &snapshot.join("raw/collected.json"),
            &json!([{"id":work,"revision":"1","title":"A frozen PDF manuscript","authors":[{"name":"Author"}],"license":"CC-BY-4.0","archive":{"doi":"10.5281/zenodo.7"},"published_on":"2026-12-01T00:00:00Z","pdf":{"url":"/pdf","sha256":sha256(pdf),"bytes":pdf.len()},"source":{"url":"/source","sha256":sha256(archive),"bytes":archive.len()}}]),
        )
        .unwrap();
        for name in ["papers", "opportunities"] {
            write_json(&snapshot.join(format!("raw/{name}.json")), &json!([])).unwrap();
        }
        let frozen = snapshot.join("files").join(work);
        fs::create_dir_all(frozen.join("manuscript")).unwrap();
        fs::write(frozen.join("paper.pdf"), pdf).unwrap();
        fs::write(frozen.join("source.archive"), archive).unwrap();
        fs::write(frozen.join("manuscript/main.pdf"), archive).unwrap();
        let mut report =
            json!({"pdf_public_sha256":sha256(pdf),"source_public_sha256":sha256(archive)});
        write_json(&frozen.join("fetch.json"), &report).unwrap();
        render(&snapshot, &before, "org", "Mathesis", "https://site", None).unwrap();

        let text = "Theorem 1. Every even integer is divisible by two.\n\u{c}";
        let receipt = PublicSourceReading::from_extraction(
            work,
            1,
            &sha256(archive),
            &BlobRef {
                id: "frozen-pdf".into(),
                bytes: pdf.len() as u64,
                sha256: sha256(pdf),
            },
            &source_reading_pdf_url(work, 1),
            &PdfTextExtraction {
                text: text.into(),
                extractor: PdfExtractor {
                    implementation: "pdftotext".into(),
                    version: "pdftotext version test".into(),
                    arguments: ["-q", "-layout", "-enc", "UTF-8", "-l", "501"]
                        .map(str::to_owned)
                        .to_vec(),
                },
            },
        )
        .unwrap();
        let receipt_hash = receipt.sha256().unwrap();
        let derived = frozen.join("derived/v1").join(&receipt_hash);
        fs::create_dir_all(&derived).unwrap();
        fs::write(
            derived.join("source-reading.json"),
            receipt.canonical_bytes().unwrap(),
        )
        .unwrap();
        fs::write(derived.join("source-reading.txt"), text).unwrap();
        report["source_reading"] = serde_json::to_value(&receipt).unwrap();
        write_json(&frozen.join("fetch.json"), &report).unwrap();
        render(&snapshot, &after, "org", "Mathesis", "https://site", None).unwrap();

        let mut previous_files = BTreeMap::new();
        let mut current_files = BTreeMap::new();
        collect_files(
            &before.join("papers"),
            &before.join("papers"),
            &mut previous_files,
            false,
        )
        .unwrap();
        collect_files(
            &after.join("papers"),
            &after.join("papers"),
            &mut current_files,
            false,
        )
        .unwrap();
        assert_eq!(previous_files, current_files);
        let relative =
            format!("source-readings/{work}/derived/v1/{receipt_hash}/source-reading.txt");
        assert_eq!(fs::read(after.join(&relative)).unwrap(), text.as_bytes());
        let seal = read_json(&after.join(".mathesis/rendered.json")).unwrap();
        assert_eq!(seal["sha256"][&relative], sha256(text.as_bytes()));
    }
}
