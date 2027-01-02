//! Deployment configuration, read once from the environment. Every key read
//! here is listed in `infra/api/configmap.yaml` or `infra/api/secret.yaml`.

use std::{collections::BTreeSet, net::SocketAddr};

use anyhow::{Context, bail};
use mathesis_core::{ids::PersonId, model::PaperCreditIdentities};
use url::Url;

/// Operator-selected transport only; canonical GitHub identities never use this base.
#[derive(Debug, Clone)]
pub struct RequestsGitHubApiBase(Url);

impl RequestsGitHubApiBase {
    pub fn parse(raw: Option<&str>) -> anyhow::Result<Self> {
        let raw = raw
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("https://api.github.com");
        let invalid = || {
            anyhow::anyhow!(
                "WISHPOOL_REQUESTS_GITHUB_API_BASE requires a canonical HTTPS base without credentials, query, fragment or escaped/dot path segments"
            )
        };
        let url = Url::parse(raw).map_err(|_| invalid())?;
        let (authority, path) = raw
            .split_once("://")
            .map(|(_, rest)| rest.split_once('/').unwrap_or((rest, "")))
            .ok_or_else(invalid)?;
        let path = if path.is_empty() {
            String::new()
        } else {
            format!("/{path}")
        };
        if url.scheme() != "https"
            || url.host_str().is_none()
            || authority.contains('@')
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || raw
                .bytes()
                .any(|b| b.is_ascii_whitespace() || b.is_ascii_control())
            || raw.contains(['%', '\\'])
            || path.trim_end_matches('/') != url.path().trim_end_matches('/')
            || path.contains("//")
        {
            return Err(invalid());
        }
        Ok(Self(url))
    }

    pub fn url(&self) -> &Url {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Storage {
    Mongo {
        uri: String,
        database: String,
    },
    /// Process memory. Local development only; refused on non-loopback binds.
    Memory,
}

#[derive(Clone, PartialEq, Eq)]
pub enum AuthMode {
    NyxId {
        base_url: Url,
        client_id: String,
        client_secret: String,
    },
    /// Sign in as any name without a provider. Local development only;
    /// refused unless the server binds to loopback.
    Dev,
}

impl std::fmt::Debug for AuthMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NyxId {
                base_url,
                client_id,
                ..
            } => f
                .debug_struct("NyxId")
                .field("base_url", &base_url.as_str())
                .field("client_id", client_id)
                .field("client_secret", &"<redacted>")
                .finish(),
            Self::Dev => f.write_str("Dev"),
        }
    }
}

#[derive(Clone)]
pub struct ReviewModelConfig {
    pub base_url: String,
    pub token: String,
    pub model: String,
}

impl std::fmt::Debug for ReviewModelConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReviewModelConfig")
            .field("base_url", &self.base_url)
            .field("token", &"<redacted>")
            .field("model", &self.model)
            .finish()
    }
}

#[derive(Debug, Clone)]
pub enum OracleConfig {
    Http {
        base_url: String,
        token: OracleToken,
        pools: Vec<String>,
        model: String,
    },
    Cli {
        program: String,
        pools: Vec<String>,
        model: String,
    },
}

#[derive(Clone)]
pub struct OracleToken(pub String);

impl std::fmt::Debug for OracleToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<redacted>")
    }
}

#[derive(Debug, Clone)]
pub enum AdvisorConfig {
    Onprem {
        model: String,
    },
    Cma(CmaConfig),
    Codex {
        program: String,
        model: Option<String>,
    },
    Chat {
        model: String,
    },
}

#[derive(Debug, Clone)]
pub struct CmaConfig {
    pub workspace: String,
    pub profile: Option<serde_json::Value>,
    pub transport: String,
    pub base_url: String,
    pub token_file: Option<String>,
    pub token_account: Option<PersonId>,
    pub program: String,
    pub poll_secs: u64,
}

#[derive(Clone)]
pub struct CmaByokConfig {
    pub public_url: String,
    pub token_key: String,
}
impl std::fmt::Debug for CmaByokConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CmaByokConfig")
            .field("public_url", &self.public_url)
            .field("token_key", &"<redacted>")
            .finish()
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub knowledge_index: Option<String>,
    /// Serve `/knowledge/search` from this process; it holds the ranked index.
    pub knowledge_search: bool,
    /// Public, credential-free archive DOI index committed by the publisher.
    pub archive_index_url: Option<String>,
    /// Separate author-consented preprint archive index; never accepted-WP authority.
    pub preprint_archive_index_url: Option<String>,
    /// Optional public catalog of exact-version reading and media links.
    pub materials_index_url: Option<String>,
    pub paper_targets_index_url: Option<String>,
    pub prepared_targets_index_url: Option<String>,
    pub lean4human_results_index_url: Option<String>,
    /// Trusted HTTPS origin/prefix for the existing read-only GitHub adapter.
    pub requests_github_api_base: RequestsGitHubApiBase,
    /// Optional file containing the Bearer credential for the selected API base.
    pub requests_github_token_file: Option<String>,
    pub requests_unranked_logins: std::collections::BTreeSet<String>,
    pub requests_ranked_logins: std::collections::BTreeSet<String>,
    pub paper_credit_identities: PaperCreditIdentities,
    pub review_concurrency: usize,
    pub collection_concurrency: usize,
    pub cma_collection_workspace: Option<String>,
    pub cma_byok: Option<CmaByokConfig>,
    pub verifier_program: String,
    pub verifier_url: Option<String>,
    /// Keep the prior prepared verifier available for historical targets.
    pub verifier_legacy_url: Option<String>,
    pub verifier_timeout_secs: u64,
    pub attempts_per_day: usize,
    pub bind: SocketAddr,
    /// The browser-facing origin, e.g. `https://wishpool.example.org`.
    pub public_url: Url,
    pub storage: Storage,
    pub auth: AuthMode,
    pub nyxid_proxy: Option<crate::auth::nyxid::ProxyConfig>,
    pub bootstrap_admins: BTreeSet<PersonId>,
    pub internal_accounts: BTreeSet<PersonId>,
    /// The machine review model; when absent, model-driven stages wait for humans.
    pub review_model: Option<ReviewModelConfig>,
    /// Subject of the machine reviewer account the worker files reports as.
    pub review_account: PersonId,
    pub oracle: Option<OracleConfig>,
    pub oracle_poll_secs: u64,
    pub referee_account: PersonId,
    pub auditor_account: PersonId,
    pub advisor: Option<AdvisorConfig>,
    /// Deadline for the Codex audit itself. Advice and letters use the
    /// shorter `advisor_timeout_secs` deadline.
    pub audit_timeout_secs: u64,
    pub advisor_timeout_secs: u64,
    pub advisor_work_dir: String,
    /// A Lean project with Mathlib built; with the Codex advisor, rounds
    /// try a private formalization probe in it.
    pub lean_workspace: Option<String>,
    pub formal_timeout_secs: u64,
    /// The TeX Live bin directory (`pdflatex`, `xelatex`, `lualatex`,
    /// `bibtex`) that compiles uploaded sources.
    pub tex_bin: String,
    /// Writable directory for TeX's font and format caches.
    pub tex_cache: String,
    /// Extra texmf tree with packages beyond the distribution.
    pub texmf_home: Option<String>,
    pub compile_timeout_secs: u64,
    /// Donated quota, when enabled (requires NyxID sign-in).
    pub hosted: Option<HostedConfig>,
    pub role: Role,
}

#[derive(Clone)]
pub struct HostedConfig {
    /// Base64 of 32 bytes; seals delegated refresh tokens.
    pub token_key: String,
    pub gateway_url: String,
    pub scope: String,
    pub service_ids: Vec<String>,
    pub default_model: String,
    pub interval_secs: u64,
}

impl std::fmt::Debug for HostedConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostedConfig")
            .field("token_key", &"<redacted>")
            .field("gateway_url", &self.gateway_url)
            .field("scope", &self.scope)
            .field("default_model", &self.default_model)
            .finish()
    }
}

/// Which parts of the service this process runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// HTTP only: stateless replicas behind the load balancer.
    Api,
    /// Background workers (compile, review, hosted, reconcile), one
    /// replica; serves health endpoints.
    Worker,
    /// Both, for single-process deployments and local work.
    All,
}

impl Role {
    pub fn runs_workers(self) -> bool {
        self != Role::Api
    }
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> anyhow::Result<Self> {
        let get = |key: &str| {
            lookup(key)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let required = |key: &str| get(key).with_context(|| format!("{key} is required"));

        let bind: SocketAddr = get("WISHPOOL_BIND")
            .unwrap_or_else(|| "0.0.0.0:8080".into())
            .parse()
            .context("WISHPOOL_BIND must be host:port")?;
        let public_url =
            Url::parse(&required("WISHPOOL_PUBLIC_URL")?).context("WISHPOOL_PUBLIC_URL")?;
        if !matches!(public_url.scheme(), "http" | "https") || public_url.path() != "/" {
            bail!("WISHPOOL_PUBLIC_URL must be a bare http(s) origin");
        }

        let storage = match get("WISHPOOL_STORAGE").as_deref().unwrap_or("mongo") {
            "mongo" => Storage::Mongo {
                uri: required("WISHPOOL_MONGODB_URI")?,
                database: get("WISHPOOL_MONGODB_DATABASE").unwrap_or_else(|| "wishpool".into()),
            },
            "memory" => Storage::Memory,
            other => bail!("WISHPOOL_STORAGE must be mongo or memory, not {other}"),
        };
        let knowledge_index = get("WISHPOOL_KNOWLEDGE_INDEX");
        if let Some(revision) = &knowledge_index
            && (!matches!(storage, Storage::Mongo { .. })
                || !revision.strip_prefix("sha256:").is_some_and(|s| {
                    s.len() == 64
                        && s.bytes()
                            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
                }))
        {
            bail!("WISHPOOL_KNOWLEDGE_INDEX requires MongoDB and an exact sha256 index revision");
        }
        // The callable search loads the whole ranked index into the serving
        // process, so a deployment opts in only where its memory allows.
        let knowledge_search = match get("WISHPOOL_KNOWLEDGE_SEARCH_ENABLED").as_deref() {
            None | Some("false") => false,
            Some("true") if knowledge_index.is_some() => true,
            Some("true") => {
                bail!("WISHPOOL_KNOWLEDGE_SEARCH_ENABLED requires WISHPOOL_KNOWLEDGE_INDEX")
            }
            Some(_) => bail!("WISHPOOL_KNOWLEDGE_SEARCH_ENABLED must be true or false"),
        };

        let auth = match get("WISHPOOL_AUTH_MODE").as_deref().unwrap_or("nyxid") {
            "nyxid" => AuthMode::NyxId {
                base_url: Url::parse(
                    &get("CHRONO_NYXID_BASE_URL")
                        .unwrap_or_else(|| "https://nyx.chrono-ai.fun".into()),
                )
                .context("CHRONO_NYXID_BASE_URL")?,
                client_id: required("CHRONO_NYXID_CLIENT_ID")?,
                client_secret: required("CHRONO_NYXID_CLIENT_SECRET")?,
            },
            "dev" => AuthMode::Dev,
            other => bail!("WISHPOOL_AUTH_MODE must be nyxid or dev, not {other}"),
        };

        let loopback = bind.ip().is_loopback();
        if !loopback && (auth == AuthMode::Dev || storage == Storage::Memory) {
            bail!("dev sign-in and memory storage require a loopback WISHPOOL_BIND");
        }

        let proxy_fields = [
            get("WISHPOOL_NYXID_PROXY_SERVICE_ID"),
            get("WISHPOOL_NYXID_PROXY_SERVICE_SLUG"),
            get("WISHPOOL_NYXID_PROXY_ORGANIZATION_ID"),
        ];
        let nyxid_proxy = if proxy_fields.iter().all(Option::is_none) {
            None
        } else {
            let [Some(service_id), Some(service_slug), Some(organization_id)] = proxy_fields else {
                bail!("NyxID proxy requires service id, slug and organization id together");
            };
            let identifier = |s: &str| {
                !s.is_empty()
                    && s.len() <= 255
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
            };
            if !identifier(&service_id)
                || !identifier(&organization_id)
                || service_slug.is_empty()
                || service_slug.len() > 80
                || !service_slug
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                || matches!(auth, AuthMode::Dev)
                || public_url.scheme() != "https"
                || !public_url.username().is_empty()
                || public_url.password().is_some()
                || public_url.query().is_some()
                || public_url.fragment().is_some()
            {
                bail!(
                    "NyxID proxy requires NyxID auth, a bare HTTPS public origin and exact service/organization identifiers"
                );
            }
            Some(crate::auth::nyxid::ProxyConfig {
                service_id,
                service_slug,
                organization_id,
            })
        };

        let bootstrap_admins = get("WISHPOOL_ADMIN_SUBJECTS")
            .map(|v| {
                v.split(',')
                    .map(|s| PersonId(s.trim().to_owned()))
                    .filter(|p| !p.0.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        let internal_accounts = get("WISHPOOL_INTERNAL_SUBJECTS")
            .map(|v| {
                v.split(',')
                    .map(|s| PersonId(s.trim().to_owned()))
                    .filter(|p| !p.0.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        let review_model = match (
            get("WISHPOOL_REVIEW_MODEL_BASE_URL"),
            get("WISHPOOL_REVIEW_MODEL_TOKEN"),
        ) {
            (Some(base_url), Some(token)) => Some(ReviewModelConfig {
                base_url,
                token,
                model: get("WISHPOOL_REVIEW_MODEL").unwrap_or_else(|| "claude-opus-5-5".into()),
            }),
            (None, None) => None,
            _ => bail!(
                "WISHPOOL_REVIEW_MODEL_BASE_URL and WISHPOOL_REVIEW_MODEL_TOKEN are set together"
            ),
        };

        // Every listed pool receives the request; the first answer wins.
        let oracle_pools: Vec<String> = get("WISHPOOL_ORACLE_POOL")
            .unwrap_or_else(|| "chrono-chatgpt-pro-pool".into())
            .split(',')
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect();
        if oracle_pools.is_empty() {
            bail!("WISHPOOL_ORACLE_POOL names no pool");
        }
        // The label recorded on referee judgements; each pool applies its
        // own default model.
        let oracle_model = get("WISHPOOL_ORACLE_MODEL").unwrap_or_else(|| "chatgpt-6-pro".into());
        let oracle = match get("WISHPOOL_ORACLE").as_deref() {
            None => None,
            Some("http") => Some(OracleConfig::Http {
                base_url: get("WISHPOOL_ORACLE_BASE_URL").unwrap_or_else(|| {
                    "https://nyx-api.chrono-ai.fun/api/v1/proxy/s/oracle".into()
                }),
                token: OracleToken(required("WISHPOOL_ORACLE_TOKEN")?),
                pools: oracle_pools,
                model: oracle_model,
            }),
            Some("cli") if loopback => Some(OracleConfig::Cli {
                program: get("WISHPOOL_ORACLE_CLI").unwrap_or_else(|| "nyxid".into()),
                pools: oracle_pools,
                model: oracle_model,
            }),
            Some("cli") => bail!("WISHPOOL_ORACLE=cli requires a loopback WISHPOOL_BIND"),
            Some(other) => bail!("WISHPOOL_ORACLE must be http or cli, not {other}"),
        };
        let legacy_advisor =
            if get("WISHPOOL_AGENT_BACKEND").is_none() && get("WISHPOOL_CMA_WORKSPACE").is_none() {
                get("WISHPOOL_ADVISOR")
            } else {
                None
            };
        let mut advisor = match legacy_advisor.as_deref() {
            None => None,
            Some("codex") if loopback => Some(AdvisorConfig::Codex {
                program: get("WISHPOOL_CODEX_BIN").unwrap_or_else(|| "codex".into()),
                model: get("WISHPOOL_CODEX_MODEL"),
            }),
            Some("codex") => bail!("WISHPOOL_ADVISOR=codex requires a loopback WISHPOOL_BIND"),
            Some("chat") => {
                if review_model.is_none() {
                    bail!(
                        "WISHPOOL_ADVISOR=chat requires WISHPOOL_REVIEW_MODEL_BASE_URL and WISHPOOL_REVIEW_MODEL_TOKEN"
                    );
                }
                Some(AdvisorConfig::Chat {
                    model: get("WISHPOOL_ADVISOR_MODEL").unwrap_or_else(|| "gpt-5.5".into()),
                })
            }
            Some(other) => bail!("WISHPOOL_ADVISOR must be codex or chat, not {other}"),
        };
        let seconds = |key: &str, default: u64| -> anyhow::Result<u64> {
            let value = get(key)
                .map(|v| v.parse::<u64>())
                .transpose()
                .with_context(|| format!("{key} must be seconds"))?
                .unwrap_or(default);
            if value == 0 {
                bail!("{key} must be positive");
            }
            Ok(value)
        };
        let workspace = get("WISHPOOL_CMA_WORKSPACE");
        let backend =
            get("WISHPOOL_AGENT_BACKEND").or_else(|| workspace.as_ref().map(|_| "cma".into()));
        match backend.as_deref() {
            Some("cma") => {
                let workspace = workspace.context("WISHPOOL_CMA_WORKSPACE is required for cma")?;
                if workspace.is_empty()
                    || workspace.len() > 200
                    || !workspace
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                {
                    bail!("invalid WISHPOOL_CMA_WORKSPACE");
                }
                let transport = get("WISHPOOL_CMA_TRANSPORT").unwrap_or_else(|| "http".into());
                if !matches!(transport.as_str(), "cli" | "http") {
                    bail!("WISHPOOL_CMA_TRANSPORT must be cli or http");
                }
                if transport == "cli" && !loopback {
                    bail!("CMA CLI requires a loopback WISHPOOL_BIND");
                }
                let base_url = get("WISHPOOL_CMA_BASE_URL")
                    .unwrap_or_else(|| "https://nyx-api.chrono-ai.fun/api/v1/proxy/s/cma".into());
                let url = Url::parse(&base_url).context("invalid WISHPOOL_CMA_BASE_URL")?;
                if url.host_str().is_none()
                    || !url.username().is_empty()
                    || url.password().is_some()
                    || url.query().is_some()
                    || url.fragment().is_some()
                    || !(url.scheme() == "https"
                        || url.scheme() == "http"
                            && url.host_str().is_some_and(|h| {
                                h == "localhost" || h == "127.0.0.1" || h == "[::1]"
                            }))
                {
                    bail!(
                        "CMA base URL requires HTTPS (HTTP only on loopback), without credentials/query/fragment"
                    );
                }
                let token_file = get("WISHPOOL_CMA_TOKEN_FILE");
                let token_account = get("WISHPOOL_CMA_TOKEN_ACCOUNT").map(PersonId);
                if transport == "cli" && (token_file.is_some() || token_account.is_some()) {
                    bail!("CMA token file/delegation is HTTP only; CLI uses operator sign-in");
                }
                if token_account.is_some()
                    && get("WISHPOOL_HOSTED_DONATIONS").as_deref() != Some("true")
                {
                    bail!("CMA delegated tokens require WISHPOOL_HOSTED_DONATIONS=true");
                }
                if transport == "http" && token_file.is_none() && token_account.is_none() {
                    bail!(
                        "CMA HTTP requires WISHPOOL_CMA_TOKEN_FILE or a delegated WISHPOOL_CMA_TOKEN_ACCOUNT"
                    );
                }
                let profile = get("WISHPOOL_CMA_AGENT_PROFILE")
                    .map(|text| serde_json::from_str::<serde_json::Value>(&text))
                    .transpose()
                    .context("CMA agent profile must be JSON")?;
                if profile.is_none() {
                    bail!(
                        "WISHPOOL_CMA_AGENT_PROFILE must specify an explicit inline model profile or a legacy id and revision"
                    );
                }
                let legacy_profile = profile.as_ref().is_some_and(|v| {
                    v.get("id").is_some()
                        && !(v.as_object().is_none_or(|o| o.len() != 2)
                            || v["id"].as_str().is_none_or(|id| {
                                id.is_empty()
                                    || id.len() > 200
                                    || !id
                                        .bytes()
                                        .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                            })
                            || v["revision"].as_u64().is_none_or(|r| r == 0))
                });
                let inline_profile = profile.as_ref().is_some_and(|v| {
                    v.as_object().is_some_and(|o| o.len() == 3)
                        && v["model"]
                            .as_str()
                            .is_some_and(|s| !s.trim().is_empty() && s.len() <= 200)
                        && matches!(
                            v["reasoning_effort"].as_str(),
                            Some("low" | "medium" | "high" | "xhigh")
                        )
                        && matches!(
                            v["permission_mode"].as_str(),
                            Some("autonomous" | "read-only" | "default")
                        )
                });
                if !legacy_profile && !inline_profile {
                    bail!(
                        "CMA agent profile requires exactly model, reasoning_effort and permission_mode, or legacy id and positive revision"
                    );
                }
                advisor = Some(AdvisorConfig::Cma(CmaConfig {
                    workspace,
                    profile,
                    transport,
                    base_url,
                    token_file,
                    token_account,
                    program: get("WISHPOOL_CMA_CLI").unwrap_or_else(|| "nyxid".into()),
                    poll_secs: seconds("WISHPOOL_CMA_POLL_SECS", 5)?,
                }));
            }
            Some("onprem") => {
                let model = required("WISHPOOL_CODEX_MODEL")?;
                if model.is_empty()
                    || model.len() > 100
                    || !model
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                {
                    bail!("invalid WISHPOOL_CODEX_MODEL");
                }
                advisor = Some(AdvisorConfig::Onprem { model });
            }
            Some("codex-local") if loopback => {
                advisor = Some(AdvisorConfig::Codex {
                    program: get("WISHPOOL_CODEX_BIN").unwrap_or_else(|| "codex".into()),
                    model: get("WISHPOOL_CODEX_MODEL"),
                })
            }
            Some("codex-local") => bail!("codex-local requires a loopback WISHPOOL_BIND"),
            Some(_) => bail!("WISHPOOL_AGENT_BACKEND must be cma, onprem or codex-local"),
            None => {}
        }
        let oracle_poll_secs = seconds("WISHPOOL_ORACLE_POLL_SECS", 60)?;
        let advisor_timeout_secs = seconds("WISHPOOL_ADVISOR_TIMEOUT_SECS", 1200)?;
        if advisor_timeout_secs > 3600 {
            bail!("WISHPOOL_ADVISOR_TIMEOUT_SECS must be at most 3600 seconds");
        }
        let audit_timeout_secs = seconds("WISHPOOL_AUDIT_TIMEOUT_SECS", 3600)?;
        if matches!(
            advisor,
            Some(AdvisorConfig::Cma(_) | AdvisorConfig::Onprem { .. })
        ) && audit_timeout_secs > 3600
        {
            bail!("agent audit timeout must be at most 3600 seconds");
        }
        if audit_timeout_secs > 7200 {
            bail!("WISHPOOL_AUDIT_TIMEOUT_SECS must be at most 7200 seconds");
        }
        let formal_timeout_secs = seconds("WISHPOOL_FORMAL_TIMEOUT_SECS", 1200)?;
        if formal_timeout_secs > 3600 {
            bail!("WISHPOOL_FORMAL_TIMEOUT_SECS must be at most 3600 seconds");
        }
        let lean_workspace = get("WISHPOOL_LEAN_WORKSPACE");
        // Accepted for deployment compatibility; saved run intents retain legacy routing.
        let cma_formalization_workspace = get("WISHPOOL_CMA_FORMALIZATION_WORKSPACE");
        let cma_collection_workspace = get("WISHPOOL_CMA_COLLECTION_WORKSPACE");
        if let Some(workspace) = &cma_collection_workspace {
            if !workspace.starts_with("wks_") || workspace.len() > 100 {
                bail!("WISHPOOL_CMA_COLLECTION_WORKSPACE requires a CMA workspace identity");
            }
            if let Some(AdvisorConfig::Cma(settings)) = &advisor
                && settings.workspace == *workspace
            {
                bail!("collection and external CMA workspaces must be distinct");
            }
        }
        if cma_formalization_workspace
            .as_ref()
            .is_some_and(|s| !s.starts_with("wks_") || s.len() > 100)
        {
            bail!("WISHPOOL_CMA_FORMALIZATION_WORKSPACE requires a CMA workspace identity");
        }
        if lean_workspace.is_some()
            && !matches!(
                advisor,
                Some(
                    AdvisorConfig::Codex { .. }
                        | AdvisorConfig::Cma(_)
                        | AdvisorConfig::Onprem { .. }
                )
            )
        {
            bail!("WISHPOOL_LEAN_WORKSPACE requires cma, onprem or codex-local");
        }

        let review_account = PersonId(
            get("WISHPOOL_REVIEW_ACCOUNT").unwrap_or_else(|| "wishpool:review-engine".into()),
        );
        let referee_account =
            PersonId(get("WISHPOOL_REFEREE_ACCOUNT").unwrap_or_else(|| "wishpool:referee".into()));
        if oracle.is_some() && review_account == referee_account {
            bail!("WISHPOOL_REFEREE_ACCOUNT must differ from WISHPOOL_REVIEW_ACCOUNT");
        }

        let auditor_account =
            PersonId(get("WISHPOOL_AUDITOR_ACCOUNT").unwrap_or_else(|| "wishpool:auditor".into()));
        if auditor_account == referee_account || auditor_account == review_account {
            bail!("WISHPOOL_AUDITOR_ACCOUNT must differ from referee and review accounts");
        }

        let hosted = match get("WISHPOOL_HOSTED_DONATIONS").as_deref() {
            Some("true" | "1") => {
                let AuthMode::NyxId { base_url, .. } = &auth else {
                    bail!("donated quota needs NyxID sign-in");
                };
                Some(HostedConfig {
                    token_key: required("WISHPOOL_TOKEN_KEY")?,
                    gateway_url: get("WISHPOOL_LLM_GATEWAY_URL").unwrap_or_else(|| {
                        format!(
                            "{}/api/v1/llm/gateway/v1",
                            base_url.as_str().trim_end_matches('/')
                        )
                    }),
                    scope: get("WISHPOOL_DONATION_SCOPE")
                        .unwrap_or_else(|| "openid offline_access proxy".into()),
                    service_ids: get("WISHPOOL_DONATION_SERVICE_IDS")
                        .map(|v| {
                            v.split(',')
                                .map(|s| s.trim().to_owned())
                                .filter(|s| !s.is_empty())
                                .collect()
                        })
                        .unwrap_or_default(),
                    default_model: get("WISHPOOL_DONATION_MODEL")
                        .unwrap_or_else(|| "claude-opus-5-5".into()),
                    interval_secs: get("WISHPOOL_HOSTED_INTERVAL_SECS")
                        .map(|v| v.parse())
                        .transpose()
                        .context("WISHPOOL_HOSTED_INTERVAL_SECS")?
                        .unwrap_or(30),
                })
            }
            _ => None,
        };

        let cma_byok = match get("WISHPOOL_CMA_BYOK_ENABLED").as_deref() {
            None | Some("false" | "0") => None,
            Some("true" | "1") => {
                if !matches!(auth, AuthMode::NyxId { .. })
                    || !matches!(&advisor, Some(AdvisorConfig::Cma(c)) if c.transport == "http")
                {
                    bail!("CMA BYOK requires NyxID auth and HTTP CMA transport");
                }
                if !matches!(&advisor, Some(AdvisorConfig::Cma(c)) if c.profile.is_some()) {
                    bail!(
                        "CMA BYOK requires WISHPOOL_CMA_AGENT_PROFILE pinning a published profile"
                    );
                }
                let public_url = required("WISHPOOL_CMA_PUBLIC_URL")?;
                let url = Url::parse(&public_url).context("invalid WISHPOOL_CMA_PUBLIC_URL")?;
                if url.host_str().is_none()
                    || !url.username().is_empty()
                    || url.password().is_some()
                    || url.query().is_some()
                    || url.fragment().is_some()
                    || !(url.scheme() == "https"
                        || url.scheme() == "http"
                            && url
                                .host_str()
                                .is_some_and(|h| matches!(h, "localhost" | "127.0.0.1" | "[::1]")))
                {
                    bail!(
                        "CMA public URL requires HTTPS (HTTP only on loopback), without credentials/query/fragment"
                    );
                }
                Some(CmaByokConfig {
                    public_url,
                    token_key: required("WISHPOOL_TOKEN_KEY")?,
                })
            }
            Some(_) => bail!("WISHPOOL_CMA_BYOK_ENABLED must be true or false"),
        };
        let archive_index_url = get("WISHPOOL_ARCHIVE_INDEX_URL")
            .filter(|value| !value.trim().is_empty())
            .map(|value| {
                let url = Url::parse(&value).context("invalid WISHPOOL_ARCHIVE_INDEX_URL")?;
                if url.scheme() != "https"
                    || url.host_str().is_none()
                    || !url.username().is_empty()
                    || url.password().is_some()
                    || url.query().is_some()
                    || url.fragment().is_some()
                {
                    bail!("WISHPOOL_ARCHIVE_INDEX_URL must be an HTTPS URL without credentials, query or fragment");
                }
                Ok::<_, anyhow::Error>(value)
            })
            .transpose()?;
        let public_index_url = |name: &str| {
            get(name)
                .filter(|value| !value.trim().is_empty())
                .map(|value| {
                    let url = Url::parse(&value).with_context(|| format!("invalid {name}"))?;
                    if url.scheme() != "https"
                        || url.host_str().is_none()
                        || !url.username().is_empty()
                        || url.password().is_some()
                        || url.query().is_some()
                        || url.fragment().is_some()
                    {
                        bail!("{name} must be an HTTPS URL without credentials, query or fragment");
                    }
                    Ok::<_, anyhow::Error>(value)
                })
                .transpose()
        };
        Ok(Self {
            knowledge_index,
            knowledge_search,
            archive_index_url,
            preprint_archive_index_url: public_index_url("WISHPOOL_PREPRINT_ARCHIVE_INDEX_URL")?,
            materials_index_url: public_index_url("WISHPOOL_MATERIALS_INDEX_URL")?,
            paper_targets_index_url: public_index_url("WISHPOOL_PAPER_TARGETS_INDEX_URL")?,
            prepared_targets_index_url: public_index_url("WISHPOOL_PREPARED_TARGETS_INDEX_URL")?,
            lean4human_results_index_url: public_index_url("WISHPOOL_LEAN4HUMAN_RESULTS_INDEX_URL")?,
            // Preserve raw input so the transport parser can reject noncanonical bases.
            requests_github_api_base: RequestsGitHubApiBase::parse(
                lookup("WISHPOOL_REQUESTS_GITHUB_API_BASE").as_deref(),
            )?,
            requests_github_token_file: get("WISHPOOL_REQUESTS_GITHUB_TOKEN_FILE")
                .filter(|s| !s.trim().is_empty()),
            requests_unranked_logins: get("WISHPOOL_REQUESTS_UNRANKED_LOGINS")
                .unwrap_or_default()
                .split(',')
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty())
                .collect(),
            requests_ranked_logins: get("WISHPOOL_REQUESTS_RANKED_LOGINS")
                .unwrap_or_default()
                .split(',')
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty())
                .collect(),
            paper_credit_identities: get("WISHPOOL_PAPER_CREDIT_IDENTITIES")
                .filter(|value| !value.trim().is_empty())
                .map(|value| {
                    let identities: PaperCreditIdentities = serde_json::from_str(&value)
                        .context("WISHPOOL_PAPER_CREDIT_IDENTITIES must contain verified contributor bindings and optional exact collected-edition author scopes")?;
                    if !identities.valid() {
                        bail!("invalid paper credit identity bindings");
                    }
                    Ok(identities)
                })
                .transpose()?
                .unwrap_or_default(),
            cma_byok,
            verifier_program: get("WISHPOOL_VERIFIER_PROGRAM")
                .unwrap_or_else(|| "mathesis-verifier".into()),
            verifier_url: get("WISHPOOL_VERIFIER_URL"),
            verifier_legacy_url: get("WISHPOOL_VERIFIER_LEGACY_URL"),
            verifier_timeout_secs: get("WISHPOOL_VERIFIER_TIMEOUT_SECS")
                .map(|v| v.parse::<u64>())
                .transpose()?
                .unwrap_or(1200)
                .clamp(1, 3600),
            attempts_per_day: get("WISHPOOL_ATTEMPTS_PER_DAY")
                .map(|v| v.parse::<usize>())
                .transpose()?
                .unwrap_or(20)
                .max(1),
            bind,
            public_url,
            storage,
            auth,
            nyxid_proxy,
            bootstrap_admins,
            internal_accounts,
            review_concurrency: {
                let concurrency = seconds("WISHPOOL_REVIEW_CONCURRENCY", 2)?;
                if concurrency > 8 {
                    bail!("WISHPOOL_REVIEW_CONCURRENCY must be between 1 and 8");
                }
                concurrency as usize
            },
            collection_concurrency: {
                let concurrency = seconds("WISHPOOL_COLLECTION_CONCURRENCY", 1)?;
                if concurrency > 4 {
                    bail!("WISHPOOL_COLLECTION_CONCURRENCY must be between 1 and 4");
                }
                concurrency as usize
            },
            cma_collection_workspace,
            review_model,
            oracle,
            oracle_poll_secs,
            referee_account,
            auditor_account,
            advisor,
            audit_timeout_secs,
            advisor_timeout_secs,
            advisor_work_dir: get("WISHPOOL_ADVISOR_WORK_DIR")
                .unwrap_or_else(|| "/tmp/wishpool-advisor".into()),
            lean_workspace,
            formal_timeout_secs,
            review_account,
            hosted,
            tex_bin: get("WISHPOOL_TEX_BIN").unwrap_or_else(|| "/usr/bin".into()),
            tex_cache: get("WISHPOOL_TEX_CACHE").unwrap_or_else(|| "/tmp/texmf-var".into()),
            texmf_home: get("WISHPOOL_TEXMF_HOME"),
            compile_timeout_secs: get("WISHPOOL_COMPILE_TIMEOUT_SECS")
                .map(|v| v.parse())
                .transpose()
                .context("WISHPOOL_COMPILE_TIMEOUT_SECS must be seconds")?
                .unwrap_or(180),
            role: match get("WISHPOOL_ROLE").as_deref().unwrap_or("all") {
                "api" => Role::Api,
                "worker" => Role::Worker,
                "all" => Role::All,
                other => bail!("WISHPOOL_ROLE must be api, worker or all, not {other}"),
            },
        })
    }

    /// The origin string browsers send in `Origin`, without a trailing slash.
    pub fn public_origin(&self) -> String {
        self.public_url.origin().ascii_serialization()
    }

    pub fn secure_cookies(&self) -> bool {
        self.public_url.scheme() == "https"
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn config(pairs: &[(&str, &str)]) -> anyhow::Result<Config> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Config::from_lookup(|k| map.get(k).cloned())
    }

    #[test]
    fn proxy_authentication_is_opt_in_complete_and_nyxid_https_only() {
        let base = [
            ("WISHPOOL_PUBLIC_URL", "https://mathesis.example"),
            ("WISHPOOL_STORAGE", "memory"),
            ("WISHPOOL_BIND", "127.0.0.1:8080"),
            ("CHRONO_NYXID_CLIENT_ID", "fixture-client"),
            ("CHRONO_NYXID_CLIENT_SECRET", "fixture-placeholder"),
        ];
        assert!(config(&base).unwrap().nyxid_proxy.is_none());
        let mut enabled = base.to_vec();
        enabled.push(("WISHPOOL_NYXID_PROXY_SERVICE_ID", "service-id"));
        assert!(config(&enabled).is_err());
        enabled.push(("WISHPOOL_NYXID_PROXY_SERVICE_SLUG", "mathesis"));
        enabled.push(("WISHPOOL_NYXID_PROXY_ORGANIZATION_ID", "org-id"));
        let proxy = config(&enabled).unwrap().nyxid_proxy.unwrap();
        assert_eq!(proxy.service_id, "service-id");
        assert_eq!(proxy.organization_id, "org-id");
        for (key, value) in [
            ("WISHPOOL_AUTH_MODE", "dev"),
            ("WISHPOOL_PUBLIC_URL", "http://mathesis.example"),
            ("WISHPOOL_PUBLIC_URL", "https://user@mathesis.example"),
            ("WISHPOOL_PUBLIC_URL", "https://mathesis.example?x=1"),
            ("WISHPOOL_NYXID_PROXY_SERVICE_ID", "../untrusted-path"),
            ("WISHPOOL_NYXID_PROXY_SERVICE_SLUG", "MATHESIS"),
        ] {
            let mut invalid = enabled.clone();
            invalid.retain(|(k, _)| *k != key);
            invalid.push((key, value));
            assert!(config(&invalid).is_err(), "{key}");
        }
    }

    #[test]
    fn requests_transport_defaults_and_trusted_https_prefix() {
        let base = [
            ("WISHPOOL_PUBLIC_URL", "http://127.0.0.1:5173"),
            ("WISHPOOL_AUTH_MODE", "dev"),
            ("WISHPOOL_STORAGE", "memory"),
            ("WISHPOOL_BIND", "127.0.0.1:8080"),
        ];
        let direct = config(&base).unwrap();
        assert_eq!(
            direct.requests_github_api_base.url().as_str(),
            "https://api.github.com/"
        );
        assert!(direct.requests_github_token_file.is_none());
        for raw in [
            "",
            " \t\n",
            "https://api.github.com",
            "https://api.nyxid.ai/api/v1/proxy/s/api-github",
            "https://api.nyxid.ai/api/v1/proxy/s/api-github/",
        ] {
            let mut values = base.to_vec();
            values.extend([
                ("WISHPOOL_REQUESTS_GITHUB_API_BASE", raw),
                (
                    "WISHPOOL_REQUESTS_GITHUB_TOKEN_FILE",
                    "/run/secrets/github-requests-proxy",
                ),
            ]);
            let parsed = config(&values).unwrap();
            assert_eq!(
                parsed.requests_github_token_file.as_deref(),
                Some("/run/secrets/github-requests-proxy")
            );
            assert_eq!(
                parsed
                    .requests_github_api_base
                    .url()
                    .as_str()
                    .trim_end_matches('/'),
                if raw.trim().is_empty() {
                    "https://api.github.com"
                } else {
                    raw.trim_end_matches('/')
                }
            );
        }
        for raw in [
            "http://api.nyxid.ai/api/v1/proxy/s/api-github",
            "//api.nyxid.ai/api/v1/proxy/s/api-github",
            "https://user@api.nyxid.ai/proxy",
            "https://@api.nyxid.ai/proxy",
            "https://api.nyxid.ai/proxy?service=api-github",
            "https://api.nyxid.ai/proxy#fragment",
            "https://api.nyxid.ai/proxy/../other",
            "https://api.nyxid.ai/proxy/./other",
            "https://api.nyxid.ai/proxy/%2e%2e/other",
            "https://api.nyxid.ai/proxy%2fother",
            "https://api.nyxid.ai/proxy//other",
            "https://api.nyxid.ai/proxy\\other",
            " https://api.nyxid.ai/proxy",
            "https://api.nyxid.ai/proxy\n",
            "not a URL",
        ] {
            let mut values = base.to_vec();
            values.push(("WISHPOOL_REQUESTS_GITHUB_API_BASE", raw));
            assert!(config(&values).is_err(), "{raw}");
        }
        let mut values = base.to_vec();
        values.push(("WISHPOOL_REQUESTS_GITHUB_TOKEN_FILE", ""));
        assert!(
            config(&values)
                .unwrap()
                .requests_github_token_file
                .is_none()
        );
    }

    #[test]
    fn lean4human_results_feed_is_separate_optional_and_https_only() {
        let base = [
            ("WISHPOOL_PUBLIC_URL", "http://127.0.0.1:5173"),
            ("WISHPOOL_AUTH_MODE", "dev"),
            ("WISHPOOL_STORAGE", "memory"),
            ("WISHPOOL_BIND", "127.0.0.1:8080"),
        ];
        assert!(
            config(&base)
                .unwrap()
                .lean4human_results_index_url
                .is_none()
        );
        let mut values = base.to_vec();
        values.push((
            "WISHPOOL_LEAN4HUMAN_RESULTS_INDEX_URL",
            "https://papers.trureturing.org/lean4human-results-index.json",
        ));
        let parsed = config(&values).unwrap();
        assert!(parsed.lean4human_results_index_url.is_some());
        assert!(parsed.prepared_targets_index_url.is_none());
        assert!(parsed.archive_index_url.is_none());
        for bad in [
            "http://example.org/results.json",
            "https://user@example.org/results.json",
            "https://example.org/results.json?q=x",
            "https://example.org/results.json#x",
            "bad",
        ] {
            let mut values = base.to_vec();
            values.push(("WISHPOOL_LEAN4HUMAN_RESULTS_INDEX_URL", bad));
            assert!(config(&values).is_err());
        }
    }

    #[test]
    fn preprint_archive_feed_is_optional_separate_and_https_only() {
        let base = [
            ("WISHPOOL_PUBLIC_URL", "http://127.0.0.1:5173"),
            ("WISHPOOL_AUTH_MODE", "dev"),
            ("WISHPOOL_STORAGE", "memory"),
            ("WISHPOOL_BIND", "127.0.0.1:8080"),
        ];
        assert!(config(&base).unwrap().preprint_archive_index_url.is_none());
        let mut configured = base.to_vec();
        configured.push((
            "WISHPOOL_PREPRINT_ARCHIVE_INDEX_URL",
            "https://papers.trureturing.org/preprint-archive-index.json",
        ));
        let parsed = config(&configured).unwrap();
        assert!(parsed.preprint_archive_index_url.is_some());
        assert!(parsed.archive_index_url.is_none());
        for bad in [
            "http://example.org/index.json",
            "https://user:pass@example.org/index.json",
            "https://example.org/index.json?key=x",
            "https://example.org/index.json#x",
            "bad",
        ] {
            let mut values = base.to_vec();
            values.push(("WISHPOOL_PREPRINT_ARCHIVE_INDEX_URL", bad));
            assert!(config(&values).is_err());
        }
    }

    #[test]
    fn materials_index_is_optional_and_requires_a_public_https_url() {
        let base = [
            ("WISHPOOL_PUBLIC_URL", "http://127.0.0.1:5173"),
            ("WISHPOOL_AUTH_MODE", "dev"),
            ("WISHPOOL_STORAGE", "memory"),
            ("WISHPOOL_BIND", "127.0.0.1:8080"),
        ];
        assert!(config(&base).unwrap().materials_index_url.is_none());
        for raw in ["", "https://papers.trureturing.org/materials-index.json"] {
            let mut values = base.to_vec();
            values.push(("WISHPOOL_MATERIALS_INDEX_URL", raw));
            let parsed = config(&values).unwrap();
            assert_eq!(
                parsed.materials_index_url.as_deref(),
                (!raw.is_empty()).then_some(raw)
            );
        }
        for raw in [
            "http://example.test/index.json",
            "https://user:pass@example.test/index.json",
            "https://example.test/index.json?q=1",
            "https://example.test/index.json#fragment",
            "garbage",
        ] {
            let mut values = base.to_vec();
            values.push(("WISHPOOL_MATERIALS_INDEX_URL", raw));
            assert!(config(&values).is_err(), "{raw}");
        }
    }

    #[test]
    fn paper_target_feed_and_verified_credit_bindings_are_optional_and_checked() {
        let base = [
            ("WISHPOOL_PUBLIC_URL", "http://127.0.0.1:5173"),
            ("WISHPOOL_AUTH_MODE", "dev"),
            ("WISHPOOL_STORAGE", "memory"),
            ("WISHPOOL_BIND", "127.0.0.1:8080"),
        ];
        let defaults = config(&base).unwrap();
        assert!(defaults.paper_targets_index_url.is_none());
        assert!(defaults.prepared_targets_index_url.is_none());
        assert!(defaults.paper_credit_identities.contributors.is_empty());
        let identities = serde_json::json!({
            "contributors": {"42": "existing-person", "43": "existing-agent"},
            "collected_authors": [{"work": "example", "version": 1,
                "source_sha256": "a".repeat(64), "people": ["existing-author"]}]
        });
        let encoded = identities.to_string();
        let mut values = base.to_vec();
        values.extend([
            (
                "WISHPOOL_PAPER_TARGETS_INDEX_URL",
                "https://papers.trureturing.org/paper-targets-index.json",
            ),
            (
                "WISHPOOL_PREPARED_TARGETS_INDEX_URL",
                "https://papers.trureturing.org/prepared-paper-targets-index.json",
            ),
            ("WISHPOOL_PAPER_CREDIT_IDENTITIES", encoded.as_str()),
        ]);
        let configured = config(&values).unwrap();
        assert!(configured.paper_targets_index_url.is_some());
        assert!(configured.prepared_targets_index_url.is_some());
        assert_eq!(
            configured.paper_credit_identities.contributors[&43],
            "existing-agent"
        );
        assert_eq!(
            configured.paper_credit_identities.collected_authors.len(),
            1
        );
        for invalid in [
            serde_json::json!({"contributors": {"0": "person"}}),
            serde_json::json!({"contributors": {"42": " person "}}),
            serde_json::json!({"contributors": {}, "unknown": true}),
            serde_json::json!({"collected_authors": [{"work": "example", "version": 0,
                "source_sha256": "a".repeat(64), "people": ["author"]}]}),
        ] {
            let encoded = invalid.to_string();
            let mut values = base.to_vec();
            values.push(("WISHPOOL_PAPER_CREDIT_IDENTITIES", encoded.as_str()));
            assert!(config(&values).is_err(), "{encoded}");
        }
        for invalid in [
            "http://example.test/feed.json",
            "https://user:pass@example.test/feed.json",
            "https://example.test/feed.json?key=value",
            "https://example.test/feed.json#fragment",
        ] {
            let mut values = base.to_vec();
            values.push(("WISHPOOL_PAPER_TARGETS_INDEX_URL", invalid));
            assert!(config(&values).is_err(), "{invalid}");
            let mut values = base.to_vec();
            values.push(("WISHPOOL_PREPARED_TARGETS_INDEX_URL", invalid));
            assert!(config(&values).is_err(), "{invalid}");
        }
    }

    #[test]
    fn production_shape() {
        let c = config(&[
            ("WISHPOOL_PUBLIC_URL", "https://wishpool.example.org"),
            ("WISHPOOL_MONGODB_URI", "mongodb://db:27017"),
            ("CHRONO_NYXID_CLIENT_ID", "id"),
            ("CHRONO_NYXID_CLIENT_SECRET", "secret"),
            ("WISHPOOL_ADMIN_SUBJECTS", "a, b"),
            ("WISHPOOL_INTERNAL_SUBJECTS", "owner, , second-owner ,"),
        ])
        .unwrap();
        assert!(c.secure_cookies());
        assert_eq!(c.public_origin(), "https://wishpool.example.org");
        assert_eq!(c.bootstrap_admins.len(), 2);
        assert_eq!(
            c.internal_accounts,
            BTreeSet::from(["owner".into(), "second-owner".into()])
        );
        assert!(!format!("{:?}", c.auth).contains("secret\""));
        assert!(c.review_model.is_none());
    }

    #[test]
    fn dev_modes_require_loopback() {
        let base = [
            ("WISHPOOL_PUBLIC_URL", "http://127.0.0.1:5173"),
            ("WISHPOOL_AUTH_MODE", "dev"),
            ("WISHPOOL_STORAGE", "memory"),
        ];
        assert!(
            config(&base).is_err(),
            "default bind 0.0.0.0 must be refused"
        );
        let mut local = base.to_vec();
        local.push(("WISHPOOL_BIND", "127.0.0.1:8080"));
        assert!(config(&local).is_ok());
    }

    #[test]
    fn review_model_keys_go_together() {
        let base = [
            ("WISHPOOL_PUBLIC_URL", "http://127.0.0.1:5173"),
            ("WISHPOOL_AUTH_MODE", "dev"),
            ("WISHPOOL_STORAGE", "memory"),
            ("WISHPOOL_BIND", "127.0.0.1:8080"),
            (
                "WISHPOOL_REVIEW_MODEL_BASE_URL",
                "https://nyx.example/api/v1/llm/gateway/v1",
            ),
        ];
        assert!(config(&base).is_err());
    }
}

#[cfg(test)]
mod referee_tests {
    use super::*;
    #[test]
    fn cma_configuration_defaults_and_bounds() {
        assert!(
            local(&[
                ("WISHPOOL_CMA_WORKSPACE", "wks_example"),
                ("WISHPOOL_CMA_TRANSPORT", "cli"),
            ])
            .unwrap_err()
            .to_string()
            .contains("WISHPOOL_CMA_AGENT_PROFILE")
        );
        let c = local(&[
            ("WISHPOOL_CMA_WORKSPACE", "wks_example"),
            ("WISHPOOL_CMA_TRANSPORT", "cli"),
            (
                "WISHPOOL_CMA_AGENT_PROFILE",
                r#"{"id":"agp_example","revision":2}"#,
            ),
        ])
        .unwrap();
        assert!(
            matches!(c.advisor,Some(AdvisorConfig::Cma(CmaConfig{workspace,transport,poll_secs:5,..})) if workspace=="wks_example" && transport=="cli")
        );
        let c = local(&[
            ("WISHPOOL_CMA_WORKSPACE", "wks_example"),
            ("WISHPOOL_CMA_TOKEN_FILE", "/mounted/user-token"),
            (
                "WISHPOOL_CMA_AGENT_PROFILE",
                r#"{"id":"agp_example","revision":2}"#,
            ),
        ])
        .unwrap();
        assert!(
            matches!(c.advisor,Some(AdvisorConfig::Cma(CmaConfig{profile:Some(_),transport,..})) if transport=="http")
        );
        let c = local(&[
            ("WISHPOOL_CMA_WORKSPACE", "wks_example"),
            ("WISHPOOL_CMA_TRANSPORT", "cli"),
            ("WISHPOOL_CMA_AGENT_PROFILE", r#"{"model":"gpt-6.1-sol","reasoning_effort":"high","permission_mode":"autonomous"}"#),
        ]).unwrap();
        assert!(
            matches!(c.advisor,Some(AdvisorConfig::Cma(CmaConfig{profile:Some(p),..})) if p["model"]=="gpt-6.1-sol")
        );
        for extra in [
            ("WISHPOOL_CMA_TRANSPORT", "other"),
            ("WISHPOOL_CMA_POLL_SECS", "0"),
            ("WISHPOOL_CMA_AGENT_PROFILE", "agp_unpinned"),
            (
                "WISHPOOL_CMA_AGENT_PROFILE",
                r#"{"id":"agp_example","revision":0}"#,
            ),
            (
                "WISHPOOL_CMA_AGENT_PROFILE",
                r#"{"id":"agp_example","revision":2,"token":"forbidden"}"#,
            ),
            (
                "WISHPOOL_CMA_AGENT_PROFILE",
                r#"{"model":"gpt-6.1-sol","reasoning_effort":"high"}"#,
            ),
            (
                "WISHPOOL_CMA_AGENT_PROFILE",
                r#"{"model":"gpt-6.1-sol","reasoning_effort":"high","permission_mode":"autonomous","token":"forbidden"}"#,
            ),
            ("WISHPOOL_CMA_BASE_URL", "https://user:secret@example.org"),
            ("WISHPOOL_CMA_BASE_URL", "http://example.org"),
            ("WISHPOOL_AUDIT_TIMEOUT_SECS", "3601"),
            ("WISHPOOL_CMA_TOKEN_ACCOUNT", "unconfigured-delegation"),
        ] {
            assert!(
                local(&[
                    ("WISHPOOL_CMA_WORKSPACE", "wks_example"),
                    ("WISHPOOL_CMA_TOKEN_FILE", "/mounted/user-token"),
                    (
                        "WISHPOOL_CMA_AGENT_PROFILE",
                        r#"{"id":"agp_example","revision":2}"#
                    ),
                    extra
                ])
                .is_err(),
                "{extra:?}"
            );
        }
        assert!(local(&[("WISHPOOL_AGENT_BACKEND", "cma")]).is_err());
        assert!(local(&[("WISHPOOL_AGENT_BACKEND", "unknown")]).is_err());
        assert!(local(&[("WISHPOOL_CMA_WORKSPACE", "wks_example")]).is_err());
        assert!(matches!(
            local(&[("WISHPOOL_AGENT_BACKEND", "codex-local")])
                .unwrap()
                .advisor,
            Some(AdvisorConfig::Codex { .. })
        ));
        assert!(
            local(&[
                ("WISHPOOL_BIND", "0.0.0.0:8080"),
                ("WISHPOOL_STORAGE", "mongo"),
                ("WISHPOOL_MONGODB_URI", "mongodb://127.0.0.1:1"),
                ("WISHPOOL_AUTH_MODE", "nyxid"),
                ("CHRONO_NYXID_CLIENT_ID", "id"),
                ("CHRONO_NYXID_CLIENT_SECRET", "secret"),
                ("WISHPOOL_AGENT_BACKEND", "codex-local")
            ])
            .is_err()
        );
    }

    use std::collections::HashMap;

    fn local(extra: &[(&str, &str)]) -> anyhow::Result<Config> {
        let mut values: HashMap<&str, String> = [
            ("WISHPOOL_BIND", "127.0.0.1:8080"),
            ("WISHPOOL_PUBLIC_URL", "http://127.0.0.1:5173"),
            ("WISHPOOL_STORAGE", "memory"),
            ("WISHPOOL_AUTH_MODE", "dev"),
        ]
        .into_iter()
        .map(|(k, v)| (k, v.into()))
        .collect();
        values.extend(extra.iter().map(|(k, v)| (*k, (*v).into())));
        Config::from_lookup(|k| values.get(k).cloned())
    }

    #[test]
    fn onprem_requires_an_explicit_model_and_no_workspace() {
        assert!(local(&[("WISHPOOL_AGENT_BACKEND", "onprem")]).is_err());
        let config = local(&[
            ("WISHPOOL_AGENT_BACKEND", "onprem"),
            ("WISHPOOL_CODEX_MODEL", "gpt-test"),
            ("WISHPOOL_CMA_WORKSPACE", "old"),
        ])
        .unwrap();
        assert!(matches!(config.advisor,Some(AdvisorConfig::Onprem{model}) if model=="gpt-test"));
    }
    #[test]
    fn defaults_and_cli_settings() {
        let disabled = local(&[]).unwrap();
        assert!(disabled.oracle.is_none() && disabled.advisor.is_none());
        assert_eq!(disabled.oracle_poll_secs, 60);
        assert_eq!(disabled.advisor_timeout_secs, 1200);
        assert_eq!(disabled.audit_timeout_secs, 3600);
        assert_eq!(disabled.advisor_work_dir, "/tmp/wishpool-advisor");
        assert!(disabled.lean_workspace.is_none());
        assert_eq!(disabled.formal_timeout_secs, 1200);
        assert!(local(&[("WISHPOOL_LEAN_WORKSPACE", "/lean")]).is_err());
        assert_eq!(disabled.referee_account.as_str(), "wishpool:referee");
        assert_eq!(disabled.auditor_account.as_str(), "wishpool:auditor");
        let c = local(&[("WISHPOOL_ORACLE", "cli"), ("WISHPOOL_ADVISOR", "codex")]).unwrap();
        assert!(
            matches!(c.oracle, Some(OracleConfig::Cli { program, pools, model }) if program == "nyxid" && pools == ["chrono-chatgpt-pro-pool"] && model == "chatgpt-6-pro")
        );
        assert!(
            matches!(c.advisor, Some(AdvisorConfig::Codex { program, model: None }) if program == "codex")
        );
        let c = local(&[
            ("WISHPOOL_ORACLE", "cli"),
            ("WISHPOOL_ORACLE_CLI", "/local/nyxid"),
            ("WISHPOOL_ORACLE_POOL", " mine, , other "),
            ("WISHPOOL_ORACLE_MODEL", "pro-label"),
            ("WISHPOOL_ORACLE_POLL_SECS", "12"),
            ("WISHPOOL_REFEREE_ACCOUNT", "referee"),
            ("WISHPOOL_ADVISOR", "codex"),
            ("WISHPOOL_CODEX_BIN", "/local/codex"),
            ("WISHPOOL_CODEX_MODEL", "m"),
            ("WISHPOOL_ADVISOR_TIMEOUT_SECS", "42"),
            ("WISHPOOL_AUDIT_TIMEOUT_SECS", "3601"),
            ("WISHPOOL_ADVISOR_WORK_DIR", "/tmp/custom"),
            ("WISHPOOL_LEAN_WORKSPACE", "/lean"),
            ("WISHPOOL_FORMAL_TIMEOUT_SECS", "99"),
        ])
        .unwrap();
        assert_eq!(c.oracle_poll_secs, 12);
        assert_eq!(c.advisor_timeout_secs, 42);
        assert_eq!(c.audit_timeout_secs, 3601);
        assert_eq!(c.referee_account.as_str(), "referee");
        assert_eq!(c.advisor_work_dir, "/tmp/custom");
        assert_eq!(c.lean_workspace.as_deref(), Some("/lean"));
        assert_eq!(c.formal_timeout_secs, 99);
        assert!(
            matches!(c.oracle, Some(OracleConfig::Cli { program, pools, model }) if program == "/local/nyxid" && pools == ["mine", "other"] && model == "pro-label")
        );
        assert!(
            matches!(c.advisor, Some(AdvisorConfig::Codex { program, model }) if program == "/local/codex" && model.as_deref() == Some("m"))
        );
    }

    #[test]
    fn timeout_caps_allow_heartbeat_extended_steps() {
        for (key, maximum) in [
            ("WISHPOOL_ADVISOR_TIMEOUT_SECS", "3600"),
            ("WISHPOOL_AUDIT_TIMEOUT_SECS", "7200"),
            ("WISHPOOL_FORMAL_TIMEOUT_SECS", "3600"),
        ] {
            assert!(
                local(&[(key, maximum)]).is_ok(),
                "{key} accepts its maximum"
            );
            for value in ["0", "not-a-number", "18446744073709551615"] {
                assert!(local(&[(key, value)]).is_err(), "{key} rejects {value}");
            }
        }
        assert!(local(&[("WISHPOOL_ADVISOR_TIMEOUT_SECS", "3601")]).is_err());
        assert!(local(&[("WISHPOOL_AUDIT_TIMEOUT_SECS", "7201")]).is_err());
        assert!(local(&[("WISHPOOL_FORMAL_TIMEOUT_SECS", "3601")]).is_err());
    }

    #[test]
    fn http_token_and_chat_endpoint_requirements() {
        let token = crate::auth::random_token();
        assert!(local(&[("WISHPOOL_ORACLE", "http")]).is_err());
        let c = local(&[
            ("WISHPOOL_ORACLE", "http"),
            ("WISHPOOL_ORACLE_TOKEN", &token),
            ("CHRONO_NYXID_BASE_URL", "https://oracle.example"),
        ])
        .unwrap();
        assert!(
            matches!(&c.oracle, Some(OracleConfig::Http { base_url, pools, model, .. }) if base_url == "https://nyx-api.chrono-ai.fun/api/v1/proxy/s/oracle" && pools == &["chrono-chatgpt-pro-pool"] && model == "chatgpt-6-pro")
        );
        assert!(!format!("{:?}", c.oracle).contains(&token));
        let c = local(&[
            ("WISHPOOL_ORACLE", "http"),
            ("WISHPOOL_ORACLE_TOKEN", &token),
            ("CHRONO_NYXID_BASE_URL", "https://fallback.example"),
            ("WISHPOOL_ORACLE_BASE_URL", "https://chosen.example"),
        ])
        .unwrap();
        assert!(
            matches!(c.oracle, Some(OracleConfig::Http { base_url, .. }) if base_url == "https://chosen.example")
        );
        assert!(local(&[("WISHPOOL_ADVISOR", "chat")]).is_err());
        let c = local(&[
            ("WISHPOOL_ADVISOR", "chat"),
            (
                "WISHPOOL_REVIEW_MODEL_BASE_URL",
                "https://gateway.example/v1",
            ),
            ("WISHPOOL_REVIEW_MODEL_TOKEN", &token),
        ])
        .unwrap();
        assert!(matches!(c.advisor, Some(AdvisorConfig::Chat { model }) if model == "gpt-5.5"));
    }

    #[test]
    fn cli_rejected_on_production_bind_and_bad_settings() {
        let token = crate::auth::random_token();
        for (key, backend) in [("WISHPOOL_ORACLE", "cli"), ("WISHPOOL_ADVISOR", "codex")] {
            let values = HashMap::from([
                ("WISHPOOL_BIND", "0.0.0.0:8080"),
                ("WISHPOOL_PUBLIC_URL", "https://wishpool.example"),
                ("WISHPOOL_MONGODB_URI", "mongodb://db:27017"),
                ("CHRONO_NYXID_CLIENT_ID", "test-client"),
                ("CHRONO_NYXID_CLIENT_SECRET", token.as_str()),
                (key, backend),
            ]);
            let error = Config::from_lookup(|k| values.get(k).map(|v| v.to_string())).unwrap_err();
            assert!(error.to_string().contains("loopback"));
        }
        assert!(
            local(&[
                ("WISHPOOL_ORACLE", "cli"),
                ("WISHPOOL_REFEREE_ACCOUNT", "shared"),
                ("WISHPOOL_REVIEW_ACCOUNT", "shared")
            ])
            .is_err()
        );
        for setting in [
            ("WISHPOOL_ORACLE", "unknown"),
            ("WISHPOOL_ADVISOR", "unknown"),
            ("WISHPOOL_ORACLE_POLL_SECS", "0"),
            ("WISHPOOL_ADVISOR_TIMEOUT_SECS", "not-a-number"),
        ] {
            assert!(local(&[setting]).is_err());
        }
    }

    #[test]
    fn all_configuration_keys_are_declared_in_infra() {
        let config = include_str!("config.rs");
        let infra = format!(
            "{}\n{}",
            include_str!("../../../../infra/api/configmap.yaml"),
            include_str!("../../../../infra/api/secret.yaml")
        );
        for part in config
            .split('"')
            .filter(|s| s.starts_with("WISHPOOL_") || s.starts_with("CHRONO_"))
        {
            if part != "WISHPOOL_"
                && part != "CHRONO_"
                && part.chars().all(|c| c.is_ascii_uppercase() || c == '_')
            {
                assert!(
                    infra.contains(&format!("{part}:")),
                    "missing infra key {part}"
                );
            }
        }
    }
}

#[cfg(test)]
mod audit_config_tests {
    use super::*;
    #[test]
    fn audit_identity_is_separate_and_advisor_timeout_is_capped() {
        let base = [
            ("WISHPOOL_PUBLIC_URL", "http://127.0.0.1:5173"),
            ("WISHPOOL_BIND", "127.0.0.1:8080"),
            ("WISHPOOL_STORAGE", "memory"),
            ("WISHPOOL_AUTH_MODE", "dev"),
        ];
        for (key, value) in [
            ("WISHPOOL_AUDITOR_ACCOUNT", "wishpool:referee"),
            ("WISHPOOL_AUDITOR_ACCOUNT", "wishpool:review-engine"),
            ("WISHPOOL_ADVISOR_TIMEOUT_SECS", "3601"),
        ] {
            let values: std::collections::BTreeMap<_, _> =
                base.into_iter().chain([(key, value)]).collect();
            assert!(Config::from_lookup(|key| values.get(key).map(|v| v.to_string())).is_err());
        }
    }
    #[test]
    fn knowledge_search_is_opt_in_and_needs_an_index() {
        let secret = crate::auth::random_token();
        let index = format!("sha256:{}", "a".repeat(64));
        let load = |search: Option<&str>, with_index: bool| {
            let mut pairs = vec![
                ("WISHPOOL_PUBLIC_URL", "https://wishpool.example"),
                ("WISHPOOL_MONGODB_URI", "mongodb://localhost:27017"),
                ("CHRONO_NYXID_CLIENT_ID", "test"),
                ("CHRONO_NYXID_CLIENT_SECRET", secret.as_str()),
            ];
            if with_index {
                pairs.push(("WISHPOOL_KNOWLEDGE_INDEX", index.as_str()));
            }
            if let Some(search) = search {
                pairs.push(("WISHPOOL_KNOWLEDGE_SEARCH_ENABLED", search));
            }
            super::Config::from_lookup(|key| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| v.to_string())
            })
        };
        assert!(!load(None, true).unwrap().knowledge_search);
        assert!(!load(Some("false"), true).unwrap().knowledge_search);
        assert!(load(Some("true"), true).unwrap().knowledge_search);
        assert!(load(Some("true"), false).is_err());
        assert!(load(Some("yes"), true).is_err());
    }

    #[test]
    fn cma_byok_is_opt_in_and_independent_of_hosted_donations() {
        let secret = crate::auth::random_token();
        let key = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            rand::random::<[u8; 32]>(),
        );
        let pairs = [
            ("WISHPOOL_PUBLIC_URL", "https://wishpool.example"),
            ("WISHPOOL_MONGODB_URI", "mongodb://localhost:27017"),
            ("CHRONO_NYXID_CLIENT_ID", "test"),
            ("CHRONO_NYXID_CLIENT_SECRET", secret.as_str()),
            ("WISHPOOL_CMA_WORKSPACE", "wks_operator"),
            ("WISHPOOL_CMA_TOKEN_FILE", "/mounted/token"),
            ("WISHPOOL_CMA_BYOK_ENABLED", "true"),
            (
                "WISHPOOL_CMA_AGENT_PROFILE",
                r#"{"id":"agp_published","revision":1}"#,
            ),
            ("WISHPOOL_CMA_PUBLIC_URL", "https://cma.example"),
            ("WISHPOOL_TOKEN_KEY", key.as_str()),
        ];
        let config = super::Config::from_lookup(|key| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.to_string())
        })
        .unwrap();
        assert!(config.cma_byok.is_some());
        assert!(config.hosted.is_none());
        assert!(!format!("{config:?}").contains(&key));
        for missing in [
            "CHRONO_NYXID_CLIENT_SECRET",
            "WISHPOOL_TOKEN_KEY",
            "WISHPOOL_CMA_PUBLIC_URL",
        ] {
            let values: Vec<_> = pairs
                .iter()
                .copied()
                .filter(|(key, _)| *key != missing)
                .collect();
            assert!(
                super::Config::from_lookup(|key| values
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| v.to_string()))
                .is_err()
            );
        }
        let mut values = pairs.to_vec();
        values.push(("WISHPOOL_CMA_TRANSPORT", "cli"));
        assert!(
            super::Config::from_lookup(|key| values
                .iter()
                .rev()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.to_string()))
            .is_err()
        );
        let defaults = [
            ("WISHPOOL_BIND", "127.0.0.1:8080"),
            ("WISHPOOL_PUBLIC_URL", "http://127.0.0.1:5173"),
            ("WISHPOOL_STORAGE", "memory"),
            ("WISHPOOL_AUTH_MODE", "dev"),
        ];
        assert!(
            super::Config::from_lookup(|key| defaults
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.to_string()))
            .unwrap()
            .cma_byok
            .is_none()
        );
        assert!(
            super::Config::from_lookup(|key| if key == "WISHPOOL_CMA_BYOK_ENABLED" {
                Some("true".into())
            } else {
                defaults
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| v.to_string())
            })
            .is_err()
        );
    }
}
