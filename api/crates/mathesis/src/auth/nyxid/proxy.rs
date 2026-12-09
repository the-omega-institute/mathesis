//! NyxID v0.79.0 service assertions and service-origin account:read delegation.
//! The provider owns connection/account authority; Layer 2 owns Mathesis access.
//! Wire contract: NyxID 976a8c137b713be16973e4b78268e1a634361b83,
//! services/identity_service.rs, crypto/jwt.rs and handlers/keys.rs.

use axum::http::HeaderMap;
use mathesis_core::{CoreError, CoreResult, ids::PersonId, model::VerifiedIdentity};
use serde_json::Value;
use std::time::Duration;
use url::Url;

use super::NyxIdClient;

pub const IDENTITY_HEADER: &str = "x-nyxid-identity-token";
pub const DELEGATION_HEADER: &str = "x-nyxid-delegation-token";
const MAX_BYTES: usize = 16 * 1024;

/// One operator-admitted organization connection, never a caller-selected trust set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyConfig {
    pub service_id: String,
    pub service_slug: String,
    pub organization_id: String,
}

pub(super) struct ProxyAuthentication {
    config: ProxyConfig,
    origin: String,
    provider_origin: Url,
    http: reqwest::Client,
}

pub fn is_proxy_request(headers: &HeaderMap) -> bool {
    headers.contains_key(IDENTITY_HEADER) || headers.contains_key(DELEGATION_HEADER)
}

fn token<'a>(headers: &'a HeaderMap, name: &str) -> CoreResult<&'a str> {
    let mut values = headers.get_all(name).iter();
    let value = values
        .next()
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.is_empty() && v.len() <= MAX_BYTES)
        .filter(|v| v.bytes().all(|b| b.is_ascii_graphic() && b != b','))
        .ok_or(CoreError::Unauthenticated)?;
    if values.next().is_some() {
        return Err(CoreError::Unauthenticated);
    }
    Ok(value)
}

fn identifier(value: &Value) -> CoreResult<&str> {
    value
        .as_str()
        .filter(|v| !v.is_empty() && v.len() <= 255)
        .filter(|v| {
            v.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        })
        .ok_or(CoreError::Unauthenticated)
}

fn time_valid(claims: &Value, ttl: u64, now: u64) -> bool {
    let (Some(iat), Some(exp)) = (claims["iat"].as_u64(), claims["exp"].as_u64()) else {
        return false;
    };
    iat <= now.saturating_add(5)
        && exp > now
        && exp > iat
        && exp - iat <= ttl
        && claims
            .get("nbf")
            .is_none_or(|n| n.as_u64().is_some_and(|n| n <= now))
}

impl NyxIdClient {
    /// Enable only the exact deployment connection. No keys, callers or roles are added.
    pub fn with_proxy(mut self, config: ProxyConfig, origin: String) -> anyhow::Result<Self> {
        let local = |u: &Url| {
            cfg!(test)
                && u.scheme() == "http"
                && matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
        };
        // OIDC discovery is the existing provider trust anchor. Published NyxID
        // discovery uses an issuer alias distinct from its public JWKS/API host;
        // do not infer API destinations from iss or add a second provider registry.
        for value in [
            self.provider_base.as_str(),
            &self.discovery.issuer,
            &self.discovery.jwks_uri,
        ] {
            let url = Url::parse(value)?;
            anyhow::ensure!(
                (url.scheme() == "https" || local(&url))
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.query().is_none()
                    && url.fragment().is_none(),
                "NyxID proxy verification requires HTTPS provider/discovery endpoints"
            );
        }
        anyhow::ensure!(
            self.provider_base.path() == "/",
            "NyxID proxy requires a provider origin"
        );
        self.proxy = Some(ProxyAuthentication {
            config,
            origin,
            provider_origin: self.provider_base.clone(),
            http: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(5))
                .build()?,
        });
        Ok(self)
    }

    /// Authenticate the signed original subject; never substitute a connection/billing owner.
    pub async fn verify_proxy_caller(&self, headers: &HeaderMap) -> CoreResult<VerifiedIdentity> {
        let proxy = self.proxy.as_ref().ok_or(CoreError::Unauthenticated)?;
        // Mixed channels must never confer browser confirmation or hide invalid credentials.
        if headers.contains_key(axum::http::header::AUTHORIZATION) {
            return Err(CoreError::Unauthenticated);
        }
        let assertion = token(headers, IDENTITY_HEADER)?;
        let delegation = token(headers, DELEGATION_HEADER)?;
        for token in [assertion, delegation] {
            let header =
                jsonwebtoken::decode_header(token).map_err(|_| CoreError::Unauthenticated)?;
            if header.typ.as_deref() != Some("JWT") {
                return Err(CoreError::Unauthenticated);
            }
        }
        let identity: Value = self.verify(assertion, &proxy.origin).await?;
        let delegated: Value = self.verify(delegation, &self.discovery.issuer).await?;
        let now = jsonwebtoken::get_current_timestamp();
        let subject = identifier(&identity["sub"])?;
        identifier(&identity["jti"])?;
        identifier(&delegated["jti"])?;
        if identity["aud"] != proxy.origin
            || identity["nyx_service_id"] != proxy.config.service_id
            || identity.get("token_type").is_some()
            || !time_valid(&identity, 60, now)
            || delegated["aud"] != self.discovery.issuer
            || delegated["sub"] != subject
            || delegated["token_type"] != "access"
            || delegated["delegated"] != true
            || delegated["delegation_origin"] != "service"
            || delegated["act"]["sub"] != proxy.config.service_slug
            || delegated["scope"] != "account:read"
            || delegated["sa"] == true
            || delegated["relay"] == true
            || delegated["assistant_forward"] == true
            || delegated.get("cnf").is_some()
            || !time_valid(&delegated, 300, now)
        {
            return Err(CoreError::Unauthenticated);
        }

        // These read-only calls reapply NyxID's live delegated/account and connection gates.
        // Responses and credentials remain request-local; no token is persisted or refreshed.
        let connection = proxy
            .read(
                &format!("/api/v1/keys/{}", proxy.config.service_id),
                delegation,
            )
            .await?;
        if connection["id"] != proxy.config.service_id
            || connection["slug"] != proxy.config.service_slug
            || !connection["endpoint_url"]
                .as_str()
                .and_then(|v| Url::parse(v).ok())
                .is_some_and(|u| {
                    u.origin().ascii_serialization() == proxy.origin
                        && u.path() == "/"
                        && u.username().is_empty()
                        && u.password().is_none()
                        && u.query().is_none()
                        && u.fragment().is_none()
                })
            || connection["source"] != "custom"
            || connection["service_type"] != "http"
            || connection["is_active"] != true
            || connection["credential_source"]["type"] != "org"
            || connection["credential_source"]["org_id"] != proxy.config.organization_id
            || connection["credential_source"]["allowed"] != true
            || connection["has_node_binding"] != false
            || !connection["node_id"].is_null()
            || !connection["catalog_service_id"].is_null()
            || !connection["catalog_service_slug"].is_null()
            || connection["auth_method"] != "none"
            || connection["credential_type"] != "none"
            || !connection["api_key_id"].is_null()
            || connection["forward_access_token"] != false
            || connection["inject_delegation_token"] != true
            || connection["delegation_token_scope"] != "account:read"
            || !matches!(
                connection["identity_propagation_mode"].as_str(),
                Some("jwt" | "both")
            )
            || connection["identity_jwt_audience"] != proxy.origin
        {
            return Err(CoreError::Unauthenticated);
        }
        let profile = proxy.read("/api/v1/users/me", delegation).await?;
        // Published proxy delegation omits `sa`; service-account subjects cannot be
        // authenticated online through this user endpoint. Do not map them to owners.
        if profile["id"] != subject
            || profile["is_active"] != true
            || profile["user_type"] != "person"
            || !time_valid(&identity, 60, jsonwebtoken::get_current_timestamp())
            || !time_valid(&delegated, 300, jsonwebtoken::get_current_timestamp())
        {
            return Err(CoreError::Unauthenticated);
        }
        Ok(VerifiedIdentity {
            subject: PersonId(subject.into()),
            name: None,
            email: None,
            picture: None,
        })
    }
}

impl ProxyAuthentication {
    async fn read(&self, path: &str, delegation: &str) -> CoreResult<Value> {
        let unavailable = || CoreError::Unavailable("NyxID caller verification unavailable".into());
        let mut response = self
            .http
            .get(self.provider_origin.join(path).map_err(|_| unavailable())?)
            .bearer_auth(delegation)
            .send()
            .await
            .map_err(|_| unavailable())?;
        match response.status().as_u16() {
            200 => {}
            400 | 401 | 403 | 404 => return Err(CoreError::Unauthenticated),
            _ => return Err(unavailable()),
        }
        if response.content_length().is_some_and(|n| n > 65_536) {
            return Err(unavailable());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| unavailable())? {
            if bytes.len() + chunk.len() > 65_536 {
                return Err(unavailable());
            }
            bytes.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&bytes).map_err(|_| unavailable())
    }
}
