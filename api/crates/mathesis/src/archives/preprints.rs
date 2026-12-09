//! Public readback only, using the same fixed-host transport as accepted archives.
use super::*;
use mathesis_core::model::PreprintArchiveVerification;
use serde_json::Value;

#[derive(Deserialize)]
struct PreprintRecord {
    #[serde(flatten)]
    record: Record,
    conceptrecid: Value,
    metadata: Value,
}
fn validate_record(bytes: &[u8], expected: &PreprintArchiveVerification) -> CoreResult<Record> {
    let actual: PreprintRecord = serde_json::from_slice(bytes)
        .map_err(|_| CoreError::invalid("invalid preprint registry record"))?;
    let citation = actual.record.citation(&expected.doi)?;
    if citation.concept_doi.as_deref() != Some(&expected.concept_doi)
        || actual
            .conceptrecid
            .as_str()
            .map(str::to_owned)
            .or_else(|| actual.conceptrecid.as_u64().map(|n| n.to_string()))
            != Some(zenodo_record_id(&expected.concept_doi)?.to_string())
    {
        return Err(CoreError::invalid("registry concept identity differs"));
    }
    let metadata = &actual.metadata;
    if metadata["doi"] != expected.doi {
        return Err(CoreError::invalid("registry metadata exact DOI differs"));
    }
    let wanted = &expected.metadata["metadata"];
    for field in [
        "title",
        "creators",
        "description",
        "version",
        "access_right",
        "publication_date",
        "upload_type",
        "publication_type",
        "related_identifiers",
    ] {
        if metadata[field] != wanted[field] {
            return Err(CoreError::invalid(format!(
                "registry preprint metadata differs: {field}"
            )));
        }
    }
    if !(metadata["license"] == wanted["license"] || metadata["license"]["id"] == wanted["license"])
        || !wanted["keywords"].as_array().is_some_and(|keys| {
            keys.iter().all(|k| {
                metadata["keywords"]
                    .as_array()
                    .is_some_and(|a| a.contains(k))
            })
        })
    {
        return Err(CoreError::invalid(
            "registry preprint license or producer identity differs",
        ));
    }
    if actual.record.files.len() != expected.files.len() {
        return Err(CoreError::invalid(
            "registry preprint file inventory differs",
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for file in &actual.record.files {
        if !seen.insert(&file.key)
            || expected
                .files
                .get(&file.key)
                .is_none_or(|b| b.bytes != file.size)
        {
            return Err(CoreError::invalid(
                "registry preprint file name or size differs",
            ));
        }
    }
    Ok(actual.record)
}
pub(super) async fn verify(expected: &PreprintArchiveVerification) -> CoreResult<ArchiveCitation> {
    let id = zenodo_record_id(&expected.doi)?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .user_agent("Mathesis/1.0 (published preprint archive)")
        .build()
        .map_err(|_| CoreError::Unavailable("archive client unavailable".into()))?;
    let root = format!("https://zenodo.org/api/records/{id}");
    let bytes = read_bounded(response(&client, &root).await?, 1024 * 1024).await?;
    let record = validate_record(&bytes, expected)?;
    for (name, blob) in &expected.files {
        // File names originate solely in the exact locally reconstructed producer package.
        let mut url = url::Url::parse(&format!("{root}/files/")).expect("fixed URL");
        url.path_segments_mut()
            .expect("fixed URL")
            .pop_if_empty()
            .push(name)
            .push("content");
        let bytes =
            read_bounded(response(&client, url.as_str()).await?, blob.bytes as usize).await?;
        check_frozen_bytes(&bytes, blob)?;
    }
    record.citation(&expected.doi)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mathesis_core::model::*;
    use serde_json::json;
    #[test]
    fn registry_readback_rejects_wrong_record_metadata_lineage_and_every_file_mismatch() {
        let expected = PreprintArchiveVerification {
            doi: "10.5281/zenodo.123".into(),
            concept_doi: "10.5281/zenodo.122".into(),
            metadata: json!({"metadata":{"title":"Exact title","creators":[{"name":"First"},{"name":"Second"}],"description":"<p>Abstract</p>","version":"1","access_right":"open","publication_date":"2026-12-09","upload_type":"publication","publication_type":"preprint","related_identifiers":[],"license":"cc-by-4.0","keywords":["exact-producer"]}}),
            files: [
                (
                    "source.md".into(),
                    BlobRef {
                        id: String::new(),
                        bytes: 5,
                        sha256: archive_sha256(b"hello"),
                    },
                ),
                (
                    "release.json".into(),
                    BlobRef {
                        id: String::new(),
                        bytes: 2,
                        sha256: archive_sha256(b"{}"),
                    },
                ),
                (
                    "mathesis-archive.json".into(),
                    BlobRef {
                        id: String::new(),
                        bytes: 2,
                        sha256: archive_sha256(b"{}"),
                    },
                ),
            ]
            .into(),
        };
        let mut good = json!({"id":123,"doi":expected.doi,"conceptdoi":expected.concept_doi,"conceptrecid":"122","submitted":true,"state":"done","metadata":expected.metadata["metadata"],"files":[{"key":"source.md","size":5},{"key":"release.json","size":2},{"key":"mathesis-archive.json","size":2}]});
        good["metadata"]["doi"] = json!(expected.doi);
        let check = |v: &Value| validate_record(&serde_json::to_vec(v).unwrap(), &expected);
        assert!(check(&good).is_ok());
        for (pointer, bad) in [
            ("/id", json!(124)),
            ("/doi", json!("10.5281/zenodo.124")),
            ("/conceptdoi", json!("10.5281/zenodo.121")),
            ("/conceptrecid", json!(121)),
            ("/submitted", json!(false)),
            ("/state", json!("draft")),
            ("/metadata/title", json!("different")),
            ("/metadata/doi", json!("10.5281/zenodo.124")),
            (
                "/metadata/creators",
                json!([{"name":"Second"},{"name":"First"}]),
            ),
            ("/metadata/keywords", json!([])),
            ("/metadata/license", json!("mit")),
            ("/metadata/publication_date", json!("2026-12-08")),
            ("/files/1/key", json!("other.json")),
            ("/files/2/size", json!(3)),
        ] {
            let mut bad_record = good.clone();
            *bad_record.pointer_mut(pointer).unwrap() = bad;
            assert!(check(&bad_record).is_err(), "{pointer}");
        }
        for i in 0..3 {
            let mut bad = good.clone();
            bad["files"].as_array_mut().unwrap().remove(i);
            assert!(check(&bad).is_err());
        }
        let mut bad = good.clone();
        bad["files"]
            .as_array_mut()
            .unwrap()
            .push(json!({"key":"private.txt","size":1}));
        assert!(check(&bad).is_err());
        assert!(check_frozen_bytes(b"hellO", &expected.files["source.md"]).is_err());
    }
}
