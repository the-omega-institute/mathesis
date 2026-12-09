//! Typed CMA resource observations; eligibility is decided by the caller's domain.
use super::{Transport, TransportReply};
use crate::{ReviewError, ReviewResult};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct ProfilePin {
    pub id: String,
    pub revision: u64,
}
#[derive(Debug, Deserialize)]
struct Workspace {
    sandbox_id: String,
    status: String,
}
#[derive(Debug, Deserialize)]
struct Sandbox {
    owner: String,
    status: String,
    profile: ProfilePin,
    // Current CMA exposes the immutable instance setting even when its internal
    // profile is not independently readable. Older servers omit this field.
    model_access: Option<String>,
}
#[derive(Debug, Deserialize)]
struct Profile {
    content: ProfileContent,
}
#[derive(Debug, Deserialize)]
struct ProfileContent {
    model_access: String,
}
#[derive(Debug)]
pub struct WorkspaceFacts {
    pub sandbox_id: String,
    pub sandbox_profile: ProfilePin,
    pub owner: String,
    pub workspace_status: String,
    pub sandbox_status: String,
    pub model_access: String,
}
fn decode<T: serde::de::DeserializeOwned>(reply: TransportReply) -> ReviewResult<T> {
    serde_json::from_value(reply.json()?)
        .map_err(|_| ReviewError::Output("invalid CMA resource response".into()))
}
fn safe_id(id: &str) -> ReviewResult<()> {
    if id.is_empty()
        || id.len() > 200
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
    {
        return Err(ReviewError::Output(
            "invalid CMA resource identifier".into(),
        ));
    }
    Ok(())
}
pub async fn workspace_facts(
    transport: &dyn Transport,
    workspace: &str,
) -> ReviewResult<WorkspaceFacts> {
    safe_id(workspace)?;
    let w: Workspace = decode(
        transport
            .request("GET", &format!("api/v1/workspaces/{workspace}"), None, None)
            .await?,
    )?;
    safe_id(&w.sandbox_id)?;
    let s: Sandbox = decode(
        transport
            .request(
                "GET",
                &format!("api/v1/sandboxes/{}", w.sandbox_id),
                None,
                None,
            )
            .await?,
    )?;
    safe_id(&s.profile.id)?;
    if s.profile.revision == 0 {
        return Err(ReviewError::Output("invalid CMA profile revision".into()));
    }
    let model_access = match s.model_access {
        Some(access) => access,
        None => {
            let p: Profile = decode(
                transport
                    .request(
                        "GET",
                        &format!(
                            "api/v1/sandbox-profiles/{}/revisions/{}",
                            s.profile.id, s.profile.revision
                        ),
                        None,
                        None,
                    )
                    .await?,
            )?;
            p.content.model_access
        }
    };
    Ok(WorkspaceFacts {
        sandbox_id: w.sandbox_id,
        sandbox_profile: s.profile,
        owner: s.owner,
        workspace_status: w.status,
        sandbox_status: s.status,
        model_access,
    })
}

/// Current Agent Manager uses nested contexts; older carriers used flat IDs.
/// Contradictory aliases are refused rather than selecting another environment.
pub fn agent_lineage(value: &serde_json::Value) -> ReviewResult<(String, String)> {
    let select = |nested: &str, flat: &str| -> ReviewResult<String> {
        let a = value[nested]["id"].as_str();
        let b = value[flat].as_str();
        if a.zip(b).is_some_and(|(a, b)| a != b) {
            return Err(ReviewError::Output(
                "contradictory CMA agent lineage".into(),
            ));
        }
        let id = a
            .or(b)
            .ok_or_else(|| ReviewError::Output("missing CMA agent lineage".into()))?;
        safe_id(id)?;
        Ok(id.into())
    };
    Ok((
        select("workspace", "workspace_id")?,
        select("sandbox", "sandbox_id")?,
    ))
}
/// Published profile revisions and Agent Manager inline profiles have distinct
/// wire schemas. Preserve all representable settings; refuse unsupported ones.
pub async fn inline_agent_profile(
    transport: &dyn Transport,
    pin: &serde_json::Value,
) -> ReviewResult<serde_json::Value> {
    use serde_json::json;
    let Some(id) = pin["id"].as_str() else {
        return Ok(pin.clone());
    };
    safe_id(id)?;
    let revision = pin["revision"]
        .as_u64()
        .filter(|r| *r > 0)
        .ok_or_else(|| ReviewError::Output("invalid published profile revision".into()))?;
    let value = transport
        .request(
            "GET",
            &format!("api/v1/agent-profiles/{id}/revisions/{revision}"),
            None,
            None,
        )
        .await?
        .json()?;
    if value["profile_id"] != id || value["revision"] != revision {
        return Err(ReviewError::Output(
            "published profile revision readback mismatch".into(),
        ));
    }
    let content = &value["content"];
    if content["isolated_agent"] == true {
        return Err(ReviewError::Output("published isolated_agent setting cannot be represented by CMA inline lifecycle; configure an eligible inline workspace profile".into()));
    }
    let effort = content["thinking_effort"]
        .as_str()
        .filter(|v| matches!(*v, "minimal" | "low" | "medium" | "high" | "x_high"))
        .ok_or_else(|| ReviewError::Output("unsupported published reasoning effort".into()))?;
    let permission = content["permission_level"]
        .as_str()
        .filter(|v| matches!(*v, "guarded" | "autonomous"))
        .ok_or_else(|| ReviewError::Output("unsupported published permission level".into()))?;
    let skills = content["skills"]
        .as_array()
        .ok_or_else(|| ReviewError::Output("invalid published skill selection".into()))?
        .iter()
        .map(|s| {
            if s["source"] != "ornn" || !s["id"].is_string() {
                return Err(ReviewError::Output(
                    "unsupported published skill source".into(),
                ));
            }
            Ok(json!({"id":s["id"],"version":s["version"]}))
        })
        .collect::<ReviewResult<Vec<_>>>()?;
    Ok(
        json!({"model":content["model"],"reasoning_effort":effort,"permission_mode":permission,"skills":skills,"system_prompt":content["system_prompt"]}),
    )
}
#[cfg(test)]
mod workspace_tests {
    use super::*;
    use serde_json::json;
    struct Revision(serde_json::Value);
    #[async_trait::async_trait]
    impl Transport for Revision {
        async fn request(
            &self,
            method: &str,
            path: &str,
            _: Option<serde_json::Value>,
            _: Option<&str>,
        ) -> ReviewResult<TransportReply> {
            assert_eq!(method, "GET");
            assert_eq!(path, "api/v1/agent-profiles/agp_source/revisions/2");
            Ok(TransportReply {
                status: 200,
                body: self.0.to_string(),
                response_id: None,
            })
        }
    }
    #[tokio::test]
    async fn source_shaped_profile_and_nested_agent_contexts_map_without_silent_loss() {
        assert_eq!(
            agent_lineage(&json!({"workspace":{"id":"wks_source"},"sandbox":{"id":"sbx_source"}}))
                .unwrap(),
            ("wks_source".into(), "sbx_source".into())
        );
        assert!(agent_lineage(&json!({"workspace":{"id":"wks_a"},"workspace_id":"wks_foreign","sandbox":{"id":"sbx_a"}})).is_err());
        let mut source = json!({"profile_id":"agp_source","revision":2,"content":{"model":"fixture","thinking_effort":"high","permission_level":"guarded","skills":[{"source":"ornn","id":"skill_fixture","version":"1"}],"system_prompt":"Retain exact instructions","isolated_agent":false}});
        let p = inline_agent_profile(
            &Revision(source.clone()),
            &json!({"id":"agp_source","revision":2}),
        )
        .await
        .unwrap();
        assert_eq!(
            p,
            json!({"model":"fixture","reasoning_effort":"high","permission_mode":"guarded","skills":[{"id":"skill_fixture","version":"1"}],"system_prompt":"Retain exact instructions"})
        );
        source["content"]["isolated_agent"] = json!(true);
        assert!(
            inline_agent_profile(&Revision(source), &json!({"id":"agp_source","revision":2}))
                .await
                .is_err()
        );
    }
}
