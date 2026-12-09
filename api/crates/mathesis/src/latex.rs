//! LaTeX sources through Layer 3: reading the structure for Layer 2, the
//! inlined text for review models, and compiling the PDF.

use std::{path::PathBuf, time::Duration};

use mathesis_core::{
    model::ClaimKind,
    ports::{PaperReader, ReadPaper, ReadStatement},
};
use mathesis_latex::{
    LatexError, StatementKind,
    archive::{Limits, unpack},
    compile::Compiler,
    parse, pdf,
};

fn kind(kind: StatementKind) -> ClaimKind {
    match kind {
        StatementKind::Contribution => ClaimKind::Contribution,
        StatementKind::Theorem => ClaimKind::Theorem,
        StatementKind::Proposition => ClaimKind::Proposition,
        StatementKind::Lemma => ClaimKind::Lemma,
        StatementKind::Corollary => ClaimKind::Corollary,
        StatementKind::Claim => ClaimKind::Claim,
        StatementKind::Conjecture => ClaimKind::Conjecture,
        StatementKind::Question => ClaimKind::Question,
    }
}

fn reason(error: LatexError) -> String {
    match error {
        LatexError::Archive(e) => format!("the upload could not be unpacked: {e}"),
        LatexError::NoMainFile(e) => format!("no main .tex file: {e}"),
        LatexError::Compile(e) => e,
    }
}

pub struct LatexReader;

#[async_trait::async_trait]
impl PaperReader for LatexReader {
    fn source_zip(
        &self,
        members: &std::collections::BTreeMap<String, Vec<u8>>,
    ) -> Result<Vec<u8>, String> {
        mathesis_latex::source_members::create_zip(members).map_err(|e| e.to_string())
    }

    fn complete_text_members(
        &self,
        bytes: &[u8],
    ) -> Result<std::collections::BTreeMap<String, Vec<u8>>, String> {
        mathesis_latex::source_members::read(bytes)
            .map(|package| package.members)
            .map_err(|error| error.to_string())
    }
    async fn public_pdf_text(
        &self,
        bytes: Vec<u8>,
    ) -> Result<mathesis_core::model::PdfTextExtraction, String> {
        let output = tokio::time::timeout(
            Duration::from_secs(2),
            tokio::process::Command::new("pdftotext")
                .env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default())
                .arg("-v")
                .kill_on_drop(true)
                .output(),
        )
        .await
        .map_err(|_| "PDF extractor identity timed out".to_owned())?
        .map_err(|_| "PDF extractor identity is unavailable".to_owned())?;
        let version = String::from_utf8_lossy(&output.stderr)
            .lines()
            .next()
            .filter(|line| line.starts_with("pdftotext version ") && line.len() <= 200)
            .ok_or("PDF extractor version is unavailable")?
            .to_owned();
        tokio::task::spawn_blocking(move || {
            let text = pdf::text(&bytes)?;
            Ok(mathesis_core::model::PdfTextExtraction {
                text,
                extractor: mathesis_core::model::PdfExtractor {
                    implementation: "pdftotext".into(),
                    version,
                    arguments: ["-q", "-layout", "-enc", "UTF-8", "-l", "501"]
                        .into_iter()
                        .map(str::to_owned)
                        .collect(),
                },
            })
        })
        .await
        .map_err(|_| "public PDF reading task failed".to_owned())?
    }
    fn files(
        &self,
        bytes: &[u8],
        filename: &str,
    ) -> Result<std::collections::BTreeMap<String, Vec<u8>>, String> {
        unpack(bytes, filename, Limits::default()).map_err(reason)
    }
    fn read(&self, bytes: &[u8], filename: &str) -> Result<ReadPaper, String> {
        let files = unpack(bytes, filename, Limits::default()).map_err(reason)?;
        let mut paper = if let Some((path, bytes)) = pdf::manuscript(&files)? {
            pdf::read(bytes, path)?
        } else {
            parse::parse(&files).map_err(reason)?
        };
        let has_headline = paper.statements.iter().any(|statement| {
            matches!(
                statement.kind,
                StatementKind::Theorem | StatementKind::Proposition
            )
        });
        let has_closed_statement = paper
            .statements
            .iter()
            .any(|statement| !statement.kind.is_open());
        if paper.statements.is_empty() || (!has_headline && has_closed_statement) {
            let text = if paper.main_file.to_ascii_lowercase().ends_with(".pdf") {
                pdf::text(
                    files
                        .get(&paper.main_file)
                        .ok_or("missing manuscript PDF")?,
                )?
            } else {
                let mut warnings = vec![];
                let expanded =
                    parse::strip_comments(&parse::expand(&files, &paper.main_file, &mut warnings));
                expanded
                    .split_once("\\begin{document}")
                    .map_or(expanded.as_str(), |(_, body)| body)
                    .split("\\end{document}")
                    .next()
                    .unwrap_or_default()
                    .to_owned()
            };
            let mut contribution = prose_contribution(paper.abstract_text.as_deref(), &text)?;
            contribution.index = paper.statements.len() + 1;
            paper.statements.push(contribution);
        }
        let bibliography = if paper.main_file.to_ascii_lowercase().ends_with(".pdf") {
            mathesis_latex::bibliography::Bibliography::pdf()
        } else {
            let mut warnings = vec![];
            let source = parse::expand(&files, &paper.main_file, &mut warnings);
            let mut bibliography =
                mathesis_latex::bibliography::extract(&files, &paper.main_file, &source);
            if !warnings.is_empty() {
                bibliography.limitations.push(
                    "Some source inputs could not be resolved; citations may be missing.".into(),
                );
            }
            bibliography
        };
        // Identical observation schema; domain identity/authority stays in Layer 2.
        let bibliography =
            serde_json::from_value(serde_json::to_value(bibliography).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        Ok(ReadPaper {
            bibliography: Some(bibliography),
            evidence: mathesis_core::model::evidence_inventory(&files)
                .map_err(|e| e.to_string())?,
            main_file: paper.main_file,
            title: paper.title,
            authors: paper.authors,
            abstract_text: paper.abstract_text,
            statements: paper
                .statements
                .into_iter()
                .map(|s| ReadStatement {
                    references: s.references,
                    kind: kind(s.kind),
                    display_name: s.display_name,
                    title: s.title,
                    latex_label: s.label,
                    body: s.body,
                    has_proof: s.has_proof,
                    section: s.section,
                })
                .collect(),
            macros: paper.macros,
            warnings: paper.warnings,
        })
    }
}

/// Keep an exact source excerpt as the scope of a whole-manuscript reading.
/// Review models receive the full source separately and must identify and check
/// its actual claims. The excerpt is never a synthetic theorem or a proof.
fn prose_contribution(
    abstract_text: Option<&str>,
    text: &str,
) -> Result<mathesis_latex::Statement, String> {
    if text.chars().filter(|c| c.is_alphanumeric()).count() < 20 {
        return Err("The manuscript has too little readable text. Upload the complete source or a searchable PDF.".into());
    }
    let (excerpt, location) = abstract_text
        .filter(|s| !s.trim().is_empty())
        .map_or((text, "Manuscript"), |s| (s, "Abstract"));
    Ok(mathesis_latex::Statement {
        index: 1,
        kind: StatementKind::Contribution,
        environment: "manuscript".into(),
        display_name: "Manuscript contribution".into(),
        title: None,
        label: None,
        body: excerpt.chars().take(40_000).collect(),
        has_proof: false,
        section: Some(location.into()),
        references: vec![],
    })
}

/// The source with inputs inlined and comments removed, for review models.
pub fn source_text(bytes: &[u8], filename: &str) -> Result<String, String> {
    let files = unpack(bytes, filename, Limits::default()).map_err(reason)?;
    if let Some((_, bytes)) = pdf::manuscript(&files)? {
        return pdf::text(bytes);
    }
    let main = parse::main_file(&files).map_err(reason)?;
    let mut warnings = Vec::new();
    Ok(parse::strip_comments(&parse::expand(
        &files,
        &main,
        &mut warnings,
    )))
}

pub struct Compile {
    /// The TeX Live bin directory.
    pub tex_bin: PathBuf,
    /// Writable cache for TeX's fonts and formats.
    pub cache_dir: PathBuf,
    /// Extra texmf tree with packages beyond the distribution.
    pub texmf_home: Option<PathBuf>,
    pub timeout: Duration,
}

impl Compile {
    /// Compile an uploaded source in a fresh temporary directory. Runs on a
    /// blocking thread. `Err` carries the message for the author.
    pub async fn pdf(&self, bytes: Vec<u8>, filename: String) -> Result<Vec<u8>, String> {
        let compiler = Compiler {
            bin_dir: self.tex_bin.clone(),
            cache_dir: self.cache_dir.clone(),
            texmf_home: self.texmf_home.clone(),
            timeout: self.timeout,
        };
        tokio::task::spawn_blocking(move || {
            let files = unpack(&bytes, &filename, Limits::default()).map_err(reason)?;
            if let Some((_, bytes)) = pdf::manuscript(&files)? {
                // The uploaded PDF is the reading copy; never re-render or substitute it.
                pdf::text(bytes)?;
                return Ok(bytes.to_vec());
            }
            let main = parse::main_file(&files).map_err(reason)?;
            let work = tempfile::tempdir().map_err(|e| e.to_string())?;
            compiler
                .compile(&files, &main, work.path())
                .map(|c| c.pdf)
                .map_err(reason)
        })
        .await
        .map_err(|e| format!("the compiler task failed: {e}"))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn frozen_public_pdf_reading_records_the_actual_extractor_and_exact_text() {
        if std::process::Command::new("pdftotext")
            .arg("-v")
            .output()
            .is_err()
        {
            eprintln!("PDF reading test requires Poppler pdftotext");
            return;
        }
        let bytes = include_bytes!("../../layer3-latex/tests/fixtures/manuscript.pdf");
        let reading = LatexReader.public_pdf_text(bytes.to_vec()).await.unwrap();
        assert_eq!(reading.text, pdf::text(bytes).unwrap());
        assert!(reading.extractor.version.starts_with("pdftotext version "));
        assert_eq!(
            reading.extractor.arguments,
            ["-q", "-layout", "-enc", "UTF-8", "-l", "501"]
        );
        assert!(
            LatexReader
                .public_pdf_text(
                    include_bytes!("../../layer3-latex/tests/fixtures/no-text.pdf").to_vec()
                )
                .await
                .is_err()
        );
    }

    #[test]
    fn reads_prose_theory_as_source_scope_without_inventing_a_theorem() {
        for abstract_part in [
            r"\begin{abstract}A verification protocol preserves a version-bound invariant.\end{abstract}",
            "",
        ] {
            let source = format!(
                r"\documentclass{{article}}\title{{Verification-centered research}}\author{{A. Author}}\begin{{document}}\maketitle {abstract_part}\section{{Model}}Let $E$ be the energy of the system. Under the stated symmetry assumptions we derive $dE/dt=0$. The model does not assert empirical validity.\end{{document}}"
            );
            let read = LatexReader.read(source.as_bytes(), "theory.tex").unwrap();
            assert_eq!(read.statements.len(), 1);
            let scope = &read.statements[0];
            assert_eq!(scope.kind, ClaimKind::Contribution);
            assert!(!scope.has_proof);
            assert!(scope.latex_label.is_none());
            assert!(source.contains(&scope.body));
            assert!(
                source_text(source.as_bytes(), "theory.tex")
                    .unwrap()
                    .contains("dE/dt=0")
            );
        }
    }

    #[test]
    fn supporting_lemmas_do_not_replace_the_manuscripts_prose_contribution() {
        let source = br"\documentclass{article}\begin{document}\begin{abstract}We introduce a dynamical model and establish its conserved quantity.\end{abstract}\section{Model}We specify the dynamics and derive its conservation law.\begin{lemma}A supporting identity.\end{lemma}\begin{proof}The two terms cancel.\end{proof}\end{document}";
        let read = LatexReader.read(source, "model.tex").unwrap();
        assert_eq!(read.statements.len(), 2);
        assert_eq!(read.statements[0].kind, ClaimKind::Lemma);
        assert_eq!(read.statements[1].kind, ClaimKind::Contribution);
        assert!(!read.statements[1].has_proof);
    }

    #[tokio::test]
    async fn prose_methodology_upload_enters_ordinary_review_after_metadata_confirmation() {
        use mathesis_core::{
            app::{App, Upload},
            memory::MemoryStores,
            model::*,
            policy::Policy,
            ports::SystemClock,
        };
        use std::{collections::BTreeSet, sync::Arc};
        let stores = Arc::new(MemoryStores::default());
        let app = App::new(
            stores.ports(Arc::new(SystemClock), Arc::new(LatexReader)),
            Policy::default(),
            BTreeSet::new(),
        );
        let author = app
            .ensure_service_account(&"author".into(), "A. Author", Role::Endorser)
            .await
            .unwrap();
        let source = br"\documentclass{article}\title{A verification protocol}\author{A. Author}\begin{document}\begin{abstract}We define a protocol for checking version-bound research claims.\end{abstract}\section{Protocol}All admitted evidence is checked against the same immutable manuscript version.\end{document}";
        let draft = app
            .prepare_submission(
                &author,
                PrepareSubmission {
                    kind: SubmissionKind::Paper,
                    purpose: SubmissionPurpose::Publication,
                    processing_consent: Some(AI_PROCESSING_REQUEST_VERSION.into()),
                },
                Upload {
                    filename: "methodology.tex".into(),
                    bytes: source.to_vec(),
                },
            )
            .await
            .unwrap();
        assert_eq!(draft.extracted[0].kind, ClaimKind::Contribution);
        assert_eq!(draft.extracted[0].role, ClaimRole::Main);
        assert!(!draft.extracted[0].has_proof);
        let worker = app
            .ensure_service_account(&"worker".into(), "Worker", Role::Reviewer)
            .await
            .unwrap();
        app.record_compilation(&worker, &draft.id, 1, Ok(b"%PDF compiled source".to_vec()))
            .await
            .unwrap();
        let metadata: NewPaper = serde_json::from_value(serde_json::json!({
            "kind":"methodology", "title":draft.title, "authors":[{"name":"A. Author"}],
            "abstract_text":draft.abstract_text, "processing_consent":AI_PROCESSING_REQUEST_VERSION,
            "ai_disclosure":{"level":"none","statement":"No AI used."}
        }))
        .unwrap();
        let request = SubmitPrepared {
            version: 1,
            source_sha256: draft.current_version().unwrap().archive.sha256.clone(),
            claims_revision: draft.claims_revision,
            metadata,
            claims: vec![ClaimConfirmation {
                id: "C1".into(),
                kind: ClaimKind::Contribution,
                role: ClaimRole::Main,
                excluded: false,
                depends_on: vec![],
                depends_on_conjectures: vec![],
                settles: None,
            }],
        };
        let submitted = app
            .submit_prepared(&author, &draft.id, request.clone())
            .await
            .unwrap();
        assert_eq!(submitted.kind, SubmissionKind::Methodology);
        assert_eq!(submitted.status, SubmissionStatus::InReview);
        assert!(matches!(
            &submitted.decision,
            Some(mathesis_core::policy::Decision::Pending { .. })
        ));
        assert!(
            submitted
                .claims
                .iter()
                .all(|c| c.kind == ClaimKind::Contribution && !c.has_proof)
        );
        assert_eq!(
            app.submit_prepared(&author, &draft.id, request)
                .await
                .unwrap(),
            submitted
        );
    }

    #[tokio::test]
    async fn pdf_intake_preserves_original_bytes_metadata_and_review_text() {
        if std::process::Command::new("pdftotext")
            .arg("-v")
            .output()
            .is_err()
        {
            eprintln!("PDF integration test needs Poppler pdftotext");
            return;
        }
        use mathesis_core::{
            app::{App, Upload},
            memory::MemoryStores,
            model::*,
            policy::Policy,
            ports::SystemClock,
        };
        use std::{collections::BTreeSet, sync::Arc};
        let bytes = include_bytes!("../../layer3-latex/tests/fixtures/manuscript.pdf").to_vec();
        let read = LatexReader.read(&bytes, "paper.pdf").unwrap();
        assert_eq!(read.main_file, "paper.pdf");
        assert_eq!(read.statements.len(), 2);
        assert!(
            source_text(&bytes, "paper.pdf")
                .unwrap()
                .contains("Proof. This follows")
        );
        let cache = tempfile::tempdir().unwrap();
        let compiler = Compile {
            tex_bin: "/nonexistent".into(),
            cache_dir: cache.path().into(),
            texmf_home: None,
            timeout: std::time::Duration::from_secs(1),
        };
        assert_eq!(
            compiler
                .pdf(bytes.clone(), "paper.pdf".into())
                .await
                .unwrap(),
            bytes
        );
        let stores = Arc::new(MemoryStores::default());
        let app = App::new(
            stores.ports(Arc::new(SystemClock), Arc::new(LatexReader)),
            Policy::default(),
            BTreeSet::new(),
        );
        let author = app
            .ensure_service_account(&"pdf-author".into(), "A. Author", Role::Endorser)
            .await
            .unwrap();
        let metadata: NewPaper = serde_json::from_value(serde_json::json!({
            "title":"Explicit PDF title", "abstract_text":"Abstract supplied by the author.",
            "purpose":"review_only", "processing_consent":"ai-review-2026-10-11",
            "ai_disclosure":{"level":"none","statement":"No AI used."}, "authors":[{"name":"A. Author","affiliation":"Example University"}]
        })).unwrap();
        let paper = app
            .submit_paper(
                &author,
                metadata,
                Upload {
                    filename: "paper.pdf".into(),
                    bytes: bytes.clone(),
                },
            )
            .await
            .unwrap();
        assert_eq!(paper.title, "Explicit PDF title");
        assert_eq!(paper.abstract_text, "Abstract supplied by the author.");
        assert_eq!(
            paper.authors[0].affiliation.as_deref(),
            Some("Example University")
        );
        assert_eq!(paper.purpose, SubmissionPurpose::ReviewOnly);
        assert_eq!(paper.analysis_visibility, Visibility::Private);
        assert_eq!(paper.status, SubmissionStatus::Draft);
        let saved = app
            .paper_file(Some(&author), &paper.id, None, false)
            .await
            .unwrap();
        assert_eq!(saved.bytes, bytes);
    }

    #[test]
    fn web_citation_fixtures_match_actual_parser_and_domain_projection() {
        let fixtures: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../web/src/test/research-citations.json"
        ))
        .unwrap();
        for fixture in fixtures.as_array().unwrap() {
            let source = fixture["source"].as_str().unwrap();
            let files =
                fixture["bbl"]
                    .as_str()
                    .map_or_else(std::collections::BTreeMap::new, |bbl| {
                        std::collections::BTreeMap::from([(
                            "main.bbl".into(),
                            bbl.as_bytes().to_vec(),
                        )])
                    });
            let observed = mathesis_latex::bibliography::extract(&files, "main.tex", source);
            let bibliography: mathesis_core::model::Bibliography =
                serde_json::from_value(serde_json::to_value(observed).unwrap()).unwrap();
            let reference = bibliography.references.into_iter().next().unwrap();
            assert!(reference.authors.is_empty()); // never guess person/title boundaries
            let actual = mathesis_core::app::PublicReference {
                work: mathesis_core::model::reference_identity(
                    &"WP-2026-0001".into(),
                    1,
                    &reference,
                ),
                display_text: reference.display_text(),
                reference,
            };
            assert_eq!(
                serde_json::to_value(actual).unwrap(),
                fixture["expected"],
                "{}",
                fixture["kind"]
            );
        }
    }

    #[test]
    fn reads_a_single_file_paper() {
        let source = br"\documentclass{article}
\newtheorem{theorem}{Theorem}
\title{Gaps}\author{A. Author}
\begin{document}\maketitle
\begin{theorem}\label{thm:main} Every gap is finite. \end{theorem}
\begin{proof} Trivial. \end{proof}
\end{document}";
        let read = LatexReader.read(source, "paper.tex").unwrap();
        assert_eq!(read.title.as_deref(), Some("Gaps"));
        assert_eq!(read.statements.len(), 1);
        assert_eq!(read.statements[0].kind, ClaimKind::Theorem);
        assert!(read.statements[0].has_proof);
        assert!(LatexReader.read(b"not latex", "paper.tex").is_err());
    }
    #[tokio::test]
    async fn typed_conjecture_generates_stored_tex_and_a_confirmable_main_claim() {
        use mathesis_core::{
            app::{App, Upload},
            memory::MemoryStores,
            model::*,
            policy::Policy,
            ports::SystemClock,
        };
        use std::{collections::BTreeSet, sync::Arc};
        let stores = Arc::new(MemoryStores::default());
        let app = App::new(
            stores.ports(Arc::new(SystemClock), Arc::new(LatexReader)),
            Policy::default(),
            BTreeSet::new(),
        );
        let author = app
            .ensure_service_account(&"author".into(), "A. Author", Role::Endorser)
            .await
            .unwrap();
        let new: NewPaper = serde_json::from_value(serde_json::json!({
            "kind":"conjecture", "processing_consent":"ai-review-2026-10-11", "ai_disclosure":{"level":"none","statement":"No AI used."}, "authors":[{"name":"A. Author"}],
            "typed_conjecture":{"title":"A conjecture: 100% & x_y","statement":"For every $n > 1$, $f(n) > 0$.", "background":"Let $f$ be the given function.", "origin":"my own"}
        })).unwrap();
        let paper = app
            .submit_paper(
                &author,
                new,
                Upload {
                    filename: String::new(),
                    bytes: vec![],
                },
            )
            .await
            .unwrap();
        assert_eq!(paper.title, "A conjecture: 100% & x_y");
        assert_eq!(paper.extracted.len(), 1);
        assert_eq!(paper.extracted[0].kind, ClaimKind::Conjecture);
        assert_eq!(paper.extracted[0].role, ClaimRole::Main);
        assert_eq!(paper.status, SubmissionStatus::Draft);
        let source = app
            .paper_file(Some(&author), &paper.id, None, false)
            .await
            .unwrap();
        assert_eq!(source.filename, "conjecture.tex");
        let text = String::from_utf8(source.bytes.clone()).unwrap();
        assert!(text.contains(r"\begin{conjecture}"));
        assert!(text.contains("my own"));
        let reread = LatexReader.read(&source.bytes, &source.filename).unwrap();
        assert_eq!(reread.statements.len(), 1);
        assert_eq!(reread.statements[0].kind, ClaimKind::Conjecture);
        let confirmed = app
            .confirm_claims(
                &author,
                &paper.id,
                vec![ClaimConfirmation {
                    depends_on_conjectures: vec![],
                    id: "C1".into(),
                    kind: ClaimKind::Conjecture,
                    role: ClaimRole::Main,
                    depends_on: vec![],
                    settles: None,
                    excluded: false,
                }],
            )
            .await
            .unwrap();
        assert_eq!(
            confirmed.claims[0].statement,
            "For every $n > 1$, $f(n) > 0$."
        );
        assert_eq!(confirmed.status, SubmissionStatus::InReview);
        if let Ok(bin) = std::env::var("WISHPOOL_TEST_TEX_BIN") {
            let cache = tempfile::tempdir().unwrap();
            let compile = Compile {
                tex_bin: bin.into(),
                cache_dir: cache.path().into(),
                texmf_home: None,
                timeout: Duration::from_secs(60),
            };
            assert!(
                compile
                    .pdf(source.bytes, source.filename)
                    .await
                    .unwrap()
                    .starts_with(b"%PDF")
            );
        }
    }
}

#[cfg(test)]
mod bibliography_tests {
    use super::*;
    #[test]
    fn ordinary_source_intake_retains_bibliography_and_unresolved_citations() {
        let source=br"\documentclass{article}\begin{document}\cite{old,missing}
\begin{theorem}A statement.\end{theorem}
\begin{thebibliography}{9}\bibitem{old}E. Earlier, An old result. \doi{10.1234/old}\end{thebibliography}
\end{document}";
        let paper = LatexReader.read(source, "main.tex").unwrap();
        let b = paper.bibliography.unwrap();
        b.validate().unwrap();
        assert_eq!(b.references.len(), 2);
        assert!(b.references.iter().any(|r| r.raw.contains("E. Earlier")));
        assert!(
            b.references
                .iter()
                .any(|r| r.key == "missing" && r.doi.is_none())
        );
    }
}
