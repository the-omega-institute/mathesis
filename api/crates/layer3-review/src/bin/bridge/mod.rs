use super::*;

const IMAGE: &str = "docker.m.daocloud.io/busybox@sha256:5b0da975d434fb4475a57a353c505122dffbe8b066b7414a3a4391e20bc41028";
const LABEL: &str = "mathesis-review";
const BOOT: &str = r#"umask 077
trap 'rm -rf /work/*' EXIT
wget -q -T 120 -O codex.tgz https://registry.npmjs.org/@openai/codex/-/codex-0.180.0-linux-x64.tgz
echo '237ce4730665925c4d49d870daf3a26605a24fdc60987abc939c47085ab44571  codex.tgz' | sha256sum -c - >/dev/null
tar -xzOf codex.tgz package/vendor/x86_64-unknown-linux-musl/bin/codex >codex
rm codex.tgz
chmod 500 codex
touch installed
until test -f ready; do sleep 1; done
echo 'GUEST_DIGEST  guest' | sha256sum -c - >/dev/null
./guest || exit 1
rm -rf prompt model home temp scratch request response codex guest
until test -f received; do sleep 1; done"#;

fn manifest(name: &str, seconds: i64, digest: &str) -> Value {
    let labels = json!({"app.kubernetes.io/name":LABEL});
    json!({"apiVersion":"batch/v1","kind":"Job","metadata":{"namespace":"default","name":name,"labels":labels},
    "spec":{"activeDeadlineSeconds":seconds,"ttlSecondsAfterFinished":60,"backoffLimit":0,
    "template":{"metadata":{"labels":labels},"spec":{
        "restartPolicy":"Never","automountServiceAccountToken":false,"enableServiceLinks":false,
        "nodeSelector":{"kubernetes.io/os":"linux","kubernetes.io/arch":"amd64"},
        "securityContext":{"runAsNonRoot":true,"runAsUser":1000,"runAsGroup":1000,"seccompProfile":{"type":"RuntimeDefault"}},
        "volumes":[{"name":"work","emptyDir":{"medium":"Memory","sizeLimit":"768Mi"}}],
        "containers":[{"name":"review","image":IMAGE,"imagePullPolicy":"IfNotPresent",
            "workingDir":"/work","volumeMounts":[{"name":"work","mountPath":"/work"}],
            "securityContext":{"allowPrivilegeEscalation":false,"readOnlyRootFilesystem":true,"capabilities":{"drop":["ALL"]}},
            "resources":{"requests":{"cpu":"100m","memory":"512Mi"},"limits":{"cpu":"1","memory":"1Gi"}},
            "command":["/bin/sh","-ec"],"args":[BOOT.replace("GUEST_DIGEST",digest)]}]
    }}}})
}

async fn kube(args: &[&str], data: &[u8], max: usize) -> Result<Vec<u8>> {
    let mut cmd = Command::new(
        PathBuf::from(std::env::var_os("HOME").context("HOME")?)
            .join(".local/bin/agent-runtime-k8s"),
    );
    cmd.env_clear();
    for key in ["HOME", "USER", "PATH", "TMPDIR", "LANG"] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    cmd.args(["kubectl", "-n", "default", "--request-timeout=95s"])
        .args(args);
    capture(cmd, data, max).await
}

pub(super) struct Job {
    pub uid: String,
    pod: String,
}
impl Job {
    pub async fn open(name: &str, deadline: i64, guest: &[u8], uid: Option<&str>) -> Result<Self> {
        let digest = hash(guest);
        let expected = manifest(name, (deadline - now()).clamp(1, 3600), &digest);
        let mut bytes = kube(
            &["get", "job", name, "--ignore-not-found", "-o", "json"],
            &[],
            100_000,
        )
        .await?;
        if bytes.is_empty() {
            ensure!(uid.is_none(), "admitted Job missing, refusing to recreate");
            let data = serde_json::to_vec(&expected)?;
            kube(
                &["create", "--dry-run=server", "-f", "-", "-o", "name"],
                &data,
                512,
            )
            .await?;
            bytes = kube(&["create", "-f", "-", "-o", "json"], &data, 100_000).await?;
        }
        let job: Value = serde_json::from_slice(&bytes)?;
        let identity = job["metadata"]["uid"].as_str().context("missing Job UID")?;
        ensure!(
            uid.is_none_or(|u| u == identity)
                && job["metadata"]["labels"]["app.kubernetes.io/name"] == LABEL
                && job["metadata"]["name"] == name
                && job["spec"]["backoffLimit"] == 0
                && job["spec"]["ttlSecondsAfterFinished"] == 60
                && job["status"]["failed"].is_null()
                && job["status"]["succeeded"].is_null(),
            "job identity or state changed"
        );
        let selector = format!("batch.kubernetes.io/controller-uid={identity}");
        for _ in 0..20 {
            let pods: Value = serde_json::from_slice(
                &kube(
                    &["get", "pods", "-l", &selector, "-o", "json"],
                    &[],
                    200_000,
                )
                .await?,
            )?;
            let items = pods["items"].as_array().context("missing pod list")?;
            ensure!(items.len() <= 1, "ambiguous Job");
            if let Some(pod) = items.first() {
                let spec = &pod["spec"];
                let container = &spec["containers"][0];
                ensure!(
                    pod["metadata"]["ownerReferences"][0]["uid"] == identity
                        && spec["automountServiceAccountToken"] == false
                        && spec["containers"].as_array().is_some_and(|c| c.len() == 1)
                        && spec["volumes"][0]["emptyDir"]["medium"] == "Memory"
                        && spec["volumes"].as_array().is_some_and(|v| v.len() == 1)
                        && container["image"] == IMAGE
                        && container["command"] == json!(["/bin/sh", "-ec"])
                        && container["args"]
                            == expected["spec"]["template"]["spec"]["containers"][0]["args"]
                        && container["securityContext"]["readOnlyRootFilesystem"] == true,
                    "review pod differs from admission"
                );
                if pod["status"]["phase"] == "Running" {
                    return Ok(Self {
                        uid: identity.into(),
                        pod: pod["metadata"]["name"].as_str().context("pod name")?.into(),
                    });
                }
                ensure!(
                    pod["status"]["phase"] == "Pending",
                    "job completed without available receipt"
                );
            }
            sleep(Duration::from_secs(3)).await;
        }
        anyhow::bail!("pending job")
    }
    async fn exec(&self, cmd: &str, data: &[u8], max: usize) -> Result<Vec<u8>> {
        kube(
            &[
                "exec", "-i", &self.pod, "-c", "review", "--", "sh", "-ec", cmd,
            ],
            data,
            max,
        )
        .await
    }
    async fn upload(&self, file: &str, data: &[u8]) -> Result<()> {
        // Ignore orphaned partial streams. Only atomically installed, hashed
        // bytes may release a model request or answer.
        let tag = hash(data);
        let parts = data.chunks(768 * 1024);
        let mut names = Vec::new();
        for (i, part) in parts.enumerate() {
            let name = format!("{file}-{i}");
            let cmd = format!(
                "cat > {name}.part; echo '{}  {name}.part' | sha256sum -c - >/dev/null; mv {name}.part {name}",
                hash(part)
            );
            self.exec(&cmd, part, 0).await?;
            names.push(name);
        }
        let names = names.join(" ");
        ensure!(!names.is_empty(), "missing input");
        self.exec(&format!("cat {names} > {file}.tmp; echo '{tag}  {file}.tmp' | sha256sum -c - >/dev/null; mv {file}.tmp {file}; rm {names}"),&[],0).await?;
        Ok(())
    }
    pub async fn prepare(&self, guest: &[u8]) -> Result<()> {
        for _ in 0..12 {
            if self.exec("for i in $(seq 1 40); do if test -f installed; then echo ok; exit; fi; sleep 1; done",&[],8).await?==b"ok\n"{self.upload("guest",guest).await?;return Ok(())}
        }
        anyhow::bail!("guest not ready")
    }
    pub async fn start(&self, prompt: &str, model: &str) -> Result<()> {
        self.upload("prompt", prompt.as_bytes()).await?;
        self.exec(
            "chmod 500 guest; cat > model; mkdir started; touch ready",
            model.as_bytes(),
            0,
        )
        .await?;
        Ok(())
    }
    pub async fn request(&self) -> Result<Option<Vec<u8>>> {
        let bytes=self.exec("for i in $(seq 1 45); do if test -d reserved || test -f result; then exit 0; fi; if test -f request; then cat request; exit; fi; sleep 1; done; exit 1",&[],8_000_000).await?;
        Ok((!bytes.is_empty()).then_some(bytes))
    }
    pub async fn reserve(&self) -> Result<()> {
        self.exec("mkdir reserved", &[], 0).await?;
        Ok(())
    }
    pub async fn respond(&self, bytes: &[u8]) -> Result<()> {
        self.upload("response", bytes).await
    }
    pub async fn answer(&self) -> Result<Vec<u8>> {
        let data=self.exec("for i in $(seq 1 65); do if test -f result; then sha256sum result; cat result; exit; fi; sleep 1; done; exit 1",&[],2_000_128).await?;
        let (header, body) = data.split_at_checked(73).context("short result")?;
        ensure!(
            !body.is_empty() && header == format!("{}  result\n", hash(body)).as_bytes(),
            "corrupt result"
        );
        Ok(body.into())
    }
    pub async fn finish(&self) -> Result<()> {
        self.exec("touch received", &[], 0).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ephemeral_job_has_no_authority_or_restarts() {
        let m = manifest("mathesis-review-test", 90, "test");
        let p = &m["spec"]["template"]["spec"];
        assert_eq!(p["automountServiceAccountToken"], false);
        assert_eq!(p["volumes"][0]["emptyDir"]["medium"], "Memory");
        assert_eq!(p["restartPolicy"], "Never");
        assert_eq!(m["spec"]["backoffLimit"], 0);
        assert_eq!(m["spec"]["ttlSecondsAfterFinished"], 60);
    }
}
