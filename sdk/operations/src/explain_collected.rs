//! Generate one collected-paper reading guide at a time from anonymous public reads.
use super::*;
use mathesis_core::model::{NewCollectedExplanation, PlainLanguageText};
use mathesis_review::{
    explanation::{ExplanationOut, admitted_prompt, collected_input},
    referee_prompts::parse_answer,
};
use reqwest::blocking::Request;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, io::Write};
use tokio::io::AsyncWriteExt;

const MAX_ANSWER: u64 = 2_000_000;

#[derive(Serialize, Deserialize)]
struct Guide {
    work_id: String,
    version: u32,
    #[serde(flatten)]
    input: NewCollectedExplanation,
}

fn work_id(s: &str) -> Result<&str> {
    require(
        !s.is_empty()
            && s.len() <= 160
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
        "invalid collected work id",
    )?;
    Ok(s)
}

fn version(s: &str) -> Result<u32> {
    s.parse::<u32>()
        .ok()
        .filter(|v| *v > 0 && v.to_string() == s)
        .ok_or_else(|| msg("invalid collected version"))
}

struct Options<'a> {
    only: Vec<(&'a str, Option<u32>)>,
    limit: usize,
    dry: bool,
    /// Regenerate or redeliver versions that already have a guide; only an
    /// administrator's delivery replaces existing text.
    replace: bool,
    out: Option<&'a Path>,
    deliver: Option<&'a Path>,
    model: &'a str,
    effort: &'a str,
    bin: &'a str,
    timeout: Duration,
}

impl<'a> Options<'a> {
    fn parse(a: &'a Args) -> Result<Self> {
        a.allowed(
            &[
                "only",
                "limit",
                "out",
                "deliver",
                "model",
                "effort",
                "codex-bin",
                "timeout-secs",
            ],
            &["dry-run", "replace"],
            0,
        )?;
        let out = a.options.get("out").map(Path::new);
        let deliver = a.options.get("deliver").map(Path::new);
        require(
            out.is_none() || deliver.is_none(),
            "--out and --deliver are mutually exclusive",
        )?;
        let only = a
            .only
            .iter()
            .map(|s| match s.split_once(':') {
                Some((id, v)) => Ok((work_id(id)?, Some(version(v)?))),
                None => Ok((work_id(s)?, None)),
            })
            .collect::<Result<_>>()?;
        let limit = a
            .options
            .get("limit")
            .map(|v| v.parse().map_err(|_| msg("invalid --limit")))
            .transpose()?
            .unwrap_or(usize::MAX);
        let seconds = a
            .value_or("timeout-secs", "1200")
            .parse::<u32>()
            .ok()
            .filter(|v| *v != 0)
            .ok_or_else(|| msg("--timeout-secs requires positive seconds"))?;
        let model = a.value_or("model", "gpt-6.1-sol");
        let effort = a.value_or("effort", "high");
        require(
            [model, effort].iter().all(|s| {
                !s.is_empty()
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            }) && format!("codex {model} {effort}").len() <= 120,
            "invalid model or reasoning effort",
        )?;
        Ok(Self {
            only,
            limit,
            dry: a.flags.contains("dry-run"),
            replace: a.flags.contains("replace"),
            out,
            deliver,
            model,
            effort,
            bin: a.value_or("codex-bin", "codex"),
            timeout: Duration::from_secs(seconds.into()),
        })
    }

    fn selected(&self, work: &str, revision: u32) -> bool {
        self.only.is_empty()
            || self
                .only
                .iter()
                .any(|&(id, v)| id == work && v.is_none_or(|v| revision == v))
    }

    fn needs_history(&self, work: &str, latest: u32) -> bool {
        self.only.is_empty()
            || self
                .only
                .iter()
                .any(|&(id, v)| id == work && v.is_none_or(|v| v <= latest))
    }
}

fn prompt(paper: &Value, source: &[u8]) -> Result<String> {
    require(
        sha256(source) == strval(&paper["source"]["sha256"])?,
        "source SHA-256 mismatch",
    )?;
    let authors = array(&paper["authors"])?
        .iter()
        .map(|a| strval(&a["name"]).map(str::to_owned))
        .collect::<Result<_>>()?;
    let text = mathesis_latex::source_text(source, "source.zip").map_err(msg)?;
    let input = collected_input(
        strval(&paper["title"])?.into(),
        strval(&paper["abstract"])?.into(),
        authors,
        text,
    );
    Ok(admitted_prompt(&input, None))
}

fn answer(raw: &str) -> Result<PlainLanguageText> {
    let ExplanationOut { en, zh } =
        parse_answer(raw).map_err(|_| msg("invalid reading guide JSON"))?;
    let text = PlainLanguageText { en, zh };
    text.validate().map_err(|e| msg(e.to_string()))?;
    Ok(text)
}

/// The guide calls the manuscript's own authors "the authors". A full author
/// name in either language is a guide that ignored that rule. Only full names
/// are compared: a bare family name can also be an ordinary word.
fn authors_unnamed(paper: &Value, text: &PlainLanguageText) -> Result<()> {
    for author in array(&paper["authors"])? {
        let name = strval(&author["name"])?;
        require(
            !text.en.contains(name) && !text.zh.contains(name),
            "reading guide names the manuscript's authors",
        )?;
    }
    Ok(())
}

fn bounded_file(path: &Path) -> Result<Vec<u8>> {
    require(
        fs::symlink_metadata(path)?.is_file(),
        "expected a regular guide file",
    )?;
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(MAX_ANSWER + 1)
        .read_to_end(&mut bytes)?;
    require(
        bytes.len() as u64 <= MAX_ANSWER,
        "reading guide exceeds size bound",
    )?;
    Ok(bytes)
}

async fn codex(options: &Options<'_>, prompt: &str) -> Result<PlainLanguageText> {
    let temp = tempfile::tempdir()?;
    let work = temp.path().join("work");
    fs::create_dir(&work)?;
    let output = temp.path().join("answer");
    let bin = Path::new(options.bin);
    let mut command = if bin.components().count() > 1 {
        tokio::process::Command::new(std::path::absolute(bin)?)
    } else {
        tokio::process::Command::new(bin)
    };
    command.env_clear();
    for key in ["PATH", "HOME"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    let mut child = command
        .current_dir(work)
        .args([
            "exec",
            "--model",
            options.model,
            "-c",
            &format!("model_reasoning_effort=\"{}\"", options.effort),
            "--sandbox",
            "read-only",
            "--skip-git-repo-check",
            "-o",
        ])
        .arg(&output)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    // Include a blocked stdin write in the deadline. Reap only our direct child.
    let operation = async {
        let mut stdin = child.stdin.take().expect("piped stdin");
        stdin.write_all(prompt.as_bytes()).await?;
        drop(stdin);
        child.wait().await
    };
    let status = match tokio::time::timeout(options.timeout, operation).await {
        Ok(Ok(status)) => status,
        result => {
            let _ = child.start_kill();
            child.wait().await?;
            return Err(if result.is_err() {
                msg("Codex deadline exceeded")
            } else {
                msg("Codex I/O failed")
            });
        }
    };
    require(status.success(), &format!("Codex failed ({status})"))?;
    answer(
        std::str::from_utf8(&bounded_file(&output)?)
            .map_err(|_| msg("invalid Codex output encoding"))?,
    )
}

struct Batch<'a> {
    options: Options<'a>,
    client: &'a Client,
    base: &'a str,
    token: Option<&'a str>,
    send: &'a dyn Fn(Request) -> Result<Vec<u8>>,
    done: usize,
    failed: usize,
    streak: std::cell::Cell<usize>,
}

/// Consecutive failed requests or model runs. An outage would otherwise spend
/// the whole list; a rejected guide is not an outage and does not count.
const MAX_STREAK: usize = 5;

impl Batch<'_> {
    fn tracked<T>(&self, result: Result<T>) -> Result<T> {
        self.streak.set(if result.is_ok() {
            0
        } else {
            self.streak.get() + 1
        });
        result
    }

    fn send(&self, request: Request) -> Result<Vec<u8>> {
        self.tracked((self.send)(request))
    }

    fn stop(&self) -> bool {
        self.done >= self.options.limit || self.streak.get() >= MAX_STREAK
    }

    fn get(&self, path: &str) -> Result<Vec<u8>> {
        let request = self
            .client
            .get(format!("{}{path}", self.base))
            .header("User-Agent", "mathesis-collection/1")
            .build()?;
        self.send(request)
    }

    fn paper(&self, work: &str, revision: u32) -> Result<Value> {
        let paper: Value = serde_json::from_slice(
            &self.get(&format!("/collected-papers/{work}?version={revision}"))?,
        )?;
        require(
            paper["id"] == work && version(strval(&paper["revision"])?)? == revision,
            "public version mismatch",
        )?;
        Ok(paper)
    }

    fn upload(&self, guide: &Guide) -> Result<()> {
        let request = self
            .client
            .put(format!(
                "{}/collected-papers/{}/versions/{}/plain-language",
                self.base, guide.work_id, guide.version
            ))
            .header("User-Agent", "mathesis-collection/1")
            .bearer_auth(
                self.token
                    .ok_or_else(|| msg("missing operator credential"))?,
            )
            .json(&guide.input)
            .build()?;
        self.send(request)?;
        Ok(())
    }

    fn generate(&self, work: &str, revision: u32, paper: &Value) -> Result<bool> {
        let destination = self
            .options
            .out
            .map(|dir| dir.join(format!("{work}-v{revision}.json")));
        if let Some(path) = &destination
            && path.try_exists()?
        {
            return Ok(false);
        }
        if self.options.dry {
            return Ok(true);
        }
        // Build the exact public file route locally. Never follow a supplied URL.
        let source = self.get(&format!(
            "/collected-papers/{work}/files/source?version={revision}"
        ))?;
        let prompt = prompt(paper, &source)?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let text = self.tracked(runtime.block_on(codex(&self.options, &prompt)))?;
        authors_unnamed(paper, &text)?;
        let guide = Guide {
            work_id: work.into(),
            version: revision,
            input: NewCollectedExplanation {
                text,
                source_sha256: strval(&paper["source"]["sha256"])?.into(),
                generator: format!("codex {} {}", self.options.model, self.options.effort),
            },
        };
        if let Some(path) = destination {
            let dir = path.parent().expect("output path has a directory");
            fs::create_dir_all(dir)?;
            let mut temp = tempfile::NamedTempFile::new_in(dir)?;
            serde_json::to_writer_pretty(&mut temp, &guide)?;
            temp.write_all(b"\n")?;
            temp.persist_noclobber(path).map_err(|e| e.error)?;
            Ok(true)
        } else {
            // CMA or another operator may have finished while Codex was running.
            self.deliver(&guide)
        }
    }

    fn deliver(&self, guide: &Guide) -> Result<bool> {
        let work = work_id(&guide.work_id)?;
        require(guide.version > 0, "invalid guide version")?;
        if !self.options.selected(work, guide.version) {
            return Ok(false);
        }
        let paper = self.paper(work, guide.version)?;
        if !self.options.replace && !paper["plain_language"].is_null() {
            return Ok(false);
        }
        require(
            guide.input.source_sha256 == strval(&paper["source"]["sha256"])?,
            "reviewed source SHA-256 mismatch",
        )?;
        guide.input.validate().map_err(|e| msg(e.to_string()))?;
        authors_unnamed(&paper, &guide.input.text)?;
        if !self.options.dry {
            self.upload(guide)?;
        }
        Ok(true)
    }

    fn report(&mut self, id: &str, result: Result<bool>) {
        match result {
            Ok(true) => {
                self.done += 1;
                let action = if self.options.dry {
                    "would process"
                } else if self.options.out.is_some() {
                    "wrote"
                } else {
                    "delivered"
                };
                println!("{action} {id}");
            }
            Ok(false) => {}
            Err(error) => {
                self.failed += 1;
                eprintln!("{id}: {error}");
            }
        }
    }

    fn reviewed(&mut self, dir: &Path) -> Result<()> {
        let mut paths = fs::read_dir(dir)?
            .map(|entry| entry.map(|e| e.path()))
            .collect::<std::io::Result<Vec<_>>>()?;
        paths.sort();
        for path in paths {
            if self.stop() {
                break;
            }
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let guide = bounded_file(&path)
                .and_then(|raw| serde_json::from_slice::<Guide>(&raw).map_err(Into::into));
            match guide {
                Ok(g) => self.report(&format!("{}:{}", g.work_id, g.version), self.deliver(&g)),
                Err(e) => self.report(&path.display().to_string(), Err(e)),
            }
        }
        Ok(())
    }

    fn history(&mut self, work: &str, mut paper: Value) -> Result<()> {
        if !self.options.needs_history(work, u32::MAX) {
            return Ok(());
        }
        loop {
            let revision = version(strval(&paper["revision"])?)?;
            if self.options.selected(work, revision)
                && (self.options.replace || paper["plain_language"].is_null())
            {
                self.report(
                    &format!("{work}:{revision}"),
                    self.generate(work, revision, &paper),
                );
            }
            if self.stop() || paper["previous_version"].is_null() {
                return Ok(());
            }
            // The list contains current versions only. Predecessors can skip numbers.
            let previous = version(strval(&paper["previous_version"])?)?;
            require(previous < revision, "invalid version history")?;
            if !self.options.needs_history(work, previous) {
                return Ok(());
            }
            paper = self.paper(work, previous)?;
        }
    }

    fn list(&mut self) -> Result<()> {
        let mut before = None;
        let mut seen = BTreeSet::new();
        while !self.stop() {
            let mut request = self
                .client
                .get(format!("{}/collected-papers", self.base))
                .header("User-Agent", "mathesis-collection/1")
                .query(&[("limit", 100)]);
            if let Some(cursor) = before {
                request = request.query(&[("before", cursor)]);
            }
            let mut page: Value = serde_json::from_slice(&self.send(request.build()?)?)?;
            for paper in page["items"]
                .as_array_mut()
                .ok_or_else(|| msg("invalid collection listing"))?
            {
                if self.stop() {
                    return Ok(());
                }
                let work = match strval(&paper["id"]).and_then(work_id) {
                    Ok(id) => id.to_owned(),
                    Err(e) => {
                        self.report("collection entry", Err(e));
                        continue;
                    }
                };
                if let Err(e) = self.history(&work, paper.take()) {
                    self.report(&work, Err(e));
                }
            }
            if page["next_before"].is_null() {
                break;
            }
            let cursor = strval(&page["next_before"])?.to_owned();
            require(
                !cursor.is_empty() && seen.insert(cursor.clone()),
                "invalid or repeated collection cursor",
            )?;
            before = Some(cursor);
        }
        Ok(())
    }

    fn execute(&mut self) -> Result<()> {
        if let Some(dir) = self.options.deliver {
            self.reviewed(dir)?;
        } else {
            self.list()?;
        }
        require(
            self.streak.get() < MAX_STREAK,
            &format!(
                "stopped after {MAX_STREAK} consecutive failed requests or model runs ({} failed)",
                self.failed
            ),
        )?;
        require(
            self.failed == 0,
            &format!("{} reading guide(s) failed", self.failed),
        )
    }
}

pub(super) fn run(args: &Args) -> Result<()> {
    let options = Options::parse(args)?;
    let base =
        collection::api_base(&std::env::var("MATHESIS_URL").map_err(|_| msg("set MATHESIS_URL"))?)?;
    let token = (!options.dry && options.out.is_none())
        .then(collection::operator_token)
        .transpose()?;
    let client = http()?;
    Batch {
        options,
        client: &client,
        base: &base,
        token: token.as_deref(),
        send: &|request| {
            bytes(
                client
                    .execute(request)
                    .map_err(|_| msg("Mathesis request failed"))?,
            )
        },
        done: 0,
        failed: 0,
        streak: std::cell::Cell::new(0),
    }
    .execute()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    fn args(values: &[&str]) -> Args {
        Args::parse(values.iter().map(|v| v.to_string()).collect()).unwrap()
    }

    fn fixture() -> (Value, Vec<u8>) {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("main.tex"),
            "\\documentclass{article}\n\\begin{document}\n\\input{part}\n\\end{document}",
        )
        .unwrap();
        fs::write(
            dir.path().join("part.tex"),
            "A precise proof. % removed comment\n",
        )
        .unwrap();
        let source = collection::deterministic_zip(dir.path()).unwrap();
        (
            json!({
                "id":"a-note","revision":"7","title":"A note","abstract":"A bound on gaps.",
                "kind":"methodology", "authors":[{"name":"Jane Smith"},{"name":"B. Author"}],
                "source":{"sha256":sha256(&source),"bytes":source.len()},
                "review":{"record":"excluded"}
            }),
            source,
        )
    }

    fn batch<'a>(
        args: &'a Args,
        client: &'a Client,
        send: &'a dyn Fn(Request) -> Result<Vec<u8>>,
    ) -> Batch<'a> {
        Batch {
            options: Options::parse(args).unwrap(),
            client,
            base: "https://example.invalid/api/v1",
            send,
            token: None,
            done: 0,
            failed: 0,
            streak: std::cell::Cell::new(0),
        }
    }

    #[test]
    fn exact_worker_prompt_inlines_the_verified_source_without_review_material() {
        let (paper, source) = fixture();
        let text = mathesis_latex::source_text(&source, "a-note-v7.zip").unwrap();
        assert!(text.contains("A precise proof.") && !text.contains("removed comment"));
        let input = mathesis_review::advisor::AdvisorInput {
            kind: "note".into(),
            title: "A note".into(),
            abstract_text: "A bound on gaps.".into(),
            authors: vec!["Jane Smith".into(), "B. Author".into()],
            text: Some(text),
            letter_contract: 0,
            manuscript_origin: None,
            computations: None,
            knowledge: None,
            review_method: None,
            confirmed_claims: None,
            followup: None,
            statements: vec![],
            referee: Default::default(),
            audit: None,
            decision: None,
            source_dir: None,
            main_file: None,
        };
        let actual = prompt(&paper, &source).unwrap();
        assert_eq!(actual, admitted_prompt(&input, None));
        let source = serde_json::to_string(&input.text).unwrap();
        let body = format!(
            r#"{{"kind":"note","title":"A note","abstract":"A bound on gaps.","authors":["Jane Smith","B. Author"],"statements":[],"source":{source}}}"#
        );
        assert!(actual.ends_with(&body));
        assert!(!actual.contains("excluded"));
        assert!(prompt(&paper, b"changed source").is_err());
    }

    #[test]
    fn model_answers_use_the_cma_parser_and_domain_validation() {
        let good = r#"{"en":"A guide.","zh":"导读。"}"#;
        assert_eq!(
            answer(good).unwrap(),
            answer(&format!("Summary\n\x60\x60\x60json\n{good}\n\x60\x60\x60")).unwrap()
        );
        for bad in [
            "no JSON",
            r#"{"en":"English"}"#,
            r#"{"en":"English","zh":"English"}"#,
            r#"{"en":"English","zh":"中文","extra":1}"#,
        ] {
            assert!(answer(bad).is_err());
        }
    }

    #[test]
    fn a_guide_that_names_the_manuscript_authors_is_rejected() {
        let paper = json!({"authors":[{"name":"Haobo Ma"},{"name":"B. Author"}]});
        let text = |en: &str, zh: &str| PlainLanguageText {
            en: en.into(),
            zh: zh.into(),
        };
        let unnamed = |en, zh| authors_unnamed(&paper, &text(en, zh)).is_ok();
        assert!(unnamed("The authors prove it.", "作者证明了它。"));
        // Words that merely contain a name part, and other people, are fine.
        assert!(unnamed(
            "Many Authors use Markov chains, after Ma and Euler.",
            "许多作者使用 Markov 链。"
        ));
        assert!(!unnamed("Haobo Ma proves it.", "作者证明了它。"));
        assert!(!unnamed("The authors prove it.", "B. Author证明了它。"));
    }

    #[test]
    fn replace_regenerates_a_version_that_already_has_a_guide() {
        let client = http().unwrap();
        let send = |r: Request| {
            let page = match r.url().query().unwrap() {
                "limit=100" => json!({"items":[
                    {"id":"a-note","revision":"1","plain_language":{"en":"A","zh":"甲"}}
                ]}),
                other => panic!("unexpected query {other}"),
            };
            Ok(serde_json::to_vec(&page)?)
        };
        let keep = args(&["--dry-run"]);
        let mut b = batch(&keep, &client, &send);
        b.execute().unwrap();
        assert_eq!(b.done, 0);
        let replace = args(&["--dry-run", "--replace"]);
        let mut b = batch(&replace, &client, &send);
        b.execute().unwrap();
        assert_eq!(b.done, 1);
    }

    #[test]
    fn an_outage_stops_the_run_after_five_consecutive_failed_requests() {
        let a = args(&["--out", "/nonexistent-reading-guides"]);
        let client = http().unwrap();
        let calls = Cell::new(0);
        // The second source download succeeds once, then the service stays down.
        let send = |r: Request| {
            calls.set(calls.get() + 1);
            if r.url().query() == Some("limit=100") {
                let items: Vec<_> = (0..12)
                    .map(|i| json!({"id":format!("note-{i}"),"revision":"1"}))
                    .collect();
                return Ok(serde_json::to_vec(
                    &json!({"items":items,"next_before":"more"}),
                )?);
            }
            if calls.get() == 3 {
                return Ok(b"not the reviewed source".to_vec());
            }
            Err(msg("Mathesis request failed"))
        };
        let mut b = batch(&a, &client, &send);
        let error = b.execute().unwrap_err().to_string();
        assert!(error.contains("5 consecutive failed"), "{error}");
        assert!(error.contains("(7 failed)"), "{error}");
        // The successful download reset the count; its paper still failed its
        // digest check, which is not an outage. The next page is never requested.
        assert_eq!((b.done, b.failed, calls.get()), (0, 7, 8));
    }

    #[test]
    fn dry_run_pages_over_current_and_historical_versions_skipping_existing_guides() {
        let a = args(&[
            "--dry-run",
            "--only",
            "a-note:2",
            "--only",
            "b-note",
            "--limit",
            "2",
        ]);
        let client = http().unwrap();
        let calls = RefCell::new(vec![]);
        let send = |r: Request| {
            assert_eq!(r.method(), "GET");
            assert!(!r.headers().contains_key("authorization"));
            calls.borrow_mut().push(r.url().as_str().to_string());
            let page = match r.url().query().unwrap() {
                "limit=100" => json!({"items":[
                    {"id":"skip","revision":"1"},
                    {"id":"a-note","revision":"8","previous_version":"2","plain_language":{"en":"A","zh":"甲"}}
                ],"next_before":"cursor&1"}),
                "version=2" => json!({"id":"a-note","revision":"2","previous_version":"1"}),
                "limit=100&before=cursor%261" => json!({"items":[
                    {"id":"b-note","revision":"4","plain_language":{"en":"B","zh":"乙"},"previous_version":"1"}
                ],"next_before":"never requested"}),
                "version=1" => json!({"id":"b-note","revision":"1"}),
                other => panic!("unexpected query {other}"),
            };
            Ok(serde_json::to_vec(&page)?)
        };
        let mut b = batch(&a, &client, &send);
        b.execute().unwrap();
        assert_eq!(b.done, 2);
        let calls = calls.into_inner();
        assert_eq!(calls.len(), 4);
        assert!(calls[1].ends_with("/a-note?version=2"));
        assert!(calls[3].ends_with("/b-note?version=1"));
    }

    #[test]
    fn reviewed_files_skip_public_guides_reject_invalid_inputs_and_continue_to_exact_put() {
        let dir = tempfile::tempdir().unwrap();
        let a = args(&["--deliver", dir.path().to_str().unwrap(), "--limit", "1"]);
        let (paper, _) = fixture();
        let input = json!({"source_sha256":paper["source"]["sha256"], "generator":"codex gpt-6.1-sol high",
            "text":{"en":"A guide.","zh":"中文导读。"}});
        for (i, revision) in [2, 3, 5, 7, 8].into_iter().enumerate() {
            let mut file = input.clone();
            file["work_id"] = "a-note".into();
            file["version"] = revision.into();
            if revision == 2 {
                file["text"]["zh"] = "Invalid".into();
            }
            if revision == 3 {
                file["source_sha256"] = sha256(b"stale").into();
            }
            write_json(&dir.path().join(format!("{i}.json")), &file).unwrap();
        }
        let client = http().unwrap();
        let puts = Cell::new(0);
        let send = |r: Request| {
            if r.method() == "GET" {
                assert!(!r.headers().contains_key("authorization"));
                let mut paper = paper.clone();
                let v = r.url().query().unwrap().strip_prefix("version=").unwrap();
                assert_ne!(v, "8");
                paper["revision"] = v.into();
                if v == "5" {
                    paper["plain_language"] = input["text"].clone();
                }
                return Ok(serde_json::to_vec(&paper)?);
            }
            assert_eq!(r.method(), "PUT");
            assert_eq!(
                r.url().as_str(),
                "https://example.invalid/api/v1/collected-papers/a-note/versions/7/plain-language"
            );
            assert!(r.headers().contains_key("authorization"));
            assert_eq!(r.headers()["content-type"], "application/json");
            let body: Value =
                serde_json::from_slice(r.body().unwrap().as_bytes().unwrap()).unwrap();
            assert_eq!(body, input);
            puts.set(puts.get() + 1);
            Ok(vec![])
        };
        let mut b = batch(&a, &client, &send);
        b.token = Some("");
        assert!(b.execute().is_err());
        assert_eq!((b.failed, b.done, puts.get()), (2, 1, 1));
    }

    #[cfg(unix)]
    fn stand_in(dir: &Path, script: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("stand-in");
        fs::write(&path, format!("#!/bin/sh\nset -eu\n{script}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    }

    #[cfg(unix)]
    #[test]
    fn local_generation_is_isolated_and_writes_reviewable_json_without_a_put() {
        let dir = tempfile::tempdir().unwrap();
        let bin = stand_in(
            dir.path(),
            r#"
test "$1" = exec
test "$2" = --model
test "$3" = gpt-6.1-sol
test "$4" = -c
test "$5" = 'model_reasoning_effort="high"'
test "$6" = --sandbox
test "$7" = read-only
test "$8" = --skip-git-repo-check
test "$9" = -o
test "${11}" = -
test -z "${MATHESIS_TOKEN+x}"
test -z "$(ls -A)"
grep -Fq 'A precise proof.'
printf '%s' '{"en":"A guide.","zh":"导读。"}' > "${10}"
"#,
        );
        let out = dir.path().join("review");
        let a = args(&[
            "--out",
            out.to_str().unwrap(),
            "--codex-bin",
            bin.to_str().unwrap(),
        ]);
        let client = http().unwrap();
        let (paper, source) = fixture();
        let calls = Cell::new(0);
        let send = |r: Request| {
            assert_eq!(r.method(), "GET");
            assert!(!r.headers().contains_key("authorization"));
            if r.url().path().ends_with("/collected-papers") {
                return Ok(serde_json::to_vec(&json!({"items":[paper]}))?);
            }
            assert_eq!(
                r.url().as_str(),
                "https://example.invalid/api/v1/collected-papers/a-note/files/source?version=7"
            );
            calls.set(calls.get() + 1);
            Ok(source.clone())
        };
        let mut b = batch(&a, &client, &send);
        b.execute().unwrap();
        let path = out.join("a-note-v7.json");
        let guide: Guide = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!((guide.work_id.as_str(), guide.version), ("a-note", 7));
        assert_eq!(guide.input.source_sha256, sha256(&source));
        assert_eq!(guide.input.generator, "codex gpt-6.1-sol high");
        assert_eq!(guide.input.text.zh, "导读。");
        batch(&a, &client, &send).execute().unwrap();
        assert_eq!(calls.get(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn direct_delivery_recovers_from_a_failed_paper_and_skips_a_concurrent_guide() {
        let dir = tempfile::tempdir().unwrap();
        let bin = stand_in(
            dir.path(),
            r#"
cat >/dev/null
printf '%s' '{"en":"A guide.","zh":"导读。"}' > "${10}"
"#,
        );
        let a = args(&[
            "--codex-bin",
            bin.to_str().unwrap(),
            "--limit",
            "1",
            "--model",
            "local",
            "--effort",
            "medium",
        ]);
        let client = http().unwrap();
        let (paper, source) = fixture();
        let mut newer = paper.clone();
        newer["revision"] = "8".into();
        newer["previous_version"] = "7".into();
        let requests = RefCell::new(Vec::new());
        let send = |r: Request| {
            let path = r
                .url()
                .as_str()
                .strip_prefix("https://example.invalid/api/v1/collected-papers")
                .unwrap();
            requests.borrow_mut().push(path.to_owned());
            match path {
                "?limit=100" => Ok(serde_json::to_vec(&json!({"items":[
                    {"id":"failed","revision":"1"}, newer, {"id":"later","revision":"3"}
                ]}))?),
                "/failed/files/source?version=1" => Err(msg("source unavailable")),
                "/a-note/files/source?version=8" | "/a-note/files/source?version=7" => {
                    Ok(source.clone())
                }
                "/a-note?version=8" => Ok(serde_json::to_vec(
                    &json!({"id":"a-note","revision":"8","plain_language":{"en":"Another guide.","zh":"另一篇导读。"}}),
                )?),
                "/a-note?version=7" => Ok(serde_json::to_vec(&paper)?),
                "/a-note/versions/7/plain-language" => {
                    assert_eq!(r.method(), "PUT");
                    let body: Value =
                        serde_json::from_slice(r.body().unwrap().as_bytes().unwrap())?;
                    assert_eq!(body["generator"], "codex local medium");
                    assert_eq!(body["source_sha256"], sha256(&source));
                    Ok(vec![])
                }
                unexpected => panic!("unexpected request {unexpected}"),
            }
        };
        let mut b = batch(&a, &client, &send);
        b.token = Some("");
        assert!(b.execute().is_err());
        assert_eq!((b.failed, b.done), (1, 1));
        assert_eq!(
            requests.into_inner(),
            [
                "?limit=100",
                "/failed/files/source?version=1",
                "/a-note/files/source?version=8",
                "/a-note?version=8",
                "/a-note?version=7",
                "/a-note/files/source?version=7",
                "/a-note?version=7",
                "/a-note/versions/7/plain-language",
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn deadline_covers_a_child_that_never_reads_the_prompt() {
        let dir = tempfile::tempdir().unwrap();
        let bin = stand_in(dir.path(), "exec sleep 30");
        let a = args(&["--codex-bin", bin.to_str().unwrap()]);
        let mut options = Options::parse(&a).unwrap();
        assert_eq!(options.timeout, Duration::from_secs(1200));
        options.timeout = Duration::from_millis(100);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let error = runtime
            .block_on(codex(&options, &"x".repeat(2_000_000)))
            .unwrap_err();
        assert!(error.to_string().contains("deadline exceeded"));
    }
}
