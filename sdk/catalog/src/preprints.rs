//! Only immutable, explicitly public preprint packages enter this projection.
use super::*;
use crate::render::write_text;
use mathesis_core::model::{PreprintRelease, PublicRepositoryAccess};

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
        write_text(&output.join("site").join(repo).join("index.html"),&publishing::page(&title,&body))?;
        directory.push_str(&format!(
            "<li><a href=\"../{repo}/\">{}</a></li>",
            html(&title)
        ));
    }
    directory.push_str("</ul>");
    fs::create_dir_all(output.join("site/preprints"))?;
    write_text(&output.join("site/preprints/index.html"),&publishing::page("Preprints",&directory))?;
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
