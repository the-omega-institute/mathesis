//! Lossless location-table transport. Every hydrated target still passes the
//! ordinary source, owner, elaboration and proof validations in the caller.
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

// The complete expanded snapshot is stored as one Mongo document. Bound its
// JSON representation below the 16 MiB BSON limit, including reference reuse.
const MAX_HYDRATED_BYTES: usize = 12 * 1024 * 1024;

fn ordered(value: &Value) -> Value {
    match value {
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, value)| (key.clone(), ordered(value)))
                .collect::<BTreeMap<_, _>>()
                .into_iter()
                .collect(),
        ),
        Value::Array(values) => Value::Array(values.iter().map(ordered).collect()),
        _ => value.clone(),
    }
}

fn digest(value: &Value) -> Result<String, String> {
    let bytes = serde_json::to_vec(&ordered(value)).map_err(|_| "invalid location packet")?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

pub(super) fn decode(bytes: &[u8]) -> Result<Value, String> {
    if bytes.len() > super::MAX_BYTES {
        return Err("paper target feed exceeds transport bound".into());
    }
    let mut document: Value =
        serde_json::from_slice(bytes).map_err(|_| "invalid paper target feed")?;
    let rows = document["targets"]
        .as_array()
        .ok_or("paper target feed needs targets")?;
    if rows.len() > 10_000 || rows.iter().any(|row| !row.is_object()) {
        return Err("invalid paper target count or row".into());
    }
    match document["schema"].as_str() {
        Some("mathesis.paper-targets-index.v1") => {
            if document.get("repository_locations").is_some()
                || rows
                    .iter()
                    .any(|row| row.get("repository_location_ref").is_some())
            {
                return Err("v1 feed cannot contain a location table or reference".into());
            }
            return Ok(document);
        }
        Some("mathesis.paper-targets-index.v2") => {}
        _ => return Err("unsupported paper target feed".into()),
    }
    let locations = document["repository_locations"]
        .as_object()
        .ok_or("missing location table")?;
    let mut packet_sizes = BTreeMap::new();
    for (key, packet) in locations {
        if key.len() != 64
            || !key
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || !packet.is_object()
            || digest(packet)? != *key
        {
            return Err("repository location table digest differs".into());
        }
        packet_sizes.insert(
            key.as_str(),
            serde_json::to_vec(packet)
                .map_err(|_| "invalid location packet")?
                .len(),
        );
    }
    let mut used = BTreeSet::new();
    let mut hydrated = Vec::with_capacity(rows.len());
    let mut hydrated_bytes = 1024usize;
    for original in rows {
        if original.get("repository_location").is_some() {
            return Err("v2 cannot mix inline and referenced location packets".into());
        }
        let row_bytes = serde_json::to_vec(original)
            .map_err(|_| "invalid target row")?
            .len();
        let reference = original.get("repository_location_ref");
        let packet_bytes = match reference {
            Some(value) => *packet_sizes
                .get(value.as_str().ok_or("invalid location reference")?)
                .ok_or("missing referenced location packet")?,
            None => 0,
        };
        hydrated_bytes = hydrated_bytes
            .checked_add(row_bytes)
            .and_then(|size| size.checked_add(packet_bytes + 64))
            .filter(|size| *size <= MAX_HYDRATED_BYTES)
            .ok_or("expanded paper target snapshot exceeds storage bound")?;
        let mut row = original.clone();
        if let Some(reference) = original.get("repository_location_ref") {
            let reference = reference.as_str().ok_or("invalid location reference")?;
            let packet = locations
                .get(reference)
                .ok_or("missing referenced location packet")?;
            let origin = packet["continuity"]["origin_repository"]
                .as_str()
                .ok_or("missing origin repository")?;
            let current = packet["repository"]["full_name"]
                .as_str()
                .ok_or("missing current repository")?;
            let id = original["id"].as_str().ok_or("missing target id")?;
            if original["identity"] != format!("{origin}/{id}")
                || original["repository_url"] != format!("https://github.com/{current}")
                || original["registry_revision"] != packet["checked_revision"]
            {
                return Err("location reference differs from its target".into());
            }
            used.insert(reference);
            row.as_object_mut()
                .ok_or("invalid target")?
                .remove("repository_location_ref");
            row["repository_location"] = packet.clone();
        } else {
            let repository = original["repository_url"]
                .as_str()
                .and_then(|url| url.strip_prefix("https://github.com/"))
                .ok_or("missing target repository")?;
            let id = original["id"].as_str().ok_or("missing target id")?;
            if original["identity"] != format!("{repository}/{id}") {
                return Err("migrated target requires its location reference".into());
            }
        }
        hydrated.push(row);
    }
    if locations.len() != used.len() {
        return Err("unreferenced repository location packet".into());
    }
    document["targets"] = Value::Array(hydrated);
    document["schema"] = json!("mathesis.paper-targets-index.v1");
    document
        .as_object_mut()
        .ok_or("invalid feed")?
        .remove("repository_locations");
    Ok(document)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> Value {
        let location = json!({"checked_revision":"a".repeat(40),"continuity":{"origin_repository":"example/old"},"repository":{"full_name":"example/current"},"comparison":{"files":[{"patch":"complete original patch\n"}]},"anchor_registry":"original exact registry\n"});
        let key = digest(&location).unwrap();
        json!({"schema":"mathesis.paper-targets-index.v2","generated_at":"2026-12-03T00:00:00Z","repository_locations":{key.clone():location},"targets":[{"identity":"example/old/window","id":"window","repository_url":"https://github.com/example/current","registry_revision":"a".repeat(40),"repository_location_ref":key}]})
    }

    #[test]
    fn hydrates_exact_complete_packet_and_preserves_legacy_transport() {
        let document = example();
        let decoded = decode(&serde_json::to_vec(&document).unwrap()).unwrap();
        assert_eq!(
            decoded["targets"][0]["repository_location"],
            document["repository_locations"]
                .as_object()
                .unwrap()
                .values()
                .next()
                .unwrap()
                .clone()
        );
        assert!(
            decoded["targets"][0]
                .get("repository_location_ref")
                .is_none()
        );
        assert_eq!(
            decode(&serde_json::to_vec(&decoded).unwrap()).unwrap(),
            decoded
        );
    }

    #[test]
    fn rejects_corruption_mixed_unused_missing_and_relabelled_evidence() {
        for field in [
            "identity",
            "repository_url",
            "registry_revision",
            "repository_location_ref",
        ] {
            let mut changed = example();
            changed["targets"][0][field] = json!("unrelated");
            assert!(decode(&serde_json::to_vec(&changed).unwrap()).is_err());
        }
        let mut changed = example();
        changed["targets"][0]["repository_location"] = json!({});
        assert!(decode(&serde_json::to_vec(&changed).unwrap()).is_err());
        let mut changed = example();
        changed["targets"] = json!([]);
        assert!(decode(&serde_json::to_vec(&changed).unwrap()).is_err());
        let mut changed = example();
        changed["targets"][0]
            .as_object_mut()
            .unwrap()
            .remove("repository_location_ref");
        changed["repository_locations"] = json!({});
        assert!(decode(&serde_json::to_vec(&changed).unwrap()).is_err());
        let mut changed = example();
        changed["repository_locations"]
            .as_object_mut()
            .unwrap()
            .values_mut()
            .next()
            .unwrap()["comparison"] = json!("truncated");
        assert!(decode(&serde_json::to_vec(&changed).unwrap()).is_err());
    }

    #[test]
    fn bounds_reference_expansion_before_materializing_large_repeated_packets() {
        let mut document = example();
        let packet = document["repository_locations"]
            .as_object()
            .unwrap()
            .values()
            .next()
            .unwrap()
            .clone();
        let mut packet = packet;
        packet["comparison"]["patch"] = json!("x".repeat(512 * 1024));
        let key = digest(&packet).unwrap();
        document["repository_locations"] = json!({key.clone():packet});
        let mut row = document["targets"][0].clone();
        row["repository_location_ref"] = json!(key);
        document["targets"] = json!(vec![row; 40]);
        let bytes = serde_json::to_vec(&document).unwrap();
        assert!(bytes.len() < super::super::MAX_BYTES);
        assert!(decode(&bytes).unwrap_err().contains("storage bound"));
    }
}
