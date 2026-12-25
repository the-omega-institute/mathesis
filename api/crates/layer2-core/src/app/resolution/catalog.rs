//! A trusted Catalog receipt is only consumed by the anonymous, fixed-origin worker.
use super::*;

const PLATFORM: &str = "Lean4Human";
const PROJECT: &str = "The Omega Institute";
const COMPANY: &str = "ChronoAI Pte. Ltd.";
const TEAM_AFFILIATION: &str = "A project of ChronoAI Pte. Ltd., Singapore";

const STAGING_PATH: &str = "lean/proofs/proposition/Solution.lean";

// The native shape guarantees ASCII date and clock fields. Existing repository
// names use the full 100-byte limit, including the timestamp and suffix.
fn valid_staging_problem(id: &str) -> bool {
    id.len() <= 100
        && lean4human_problem_id_shape(id)
        && !id.starts_with("L4H-0000")
        && !id[13..19].ends_with("60")
        && chrono::NaiveDateTime::parse_from_str(&id[4..19], "%Y%m%d-%H%M%S").is_ok()
        && id
            .splitn(5, '-')
            .nth(4)
            .is_some_and(|slug| slug.bytes().any(|b| b.is_ascii_alphabetic()))
}

pub fn staging_problem_url(problem: &str) -> CoreResult<String> {
    if !valid_staging_problem(problem) {
        return Err(CoreError::invalid("invalid staging problem ID"));
    }
    Ok(format!(
        "https://just-for-staging.lean4human.org/api/v1/problems/{problem}"
    ))
}

fn staging_repository(problem: &str) -> String {
    format!("lean4human-staging/{problem}")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Staging {
    repository_id: String,
    paper_commit: String,
    tex_sha256: String,
}

// Require a named object. A derived struct also accepts a positional array.
fn present_staging<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Staging>, D::Error> {
    struct Object;
    impl<'de> serde::de::Visitor<'de> for Object {
        type Value = Staging;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a staging object")
        }
        fn visit_map<M: serde::de::MapAccess<'de>>(self, m: M) -> Result<Staging, M::Error> {
            Staging::deserialize(serde::de::value::MapAccessDeserializer::new(m))
        }
    }
    d.deserialize_map(Object).map(Some)
}

impl Staging {
    fn check_edition(
        &self,
        n: &CatalogNote,
        detail: &Value,
        paper: &Value,
    ) -> CoreResult<Resolution> {
        let problem = &n.problem;
        let repo = staging_repository(problem);
        let r = Resolution::read_from(problem, detail, &format!("https://github.com/{repo}"))?;
        let commit = &self.paper_commit;
        let path = format!("/api/v1/problems/{problem}/solution-paper/{commit}");
        if detail["repository"]["id"] != self.repository_id
            || r.proof_path != STAGING_PATH
            || paper["repository"] != repo
            || paper["commit"] != *commit
            || paper["tag"] != format!("solution-paper-{commit}")
            || paper["targetDigest"] != n.target_sha256
            || paper["texSha256"] != self.tex_sha256
            || paper["pdfSha256"] != n.pdf_sha256
            || paper["sourceSha256"] != n.source_sha256
            || paper["pdfUrl"] != format!("{path}/paper.pdf")
            || paper["sourceUrl"] != format!("{path}/source.zip")
            || (!paper["doi"].is_null()
                && !n
                    .authorship
                    .archive_doi
                    .as_ref()
                    .is_some_and(|doi| paper["doi"] == *doi))
        {
            return Err(CoreError::conflict(
                "staging source or published edition changed",
            ));
        }
        Ok(r)
    }
}

// A field that belongs only to the other track must be absent, even if null.
fn present_string<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}

/// The receipt has a narrower author schema than a Mathesis account profile.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogAuthor {
    name: String,
    #[serde(default, deserialize_with = "present_string")]
    affiliation: Option<String>,
    #[serde(default, deserialize_with = "present_string")]
    orcid: Option<String>,
}

impl From<CatalogAuthor> for Author {
    fn from(a: CatalogAuthor) -> Self {
        Self {
            name: a.name,
            affiliation: a.affiliation,
            orcid: a.orcid,
            person: None,
            google_scholar: None,
            website: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Track {
    Individual,
    Joint,
}

/// Public fields attested by the fixed Catalog origin for one immutable edition.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Authorship {
    track: Track,
    platform: String,
    project: String,
    company: String,
    contributions: Vec<String>,
    corresponding_author: usize,
    ai_use: String,
    authors_approved: bool,
    #[serde(
        default,
        deserialize_with = "present_string",
        skip_serializing_if = "Option::is_none"
    )]
    archive_doi: Option<String>,
    #[serde(
        default,
        deserialize_with = "present_string",
        skip_serializing_if = "Option::is_none"
    )]
    company_approval: Option<String>,
}

impl Authorship {
    fn validate(&self, authors: &[CatalogAuthor], authorize_zenodo: bool) -> CoreResult<()> {
        let text = |s: &str, limit| !s.trim().is_empty() && s.len() <= limit;
        if self.platform != PLATFORM
            || self.project != PROJECT
            || self.company != COMPANY
            || !self.authors_approved
            || self.contributions.len() != authors.len()
            || self.contributions.iter().any(|s| !text(s, 500))
            || !text(&self.ai_use, 1000)
            || authorize_zenodo != (self.track == Track::Joint)
        {
            return Err(CoreError::invalid(
                "invalid Catalog authorship or archive delegation",
            ));
        }
        let individuals = match self.track {
            Track::Individual => {
                if self.company_approval.is_some() {
                    return Err(CoreError::invalid(
                        "individual paper cannot claim company approval",
                    ));
                }
                zenodo_record_id(self.archive_doi.as_deref().unwrap_or_default())?;
                authors
            }
            Track::Joint => {
                let Some((team, people)) = authors.split_last() else {
                    return Err(CoreError::invalid("missing joint byline"));
                };
                if team.name != PROJECT
                    || team.affiliation.as_deref() != Some(TEAM_AFFILIATION)
                    || team.orcid.is_some()
                    || self.archive_doi.is_some()
                    || !self.company_approval.as_deref().is_some_and(|s| hex(s, 40))
                {
                    return Err(CoreError::invalid(
                        "require the final project team and Catalog's approval revision",
                    ));
                }
                people
            }
        };
        if self.corresponding_author >= individuals.len()
            || individuals.iter().any(|a| {
                let name = canonical_author_name(a.name.trim());
                name.is_empty()
                    || [PLATFORM, PROJECT, COMPANY]
                        .iter()
                        .any(|s| name.eq_ignore_ascii_case(s))
            })
        {
            return Err(CoreError::invalid(
                "require personal authors and a personal correspondence contact",
            ));
        }
        Ok(())
    }
}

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
    #[serde(default, deserialize_with = "present_staging")]
    staging: Option<Staging>,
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
    authors: Vec<CatalogAuthor>,
    authorship: Authorship,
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
            || !self.checked_proof
            || !self.checked_render
            || self.license != "CC-BY-4.0"
        {
            return Err(CoreError::invalid(
                "invalid Catalog writing credit or publication authority",
            ));
        }
        self.authorship
            .validate(&self.authors, self.authorize_zenodo)?;
        match &self.staging {
            Some(s)
                if valid_staging_problem(&self.problem)
                    && hex(&self.target_sha256, 64)
                    && numeric(&s.repository_id)
                    && hex(&s.paper_commit, 40)
                    && hex(&s.tex_sha256, 64) =>
            {
                Ok(format!(
                    "lean4human-{:x}",
                    Sha256::digest(staging_repository(&self.problem).as_bytes())
                ))
            }
            None => key(&self.problem),
            _ => Err(CoreError::invalid("unrecognized staging edition")),
        }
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
        let (r, locator, lean_url) = if let Some(staging) = &n.staging {
            let site =
                self.ports.resolution_source.as_ref().ok_or_else(|| {
                    CoreError::Unavailable("resolution source unavailable".into())
                })?;
            let (detail, paper) = site.staging_edition(&n.problem).await?;
            let r = staging.check_edition(&n, &detail, &paper)?;
            let url = format!(
                "https://github.com/{}/blob/{}/{STAGING_PATH}",
                staging_repository(&n.problem),
                r.proof_sha
            );
            (r, staging_problem_url(&n.problem)?, url)
        } else {
            let r = self.read_resolution(&n.problem).await?;
            let locator = format!("https://lean4human.org/api/v1/problems/{}", r.problem);
            let url = r.url();
            (r, locator, url)
        };
        if r.proof_sha != n.proof_sha
            || r.merge_sha != n.merge_sha
            || r.target_sha256 != n.target_sha256
            || r.solver != n.solver
        {
            return Err(CoreError::conflict(
                "Catalog note no longer matches the accepted proof",
            ));
        }
        let mut record = json!({
            "writing_credit": n.writing_credit, "resolution_sha256": r.digest(),
            "authorship": n.authorship, "checked_proof": n.checked_proof, "checked_render": n.checked_render
        });
        if let Some(staging) = &n.staging {
            record["staging"] = json!(staging);
        }
        if n.authorize_zenodo {
            // Older readers must never turn a staging approval into a production marker.
            let consent = if n.staging.is_some() {
                "staging_zenodo_consent"
            } else {
                "zenodo_consent"
            };
            record[consent] = json!(format!(
                "https://github.com/the-omega-institute/mathesis-catalog/issues/{}",
                n.writing_credit.issue
            ));
        }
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
                authors: n.authors.into_iter().map(Author::from).collect(),
                license: n.license,
                plain_language: n.plain_language,
                msc: vec![],
                version_label: None,
                changelog: None,
                archive_doi: n.authorship.archive_doi,
                repository_url: None,
                issues_url: None,
                lean: Some(CollectedLean {
                    url: lean_url,
                    revision: r.proof_sha.clone(),
                }),
                problems: vec![CollectedProblem {
                    name: r.problem.clone(),
                    source: Source {
                        kind: SourceKind::Url,
                        locator,
                        year: None,
                    },
                }],
            },
            review: CollectionReview {
                verdict: "INTERNAL_EDITORIAL".into(),
                pdf_sha256: n.pdf_sha256,
                source_sha256: n.source_sha256,
                record,
            },
        };
        delivery.validate()?;
        if n.staging.is_none() {
            self.check_internal_resolution(&delivery).await?;
        }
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
