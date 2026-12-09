//! Complete bounded text packages for downstream preparation. No source code runs.
//! Ordinary manuscript intake keeps its independent compatibility reader.
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Cursor, Read},
};
use unicode_casefold::UnicodeCaseFold;
use unicode_normalization::UnicodeNormalization;

const MEMBERS: usize = 16;
const ENTRIES: usize = 256;
const EXPANDED: usize = 2 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("source package: {0}")]
    Invalid(String),
    #[error("source package IO: {0}")]
    Io(#[from] io::Error),
}
pub type Result<T> = std::result::Result<T, Error>;
#[derive(Debug)]
pub struct Package {
    pub format: &'static str,
    pub members: BTreeMap<String, Vec<u8>>,
}
fn ensure(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(Error::Invalid(message.into()))
    }
}
fn safe_path(name: &str) -> Result<()> {
    ensure(
        !name.is_empty()
            && !name.contains('\\')
            && !name.contains('\0')
            && !name.starts_with('/')
            && !name.ends_with('/')
            && !name.contains("//")
            && name
                .split('/')
                .all(|part| !matches!(part, "." | ".." | ".git") && !part.is_empty()),
        "unsafe relative source path",
    )
}
fn member_path(name: &str) -> Result<()> {
    safe_path(name)?;
    ensure(
        name.len() <= 4096
            && !name.starts_with('-')
            && !name.contains(['*', '?', '[', ']'])
            && !name.chars().any(char::is_control)
            && name
                .split('/')
                .all(|part| part.nfc().case_fold().collect::<String>() != ".git"),
        "unsupported manuscript member path",
    )
}

fn readable(data: &[u8]) -> bool {
    !data.is_empty()
        && !data.starts_with(b"%PDF-")
        && !data.starts_with(b"PK\x03\x04")
        && !data.contains(&0)
        && std::str::from_utf8(data).is_ok()
}

fn insert(files: &mut BTreeMap<String, Vec<u8>>, name: &str, data: Vec<u8>) -> Result<()> {
    member_path(name)?;
    ensure(
        files.len() < MEMBERS
            && !files.contains_key(name)
            && files.values().map(Vec::len).sum::<usize>() + data.len() <= EXPANDED,
        "complete manuscript package duplicates a member or exceeds the 16-member/2-MiB bound",
    )?;
    ensure(
        readable(&data),
        "complete source package contains an empty or binary member",
    )?;
    files.insert(name.into(), data);
    Ok(())
}

fn contents(reader: impl Read) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    reader.take(EXPANDED as u64 + 1).read_to_end(&mut data)?;
    ensure(
        data.len() <= EXPANDED,
        "expanded manuscript member exceeds bound",
    )?;
    Ok(data)
}

fn inventory(names: &mut BTreeMap<String, bool>, name: &str, directory: bool) -> Result<()> {
    let key: String = name.nfc().case_fold().collect();
    ensure(
        !names.contains_key(&key),
        "duplicate or colliding manuscript archive path",
    )?;
    for (i, _) in key.match_indices('/') {
        ensure(
            names.get(&key[..i]) != Some(&false),
            "manuscript file/directory collision",
        )?;
    }
    if !directory {
        let prefix = format!("{key}/");
        ensure(
            !names.keys().any(|old| old.starts_with(&prefix)),
            "manuscript file/directory collision",
        )?;
    }
    names.insert(key, directory);
    Ok(())
}

fn zip(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>> {
    // Check the original count as well as the reader's normalized directory.
    let footer = bytes
        .windows(4)
        .enumerate()
        .rev()
        .find_map(|(i, magic)| {
            if magic != b"PK\x05\x06" || i + 22 > bytes.len() {
                return None;
            }
            let comment = u16::from_le_bytes([bytes[i + 20], bytes[i + 21]]) as usize;
            (i + 22 + comment == bytes.len()).then_some(i)
        })
        .ok_or_else(|| Error::Invalid("complete ZIP directory is missing".into()))?;
    let count = u16::from_le_bytes([bytes[footer + 10], bytes[footer + 11]]) as usize;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| Error::Invalid(format!("unsupported ZIP source: {e}")))?;
    ensure(
        count == archive.len() && count <= ENTRIES,
        "duplicate or oversized ZIP inventory",
    )?;
    // Whole-source verification also reads this unchanged archive with unzip.
    // Require both ZIP headers to describe the same members before retaining
    // any bytes; central-directory-only inspection can hide a different file.
    archive
        .validate_header_consistency()
        .map_err(|error| Error::Invalid(format!("inconsistent ZIP source headers: {error}")))?;
    let mut files = BTreeMap::new();
    let mut names = BTreeMap::new();
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| Error::Invalid(format!("unreadable ZIP source member: {e}")))?;
        let name = std::str::from_utf8(entry.name_raw())
            .map_err(|_| Error::Invalid("manuscript member names must be UTF-8".into()))?
            .to_owned();
        let directory = entry.is_dir();
        let path = name.trim_end_matches('/');
        member_path(path)?;
        inventory(&mut names, path, directory)?;
        let kind = entry.unix_mode().unwrap_or(0) & 0o170000;
        ensure(
            kind == 0 || kind == if directory { 0o040000 } else { 0o100000 },
            "manuscript archive contains a link or special file",
        )?;
        if !directory {
            let name = path.to_owned();
            let data = contents(&mut entry)?;
            insert(&mut files, &name, data)?;
        }
    }
    Ok(files)
}

struct Limited<R> {
    inner: R,
    read: usize,
}
impl<R: Read> Read for Limited<R> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        if bytes.is_empty() {
            return Ok(0);
        }
        let left = (EXPANDED + ENTRIES * 1024).saturating_sub(self.read);
        if left == 0 {
            return Err(io::Error::other("expanded tar source exceeds bound"));
        }
        let cap = bytes.len().min(left);
        let n = self.inner.read(&mut bytes[..cap])?;
        self.read += n;
        Ok(n)
    }
}

fn tar(reader: impl Read) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut archive = tar::Archive::new(Limited {
        inner: reader,
        read: 0,
    });
    archive.set_ignore_zeros(true);
    let mut files = BTreeMap::new();
    let mut names = BTreeMap::new();
    for (index, entry) in archive.entries()?.enumerate() {
        ensure(index < ENTRIES, "tar source inventory exceeds bound")?;
        let mut entry = entry?;
        let name = std::str::from_utf8(entry.path_bytes().as_ref())
            .map_err(|_| Error::Invalid("manuscript member names must be UTF-8".into()))?
            .to_owned();
        let name = name.trim_end_matches('/');
        member_path(name)?;
        let kind = entry.header().entry_type();
        ensure(
            kind.is_file() || kind.is_dir(),
            "manuscript archive contains a link or special file",
        )?;
        inventory(&mut names, name, kind.is_dir())?;
        if kind.is_file() {
            let data = contents(&mut entry)?;
            insert(&mut files, name, data)?;
        }
    }
    Ok(files)
}

pub fn read(bytes: &[u8]) -> Result<Package> {
    ensure(
        bytes.len() <= 32 * 1024 * 1024,
        "original source exceeds archive bound",
    )?;
    let (format, members) = if bytes.starts_with(b"PK") {
        ("zip", zip(bytes)?)
    } else if bytes.starts_with(&[0x1f, 0x8b]) {
        ("tar.gz", tar(flate2::read::MultiGzDecoder::new(bytes))?)
    } else if bytes.get(257..262) == Some(b"ustar") {
        ("tar", tar(bytes)?)
    } else if readable(bytes)
        && std::str::from_utf8(bytes)
            .is_ok_and(|s| s.contains("\\documentclass") || s.contains("\\begin{document}"))
    {
        let mut files = BTreeMap::new();
        insert(&mut files, "main.tex", bytes.to_vec())?;
        ("tex", files)
    } else {
        return Err(Error::Invalid("complete source format is unsupported; provide ZIP, tar, tar.gz or a UTF-8 TeX manuscript".into()));
    };
    ensure(!members.is_empty(), "complete manuscript package is empty")?;
    normalized(&members)?;
    Ok(Package { format, members })
}

fn normalized(files: &BTreeMap<String, Vec<u8>>) -> Result<()> {
    let mut names = BTreeSet::new();
    for name in files.keys() {
        member_path(name)?;
        let name: String = name.nfc().case_fold().collect();
        ensure(names.insert(name), "colliding manuscript member paths")?;
    }
    for name in &names {
        for (offset, _) in name.match_indices('/') {
            ensure(
                !names.contains(&name[..offset]),
                "manuscript file/directory collision",
            )?;
        }
    }
    Ok(())
}

/// Deterministic stored ZIP of the complete bounded readable package.
pub fn create_zip(members: &BTreeMap<String, Vec<u8>>) -> Result<Vec<u8>> {
    use std::io::Write;
    normalized(members)?;
    let mut checked = BTreeMap::new();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in members {
        insert(&mut checked, name, bytes.clone())?;
        zip.start_file(
            name,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )
        .map_err(|e| Error::Invalid(e.to_string()))?;
        zip.write_all(bytes)?;
    }
    ensure(!checked.is_empty(), "empty source package")?;
    let bytes = zip
        .finish()
        .map_err(|e| Error::Invalid(e.to_string()))?
        .into_inner();
    ensure(
        read(&bytes)?.members == *members,
        "source ZIP roundtrip differs",
    )?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn package(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in files {
            archive
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            archive.write_all(bytes).unwrap();
        }
        archive.finish().unwrap().into_inner()
    }

    #[test]
    fn complete_text_reader_preserves_archive_names_and_canonicalizes_only_raw_tex() {
        let tex = b"\\documentclass{article}\\begin{document}A complete mathematical source.\\end{document}";
        let raw = read(tex).unwrap();
        assert_eq!(raw.format, "tex");
        assert_eq!(raw.members["main.tex"], tex);
        let archive = read(&package(&[
            ("chapters/main.tex", tex),
            ("appendix.txt", b"A complete supporting argument."),
        ]))
        .unwrap();
        assert_eq!(archive.format, "zip");
        assert_eq!(archive.members.len(), 2);
        for name in [
            "paper[final].tex",
            "./main.tex",
            "folder/../main.tex",
            "folder\\main.tex",
            ".GIT/config",
        ] {
            assert!(read(&package(&[(name, tex)])).is_err(), "{name}");
        }
        assert!(read(&package(&[("Straße.tex", tex), ("STRASSE.tex", tex)])).is_err());
        assert!(
            read(&package(&[
                ("main.tex", tex),
                ("figure.pdf", b"%PDF-frozen figure")
            ]))
            .is_err()
        );
        assert!(read(b"%PDF-original manuscript").is_err());
    }

    #[test]
    fn no_ready_package_omits_an_excess_member() {
        let names: Vec<_> = (0..17).map(|index| format!("part-{index}.tex")).collect();
        let files: Vec<_> = names
            .iter()
            .map(|name| (name.as_str(), b"A mathematical paragraph.".as_slice()))
            .collect();
        assert!(read(&package(&files)).is_err());
    }
}
