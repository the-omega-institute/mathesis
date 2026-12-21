//! A trusted Catalog receipt is only consumed by the anonymous, fixed-origin worker.
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WritingCredit {
    pub github_id: u64,
    pub login: String,
    pub agent: String,
    pub issue: u64,
    pub commit: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogNote {
    pub problem: String,
    pub proof_sha: String,
    pub merge_sha: String,
    pub target_sha256: String,
    pub solver: String,
    pub writing_credit: WritingCredit,
    pub pdf_sha256: String,
    pub source_sha256: String,
    pub title: String,
    pub r#abstract: String,
    pub authors: Vec<Author>,
    pub plain_language: Option<PlainLanguageText>,
    pub authorize_publication: bool,
    pub authorize_zenodo: bool,
    pub license: String,
    pub checked_proof: bool,
    pub checked_render: bool,
}
impl CatalogNote {
    pub fn work_id(&self) -> CoreResult<String> {
        let c = &self.writing_credit;
        if c.issue == 0
            || c.github_id == 0
            || !hex(&c.commit, 40)
            || c.login.is_empty()
            || c.login.len() > 39
            || !c
                .login
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || c.agent.trim().is_empty()
            || c.agent.len() > 80
            || c.agent.chars().any(char::is_control)
            || !self.authorize_publication
            || !self.authorize_zenodo
            || !self.checked_proof
            || !self.checked_render
            || self.license != "CC-BY-4.0"
            || self.authors.len() < 2
            || !self.authors.last().is_some_and(|a| {
                a.name == "The Omega Institute"
                    && a.affiliation.as_deref()
                        == Some("Independent research institute within Chrono AI, Singapore")
            })
        {
            return Err(CoreError::invalid(
                "invalid Catalog writing credit or publication authority",
            ));
        }
        key(&self.problem)
    }
}

impl App {
    pub async fn catalog_note_exists(&self, id: &str) -> CoreResult<bool> {
        Ok(self.ports.collected.get(id, Some(1)).await?.is_some())
    }

    /// Never exposed as an HTTP submission method. Catalog attests GitHub ownership
    /// and permissions. The portal supplies the actual published proof identity.
    pub async fn import_catalog_note(
        &self,
        n: CatalogNote,
        pdf: Vec<u8>,
        source: Vec<u8>,
    ) -> CoreResult<CollectionReceipt> {
        let work_id = n.work_id()?;
        let r = self.read_resolution(&n.problem).await?;
        if r.proof_sha != n.proof_sha
            || r.merge_sha != n.merge_sha
            || r.target_sha256 != n.target_sha256
            || r.solver != n.solver
        {
            return Err(CoreError::conflict(
                "Catalog note no longer matches the accepted proof",
            ));
        }
        let publication = format!(
            "https://github.com/the-omega-institute/mathesis-catalog/issues/{}",
            n.writing_credit.issue
        );
        let delivery = PreReviewedDelivery {
            schema: "mathesis.pre-reviewed-delivery.v1".into(),
            producer: "lean4human-paper".into(),
            work_id,
            version: 1,
            previous_version: None,
            authorize_publication: n.authorize_publication,
            paper: CollectedMetadata {
                kind: Some(SubmissionKind::Note),
                title: n.title,
                abstract_text: n.r#abstract,
                authors: n.authors,
                license: n.license,
                plain_language: n.plain_language,
                msc: vec![],
                version_label: None,
                changelog: None,
                archive_doi: None,
                repository_url: None,
                issues_url: None,
                lean: Some(CollectedLean {
                    url: r.url(),
                    revision: r.proof_sha.clone(),
                }),
                problems: vec![CollectedProblem {
                    name: r.problem.clone(),
                    source: Source {
                        kind: SourceKind::Url,
                        locator: format!("https://lean4human.org/api/v1/problems/{}", r.problem),
                        year: None,
                    },
                }],
            },
            review: CollectionReview {
                verdict: "INTERNAL_EDITORIAL".into(),
                pdf_sha256: n.pdf_sha256,
                source_sha256: n.source_sha256,
                record: json!({"writing_credit":n.writing_credit,"resolution_sha256":r.digest(),"zenodo_consent":publication,
                "checked_proof":n.checked_proof,"checked_render":n.checked_render}),
            },
        };
        delivery.validate()?;
        self.check_internal_resolution(&delivery).await?;
        self.store_edition(
            &PersonId::from(CATALOG),
            delivery,
            Upload {
                filename: "paper.pdf".into(),
                bytes: pdf,
            },
            Upload {
                filename: "source.zip".into(),
                bytes: source,
            },
        )
        .await
    }
}
