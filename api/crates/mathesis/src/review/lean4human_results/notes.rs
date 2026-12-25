//! Import only complete editions from the Catalog-owned data branch.
//! No user-supplied hosts, GitHub access token, command execution or model use.
use super::super::materials::fetch_public_index;
use mathesis_core::app::{App, MAX_UPLOAD_BYTES, resolution::CatalogNote};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const BASE: &str = "https://raw.githubusercontent.com/the-omega-institute/mathesis-catalog/refs/heads/lean4human-notes";
#[derive(Default)]
pub(super) struct Imports {
    done: BTreeSet<String>,
    cursor: usize,
}

fn valid_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
fn decode(id: &str, hash: &str, bytes: &[u8]) -> Result<CatalogNote, String> {
    if format!("{:x}", Sha256::digest(bytes)) != hash {
        return Err("Catalog receipt digest differs".into());
    }
    let note: CatalogNote = serde_json::from_slice(bytes).map_err(|_| "invalid Catalog receipt")?;
    if note.work_id().map_err(|e| e.to_string())? != id {
        return Err("Catalog work differs from canonical problem".into());
    }
    Ok(note)
}
async fn import(app: &App, id: &str, hash: &str) -> Result<(), String> {
    if app
        .catalog_note_exists(id)
        .await
        .map_err(|e| e.to_string())?
    {
        return Ok(());
    }
    let base = format!("{BASE}/{id}");
    let bytes = fetch_public_index(&format!("{base}/paper.json"), 128 * 1024).await?;
    let note = decode(id, hash, &bytes)?;
    let pdf = fetch_public_index(&format!("{base}/paper.pdf"), MAX_UPLOAD_BYTES).await?;
    let source = fetch_public_index(&format!("{base}/source.zip"), MAX_UPLOAD_BYTES).await?;
    app.import_catalog_note(note, pdf, source)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}
impl Imports {
    pub(super) async fn refresh(&mut self, app: &App) -> Result<(), String> {
        let bytes = fetch_public_index(&format!("{BASE}/index.json"), 2 * 1024 * 1024).await?;
        let index: BTreeMap<String, String> =
            serde_json::from_slice(&bytes).map_err(|_| "invalid note index")?;
        let todo: Vec<_> = index
            .into_iter()
            .filter(|(id, hash)| {
                id.strip_prefix("lean4human-").is_some_and(valid_digest)
                    && valid_digest(hash)
                    && !self.done.contains(id)
            })
            .collect();
        if todo.is_empty() {
            return Ok(());
        }
        // Rotate so an unavailable manuscript cannot starve later notes.
        for (id, hash) in todo
            .iter()
            .cycle()
            .skip(self.cursor % todo.len())
            .take(todo.len().min(32))
        {
            if let Err(error) = import(app, id, hash).await {
                tracing::warn!(%id,%error,"Catalog edition pending");
                self.cursor += 1;
            } else {
                self.done.insert(id.clone());
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_only_exact_canonical_receipts() {
        let mut row = serde_json::json!({
            "problem":"L4H-Example","proof_sha":"b".repeat(40),"merge_sha":"c".repeat(40),"target_sha256":"a".repeat(64),"solver":"10",
            "title":"Title","abstract":"Abstract","authors":[{"name":"Example Author"},{"name":"The Omega Institute","affiliation":"Independent research institute within Chrono AI, Singapore"}],
            "writing_credit":{"github_id":22,"login":"writer","agent":"Example Bot","issue":42,"commit":"d".repeat(40)},
            "license":"CC-BY-4.0","authorize_publication":true,"authorize_zenodo":true,"checked_proof":true,"checked_render":true,
            "pdf_sha256":"a".repeat(64),"source_sha256":"b".repeat(64)
        });
        let id = format!("lean4human-{:x}", Sha256::digest(b"L4H-Example"));
        // The worker skips frozen editions before fetching. A pre-authorship
        // receipt cannot bootstrap another edition or a fresh archive grant.
        let legacy = serde_json::to_vec(&row).unwrap();
        assert!(decode(&id, &format!("{:x}", Sha256::digest(&legacy)), &legacy).is_err());
        row["authors"][1]["affiliation"] =
            serde_json::json!("A project of ChronoAI Pte. Ltd., Singapore");
        row["authorship"] = serde_json::json!({
            "track":"joint","platform":"Lean4Human","project":"The Omega Institute","company":"ChronoAI Pte. Ltd.",
            "contributions":["The first author translated the cited proof into Lean, supplied a missing step, reviewed and approved the final text and takes responsibility for the formalization.","R. Lee proved and takes responsibility for the lemma."],
            "corresponding_author":0,"authors_approved":true,"ai_use":"Example Bot helped check the author's proof in Lean and revised the notation.",
            "company_approval":"e".repeat(40)
        });
        let bytes = serde_json::to_vec(&row).unwrap();
        let digest = format!("{:x}", Sha256::digest(&bytes));
        assert!(decode(&id, &digest, &bytes).is_ok());
        assert!(decode("other", &digest, &bytes).is_err());
        assert!(decode(&id, &"0".repeat(64), &bytes).is_err());
        row["authorship"]["company_approval"] = serde_json::json!("a".repeat(40));
        assert!(decode(&id, &digest, &serde_json::to_vec(&row).unwrap()).is_err());

        // Even a freshly hashed receipt cannot switch origins under the same index key.
        let problem = "L4H-20990101-000001-ABCD-SyntheticAlpha";
        let production = format!("lean4human-{:x}", Sha256::digest(problem.as_bytes()));
        let staged = "lean4human-1ce49c2e1e9888ccbde878dd3d33f1fc36c8a4045dc1961fe72f00f57dca3d07";
        row["problem"] = serde_json::json!(problem);
        let accepts = |key: &str, note: &serde_json::Value| {
            let bytes = serde_json::to_vec(note).unwrap();
            decode(key, &format!("{:x}", Sha256::digest(&bytes)), &bytes).is_ok()
        };
        row["staging"] = serde_json::json!({
            "repository_id":"900001","paper_commit":"f".repeat(40),"tex_sha256":"7".repeat(64)
        });
        assert!(accepts(staged, &row));
        assert!(!accepts(&production, &row));
        row.as_object_mut().unwrap().remove("staging");
        assert!(!accepts(staged, &row));
        assert!(accepts(&production, &row));
    }
}
