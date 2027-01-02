//! Venue operator process. The member CLI and the model transport stay on
//! the trusted host; each Linux Codex process lives in its own short-lived Job.
mod bridge;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    io::Read,
    path::PathBuf,
    process::Stdio,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    time::{sleep, timeout},
};

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
fn hash(data: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(data))
}

async fn capture(mut command: Command, bytes: &[u8], max: usize) -> Result<Vec<u8>> {
    let mut child = command
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().context("input")?;
    let mut output = child.stdout.take().context("output")?.take(max as u64 + 1);
    let mut buf = Vec::new();
    timeout(Duration::from_secs(115), async {
        tokio::try_join!(
            async move {
                input.write_all(bytes).await?;
                input.shutdown().await
            },
            output.read_to_end(&mut buf)
        )?;
        ensure!(
            buf.len() <= max && child.wait().await?.success(),
            "operator transport unavailable"
        );
        Ok(buf)
    })
    .await?
}

async fn api(body: Option<Value>) -> Result<Value> {
    let mut cmd = Command::new(
        PathBuf::from(std::env::var_os("HOME").context("HOME")?).join(".cargo/bin/nyxid"),
    );
    cmd.args([
        "proxy",
        "request",
        "mathesis",
        "api/v1/staff/onprem-reviews",
        "--output",
        "json",
    ]);
    let data = if let Some(body) = body {
        cmd.args(["-m", "POST", "-d", "-"]);
        serde_json::to_vec(&body)?
    } else {
        vec![]
    };
    Ok(serde_json::from_slice(
        &capture(cmd, &data, 5_000_000).await?,
    )?)
}
struct Operator {
    url: reqwest::Url,
    model: String,
    auth: String,
    guest: Vec<u8>,
    http: reqwest::Client,
}

fn validate_request(raw: &[u8], model: &str, digest: &str) -> Result<()> {
    let value: Value = serde_json::from_slice(raw)?;
    let message = value["input"]
        .as_array()
        .and_then(|v| v.last())
        .context("missing prompt")?;
    ensure!(
        value["model"] == model
            && value["store"] == false
            && value["stream"] == true
            && value["previous_response_id"].is_null()
            && value["tools"].is_null()
            && message["role"] == "user"
            && message["content"].as_array().is_some_and(|c| c.len() == 1)
            && hash(
                message["content"][0]["text"]
                    .as_str()
                    .context("invalid prompt")?
            ) == digest,
        "Codex request did not match the admitted prompt"
    );
    Ok(())
}

impl Operator {
    async fn infer(&self, raw: Vec<u8>, digest: &str) -> Result<Vec<u8>> {
        validate_request(&raw, &self.model, digest)?;
        let mut response = self
            .http
            .post(self.url.clone())
            .bearer_auth(&self.auth)
            .header("Content-Type", "application/json")
            .header("Accept", "text/event-stream")
            .body(raw)
            .send()
            .await?;
        ensure!(
            response.status().is_success(),
            "inference refused ({})",
            response.status().as_u16()
        );
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(
                bytes.len() + chunk.len() <= 16_000_000,
                "response exceeds budget"
            );
            bytes.extend_from_slice(&chunk);
        }
        ensure!(
            bytes.split(|x| *x == b'\n').any(|line| line
                .strip_prefix(b"data: ")
                .and_then(|data| serde_json::from_slice::<Value>(data).ok())
                .is_some_and(|event| event["type"] == "response.completed"
                    && event["response"]["status"] == "completed"
                    && event["response"]["model"] == self.model)),
            "missing completed model response"
        );
        Ok(bytes)
    }

    async fn handle(&self, mut ticket: Value, smoke: Option<&str>) -> Result<()> {
        let deadline = ticket["deadline"].as_i64().context("deadline")?;
        ensure!(ticket["model"] == self.model, "unconfigured review model");
        let digest = ticket["input"].as_str().context("digest")?.to_owned();
        let name = format!(
            "mathesis-review-{}",
            &hash(ticket["key"].as_str().context("key")?)[..36]
        );
        let job = bridge::Job::open(&name, deadline, &self.guest, ticket["job"].as_str()).await?;
        if ticket["job"].is_null() {
            job.prepare(&self.guest).await?;
            let prompt = match smoke {
                Some(text) => text.to_string(),
                None => api(Some(json!({"ticket":ticket,"uid":job.uid}))).await?["prompt"]
                    .as_str()
                    .context("claim not confirmed")?
                    .to_owned(),
            };
            ensure!(hash(&prompt) == digest, "input digest mismatch");
            ticket["job"] = json!(job.uid);
            job.start(&prompt, &self.model).await?;
        }
        let request = job.request().await?;
        if let Some(request) = request {
            validate_request(&request, &self.model, &digest)?;
            if smoke.is_none() {
                ensure!(listed(&ticket).await?, "review superseded")
            }
            job.reserve().await?;
            eprintln!("review inference admitted");
            let response = self.infer(request, &digest).await?;
            job.respond(&response).await?;
        }
        let answer = job.answer().await?;
        if smoke.is_some() {
            let parsed: Value = serde_json::from_slice(&answer)?;
            ensure!(parsed == json!({"check":49}), "synthetic review mismatch");
        } else {
            let body =
                json!({"ticket":ticket,"uid":job.uid,"answer":std::str::from_utf8(&answer)?});
            ensure!(
                api(Some(body)).await?["received"] == true,
                "unconfirmed review receipt"
            );
        }
        job.finish().await?;
        eprintln!("review receipt verified, Job acknowledged");
        Ok(())
    }
}
async fn listed(ticket: &Value) -> Result<bool> {
    Ok(api(None)
        .await?
        .as_array()
        .context("queue unavailable")?
        .contains(ticket))
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mode = args.next().context("expected --serve or --smoke")?;
    let url = reqwest::Url::parse(&args.next().context("trusted HTTPS responses endpoint")?)?;
    ensure!(
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && url.path().ends_with("/responses"),
        "invalid operator endpoint"
    );
    let model = args.next().context("model")?;
    ensure!(
        !model.is_empty()
            && model
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
        "invalid model"
    );
    let guest = std::fs::read(args.next().context("Linux guest executable")?)?;
    ensure!(
        guest.starts_with(b"\x7fELF") && guest.len() < 1_000_000 && args.next().is_none(),
        "invalid guest"
    );
    let mut auth = String::new();
    std::io::stdin().take(4096).read_to_string(&mut auth)?;
    let auth = auth.trim().to_owned();
    ensure!(
        !auth.is_empty() && auth.len() < 4096,
        "expected model authorization on stdin"
    );
    let op = Arc::new(Operator {
        url,
        model,
        auth,
        guest,
        http: reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(3000))
            .build()?,
    });
    if mode == "--smoke" {
        let text = r#"Return exactly the JSON object {"check":49}, after checking the arithmetic 7 times 7. This is a synthetic Mathesis transport check. Use no tools."#;
        return op.handle(json!({"model":op.model,"key":format!("synthetic-{}",now()),"input":hash(text),"deadline":now()+900}),Some(text)).await;
    }
    ensure!(mode == "--serve", "invalid operation");
    let mut keys = HashSet::new();
    let mut active = tokio::task::JoinSet::new();
    loop {
        while let Some(status) = active.try_join_next() {
            keys.remove(&status?);
        }
        if let Ok(Value::Array(queue)) = api(None).await {
            for ticket in queue {
                if keys.len() >= 6 {
                    break;
                }
                let Some(key) = ticket["key"].as_str().map(String::from) else {
                    continue;
                };
                if !keys.insert(key.clone()) {
                    continue;
                }
                let op = op.clone();
                active.spawn(async move {
                    let seconds = ticket["deadline"].as_i64().unwrap_or(0) - now();
                    if seconds > 0
                        && !matches!(
                            timeout(Duration::from_secs(seconds as u64), op.handle(ticket, None))
                                .await,
                            Ok(Ok(()))
                        )
                    {
                        eprintln!("review transport interrupted; reconcile saved job");
                    }
                    key
                });
            }
        } else {
            eprintln!("operator queue unavailable");
        }
        sleep(Duration::from_secs(20)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn relay_checks_input_provider_and_storage() {
        let mut v = json!({"input":[{"role":"user","content":[{"text":"synthetic"}]}],"model":"test","stream":true,"store":false});
        let check = |v: &Value| {
            validate_request(&serde_json::to_vec(v).unwrap(), "test", &hash("synthetic")).is_ok()
        };
        assert!(check(&v));
        for (field, val) in [
            ("store", json!(true)),
            ("model", json!("unapproved")),
            ("previous_response_id", json!("other")),
            ("tools", json!([{}])),
        ] {
            let mut changed = v.clone();
            changed[field] = val;
            assert!(!check(&changed));
        }
        v["input"][0]["content"][0]["text"] = json!("changed");
        assert!(!check(&v));
    }
}
