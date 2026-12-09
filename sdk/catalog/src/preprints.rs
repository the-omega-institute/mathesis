//! Only immutable, explicitly public preprint packages enter this projection.
use super::*;
use crate::render::write_text;
use mathesis_core::model::{PreprintRelease, PublicRepositoryAccess};

/// Typed read of the independent archive contract. The public release is immutable;
/// this descriptor is additive and absent until the owner's permanent-deposit consent.
pub fn archive_input(
    api_base: &str,
    release_id: &str,
) -> Result<Option<mathesis_core::model::PreprintArchiveInput>> {
    if !identifier(release_id) {
        return Err(msg("invalid preprint release identity"));
    }
    let client = http_client()?;
    let value = get_json(
        &client,
        &format!("{}/preprints/{release_id}/archive", api_root(api_base)),
    )?;
    if value.is_null() {
        return Ok(None);
    }
    let descriptor: mathesis_core::model::PreprintArchiveInput = serde_json::from_value(value)?;
    if descriptor.package.release.id != release_id
        || descriptor.consent.package_sha256 != descriptor.package.digest()
    {
        return Err(msg(
            "preprint archive descriptor does not bind the requested release/package",
        ));
    }
    Ok(Some(descriptor))
}

/// Exact typed state; mutable eligibility never enters the immutable Git snapshot.
pub fn preparation_input(
    api_base: &str,
    release: &PreprintRelease,
) -> Result<Option<mathesis_core::model::PreprintPreparationState>> {
    let client = http_client()?;
    let Some(bytes) = request_optional_bytes(
        &client,
        &format!(
            "{}/preprints/{}/preparation",
            api_root(api_base),
            release.id
        ),
        true,
    )?
    else {
        return Ok(None);
    };
    let state: Option<mathesis_core::model::PreprintPreparationState> =
        serde_json::from_slice(&bytes)?;
    if let Some(state) = &state {
        if state.schema != mathesis_core::model::PREPRINT_PREPARATION_STATE {
            return Err(msg("unexpected preparation state schema"));
        }
        state
            .input
            .validate(release)
            .map_err(|e| msg(e.to_string()))?;
    }
    Ok(state)
}
/// Read only the exact bounded ZIP inventory. No extract/stream/permissions APIs.
pub fn preparation_members(
    input: &mathesis_core::model::PreprintPreparationInput,
    bytes: &[u8],
) -> Result<BTreeMap<String, Vec<u8>>> {
    if bytes.len() > 32 * 1024 * 1024 || !bytes.starts_with(b"PK") {
        return Err(msg("source archive exceeds ZIP bound"));
    }
    let footer = bytes
        .windows(4)
        .enumerate()
        .rev()
        .find_map(|(i, b)| {
            if b != b"PK\x05\x06" || i + 22 > bytes.len() {
                return None;
            }
            let n = u16::from_le_bytes([bytes[i + 20], bytes[i + 21]]) as usize;
            (i + 22 + n == bytes.len()).then_some(i)
        })
        .ok_or_else(|| msg("complete ZIP footer missing"))?;
    let original_count = u16::from_le_bytes([bytes[footer + 10], bytes[footer + 11]]) as usize;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| msg(e.to_string()))?;
    if archive.len() > 16 || archive.len() != original_count {
        return Err(msg("source package exceeds 16 members"));
    }
    let mut out = BTreeMap::new();
    let mut total = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| msg(e.to_string()))?;
        let name = std::str::from_utf8(entry.name_raw())
            .map_err(|_| msg("non-UTF8 member path"))?
            .to_owned();
        // Join local and central headers before writing any member to the stage.
        let start =
            usize::try_from(entry.header_start()).map_err(|_| msg("ZIP header overflow"))?;
        let header = bytes
            .get(start..start + 30)
            .ok_or_else(|| msg("missing local ZIP header"))?;
        if &header[..4] != b"PK\x03\x04" {
            return Err(msg("invalid local ZIP header"));
        }
        let size = u16::from_le_bytes([header[26], header[27]]) as usize;
        if bytes.get(start + 30..start + 30 + size) != Some(name.as_bytes()) {
            return Err(msg("local/central source member names differ"));
        }

        let kind = entry.unix_mode().unwrap_or(0) & 0o170000;
        if entry.is_dir() || ![0, 0o100000].contains(&kind) || out.contains_key(&name) {
            return Err(msg("duplicate, directory or special source member"));
        }
        let mut data = vec![];
        entry
            .by_ref()
            .take(2 * 1024 * 1024 + 1)
            .read_to_end(&mut data)?;
        total += data.len();
        if total > 2 * 1024 * 1024
            || data.is_empty()
            || data.contains(&0)
            || data.starts_with(b"%PDF-")
            || data.starts_with(b"PK")
            || std::str::from_utf8(&data).is_err()
        {
            return Err(msg(
                "complete source package contains unsupported/binary/oversized members",
            ));
        }
        out.insert(name, data);
    }
    input
        .validate_members(bytes, &out)
        .map_err(|e| msg(e.to_string()))?;
    Ok(out)
}

fn identifier(id: &str) -> bool {
    id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// Stage every page before the publisher obtains a write credential. The output
/// owns only PREPRINTS.md, preprints/ and .mathesis/preprints.json in each repo.
pub fn snapshot(api_base: &str, output: &Path) -> Result<()> {
    if output.exists() {
        return Err(msg("preprint output already exists; use a fresh stage"));
    }
    let parent = output.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let stage = tempfile::tempdir_in(parent)?;
    let client = http_client()?;
    let api = api_root(api_base);
    let site = public_root(api_base);
    let mut before = None;
    let mut seen = BTreeSet::new();
    let mut papers: BTreeMap<String, Vec<PreprintRelease>> = BTreeMap::new();
    loop {
        let value = get_json(&client, &page_url(&api, "/preprints", before.as_deref()))?;
        let (items, next) = listing_page(value)?;
        for item in items {
            let listed: PreprintRelease = serde_json::from_value(item)?;
            if !identifier(&listed.id)
                || !identifier(&listed.paper)
                || !seen.insert(listed.id.clone())
            {
                return Err(msg("invalid or duplicate public preprint identity"));
            }
            let actual: PreprintRelease = serde_json::from_value(get_json(
                &client,
                &format!("{api}/preprints/{}", listed.id),
            )?)?;
            if actual.id != listed.id
                || actual.paper != listed.paper
                || actual.digest != listed.digest
                || actual.content_digest() != actual.digest
            {
                return Err(msg("preprint changed or its manifest digest differs"));
            }
            papers.entry(actual.paper.clone()).or_default().push(actual);
        }
        if next == before && next.is_some() {
            return Err(msg("preprint listing cursor did not advance"));
        }
        before = next;
        if before.is_none() {
            break;
        }
    }
    let mut repositories = Vec::new();
    for (paper, mut releases) in papers {
        releases.sort_by_key(|r| r.version);
        let latest = releases.last().ok_or_else(|| msg("empty preprint group"))?;
        let access: PublicRepositoryAccess = serde_json::from_value(get_json(
            &client,
            &format!("{api}/preprints/{}/repository", latest.id),
        )?)?;
        if access.paper != paper
            || access.public_access != "read_and_fork"
            || access.maintainer_access != "push_via_protected_branch"
        {
            return Err(msg("invalid paper repository access plan"));
        }
        let repo = format!("paper-{paper}");
        let root = stage.path().join(&repo);
        fs::create_dir_all(&root)?;
        let mut readme = format!(
            "# {}\n\nAuthor-published preprints. These releases do not establish editorial acceptance or independent proof verification. The platform record is the authority.\n\nPublic readers may read and fork; proposals grant no write, merge or release rights. Selected maintainers and the platform manage this repository; organization administrators retain their GitHub authority. Keep unpublished drafts outside preprints/.\n\n",
            latest.title
        );
        let mut versions = BTreeSet::new();
        for release in &releases {
            if release.version == 0 || !versions.insert(release.version) {
                return Err(msg("duplicate or invalid preprint version"));
            }
            let dir = root.join(format!("preprints/v{}", release.version));
            fs::create_dir_all(&dir)?;
            write_json(
                &dir.join("manifest.json"),
                &json!({"manifest":release.manifest(),"sha256":release.digest,"public_url":format!("{site}/preprints/{}",release.id)}),
            )?;
            let mut text = format!(
                "# {}\n\n{}\n\nPreprint v{} · {} · {}\n\n## Abstract\n\n{}\n\n## Research statement\n\n{}\n",
                release.title,
                release.authors.join(", "),
                release.version,
                release.published_at,
                release.license,
                release.abstract_text,
                release.statement
            );
            let mut total = 0_u64;
            for resource in &release.resources {
                text.push_str(&format!("\n## {}\n\n{}\n", resource.title, resource.text));
                if let Some(url) = &resource.url {
                    text.push_str(&format!("\nSource: {url}\n"));
                }
                if let Some(media) = &resource.media {
                    total = total.saturating_add(media.blob.bytes);
                    if total > 64 * 1024 * 1024 || !identifier(&resource.id) {
                        return Err(msg("invalid public media inventory"));
                    }
                    let bytes = request_bytes(
                        &client,
                        &format!(
                            "{api}/preprints/{}/resources/{}/{}/file",
                            release.id, resource.id, resource.version
                        ),
                    )?;
                    if bytes.len() as u64 != media.blob.bytes || sha256(&bytes) != media.blob.sha256
                    {
                        return Err(msg("public preprint media hash or size differs"));
                    }
                    fs::create_dir_all(dir.join("media"))?;
                    fs::write(
                        dir.join(format!("media/{}-{}", resource.id, resource.version)),
                        bytes,
                    )?;
                    text.push_str(&format!(
                        "\nAttachment: [stored media](media/{}-{}) — {}\n",
                        resource.id, resource.version, media.filename
                    ));
                }
            }
            fs::write(dir.join("preprint.md"), text)?;
            if let Some(state) = preparation_input(api_base, release)? {
                // Retain original selected bytes even after eligibility withdrawal.
                let archive = request_optional_bytes_cap(
                    &client,
                    &format!("{site}{}", state.input.source.url),
                    false,
                    32 * 1024 * 1024,
                )?
                .ok_or_else(|| msg("source archive missing"))?;
                let members = preparation_members(&state.input, &archive)?;
                for (path, bytes) in &members {
                    let url = if path == "source.md" {
                        state.input.manuscript.url.clone()
                    } else {
                        state
                            .input
                            .media
                            .iter()
                            .find(|m| *path == format!("media/{}-{}", m.resource, m.version))
                            .ok_or_else(|| msg("unselected source member"))?
                            .file
                            .url
                            .clone()
                    };
                    if request_optional_bytes_cap(
                        &client,
                        &format!("{site}{url}"),
                        false,
                        2 * 1024 * 1024,
                    )?
                    .as_deref()
                        != Some(bytes)
                    {
                        return Err(msg("original public source member changed"));
                    }
                    let target = dir.join("manuscript").join(path);
                    fs::create_dir_all(
                        target
                            .parent()
                            .ok_or_else(|| msg("source parent missing"))?,
                    )?;
                    fs::write(target, bytes)?;
                }
                let live = preparation_input(api_base, release)?
                    .ok_or_else(|| msg("source selection disappeared"))?;
                if live.input != state.input {
                    return Err(msg("immutable source selection changed"));
                }
                write_json(
                    &dir.join("preparation.json"),
                    &json!({"release":mathesis_core::model::preprint_public_release(release),"preparation":state.input}),
                )?;
                fs::write(dir.join("source.archive"), archive)?;
            }
            readme.push_str(&format!(
                "- [v{}: {}](preprints/v{}/preprint.md) · [{}]({site}/preprints/{}) · {}\n",
                release.version,
                release.title,
                release.version,
                release.id,
                release.id,
                release.license
            ));
        }
        fs::write(root.join("PREPRINTS.md"), readme)?;
        fs::create_dir_all(root.join(".mathesis"))?;
        let inventory = file_hashes(&root)?;
        let document = json!({"schema":"mathesis.preprint-repository.v1","paper":paper,"repository":repo,"api_base":api,"access":access,"releases":releases.iter().map(|r|json!({"id":r.id,"version":r.version,"sha256":r.digest})).collect::<Vec<_>>(),"files":inventory});
        write_json(&root.join(".mathesis/preprints.json"), &document)?;
        repositories.push(document);
    }
    write_json(
        &stage.path().join("index.json"),
        &json!({"schema":"mathesis.preprint-repositories.v1","api_base":api,"repositories":repositories}),
    )?;
    fs::rename(stage.path(), output)?;
    Ok(())
}
fn file_hashes(root: &Path) -> Result<BTreeMap<String, String>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) -> Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                return Err(msg("preprint stage contains a symlink"));
            }
            if kind.is_dir() {
                walk(root, &path, out)?;
            } else if kind.is_file() {
                out.insert(
                    path.strip_prefix(root)
                        .map_err(|_| msg("preprint stage path escaped"))?
                        .to_string_lossy()
                        .replace('\\', "/"),
                    sha256(&fs::read(path)?),
                );
            }
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out)?;
    Ok(out)
}

pub(crate) fn append_to_output(input: &Path, output: &Path, organization: &str) -> Result<()> {
    if organization != "mathesis-papers" {
        return Err(msg(
            "preprint publication requires the platform paper organization",
        ));
    }
    let index: Value = serde_json::from_slice(&fs::read(input.join("index.json"))?)?;
    if index["schema"] != "mathesis.preprint-repositories.v1" {
        return Err(msg("invalid preprint snapshot"));
    }
    let rows = index["repositories"]
        .as_array()
        .ok_or_else(|| msg("preprint repository list missing"))?;
    let mut materials: Value =
        serde_json::from_slice(&fs::read(output.join("site/materials-index.json"))?)?;
    let entries = materials["entries"]
        .as_array_mut()
        .ok_or_else(|| msg("materials index entries missing"))?;
    let mut directory = String::from(
        "<h1>Preprints</h1><p>Author-published versions; publication does not imply editorial acceptance or independent proof verification.</p><ul>",
    );
    let html = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;")
    };
    for row in rows {
        let paper = row["paper"]
            .as_str()
            .ok_or_else(|| msg("preprint paper missing"))?;
        let repo = row["repository"]
            .as_str()
            .ok_or_else(|| msg("preprint repository missing"))?;
        if !identifier(paper) || repo != format!("paper-{paper}") {
            return Err(msg("preprint repository identity differs"));
        }
        let root = input.join(repo);
        let mut body = String::from("<h1>Public preprint versions</h1><ul>");
        let mut title = String::new();
        for release in row["releases"]
            .as_array()
            .ok_or_else(|| msg("missing preprint versions"))?
        {
            let version = release["version"]
                .as_u64()
                .filter(|v| *v > 0 && *v <= u32::MAX as u64)
                .ok_or_else(|| msg("preprint version exceeds materials protocol"))?;
            let id = release["id"]
                .as_str()
                .filter(|v| identifier(v))
                .ok_or_else(|| msg("invalid preprint identity"))?;
            let package: Value = serde_json::from_slice(&fs::read(
                root.join(format!("preprints/v{version}/manifest.json")),
            )?)?;
            if package["sha256"] != release["sha256"]
                || mathesis_core::model::canonical_research_digest(&package["manifest"])
                    != release["sha256"].as_str().unwrap_or("")
            {
                return Err(msg("preprint package changed before rendering"));
            }
            title = package["manifest"]["title"]
                .as_str()
                .unwrap_or("Preprint")
                .to_owned();
            let link = format!(
                "{}/preprints/{id}",
                public_root(
                    index["api_base"]
                        .as_str()
                        .ok_or_else(|| msg("missing preprint API"))?
                )
            );
            body.push_str(&format!(
                "<li><a href=\"{}\">{} — v{version}</a></li>",
                html(&link),
                html(&title)
            ));
            entries.push(json!({"kind":"preprint","id":id,"version":version,"repository_url":format!("https://github.com/{organization}/{repo}"),"site_url":format!("https://papers.trureturing.org/{repo}/"),"reading":{},"slides":[],"visualizations":[],"videos":[],"formalization_requests":[]}));
        }
        body.push_str(&format!("</ul><p><a href=\"https://github.com/{organization}/{repo}\">Public paper repository</a></p>"));
        fs::create_dir_all(output.join("site").join(repo))?;
        write_text(
            &output.join("site").join(repo).join("index.html"),
            &publishing::page(&title, &body),
        )?;
        directory.push_str(&format!(
            "<li><a href=\"../{repo}/\">{}</a></li>",
            html(&title)
        ));
    }
    directory.push_str("</ul>");
    fs::create_dir_all(output.join("site/preprints"))?;
    write_text(
        &output.join("site/preprints/index.html"),
        &publishing::page("Preprints", &directory),
    )?;
    let site_index = output.join("site/index.html");
    let home = fs::read_to_string(&site_index)?;
    write_text(
        &site_index,
        &home.replacen(
            "</main>",
            "<p><a href=\"preprints/\">Author-published preprints</a></p></main>",
            1,
        ),
    )?;
    write_json(&output.join("site/materials-index.json"), &materials)?;
    write_json(&output.join("catalog/preprints.json"), &index)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{mock_server, temp};
    const PAPER: &str = "00000000-0000-4000-8000-000000000001";
    const FIRST: &str = "00000000-0000-4000-8000-000000000002";
    const SECOND: &str = "00000000-0000-4000-8000-000000000003";
    const MEDIA: &str = "00000000-0000-4000-8000-000000000004";
    #[test]
    fn typed_archive_reads_null_and_rejects_unknown_or_cross_release_packages() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../api/crates/layer2-core/src/app/tests/fixtures/preprint-archive-input.json"
        ))
        .unwrap();
        let id = fixture["input"]["release"]["id"].as_str().unwrap();
        for mode in ["valid", "absent", "cross-release", "digest", "unknown"] {
            let mut value = fixture["input"].clone();
            match mode {
                "absent" => value = Value::Null,
                "cross-release" => value["release"]["id"] = json!(FIRST),
                "digest" => value["consent"]["package_sha256"] = json!("0".repeat(64)),
                "unknown" => value["private"] = json!(true),
                _ => {}
            }
            let path = format!("/api/v1/preprints/{id}/archive");
            let (base, stop, server) = mock_server(move |p| {
                assert_eq!(p, path);
                (200, serde_json::to_vec(&value).unwrap())
            });
            let result = archive_input(&base, id);
            match mode {
                "valid" => assert!(result.unwrap().is_some()),
                "absent" => assert!(result.unwrap().is_none()),
                _ => assert!(result.is_err()),
            }
            stop.send(()).unwrap();
            server.join().unwrap();
        }
    }
    fn release(id: &str, version: u64) -> PreprintRelease {
        let mut r:PreprintRelease=serde_json::from_value(json!({"id":id,"paper":PAPER,"version":version,"request_key":format!("release-{version}"),"request_digest":"request-digest","title":"A public question","authors":["A. Author"],"abstract_text":"Exploration","statement":"Can this happen?","resources":[{"id":MEDIA,"version":1,"title":"Figure","kind":"media","text":"Author-selected description","url":null,"rights":"owned","media":{"filename":"figure.bin","content_type":"application/octet-stream","blob":{"id":"private-blob-id","bytes":7,"sha256":sha256(b"FIGURE!")}},"creator":"owner","editor":"owner","created_at":"2026-12-08T00:00:00Z"}],"license":"CC-BY-4.0","digest":"","published_at":"2026-12-08T00:00:00Z","source_revision":version,"rights_confirmed_at":"2026-12-08T00:00:00Z"})).unwrap();
        r.digest = r.content_digest();
        r
    }
    fn serve(
        mode: &'static str,
    ) -> (
        String,
        std::sync::mpsc::Sender<()>,
        std::thread::JoinHandle<()>,
    ) {
        let first = release(FIRST, 1);
        let second = release(SECOND, 2);
        mock_server(move |path| {
            assert!(
                !path.contains("/projects") && !path.contains("/submissions"),
                "public staging must not read private research"
            );
            let body = |v: Value| (200, serde_json::to_vec(&v).unwrap());
            if path.starts_with("/api/v1/preprints?") {
                return if path.contains("before=page2") {
                    body(json!({"items":[first],"next_before":null}))
                } else {
                    body(json!({"items":[second],"next_before":"page2"}))
                };
            }
            if path.ends_with("/repository") {
                return body(
                    json!({"paper":PAPER,"generation":1,"maintainers":[],"managed_identities":[],"public_access":"read_and_fork","maintainer_access":"push_via_protected_branch","contribution_policy":"Proposals grant no write access"}),
                );
            }
            if path.ends_with("/file") {
                return (
                    200,
                    if mode == "media" {
                        b"CHANGED".to_vec()
                    } else {
                        b"FIGURE!".to_vec()
                    },
                );
            }
            if path == format!("/api/v1/preprints/{FIRST}") {
                let mut value = serde_json::to_value(&first).unwrap();
                if mode == "manifest" {
                    value["statement"] = json!("Changed after listing");
                }
                return body(value);
            }
            if path == format!("/api/v1/preprints/{SECOND}") {
                return body(serde_json::to_value(&second).unwrap());
            }
            (404, vec![])
        })
    }
    #[test]
    fn public_preprints_traverse_pages_freeze_versions_and_feed_hashed_materials() {
        let root = temp("preprints-all-pages");
        let stage = root.join("snapshot");
        let (base, stop, join) = serve("ok");
        snapshot(&base, &stage).unwrap();
        stop.send(()).unwrap();
        join.join().unwrap();
        let index: Value =
            serde_json::from_slice(&fs::read(stage.join("index.json")).unwrap()).unwrap();
        assert_eq!(index["repositories"].as_array().unwrap().len(), 1);
        assert_eq!(index["repositories"][0]["releases"][0]["version"], 1);
        assert_eq!(index["repositories"][0]["releases"][1]["version"], 2);
        let repo = stage.join(format!("paper-{PAPER}"));
        assert_eq!(
            fs::read(repo.join(format!("preprints/v1/media/{MEDIA}-1"))).unwrap(),
            b"FIGURE!"
        );
        let output = root.join("rendered");
        fs::create_dir_all(output.join("site")).unwrap();
        fs::write(output.join("site/index.html"), "<main></main>").unwrap();
        write_json(&output.join("site/materials-index.json"),&json!({"schema":"mathesis.materials-index.v1","generated_at":"2026-12-08T00:00:00Z","entries":[]})).unwrap();
        append_to_output(&stage, &output, "mathesis-papers").unwrap();
        let materials: Value =
            serde_json::from_slice(&fs::read(output.join("site/materials-index.json")).unwrap())
                .unwrap();
        assert_eq!(materials["entries"].as_array().unwrap().len(), 2);
        assert_eq!(materials["entries"][0]["kind"], "preprint");
        assert!(
            materials["entries"][1]["repository_url"]
                .as_str()
                .unwrap()
                .ends_with(&format!("paper-{PAPER}"))
        );
        let files = file_hashes(&output).unwrap();
        assert!(files.contains_key(&format!("site/paper-{PAPER}/index.html")));
        let manifest = repo.join("preprints/v1/manifest.json");
        let mut value: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
        value["manifest"]["statement"] = json!("tampered");
        write_json(&manifest, &value).unwrap();
        assert!(append_to_output(&stage, &output, "mathesis-papers").is_err());
    }
    #[test]
    fn altered_public_manifest_or_media_aborts_without_promoting_partial_snapshot() {
        for mode in ["manifest", "media"] {
            let root = temp(&format!("preprints-bad-{mode}"));
            let stage = root.join("snapshot");
            let (base, stop, join) = serve(mode);
            assert!(snapshot(&base, &stage).is_err());
            assert!(!stage.exists());
            stop.send(()).unwrap();
            join.join().unwrap();
        }
    }
    #[test]
    fn native_fixture_stages_original_zip_selection_and_members_in_same_paper_repository() {
        use base64::Engine;
        let fixture: Value = serde_json::from_slice(include_bytes!(
            "../../../api/fixtures/preprint-preparation-input.json"
        ))
        .unwrap();
        for eligible in [true, false] {
            let root = temp(if eligible {
                "native-source-eligible"
            } else {
                "native-source-withdrawn"
            });
            let data = fixture.clone();
            let (base, stop, server) = mock_server(move |path| {
                let body = |v: Value| (200, serde_json::to_vec(&v).unwrap());
                let id = data["release"]["id"].as_str().unwrap();
                let mut release = data["release"].clone();
                release["request_key"] = json!("native-fixture-release");
                release["request_digest"] = json!("native-fixture-request");
                if path.starts_with("/api/v1/preprints?") {
                    return body(json!({"items":[release],"next_before":null}));
                }
                if path == format!("/api/v1/preprints/{id}") {
                    return body(release);
                }
                if path.ends_with("/repository") {
                    return body(
                        json!({"paper":data["release"]["paper"],"generation":1,"maintainers":[],"managed_identities":[],"public_access":"read_and_fork","maintainer_access":"push_via_protected_branch","contribution_policy":"No proof credit"}),
                    );
                }
                if path.ends_with("/preparation") {
                    let mut state = data["state"].clone();
                    state["eligible"] = json!(eligible);
                    return body(state);
                }
                if path.ends_with("/preparation/source") {
                    return (
                        200,
                        base64::engine::general_purpose::STANDARD
                            .decode(data["archive_base64"].as_str().unwrap())
                            .unwrap(),
                    );
                }
                if path.ends_with("/source.md") {
                    return (
                        200,
                        data["manuscript"].as_str().unwrap().as_bytes().to_vec(),
                    );
                }
                if path.ends_with("/file") {
                    return (200, data["media"].as_str().unwrap().as_bytes().to_vec());
                }
                panic!("unexpected source read {path}");
            });
            let stage = root.join("snapshot");
            snapshot(&base, &stage).unwrap();
            stop.send(()).unwrap();
            server.join().unwrap();
            let repo = format!("paper-{}", fixture["release"]["paper"].as_str().unwrap());
            let dir = stage.join(&repo).join("preprints/v1");
            let binding: mathesis_core::model::PreprintSourceBinding =
                serde_json::from_slice(&fs::read(dir.join("preparation.json")).unwrap()).unwrap();
            binding.validate().unwrap();
            assert_eq!(
                serde_json::to_value(binding).unwrap(),
                json!({"release":fixture["release"],"preparation":fixture["input"]})
            );
            let archive = fs::read(dir.join("source.archive")).unwrap();
            assert_eq!(
                archive,
                base64::engine::general_purpose::STANDARD
                    .decode(fixture["archive_base64"].as_str().unwrap())
                    .unwrap()
            );
            let input = serde_json::from_value(fixture["input"].clone()).unwrap();
            let members = preparation_members(&input, &archive).unwrap();
            for (path, bytes) in members {
                assert_eq!(fs::read(dir.join("manuscript").join(path)).unwrap(), bytes);
            }
            let inventory: Value = serde_json::from_slice(
                &fs::read(stage.join(repo).join(".mathesis/preprints.json")).unwrap(),
            )
            .unwrap();
            assert!(inventory["files"]["preprints/v1/preparation.json"].is_string());
            assert!(inventory["files"]["preprints/v1/source.archive"].is_string());
            assert_eq!(
                fs::read(dir.join("manuscript/source.md")).unwrap(),
                fixture["manuscript"].as_str().unwrap().as_bytes()
            );
            fs::remove_dir_all(root).unwrap();
        }
    }
}
