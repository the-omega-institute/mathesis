//! Exact image provenance and a scoped, optimistic Web-only deployment.
use super::*;
const IMAGE: &str = "ghcr.io/the-omega-institute/mathesis-web@sha256:";
const CD: &str = "https://api.nyxid.ai/api/v1/proxy/s/mathesis-display-deploy/api/v1/projects/omega/apps/mathesis";
const ORG: &str = "58116a9d-3426-4b90-9e25-2154e34788e9";
const PUBLIC: &str = "https://mathesis-omega-research.apps.chrono-ai.fun/";
const REGISTRY: &str = "https://ghcr.io/v2/the-omega-institute/mathesis-web/manifests/";
const MANIFEST_CAP: usize = 1024 * 1024;
const OCI_INDEX: &str = "application/vnd.oci.image.index.v1+json";
const DOCKER_INDEX: &str = "application/vnd.docker.distribution.manifest.list.v2+json";
const OCI_MANIFEST: &str = "application/vnd.oci.image.manifest.v1+json";
const DOCKER_MANIFEST: &str = "application/vnd.docker.distribution.manifest.v2+json";
fn image(s: &str) -> bool {
    s.strip_prefix(IMAGE).is_some_and(|s| hex(s, 64))
}
pub fn validate_receipt(receipt: &Value, run: &Value, baseline: bool) -> Result<()> {
    let source = strval(&receipt["source_commit"])?;
    require(hex(source, 40), "invalid source identity")?;
    require(
        receipt["source_ref"] == "develop"
            || baseline && receipt["source_ref"] == format!("run-{}", &source[..12]),
        "invalid source identity",
    )?;
    let run_id = run["id"]
        .as_u64()
        .ok_or_else(|| msg("invalid publisher run"))?
        .to_string();
    require(
        receipt["workflow_run"].as_str() == Some(run_id.as_str())
            || receipt["workflow_run"].as_u64().map(|n| n.to_string()) == Some(run_id),
        "foreign image workflow receipt",
    )?;
    require(
        run["head_branch"] == "develop" && run["head_sha"] == source,
        "publisher workflow source does not match its receipt",
    )?;
    require(
        receipt["image"].as_str().is_some_and(image),
        "foreign or mutable Web image",
    )
}
pub fn validate_changes(files: &[Value]) -> Result<()> {
    let operational = [
        ".github/workflows/display-rollout.yml",
        ".github/workflows/display-monitor.yml",
        ".github/display-monitor.json",
        ".github/scripts/deploy_display.py",
        ".github/scripts/test_deploy_display.py",
        "sdk/operations/src/display.rs",
        "sdk/operations/src/lib.rs",
        "sdk/operations/src/main.rs",
        "sdk/operations/Cargo.toml",
        "sdk/operations/Cargo.lock",
    ];
    for file in files {
        for field in ["filename", "previous_filename"] {
            if let Some(path) = file[field].as_str() {
                require(
                    path.starts_with("web/src/") || operational.contains(&path),
                    "source delta includes changes outside display maintenance; use existing operator deployment path",
                )?;
            }
        }
    }
    Ok(())
}
pub fn desired_spec(before: &Value, image: &str) -> Result<Value> {
    require(
        before["project"] == "omega"
            && before["name"] == "mathesis"
            && before["owner_type"] == "org"
            && before["owner"] == ORG,
        "foreign CD application",
    )?;
    let mut spec = before["spec"].clone();
    spec["target_org_id"] = ORG.into();
    spec["services"]["web"]["image"] = image.into();
    for service in spec["services"]
        .as_object_mut()
        .ok_or_else(|| msg("missing service map"))?
        .values_mut()
    {
        service
            .as_object_mut()
            .ok_or_else(|| msg("invalid service"))?
            .remove("image_digest");
    }
    Ok(spec)
}
fn ready_images<'a>(status: &'a Value, observed: &Value) -> Option<Vec<&'a str>> {
    let web = &status["services"]["web"];
    let replicas = observed["spec"]["services"]["web"]["replicas"]
        .as_u64()
        .unwrap_or(1);
    let pods = web["pods"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter(|p| p["ready"] == true)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let ready = replicas > 0
        && observed["revision"].as_u64().is_some()
        && status["last_reconcile"]["ok"] == true
        && status["last_reconcile"]["revision"] == observed["revision"]
        && web["ready"].as_u64().unwrap_or(0) >= replicas
        && web["updated"].as_u64().unwrap_or(0) >= replicas
        && pods.len() as u64 >= replicas;
    ready.then(|| {
        pods.iter()
            .map(|p| p["app_container"]["image_id"].as_str())
            .collect()
    })?
}
pub fn web_ready(status: &Value, observed: &Value, image: &str) -> bool {
    ready_images(status, observed).is_some_and(|images| images.iter().all(|id| *id == image))
}
fn digest(v: &Value) -> Result<&str> {
    let d = strval(v)?;
    require(
        d.strip_prefix("sha256:").is_some_and(|s| hex(s, 64)),
        "invalid registry content digest",
    )?;
    Ok(d)
}
fn checked_manifest(raw: &[u8], expected: &str) -> Result<Value> {
    require(raw.len() <= MANIFEST_CAP, "registry manifest exceeds bound")?;
    require(
        format!("sha256:{}", sha256(raw)) == expected,
        "registry manifest content differs from requested digest",
    )?;
    let value: Value = serde_json::from_slice(raw)?;
    require(value["schemaVersion"] == 2, "unsupported registry schema")?;
    Ok(value)
}
// The publisher currently builds exactly linux/amd64. Attestation descriptors
// describe provenance, not runnable content; all other platform ambiguity fails.
fn runnable_manifest(e: &mut impl Effects, image_ref: &str) -> Result<String> {
    require(
        image(image_ref),
        "runtime Web image is outside registered repository",
    )?;
    let expected = image_ref.strip_prefix(IMAGE).expect("validated image");
    let expected = format!("sha256:{expected}");
    let mut value = checked_manifest(&e.manifest(image_ref)?, &expected)?;
    let mut content = expected;
    if [OCI_INDEX, DOCKER_INDEX].contains(&strval(&value["mediaType"])?) {
        let descriptors = array(&value["manifests"])?;
        require(
            !descriptors.is_empty() && descriptors.len() <= 16,
            "unsupported registry index inventory",
        )?;
        let mut runnable = vec![];
        for descriptor in descriptors {
            digest(&descriptor["digest"])?;
            require(
                [OCI_MANIFEST, DOCKER_MANIFEST].contains(&strval(&descriptor["mediaType"])?)
                    && descriptor["size"]
                        .as_u64()
                        .is_some_and(|n| n > 0 && n <= MANIFEST_CAP as u64),
                "unsupported registry descriptor",
            )?;
            if descriptor["annotations"]["vnd.docker.reference.type"] == "attestation-manifest"
                && descriptor["platform"]["os"] == "unknown"
                && descriptor["platform"]["architecture"] == "unknown"
            {
                continue;
            }
            require(
                descriptor["platform"]["os"] == "linux"
                    && descriptor["platform"]["architecture"] == "amd64"
                    && descriptor["platform"].get("variant").is_none(),
                "unsupported or ambiguous runnable Web platform",
            )?;
            runnable.push(descriptor);
        }
        require(runnable.len() == 1, "one runnable Web manifest is required")?;
        let descriptor = runnable[0];
        content = digest(&descriptor["digest"])?.into();
        let raw = e.manifest(&format!("{}{}", IMAGE.trim_end_matches("sha256:"), content))?;
        require(
            descriptor["size"].as_u64() == Some(raw.len() as u64),
            "registry descriptor size differs",
        )?;
        value = checked_manifest(&raw, &content)?;
    }
    require(
        [OCI_MANIFEST, DOCKER_MANIFEST].contains(&strval(&value["mediaType"])?)
            && !array(&value["layers"])?.is_empty(),
        "runnable Web content is not an image manifest",
    )?;
    digest(&value["config"]["digest"])?;
    for layer in array(&value["layers"])? {
        digest(&layer["digest"])?;
    }
    Ok(content)
}
fn verified_web_ready(
    e: &mut impl Effects,
    status: &Value,
    observed: &Value,
    desired: &str,
    content: &mut BTreeMap<String, String>,
) -> Result<bool> {
    let Some(images) = ready_images(status, observed) else {
        return Ok(false);
    };
    for runtime in images {
        if runtime == desired {
            continue;
        }
        for image_ref in [desired, runtime] {
            if !content.contains_key(image_ref) {
                content.insert(image_ref.into(), runnable_manifest(e, image_ref)?);
            }
        }
        if content[desired] != content[runtime] {
            return Ok(false);
        }
    }
    Ok(true)
}
pub trait Effects {
    fn github(&mut self, path: &str) -> Result<Value>;
    fn archive(&mut self, id: u64) -> Result<Vec<u8>>;
    fn manifest(&mut self, image_ref: &str) -> Result<Vec<u8>>;
    fn cd(
        &mut self,
        method: &str,
        spec: Option<&Value>,
        generation: Option<&Value>,
        status: bool,
    ) -> Result<Value>;
    fn public(&mut self) -> Result<()>;
    fn pause(&mut self);
}
struct Live;
impl Effects for Live {
    fn github(&mut self, path: &str) -> Result<Value> {
        gh(path)
    }
    fn archive(&mut self, id: u64) -> Result<Vec<u8>> {
        gh_zip(id)
    }
    fn manifest(&mut self, image_ref: &str) -> Result<Vec<u8>> {
        require(image(image_ref), "foreign registry image")?;
        // Read only the fixed repository. Credentials and the pull token stay
        // in memory; redirects are disabled by http(), including for auth.
        let credential = command("gh", &["auth".into(), "token".into()])?;
        let credential = std::str::from_utf8(&credential)
            .map_err(|_| msg("invalid GitHub credential"))?
            .trim();
        let auth = http()?
            .get("https://ghcr.io/token")
            .query(&[
                ("service", "ghcr.io"),
                ("scope", "repository:the-omega-institute/mathesis-web:pull"),
            ])
            .basic_auth("token", Some(credential))
            .send()?;
        let auth: Value = serde_json::from_slice(&manifest_bytes(auth)?)?;
        let token = strval(&auth["token"])?;
        let reference = image_ref
            .strip_prefix(IMAGE.trim_end_matches("sha256:"))
            .expect("validated image");
        manifest_bytes(
            http()?
                .get(format!("{REGISTRY}{reference}"))
                .bearer_auth(token)
                .header(
                    "Accept",
                    format!("{OCI_INDEX}, {DOCKER_INDEX}, {OCI_MANIFEST}, {DOCKER_MANIFEST}"),
                )
                .send()?,
        )
    }
    fn cd(
        &mut self,
        method: &str,
        spec: Option<&Value>,
        generation: Option<&Value>,
        status: bool,
    ) -> Result<Value> {
        let key = std::env::var("NYXID_MATHESIS_DEPLOY_KEY")
            .map_err(|_| msg("deployment credential is not configured"))?;
        require(
            !key.is_empty() && !key.chars().any(char::is_whitespace),
            "invalid deployment credential",
        )?;
        let url = format!("{CD}{}?org_id={ORG}", if status { "/status" } else { "" });
        let mut req = http()?
            .request(method.parse().map_err(|_| msg("invalid CD method"))?, url)
            .bearer_auth(key)
            .header("User-Agent", "mathesis-display-rollout");
        if let Some(g) = generation {
            let g = g
                .as_u64()
                .ok_or_else(|| msg("missing optimistic generation"))?;
            req = req.header("If-Match", g.to_string());
        }
        if let Some(spec) = spec {
            req = req.json(spec);
        }
        let response=req.send().map_err(|_|msg("CD request outcome is uncertain; recover by reading the original application before retrying"))?;
        Ok(serde_json::from_slice(&bytes(response)?)?)
    }
    fn public(&mut self) -> Result<()> {
        let response = http()?
            .get(PUBLIC)
            .header("User-Agent", "mathesis-paper-factory-verification")
            .header("Accept", "text/html")
            .send()?;
        require(
            response.status().as_u16() == 200,
            "public Web readback failed",
        )?;
        let mut b = vec![];
        response.take(1024 * 1024).read_to_end(&mut b)?;
        require(
            String::from_utf8_lossy(&b)
                .to_ascii_lowercase()
                .contains("<html"),
            "public Web readback failed",
        )
    }
    fn pause(&mut self) {
        std::thread::sleep(Duration::from_secs(5));
    }
}
fn manifest_bytes(response: reqwest::blocking::Response) -> Result<Vec<u8>> {
    require(
        response.status().is_success(),
        &format!(
            "registry content verification returned HTTP {}",
            response.status().as_u16()
        ),
    )?;
    let mut raw = vec![];
    response
        .take(MANIFEST_CAP as u64 + 1)
        .read_to_end(&mut raw)?;
    require(raw.len() <= MANIFEST_CAP, "registry manifest exceeds bound")?;
    Ok(raw)
}
fn receipt(e: &mut impl Effects, asset: &Value) -> Result<Value> {
    require(
        asset["size_in_bytes"]
            .as_u64()
            .is_some_and(|s| s <= CAP as u64),
        "receipt artifact exceeds bound",
    )?;
    let raw = e.archive(
        asset["id"]
            .as_u64()
            .ok_or_else(|| msg("missing artifact ID"))?,
    )?;
    // Older retained image artifacts did not expose digest. When present it must match.
    if let Some(d) = asset["digest"].as_str() {
        require(
            d == format!("sha256:{}", sha256(&raw)),
            "image receipt archive checksum differs",
        )?;
    }
    Ok(serde_json::from_slice(&zip_file(&raw, "web.json")?)?)
}
pub fn prepare_with(e: &mut impl Effects, run_id: &str) -> Result<Value> {
    require(
        run_id.parse::<u64>().is_ok_and(|n| n > 0),
        "positive image workflow run ID required",
    )?;
    let run = e.github(&format!("actions/runs/{run_id}"))?;
    require(
        run["path"] == ".github/workflows/publish-images.yml"
            && run["status"] == "completed"
            && run["conclusion"] == "success",
        "image publication has not succeeded",
    )?;
    let assets = e.github(&format!("actions/runs/{run_id}/artifacts?per_page=100"))?;
    let assets = array(&assets["artifacts"])?
        .iter()
        .filter(|a| {
            a["name"]
                .as_str()
                .is_some_and(|s| s.starts_with("mathesis-app-image-receipts-"))
                && a["expired"] == false
        })
        .collect::<Vec<_>>();
    require(
        assets.len() == 1,
        "one live immutable app image receipt is required",
    )?;
    let mut receipt = receipt(e, assets[0])?;
    validate_receipt(&receipt, &run, false)?;
    let source = strval(&receipt["source_commit"])?;
    let runs = e.github(&format!(
        "actions/workflows/ci.yml/runs?head_sha={source}&event=push&status=success&per_page=100"
    ))?;
    require(
        array(&runs["workflow_runs"])?.iter().any(|r| {
            r["head_sha"] == source
                && r["head_branch"] == "develop"
                && r["conclusion"] == "success"
                && r["event"] == "push"
                && r["path"] == ".github/workflows/ci.yml"
        }),
        "successful push CI for exact source is required",
    )?;
    receipt["image_run_id"] = run_id.into();
    Ok(receipt)
}
pub fn prepare(run_id: &str) -> Result<Value> {
    prepare_with(&mut Live, run_id)
}
fn image_revision(e: &mut impl Effects, image_ref: &str) -> Result<String> {
    require(
        image(image_ref),
        "current Web image is outside registered repository",
    )?;
    let runs = e.github("actions/workflows/publish-images.yml/runs?status=success&per_page=50")?;
    for run in array(&runs["workflow_runs"])? {
        if run["path"] != ".github/workflows/publish-images.yml" {
            continue;
        }
        let id = run["id"].as_u64().ok_or_else(|| msg("missing image run"))?;
        let assets = e.github(&format!("actions/runs/{id}/artifacts?per_page=100"))?;
        for asset in array(&assets["artifacts"])? {
            if !asset["name"]
                .as_str()
                .is_some_and(|s| s.starts_with("mathesis-app-image-receipts-"))
                || asset["expired"] != false
            {
                continue;
            }
            let receipt = receipt(e, asset)?;
            if receipt["image"] == image_ref {
                validate_receipt(&receipt, run, true)?;
                return Ok(strval(&receipt["source_commit"])?.into());
            }
        }
    }
    Err(msg(
        "deployed Web digest has no retained publisher receipt; reconcile original source before rollout",
    ))
}
pub fn apply_with(e: &mut impl Effects, plan: &Value, dry_run: bool) -> Result<Value> {
    require(
        prepare_with(e, strval(&plan["image_run_id"])?)? == *plan,
        "image/source plan changed",
    )?;
    let before = e.cd("GET", None, None, false)?;
    let current = strval(&before["spec"]["services"]["web"]["image"])?;
    let image = strval(&plan["image"])?;
    if current != image {
        require(
            e.github("git/ref/heads/develop")?["object"]["sha"] == plan["source_commit"],
            "newer default-branch work exists; refuse stale deployment",
        )?;
    }
    let baseline = image_revision(e, current)?;
    let comparison = e.github(&format!(
        "compare/{baseline}...{}",
        strval(&plan["source_commit"])?
    ))?;
    require(
        ["ahead", "identical"].contains(&comparison["status"].as_str().unwrap_or_default()),
        "source is not a descendant of deployed Web version",
    )?;
    let files = array(&comparison["files"])?;
    require(files.len() < 300, "source delta exceeds API coverage")?;
    validate_changes(files)?;
    if dry_run {
        return Ok(
            json!({"state":"validated","image":image,"source_commit":plan["source_commit"],"generation":before["generation"]}),
        );
    }
    if current != image {
        e.cd(
            "PUT",
            Some(&desired_spec(&before, image)?),
            Some(&before["generation"]),
            false,
        )?;
    }
    let mut content = BTreeMap::new();
    for _ in 0..24 {
        let observed = e.cd("GET", None, None, false)?;
        require(
            observed["spec"]["services"]["web"]["image"] == image,
            "a concurrent operator changed Web image",
        )?;
        for (name, service) in before["spec"]["services"]
            .as_object()
            .ok_or_else(|| msg("missing services"))?
        {
            if name != "web" {
                require(
                    observed["spec"]["services"][name] == *service,
                    "another service changed during Web rollout",
                )?;
            }
        }
        let status = e.cd("GET", None, None, true)?;
        if verified_web_ready(e, &status, &observed, image, &mut content)? {
            e.public()?;
            return Ok(
                json!({"state":"deployed","image":image,"source_commit":plan["source_commit"],"generation":observed["generation"],"verified_runtime_manifests":content}),
            );
        }
        e.pause();
    }
    Err(msg(
        "Web rollout has not become ready; preserve image and inspect original deployment",
    ))
}
pub fn apply(plan: &Value, dry_run: bool) -> Result<Value> {
    apply_with(&mut Live, plan, dry_run)
}
fn env(name: &str) -> Result<String> {
    std::env::var(name).map_err(|_| msg(format!("missing publisher input {name}")))
}
pub fn image_receipts(a: &Args) -> Result<()> {
    a.allowed(&["output", "kind"], &[], 0)?;
    let output = Path::new(a.get("output")?);
    let commit = env("SOURCE_COMMIT")?;
    require(hex(&commit, 40), "invalid image source revision")?;
    let common = json!({"source_commit":commit,"source_ref":env("SOURCE_REF")?,"workflow_run":env("GITHUB_RUN_ID")?});
    let owner = env("GITHUB_REPOSITORY_OWNER")?;
    let mut records = vec![];
    match a.get("kind")? {
        "app" => {
            for service in ["web", "api"] {
                let d = env(&format!("{}_DIGEST", service.to_uppercase()))?;
                require(
                    d.strip_prefix("sha256:").is_some_and(|s| hex(s, 64)),
                    "invalid published image digest",
                )?;
                let mut value = common.clone();
                value["image"] = format!("ghcr.io/{owner}/mathesis-{service}@{d}").into();
                records.push((service, value));
            }
        }
        "verifier" => {
            let lean = env("LEAN_IMAGE")?;
            let mut value = common.clone();
            value["image"] = lean.clone().into();
            value["pin"] = env("LEAN_PIN")?.into();
            records.push(("lean", value));
            let d = env("VERIFIER_DIGEST")?;
            require(
                d.strip_prefix("sha256:").is_some_and(|s| hex(s, 64)),
                "invalid verifier digest",
            )?;
            let mut value = common;
            value["image"] = format!("ghcr.io/{owner}/mathesis-verifier@{d}").into();
            value["lean_image"] = lean.into();
            records.push(("verifier", value));
        }
        _ => return Err(msg("image receipt kind must be app or verifier")),
    }
    for (service, value) in records {
        write_json(&output.join(format!("{service}.json")), &value)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_publisher_and_baseline_receipts() {
        let receipt = json!({"source_ref":"develop","source_commit":"a".repeat(40),"workflow_run":"12","image":format!("{IMAGE}{}","b".repeat(64))});
        let run = json!({"id":12,"head_branch":"develop","head_sha":"a".repeat(40)});
        validate_receipt(&receipt, &run, false).unwrap();
        for field in ["source_ref", "source_commit", "workflow_run", "image"] {
            let mut bad = receipt.clone();
            bad[field] = "foreign".into();
            assert!(validate_receipt(&bad, &run, false).is_err());
        }
        let mut manual = receipt;
        manual["source_ref"] = format!("run-{}", "a".repeat(12)).into();
        validate_receipt(&manual, &run, true).unwrap();
        assert!(validate_receipt(&manual, &run, false).is_err());
    }
    #[test]
    fn source_scope_covers_rename_origins() {
        validate_changes(&[json!({"filename":"web/src/Page.tsx"})]).unwrap();
        for path in [
            "api/main.rs",
            "web/package.json",
            "infra/api/deployment.yaml",
            ".github/workflows/ci.yml",
        ] {
            assert!(
                validate_changes(&[json!({"filename":"web/src/New.tsx","previous_filename":path})])
                    .is_err()
            );
        }
    }
    #[test]
    fn spec_preserves_original_and_non_web_state() {
        let before = json!({"project":"omega","name":"mathesis","owner_type":"org","owner":ORG,"spec":{"addons":{"mongodb":{"enabled":true}},"services":{"web":{"image":"old","image_digest":"computed","replicas":2},"worker":{"image":"same","image_digest":"computed","env":{"SECRET":"preserved"}}}}});
        let original = before.clone();
        let after = desired_spec(&before, "new").unwrap();
        assert_eq!(before, original);
        assert_eq!(after["target_org_id"], ORG);
        assert_eq!(after["services"]["worker"]["image"], "same");
        assert_eq!(
            after["services"]["worker"]["env"],
            before["spec"]["services"]["worker"]["env"]
        );
        assert!(after["services"]["worker"].get("image_digest").is_none());
    }
    #[test]
    fn old_ready_pods_cannot_confirm_new_revision() {
        let observed = json!({"revision":7,"spec":{"services":{"web":{"replicas":1}}}});
        let mut status = json!({"last_reconcile":{"ok":true,"revision":7},"services":{"web":{"ready":1,"updated":1,"pods":[{"ready":true,"app_container":{"image_id":"new"}}]}}});
        assert!(web_ready(&status, &observed, "new"));
        status["last_reconcile"]["revision"] = 6.into();
        assert!(!web_ready(&status, &observed, "new"));
        status["last_reconcile"]["revision"] = 7.into();
        status["services"]["web"]["pods"][0]["app_container"]["image_id"] = "old".into();
        assert!(!web_ready(&status, &observed, "new"));
        status["services"]["web"]["pods"][0]["app_container"]["image_id"] = "new".into();
        status["last_reconcile"]
            .as_object_mut()
            .unwrap()
            .remove("revision");
        let mut unknown = observed.clone();
        unknown.as_object_mut().unwrap().remove("revision");
        assert!(!web_ready(&status, &unknown, "new"));
    }
}

#[cfg(test)]
mod recovery_tests {
    use super::*;
    use std::io::Write;
    struct Mock {
        image: String,
        source: String,
        current: String,
        head: String,
        before: Value,
        puts: usize,
        uncertain: bool,
        public_reads: usize,
        ready: bool,
        runtime: Option<String>,
        manifests: BTreeMap<String, Vec<u8>>,
        registry_reads: usize,
        public_ok: bool,
        concurrent_change: Option<&'static str>,
        app_reads: usize,
    }
    impl Mock {
        fn new(completed: bool) -> Self {
            let image = format!("{IMAGE}{}", "b".repeat(64));
            let source = "b".repeat(40);
            let current = if completed {
                image.clone()
            } else {
                format!("{IMAGE}{}", "a".repeat(64))
            };
            let before = json!({"project":"omega","name":"mathesis","owner_type":"org","owner":ORG,"generation":3,"revision":7,"spec":{"services":{"web":{"image":current,"replicas":1},"worker":{"image":"unchanged","env":{"PRIVATE":"preserved"}}}}});
            Self {
                image,
                source: source.clone(),
                current,
                head: source,
                before,
                puts: 0,
                uncertain: false,
                public_reads: 0,
                ready: true,
                runtime: None,
                manifests: BTreeMap::new(),
                registry_reads: 0,
                public_ok: true,
                concurrent_change: None,
                app_reads: 0,
            }
        }
        fn plan(&self) -> Value {
            json!({"source_ref":"develop","source_commit":self.source,"workflow_run":"12","image":self.image,"image_run_id":"12"})
        }
        fn run(&self, id: u64) -> Value {
            json!({"id":id,"head_branch":"develop","head_sha":if id==12{self.source.clone()}else{"a".repeat(40)},"path":".github/workflows/publish-images.yml","status":"completed","conclusion":"success"})
        }
    }
    impl Effects for Mock {
        fn github(&mut self, path: &str) -> Result<Value> {
            Ok(if path == "actions/runs/12" {
                self.run(12)
            } else if path.starts_with("actions/runs/") && path.contains("/artifacts?") {
                json!({"artifacts":[{"id":if path.starts_with("actions/runs/12/"){12}else{11},"name":"mathesis-app-image-receipts-unique","expired":false,"size_in_bytes":4096}]})
            } else if path.starts_with("actions/workflows/ci.yml/runs?") {
                json!({"workflow_runs":[{"head_sha":self.source,"head_branch":"develop","conclusion":"success","event":"push","path":".github/workflows/ci.yml"}]})
            } else if path == "git/ref/heads/develop" {
                json!({"object":{"sha":self.head}})
            } else if path == "actions/workflows/publish-images.yml/runs?status=success&per_page=50"
            {
                json!({"workflow_runs":[self.run(12),self.run(11)]})
            } else if path.starts_with("compare/") {
                json!({"status":"ahead","files":[{"filename":"web/src/pages/Home.tsx"}]})
            } else {
                return Err(msg(format!("unexpected test github path {path}")));
            })
        }
        fn archive(&mut self, id: u64) -> Result<Vec<u8>> {
            let receipt = if id == 12 {
                let mut v = self.plan();
                v.as_object_mut().unwrap().remove("image_run_id");
                v
            } else {
                json!({"source_ref":"develop","source_commit":"a".repeat(40),"workflow_run":"11","image":format!("{IMAGE}{}","a".repeat(64))})
            };
            let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
            z.start_file("web.json", zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(&serde_json::to_vec(&receipt).unwrap()).unwrap();
            Ok(z.finish().unwrap().into_inner())
        }
        fn manifest(&mut self, image_ref: &str) -> Result<Vec<u8>> {
            self.registry_reads += 1;
            self.manifests
                .get(image_ref)
                .cloned()
                .ok_or_else(|| msg("registry unavailable"))
        }
        fn cd(
            &mut self,
            method: &str,
            spec: Option<&Value>,
            generation: Option<&Value>,
            status: bool,
        ) -> Result<Value> {
            if method == "PUT" {
                self.puts += 1;
                assert_eq!(generation, Some(&json!(3)));
                assert_eq!(
                    spec.unwrap()["services"]["worker"],
                    self.before["spec"]["services"]["worker"]
                );
                if self.uncertain {
                    return Err(msg("uncertain update"));
                }
                self.current = self.image.clone();
                self.before["spec"]["services"]["web"]["image"] = self.image.clone().into();
                return Ok(json!({}));
            }
            if status {
                let count = self.before["spec"]["services"]["web"]["replicas"]
                    .as_u64()
                    .unwrap();
                let pods = (0..count).map(|_| json!({"ready":true,"app_container":{"image_id":self.runtime.as_ref().unwrap_or(&self.current)}})).collect::<Vec<_>>();
                return Ok(
                    json!({"last_reconcile":{"ok":self.ready,"revision":7},"services":{"web":{"ready":count,"updated":count,"pods":pods}}}),
                );
            }
            self.app_reads += 1;
            let mut observed = self.before.clone();
            if self.app_reads > 1
                && let Some(service) = self.concurrent_change
            {
                observed["spec"]["services"][service]["image"] = "concurrent".into();
            }
            Ok(observed)
        }
        fn public(&mut self) -> Result<()> {
            self.public_reads += 1;
            require(self.public_ok, "public readback unavailable")
        }
        fn pause(&mut self) {}
    }
    #[test]
    fn uncertain_update_is_never_blindly_retried() {
        let mut m = Mock::new(false);
        let plan = m.plan();
        m.uncertain = true;
        assert!(apply_with(&mut m, &plan, false).is_err());
        assert_eq!(m.puts, 1);
        assert_eq!(m.public_reads, 0);
    }
    #[test]
    fn already_completed_image_is_read_back_without_another_write() {
        let mut m = Mock::new(true);
        let plan = m.plan();
        assert_eq!(
            apply_with(&mut m, &plan, false).unwrap()["state"],
            "deployed"
        );
        assert_eq!((m.puts, m.public_reads), (0, 1));
        assert_eq!(m.registry_reads, 0);
    }
    #[test]
    fn dry_run_and_stale_plan_do_not_write() {
        let mut m = Mock::new(false);
        let plan = m.plan();
        assert_eq!(
            apply_with(&mut m, &plan, true).unwrap()["state"],
            "validated"
        );
        assert_eq!(m.puts, 0);
        m.head = "d".repeat(40);
        assert!(
            apply_with(&mut m, &plan, false)
                .unwrap_err()
                .to_string()
                .contains("stale")
        );
        assert_eq!(m.puts, 0);
        let mut bad = plan;
        bad["source_commit"] = "c".repeat(40).into();
        assert!(
            apply_with(&mut m, &bad, false)
                .unwrap_err()
                .to_string()
                .contains("plan changed")
        );
        assert_eq!(m.puts, 0);
    }
    #[test]
    fn successful_write_requires_controller_exact_pods_and_public_readback() {
        let mut m = Mock::new(false);
        let plan = m.plan();
        assert_eq!(
            apply_with(&mut m, &plan, false).unwrap()["state"],
            "deployed"
        );
        assert_eq!((m.puts, m.public_reads), (1, 1));
        let mut m = Mock::new(false);
        m.ready = false;
        let plan = m.plan();
        assert!(apply_with(&mut m, &plan, false).is_err());
        assert_eq!((m.puts, m.public_reads), (1, 0));
    }
    fn store(m: &mut Mock, value: &Value) -> String {
        let raw = serde_json::to_vec(value).unwrap();
        let image = format!("{IMAGE}{}", sha256(&raw));
        m.manifests.insert(image.clone(), raw);
        image
    }
    fn platform(m: &mut Mock, layer: char) -> String {
        store(
            m,
            &json!({"schemaVersion":2,"mediaType":OCI_MANIFEST,
            "config":{"digest":format!("sha256:{}", "c".repeat(64))},
            "layers":[{"digest":format!("sha256:{}",layer.to_string().repeat(64))}]}),
        )
    }
    fn index_value(m: &Mock, platform: &str, attestation: char) -> Value {
        json!({"schemaVersion":2,"mediaType":OCI_INDEX,"manifests":[
            {"mediaType":OCI_MANIFEST,"digest":platform.split('@').nth(1).unwrap(),"size":m.manifests[platform].len(),"platform":{"os":"linux","architecture":"amd64"}},
            {"mediaType":OCI_MANIFEST,"digest":format!("sha256:{}",attestation.to_string().repeat(64)),"size":500,"platform":{"os":"unknown","architecture":"unknown"},"annotations":{"vnd.docker.reference.type":"attestation-manifest"}}
        ]})
    }
    fn aliased() -> (Mock, String) {
        let mut m = Mock::new(true);
        let platform = platform(&mut m, 'd');
        let desired = index_value(&m, &platform, 'e');
        m.image = store(&mut m, &desired);
        let runtime = index_value(&m, &platform, 'f');
        m.runtime = Some(store(&mut m, &runtime));
        m.current = m.image.clone();
        m.before["spec"]["services"]["web"]["image"] = m.image.clone().into();
        m.before["spec"]["services"]["web"]["replicas"] = 2.into();
        (m, platform)
    }
    #[test]
    fn attestation_only_aliases_require_identical_hash_checked_runnable_content() {
        let (mut m, platform) = aliased();
        let plan = m.plan();
        let result = apply_with(&mut m, &plan, false).unwrap();
        let content = platform.split('@').nth(1).unwrap();
        assert_eq!(result["verified_runtime_manifests"][&m.image], content);
        assert_eq!(
            result["verified_runtime_manifests"][m.runtime.as_ref().unwrap()],
            content
        );
        assert_eq!((m.puts, m.public_reads, m.registry_reads), (0, 1, 4));
        // A runtime may report the selected platform manifest directly.
        m.runtime = Some(platform);
        apply_with(&mut m, &plan, false).unwrap();
        // Matching content cannot replace controller readiness or public readback.
        m.ready = false;
        assert!(apply_with(&mut m, &plan, false).is_err());
        m.ready = true;
        m.public_ok = false;
        assert!(apply_with(&mut m, &plan, false).is_err());
    }
    #[test]
    fn verified_aliases_cannot_bypass_concurrent_service_changes() {
        for service in ["web", "worker"] {
            let (mut m, _) = aliased();
            m.concurrent_change = Some(service);
            let plan = m.plan();
            assert!(
                apply_with(&mut m, &plan, false)
                    .unwrap_err()
                    .to_string()
                    .contains("changed")
            );
            assert_eq!((m.puts, m.public_reads, m.registry_reads), (0, 0, 0));
        }
    }
    #[test]
    fn same_config_with_different_layers_is_not_an_alias() {
        let (mut m, _) = aliased();
        let platform = platform(&mut m, 'e');
        let runtime = index_value(&m, &platform, 'f');
        m.runtime = Some(store(&mut m, &runtime));
        let plan = m.plan();
        assert!(apply_with(&mut m, &plan, false).is_err());
        assert_eq!((m.public_reads, m.registry_reads), (0, 4));
    }
    #[test]
    fn registry_unavailable_corrupt_or_foreign_runtime_fails_closed() {
        let (mut m, _) = aliased();
        let plan = m.plan();
        let runtime = m.runtime.clone().unwrap();
        let original = m.manifests.remove(&runtime).unwrap();
        assert!(
            apply_with(&mut m, &plan, false)
                .unwrap_err()
                .to_string()
                .contains("unavailable")
        );
        m.manifests
            .insert(runtime, original.iter().copied().chain([b' ']).collect());
        assert!(
            apply_with(&mut m, &plan, false)
                .unwrap_err()
                .to_string()
                .contains("differs")
        );
        m.runtime = Some(format!("ghcr.io/foreign/web@sha256:{}", "a".repeat(64)));
        assert!(
            apply_with(&mut m, &plan, false)
                .unwrap_err()
                .to_string()
                .contains("outside registered")
        );
        assert_eq!((m.puts, m.public_reads), (0, 0));
        let (mut m, platform) = aliased();
        m.manifests.get_mut(&platform).unwrap().push(b' ');
        let plan = m.plan();
        assert!(
            apply_with(&mut m, &plan, false)
                .unwrap_err()
                .to_string()
                .contains("differs")
        );
        assert_eq!(m.public_reads, 0);
    }
    #[test]
    fn unknown_ambiguous_nested_or_wrong_size_indexes_are_rejected() {
        let (mut m, platform) = aliased();
        let original = index_value(&m, &platform, 'e');
        let mut cases = vec![];
        let mut bad = original.clone();
        bad["manifests"][0]["platform"]["architecture"] = "arm64".into();
        cases.push(bad);
        let mut bad = original.clone();
        bad["manifests"]
            .as_array_mut()
            .unwrap()
            .push(original["manifests"][0].clone());
        cases.push(bad);
        let mut bad = original.clone();
        bad["manifests"][0]["mediaType"] = OCI_INDEX.into();
        cases.push(bad);
        let mut bad = original.clone();
        bad["manifests"][0]["size"] = 1.into();
        cases.push(bad);
        let mut bad = original.clone();
        bad["manifests"][1]["annotations"] = json!({});
        cases.push(bad);
        let mut bad = original;
        bad["manifests"] = json!([]);
        cases.push(bad);
        for bad in cases {
            let image = store(&mut m, &bad);
            assert!(runnable_manifest(&mut m, &image).is_err(), "{bad}");
        }
        assert!(checked_manifest(&vec![b' '; MANIFEST_CAP + 1], "sha256:bad").is_err());
        let image = store(
            &mut m,
            &json!({"schemaVersion":2,"mediaType":OCI_MANIFEST,"config":{"digest":format!("sha256:{}","a".repeat(64))},"layers":[]}),
        );
        assert!(runnable_manifest(&mut m, &image).is_err());
    }
}
