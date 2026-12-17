//! Trusted collection delivery reuses the API domain validator and file authority.
use super::*;
use mathesis_core::model::PreReviewedDelivery;
const MAX_FILE: usize = 30 * 1024 * 1024;
pub(super) fn api_base(raw: &str) -> Result<String> {
    let u = reqwest::Url::parse(raw)
        .map_err(|_| msg("MATHESIS_URL requires HTTPS (HTTP only on loopback)"))?;
    let local = matches!(
        u.host_str(),
        Some("localhost" | "127.0.0.1" | "[::1]" | "::1")
    );
    require(
        (u.scheme() == "https" || u.scheme() == "http" && local)
            && u.host_str().is_some()
            && u.username().is_empty()
            && u.password().is_none()
            && u.query().is_none()
            && u.fragment().is_none(),
        "MATHESIS_URL requires HTTPS without credentials/query/fragment",
    )?;
    let base = raw.trim_end_matches('/');
    Ok(if base.ends_with("/api/v1") {
        base.into()
    } else {
        format!("{base}/api/v1")
    })
}
pub(super) fn operator_token() -> Result<String> {
    let token =
        std::env::var("MATHESIS_TOKEN").map_err(|_| msg("set trusted operator MATHESIS_TOKEN"))?;
    require(
        !token.is_empty() && !token.chars().any(char::is_whitespace),
        "invalid collection credential",
    )?;
    Ok(token)
}
pub fn validate(value: &Value) -> Result<()> {
    let delivery: PreReviewedDelivery = serde_json::from_value(value.clone())?;
    delivery.validate().map_err(|e| msg(e.to_string()))
}
fn collect_files(root: &Path, p: &Path, files: &mut BTreeMap<String, PathBuf>) -> Result<()> {
    for entry in fs::read_dir(p)? {
        let entry = entry?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)?;
        require(
            !meta.file_type().is_symlink(),
            "source archive refuses symlinks",
        )?;
        let name = path
            .strip_prefix(root)
            .map_err(|_| msg("source path escapes root"))?
            .to_str()
            .ok_or_else(|| msg("non UTF-8 source path"))?
            .replace(std::path::MAIN_SEPARATOR, "/");
        require(
            !name.contains('\\')
                && !name.chars().any(char::is_control)
                && !name
                    .split('/')
                    .any(|p| [".git", ".env", "node_modules", "__pycache__"].contains(&p)),
            "source contains private/generated/unsafe paths; stage manuscript inputs only",
        )?;
        if meta.is_dir() {
            collect_files(root, &path, files)?;
        } else {
            require(meta.is_file(), "source archive accepts regular files only")?;
            files.insert(name, path);
            require(files.len() <= 2000, "source exceeds 2000 files")?;
        }
    }
    Ok(())
}
fn u16le(out: &mut Vec<u8>, n: u16) {
    out.extend(n.to_le_bytes());
}
fn u32le(out: &mut Vec<u8>, n: u32) {
    out.extend(n.to_le_bytes());
}
/// Match the legacy Python ZIP_STORED bytes (Unix 100644, DOS 1980-01-01,
/// no extras/comments/data descriptor). A new ZIP library's defaults would change
/// source_sha256 and break immutable retries of already delivered packages.
pub fn deterministic_zip(source: &Path) -> Result<Vec<u8>> {
    require(source.is_dir(), "source directory does not exist")?;
    let mut files = BTreeMap::new();
    collect_files(source, source, &mut files)?;
    require(!files.is_empty(), "source archive must be nonempty")?;
    let mut out = vec![];
    let mut central = vec![];
    let mut total = 0usize;
    for (name, path) in &files {
        require(
            fs::metadata(path)?.len() <= MAX_FILE as u64,
            "source exceeds 30 MiB",
        )?;
        let data = fs::read(path)?;
        total = total
            .checked_add(data.len())
            .ok_or_else(|| msg("source exceeds bound"))?;
        require(total <= MAX_FILE, "source exceeds 30 MiB")?;
        let n = name.as_bytes();
        require(n.len() <= u16::MAX as usize, "source path too long")?;
        let flags = if name.is_ascii() { 0 } else { 0x800 };
        let size = data.len() as u32;
        let crc = crc32fast::hash(&data);
        let offset = out.len() as u32;
        u32le(&mut out, 0x04034b50);
        for x in [20, flags, 0, 0, 33] {
            u16le(&mut out, x);
        }
        for x in [crc, size, size] {
            u32le(&mut out, x);
        }
        u16le(&mut out, n.len() as u16);
        u16le(&mut out, 0);
        out.extend(n);
        out.extend(data);
        u32le(&mut central, 0x02014b50);
        for x in [0x0314, 20, flags, 0, 0, 33] {
            u16le(&mut central, x);
        }
        for x in [crc, size, size] {
            u32le(&mut central, x);
        }
        for x in [n.len() as u16, 0, 0, 0, 0] {
            u16le(&mut central, x);
        }
        u32le(&mut central, 0o100644 << 16);
        u32le(&mut central, offset);
        central.extend(n);
    }
    let offset = out.len() as u32;
    let size = central.len() as u32;
    out.extend(central);
    u32le(&mut out, 0x06054b50);
    for x in [0, 0, files.len() as u16, files.len() as u16] {
        u16le(&mut out, x);
    }
    u32le(&mut out, size);
    u32le(&mut out, offset);
    u16le(&mut out, 0);
    require(out.len() <= MAX_FILE, "source ZIP exceeds 30 MiB")?;
    Ok(out)
}
pub fn package(
    repo: &Path,
    metadata: &str,
    pdf: &str,
    source: &str,
    overrides: &BTreeMap<String, String>,
) -> Result<(Value, Vec<u8>, Vec<u8>)> {
    let mut value = read_json(&inside(repo, metadata)?)?;
    for (key, v) in overrides {
        match key.as_str() {
            "kind" | "repository_url" | "issues_url" | "version_label" | "changelog" => {
                value["paper"][key] = v.clone().into()
            }
            "verdict" => value["review"][key] = v.clone().into(),
            _ => return Err(msg("unknown delivery override")),
        }
    }
    let path = inside(repo, pdf)?;
    require(
        fs::metadata(&path)?.len() <= MAX_FILE as u64,
        "PDF exceeds 30 MiB",
    )?;
    let pdf = fs::read(path)?;
    require(pdf.starts_with(b"%PDF-"), "PDF signature missing")?;
    let source = deterministic_zip(&inside(repo, source)?)?;
    value["review"]["pdf_sha256"] = sha256(&pdf).into();
    value["review"]["source_sha256"] = sha256(&source).into();
    validate(&value)?;
    Ok((value, pdf, source))
}
pub fn previous_version(envelope: &Value, latest: Option<&Value>) -> Result<Value> {
    let Some(latest) = latest else {
        return Ok(Value::Null);
    };
    let current = latest["revision"]
        .as_u64()
        .or_else(|| latest["revision"].as_str().and_then(|s| s.parse().ok()))
        .ok_or_else(|| msg("invalid latest revision"))?;
    let version = envelope["version"]
        .as_u64()
        .ok_or_else(|| msg("invalid delivery version"))?;
    require(
        current <= version,
        "delivery version is older than current publication",
    )?;
    if current == version {
        Ok(match &latest["previous_version"] {
            Value::Null => Value::Null,
            v => json!(
                v.as_u64()
                    .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                    .ok_or_else(|| msg("invalid predecessor"))?
            ),
        })
    } else {
        Ok(json!(current))
    }
}
pub fn multipart(value: &Value, pdf: &[u8], source: &[u8]) -> Result<(Vec<u8>, String)> {
    let metadata = serde_json::to_vec(value)?;
    let mut all = metadata.clone();
    all.extend(pdf);
    all.extend(source);
    let boundary = format!("mathesis-{}", sha256(&all));
    let mut body = vec![];
    for (name, filename, kind, data) in [
        ("metadata", None, "application/json", metadata.as_slice()),
        ("pdf", Some("paper.pdf"), "application/pdf", pdf),
        ("source", Some("source.zip"), "application/zip", source),
    ] {
        body.extend(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"").as_bytes(),
        );
        if let Some(filename) = filename {
            body.extend(format!("; filename=\"{filename}\"").as_bytes());
        }
        body.extend(format!("\r\nContent-Type: {kind}\r\n\r\n").as_bytes());
        body.extend(data);
        body.extend(b"\r\n");
    }
    body.extend(format!("--{boundary}--\r\n").as_bytes());
    Ok((body, format!("multipart/form-data; boundary={boundary}")))
}
pub fn run(a: &Args) -> Result<()> {
    a.allowed(
        &[
            "metadata",
            "pdf",
            "source-dir",
            "kind",
            "verdict",
            "repository-url",
            "issues-url",
            "version-label",
            "changelog",
        ],
        &["dry-run", "auto-previous-version"],
        1,
    )?;
    let overrides = a
        .options
        .iter()
        .filter(|(k, _)| !["metadata", "pdf", "source-dir"].contains(&k.as_str()))
        .map(|(k, v)| (k.replace('-', "_"), v.clone()))
        .collect();
    let (mut value, pdf, source) = package(
        Path::new(&a.positionals[0]),
        a.value_or("metadata", "mathesis.json"),
        a.value_or("pdf", "paper.pdf"),
        a.value_or("source-dir", "manuscript"),
        &overrides,
    )?;
    let dry = a.flags.contains("dry-run");
    let auto = a.flags.contains("auto-previous-version");
    let base = if auto || !dry {
        Some(api_base(
            &std::env::var("MATHESIS_URL").map_err(|_| msg("set MATHESIS_URL"))?,
        )?)
    } else {
        None
    };
    if auto {
        let response = http()?
            .get(format!(
                "{}/collected-papers/{}",
                base.as_deref().ok_or_else(|| msg("missing API base"))?,
                strval(&value["work_id"])?
            ))
            .header("User-Agent", "mathesis-collection/1")
            .send()?;
        let latest = if response.status().as_u16() == 404 {
            None
        } else {
            Some(serde_json::from_slice::<Value>(&bytes(response)?)?)
        };
        value["previous_version"] = previous_version(&value, latest.as_ref())?;
        validate(&value)?;
    }
    if dry {
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }
    let token = operator_token()?;
    let (body, kind) = multipart(&value, &pdf, &source)?;
    // No retry after POST: an uncertain result must recover with the same work/version.
    let response=http()?.post(format!("{}/pre-reviewed-deliveries",base.ok_or_else(||msg("missing API base"))?)).bearer_auth(token).header("User-Agent","mathesis-collection/1").header("Content-Type",kind).body(body).send().map_err(|_|msg("delivery outcome uncertain; preserve exact work/version and recover before retrying"))?;
    let result: Value = serde_json::from_slice(&bytes(response)?)?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Value {
        json!({"schema":"mathesis.pre-reviewed-delivery.v1","producer":"internal","work_id":"protocol","version":1,"previous_version":null,"authorize_publication":true,"paper":{"title":"Protocol","abstract":"A checked mechanism.","authors":[{"name":"Author"}],"license":"CC-BY-4.0","kind":"methodology","msc":[],"repository_url":"https://github.com/mathesis-papers/protocol"},"review":{"verdict":"INTERNAL_EDITORIAL","record":{"editorial":"Operator reviewed"}}})
    }
    #[test]
    fn deterministic_source_and_domain_validator_keep_legacy_optional_fields_absent() {
        let t = tempfile::tempdir().unwrap();
        fs::create_dir(t.path().join("manuscript")).unwrap();
        fs::write(t.path().join("manuscript/z.tex"), "Z").unwrap();
        fs::write(t.path().join("manuscript/main.tex"), "A source").unwrap();
        fs::write(t.path().join("paper.pdf"), b"%PDF-test").unwrap();
        let mut v = fixture();
        v["paper"].as_object_mut().unwrap().remove("kind");
        v["paper"].as_object_mut().unwrap().remove("repository_url");
        write_json(&t.path().join("mathesis.json"), &v).unwrap();
        let first = package(
            t.path(),
            "mathesis.json",
            "paper.pdf",
            "manuscript",
            &BTreeMap::new(),
        )
        .unwrap();
        let second = package(
            t.path(),
            "mathesis.json",
            "paper.pdf",
            "manuscript",
            &BTreeMap::new(),
        )
        .unwrap();
        assert_eq!(first, second);
        assert!(first.0["paper"].get("kind").is_none());
        let zip = zip::ZipArchive::new(Cursor::new(&first.2)).unwrap();
        assert_eq!(zip.file_names().collect::<Vec<_>>(), ["main.tex", "z.tex"]);
        assert_eq!(first.0["review"]["source_sha256"], sha256(&first.2));
    }
    #[test]
    fn predecessor_preserves_exact_retry_and_refuses_stale_delivery() {
        let mut v = fixture();
        v["version"] = 2.into();
        assert!(previous_version(&v, None).unwrap().is_null());
        assert_eq!(
            previous_version(&v, Some(&json!({"revision":"1"}))).unwrap(),
            1
        );
        assert_eq!(
            previous_version(&v, Some(&json!({"revision":"2","previous_version":"1"}))).unwrap(),
            1
        );
        assert!(previous_version(&v, Some(&json!({"revision":"3"}))).is_err());
    }
    #[test]
    fn credentials_redirect_destinations_and_private_paths_are_refused() {
        for url in [
            "http://remote.example",
            "https://token@site.example",
            "https://site.example?token=x",
        ] {
            assert!(api_base(url).is_err());
        }
        assert_eq!(
            api_base("http://127.0.0.1:8000").unwrap(),
            "http://127.0.0.1:8000/api/v1"
        );
        let t = tempfile::tempdir().unwrap();
        fs::create_dir(t.path().join(".git")).unwrap();
        fs::write(t.path().join(".git/config"), "private").unwrap();
        assert!(deterministic_zip(t.path()).is_err());
    }
    #[test]
    fn zip_bytes_match_legacy_python_stored_header() {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("a"), b"x").unwrap();
        let b = deterministic_zip(t.path()).unwrap();
        assert_eq!(
            &b[..30],
            &[
                80, 75, 3, 4, 20, 0, 0, 0, 0, 0, 0, 0, 33, 0, 131, 22, 220, 140, 1, 0, 0, 0, 1, 0,
                0, 0, 1, 0, 0, 0
            ]
        );
        assert_eq!(b[37], 3);
    }
}
