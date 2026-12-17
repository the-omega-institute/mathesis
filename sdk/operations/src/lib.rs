//! Native operator controls at the existing Mathesis boundaries.
use reqwest::blocking::Client;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Read},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
pub mod collection;
pub mod display;
mod explain_collected;
pub mod notes;
pub mod pins;
mod registration;
const CAP: usize = 64 * 1024 * 1024;
fn require(ok: bool, message: &str) -> Result<()> {
    if ok { Ok(()) } else { Err(msg(message)) }
}
fn strval(v: &Value) -> Result<&str> {
    v.as_str().ok_or_else(|| msg("expected string"))
}
fn array(v: &Value) -> Result<&Vec<Value>> {
    v.as_array().ok_or_else(|| msg("expected array"))
}
fn hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn http() -> Result<Client> {
    Ok(Client::builder()
        .timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::none())
        .build()?)
}
fn bytes(response: reqwest::blocking::Response) -> Result<Vec<u8>> {
    require(
        response.status().is_success(),
        &format!("operation returned HTTP {}", response.status().as_u16()),
    )?;
    let mut b = vec![];
    response.take(CAP as u64 + 1).read_to_end(&mut b)?;
    require(b.len() <= CAP, "response exceeds bound")?;
    Ok(b)
}
fn inside(root: &Path, name: &str) -> Result<PathBuf> {
    require(
        !name.is_empty()
            && !name.contains('\\')
            && Path::new(name)
                .components()
                .all(|c| matches!(c, Component::Normal(_))),
        "input paths must stay inside repository",
    )?;
    let root = root.canonicalize()?;
    let mut p = root.clone();
    for part in Path::new(name).components() {
        p.push(part);
        require(
            !fs::symlink_metadata(&p)?.file_type().is_symlink(),
            "input path refuses symlinks",
        )?;
    }
    require(
        p.canonicalize()?.starts_with(root),
        "input path escapes repository",
    )?;
    Ok(p)
}
fn command(program: &str, args: &[String]) -> Result<Vec<u8>> {
    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut out = vec![];
    let result = child
        .stdout
        .take()
        .ok_or_else(|| msg("missing command output"))?
        .take(CAP as u64 + 1)
        .read_to_end(&mut out);
    if result.is_err() || out.len() > CAP {
        let _ = child.kill();
        let _ = child.wait();
        return Err(msg("external command exceeded output bound"));
    }
    require(
        child.wait()?.success(),
        "external operation failed; preserve original operation and retry recovery",
    )?;
    Ok(out)
}
fn gh(path: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&command(
        "gh",
        &[
            "api".into(),
            format!("repos/the-omega-institute/mathesis/{path}"),
        ],
    )?)?)
}
fn gh_zip(id: u64) -> Result<Vec<u8>> {
    command(
        "gh",
        &[
            "api".into(),
            format!("repos/the-omega-institute/mathesis/actions/artifacts/{id}/zip"),
        ],
    )
}
fn zip_file(raw: &[u8], name: &str) -> Result<Vec<u8>> {
    require(raw.len() <= CAP, "ZIP exceeds bound")?;
    let mut zip = zip::ZipArchive::new(Cursor::new(raw)).map_err(|e| msg(e.to_string()))?;
    let footer = raw
        .windows(4)
        .enumerate()
        .rev()
        .find_map(|(i, sig)| {
            if sig != b"PK\x05\x06" || i + 22 > raw.len() {
                return None;
            }
            let comment = u16::from_le_bytes([raw[i + 20], raw[i + 21]]) as usize;
            (i + 22 + comment == raw.len()).then_some(i)
        })
        .ok_or_else(|| msg("missing ZIP directory footer"))?;
    let count = u16::from_le_bytes([raw[footer + 10], raw[footer + 11]]) as usize;
    require(
        count < 65535 && count == zip.len() && count <= 4096,
        "duplicate or unsupported ZIP receipt inventory",
    )?;
    require(
        zip.file_names().filter(|n| *n == name).count() == 1,
        "unexpected receipt inventory",
    )?;
    let file = zip.by_name(name).map_err(|e| msg(e.to_string()))?;
    require(
        file.size() <= CAP as u64,
        "uncompressed receipt exceeds bound",
    )?;
    let mut out = vec![];
    file.take(CAP as u64 + 1).read_to_end(&mut out)?;
    require(out.len() <= CAP, "uncompressed receipt exceeds bound")?;
    Ok(out)
}
#[derive(Default)]
pub struct Args {
    pub positionals: Vec<String>,
    pub options: BTreeMap<String, String>,
    pub flags: std::collections::BTreeSet<String>,
    pub only: Vec<String>,
}
impl Args {
    fn parse(args: Vec<String>) -> Result<Self> {
        let mut out = Self::default();
        let mut it = args.into_iter();
        while let Some(s) = it.next() {
            if s.starts_with("--") {
                let key = s.trim_start_matches("--").to_owned();
                if [
                    "dry-run",
                    "auto-previous-version",
                    "authorize-publication",
                    "install-tools",
                    "replace",
                ]
                .contains(&key.as_str())
                {
                    require(out.flags.insert(key), "duplicate flag")?;
                } else {
                    let value = it
                        .next()
                        .filter(|v| !v.starts_with("--"))
                        .ok_or_else(|| msg("missing option value"))?;
                    if key == "only" {
                        out.only.push(value);
                    } else {
                        require(out.options.insert(key, value).is_none(), "duplicate option")?;
                    }
                }
            } else {
                out.positionals.push(s);
            }
        }
        Ok(out)
    }
    fn get(&self, k: &str) -> Result<&str> {
        self.options
            .get(k)
            .map(String::as_str)
            .ok_or_else(|| msg(format!("missing --{k}")))
    }
    fn value_or<'a>(&'a self, k: &str, d: &'a str) -> &'a str {
        self.options.get(k).map(String::as_str).unwrap_or(d)
    }
    fn allowed(&self, options: &[&str], flags: &[&str], positionals: usize) -> Result<()> {
        require(
            self.positionals.len() == positionals
                && (self.only.is_empty() || options.contains(&"only"))
                && self.options.keys().all(|k| options.contains(&k.as_str()))
                && self.flags.iter().all(|k| flags.contains(&k.as_str())),
            "unknown argument or wrong positional argument count",
        )
    }
}
pub fn run(mut args: Vec<String>) -> Result<()> {
    require(
        !args.is_empty(),
        "command required: deliver, explain-collected, import-project-notes, update-theory-catalog, refresh-verifier-pins, image-receipts, display-prepare, display-apply, verify-registration",
    )?;
    let command = args.remove(0);
    let a = Args::parse(args)?;
    match command.as_str() {
        "deliver" => collection::run(&a),
        "explain-collected" => explain_collected::run(&a),
        "import-project-notes" => notes::run(&a),
        "update-theory-catalog" => pins::theory(&a),
        "refresh-verifier-pins" => pins::refresh(&a),
        "verify-registration" => registration::verify(&a),
        "image-receipts" => display::image_receipts(&a),
        "display-prepare" => {
            a.allowed(&["run-id", "plan"], &[], 0)?;
            write_json(
                Path::new(a.get("plan")?),
                &display::prepare(a.get("run-id")?)?,
            )
        }
        "display-apply" => {
            a.allowed(&["plan"], &["dry-run"], 0)?;
            let plan = read_json(Path::new(a.get("plan")?))?;
            println!("{}", display::apply(&plan, a.flags.contains("dry-run"))?);
            Ok(())
        }
        _ => Err(msg("unknown operation command")),
    }
}

#[derive(Debug)]
pub struct Error(Box<dyn std::error::Error + Send + Sync>);
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
impl std::error::Error for Error {}
macro_rules! from_error {
    ($($ty:ty),+) => { $(impl From<$ty> for Error {
        fn from(error: $ty) -> Self { Self(Box::new(error)) }
    })+ };
}
from_error!(std::io::Error, serde_json::Error, reqwest::Error);
pub type Result<T> = std::result::Result<T, Error>;
fn msg(message: impl Into<String>) -> Error {
    Error(Box::new(std::io::Error::other(message.into())))
}
fn read_json(path: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}
fn write_json(path: &Path, value: &Value) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    fs::write(path, bytes)?;
    Ok(())
}
fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}
