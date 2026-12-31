//! Finite archival admission for original executions in Mathesis #306, #333, #356 and #372.
use super::{
    Evidence, Github, Route, api, authenticate_paper_source, list, publish_route,
    read_original_paper, require,
};
use crate::{Result, paper};
use chrono::{DateTime, FixedOffset};
use serde_json::{Value, json};
use std::path::Path;

const SANDBOX_STEP: &str = "Check the exact proof in the offline sandbox";
const UPLOAD_STEP: &str = "Preserve actual inputs and receipts";

#[derive(Clone, Copy)]
struct Fork<'a> {
    repo: &'a str,
    repo_id: u64,
    branch: &'a str,
}

pub(super) struct Registration<'a> {
    repo: &'a str,
    repo_id: u64,
    number: u64,
    pr_id: u64,
    contributor_id: u64,
    run: u64,
    attempt: u64,
    workflow: u64,
    suite: u64,
    job: u64,
    base: &'a str,
    head: &'a str,
    merge: &'a str,
    checker: &'a str,
    workflow_digest: &'a str,
    artifact: u64,
    zip_digest: &'a str,
    proof_step: &'a str,
    fork: Option<Fork<'a>>,
}

// Reviewed PR, exact attempt, original protected Git inputs and provider ZIP.
// GitHub's exact-attempt response for these runs has an empty PR association.
const REGISTERED: [Registration<'static>; 12] = [
    Registration {
        repo: "lean4human/L4H-20261209-181838-768B-ZhangQubitIncompatibilityProbability",
        repo_id: 1490286082,
        number: 2,
        pr_id: 5793976464,
        contributor_id: 1593871,
        run: 48995649662,
        attempt: 1,
        workflow: 447320115,
        suite: 132456624189,
        job: 150700076666,
        base: "d830658596c3c79959aad3a3813730b87cf3d823",
        head: "b8dd30d459bbc421ce09ad64ff57e4a9fb8f756b",
        merge: "b1ee45d43505759c1f39535599ea7571e402cad1",
        checker: "7c4d354f939d2feac97eac7fb0ee0a1ef09fe091",
        workflow_digest: "90fb6b04df6ae16ee8554f6d35319c5fb869efab04eca52453c410ec059a2684",
        artifact: 16626032815,
        zip_digest: "sha256:ee751209578a0f8f59f189bbb34677ccd57edae408e60899484934d1cec2b0b3",
        proof_step: SANDBOX_STEP,
        fork: None,
    },
    Registration {
        repo: "lean4human/L4H-20261209-130900-16B6-TaHoangNguyenFerrersStability",
        repo_id: 1489909462,
        number: 4,
        pr_id: 5794057137,
        contributor_id: 1593871,
        run: 48999178651,
        attempt: 1,
        workflow: 446937806,
        suite: 132466227956,
        job: 150711517013,
        base: "ba412b3e45c1d2ad8cdbb5c6505dd2ce27828a56",
        head: "dc254640d1d7985e58db3afcf2b8e1be89df3bc7",
        merge: "b8055628fe67b645a262595f353565d67fd97cba",
        checker: "3c7feca4c5b3db77c2eb837228d8c3240ce17095",
        workflow_digest: "b14459da9c624ced2050ad14952691796278f0a12eb041455c8d86a3e4e7af2f",
        artifact: 16627852254,
        zip_digest: "sha256:f3f37e2b8bccf984a2789215cebc9d4a1c34248c12dbaf643d419a69b9cdf710",
        proof_step: SANDBOX_STEP,
        fork: None,
    },
    Registration {
        repo: "lean4human/L4H-20261210-155723-70B8-oeis-a378252-running-sum-residue-zero",
        repo_id: 1491525814,
        number: 2,
        pr_id: 5792509156,
        contributor_id: 1593871,
        run: 48981381934,
        attempt: 1,
        workflow: 448619640,
        suite: 132417675931,
        job: 150654832217,
        base: "b34b8f9f5639fee6b084a9541dd13c192ebdb419",
        head: "204e855c1265fff9b63be319abdcbf7532f8998d",
        merge: "f53efcf51540124623709b20c66d5f76e1d85821",
        checker: "d1b183641e0034958572fd9d11ea0f424bd7d938",
        workflow_digest: "a54e07e3521a0ae2e914cce901f6c070f4a877ca008bb97f535d10e35015a289",
        artifact: 16620497053,
        zip_digest: "sha256:c3e534021919acdf66e431bb611c0c2bc90b5c8cf627ac7b25e2fe3cbf29912d",
        proof_step: SANDBOX_STEP,
        fork: None,
    },
    Registration {
        repo: "lean4human/L4H-20261210-164038-3ED5-oeis-a381670-compositional-square-dyadic-denominators",
        repo_id: 1491577075,
        number: 2,
        pr_id: 5791804622,
        contributor_id: 1593871,
        run: 48974206358,
        attempt: 1,
        workflow: 448670771,
        suite: 132398356323,
        job: 150631734686,
        base: "d23a8285fa571d10007623fd0a49b2abe407ca0b",
        head: "3408c0d1c9cf797ba77a8c74e096fe33cca64348",
        merge: "62659d464ce54ba97f572bf8f819b71541a8a2ed",
        checker: "d1b183641e0034958572fd9d11ea0f424bd7d938",
        workflow_digest: "a54e07e3521a0ae2e914cce901f6c070f4a877ca008bb97f535d10e35015a289",
        artifact: 16616164950,
        zip_digest: "sha256:25eefb77c7ecdad4d578bd36e4d5a8f3054c69c19cdb47553b44aef8b1152a95",
        proof_step: SANDBOX_STEP,
        fork: None,
    },
    Registration {
        repo: "lean4human/L4H-20261210-121420-FB82-HannaOEISA396099PeriodFour",
        repo_id: 1491258450,
        number: 3,
        pr_id: 5768792959,
        contributor_id: 1593871,
        run: 48717012415,
        attempt: 1,
        workflow: 448353085,
        suite: 131698121399,
        job: 149753913228,
        base: "9818c578a2d571df12a11ec7ac0e96df0f3eda7b",
        head: "1cfa858c6ad0ff31210907b12ef6445d4db82131",
        merge: "fde7bbf7e0c3b782ed647dda405c62296c891ed9",
        checker: "d1b183641e0034958572fd9d11ea0f424bd7d938",
        workflow_digest: "a54e07e3521a0ae2e914cce901f6c070f4a877ca008bb97f535d10e35015a289",
        artifact: 16489617163,
        zip_digest: "sha256:3f91d68fb59c207a37397eb3186bdefa2bc5256a6021f2fe36e28ed303cb6b09",
        proof_step: SANDBOX_STEP,
        fork: None,
    },
    Registration {
        repo: "lean4human/L4H-20261210-121459-4309-oeis-a396794-triple-iterate-product-mod-four",
        repo_id: 1491259122,
        number: 3,
        pr_id: 5791800765,
        contributor_id: 1593871,
        run: 48974165893,
        attempt: 1,
        workflow: 448353736,
        suite: 132398244184,
        job: 150631602542,
        base: "1eda5837b3f15316c738187e1c5986673aa42dda",
        head: "4426f73e2b582883536acec728a34c93cefb235c",
        merge: "cc1cdd5b37f28b7c38359137e8e92f219fa293b2",
        checker: "d1b183641e0034958572fd9d11ea0f424bd7d938",
        workflow_digest: "a54e07e3521a0ae2e914cce901f6c070f4a877ca008bb97f535d10e35015a289",
        artifact: 16616921833,
        zip_digest: "sha256:e8bdc9d6d97e916c7bd11e0a8cdd63422bf60d789a4764666bb7594d19c794c7",
        proof_step: SANDBOX_STEP,
        fork: None,
    },
    Registration {
        repo: "lean4human/L4H-20261211-061833-6285-TwoMoveZeroSumScoresEqualAntagonisticPayoffDifferences",
        repo_id: 1492273152,
        number: 3,
        pr_id: 5890278501,
        contributor_id: 50111876,
        run: 50094357943,
        attempt: 1,
        workflow: 449420063,
        suite: 135393399137,
        job: 154449006174,
        base: "bda027589ed9831f48656ee2e404d3baf5a25587",
        head: "2c96c52d1229d08ad77b06c57b31e5d497cd95cc",
        merge: "953ab7ac4c304fe4e72b87cd803cca2fc208d415",
        checker: "d1b183641e0034958572fd9d11ea0f424bd7d938",
        workflow_digest: "a54e07e3521a0ae2e914cce901f6c070f4a877ca008bb97f535d10e35015a289",
        artifact: 17136466722,
        zip_digest: "sha256:bdaef35d4f76ced944f2ceb0c6291ccf714dab71311ee038892aae1d5cb0eb53",
        proof_step: SANDBOX_STEP,
        fork: Some(Fork {
            repo: "AlyciaBHZ/L4H-20261211-061833-6285-TwoMoveZeroSumScoresEqualAntagonisticPayoffDifferences",
            repo_id: 1500873014,
            branch: "feat/lean-proof",
        }),
    },
    Registration {
        repo: "lean4human/L4H-20261212-005423-BDE6-GenericKirkwoodDiracMarginalEntropyGap",
        repo_id: 1493350753,
        number: 3,
        pr_id: 5928778933,
        contributor_id: 293525633,
        run: 50544140354,
        attempt: 1,
        workflow: 450559794,
        suite: 136586226135,
        job: 155958467505,
        base: "c2a4bd1ed87fb82ab8d56c84037eb7dab919240d",
        head: "bdf43e08a61f6889c98154b85e1ac74b109ddb41",
        merge: "f580907b7b6c0f99ab4b30c501011fc65fe881ee",
        checker: "d1b183641e0034958572fd9d11ea0f424bd7d938",
        workflow_digest: "a54e07e3521a0ae2e914cce901f6c070f4a877ca008bb97f535d10e35015a289",
        artifact: 17333195618,
        zip_digest: "sha256:ab797c89c8be7ee33b0a9fbfd3411b612693fac3ca55d4d75dc755479b75e259",
        proof_step: SANDBOX_STEP,
        fork: Some(Fork {
            repo: "ElonSG/L4H-20261212-005423-BDE6-GenericKirkwoodDiracMarginalEntropyGap",
            repo_id: 1503717419,
            branch: "feat/lean-proof",
        }),
    },
    Registration {
        repo: "lean4human/L4H-20261211-234511-EC25-BeamSplitterUnitaryDesignAtVarianceScale",
        repo_id: 1493305551,
        number: 2,
        pr_id: 5929170957,
        contributor_id: 293525633,
        run: 50548220423,
        attempt: 1,
        workflow: 450508802,
        suite: 136596774186,
        job: 155971287495,
        base: "a581e7af2a8d899378a5125ae9cbe2e0adf2bf4a",
        head: "949e0fc45517f6e88da7d8df2ca98ca3c4c13929",
        merge: "45caa845f56a1bf91a4830b17d07c472bcb5a07f",
        checker: "d1b183641e0034958572fd9d11ea0f424bd7d938",
        workflow_digest: "a54e07e3521a0ae2e914cce901f6c070f4a877ca008bb97f535d10e35015a289",
        artifact: 17333524228,
        zip_digest: "sha256:0074bb3658bcc8041a5ce66229fca2698764b6708e2a899d1cf08db7d236e70c",
        proof_step: SANDBOX_STEP,
        fork: Some(Fork {
            repo: "ElonSG/L4H-20261211-234511-EC25-BeamSplitterUnitaryDesignAtVarianceScale",
            repo_id: 1503746926,
            branch: "feat/lean-proof",
        }),
    },
    Registration {
        repo: "lean4human/L4H-20261211-234612-AFE0-PolynomialRepetitionsForBeamSplitterUnitaryDesign",
        repo_id: 1493306235,
        number: 2,
        pr_id: 5929447022,
        contributor_id: 293525633,
        run: 50551403450,
        attempt: 1,
        workflow: 450509524,
        suite: 136605048449,
        job: 155981195326,
        base: "ff6664ca0b5a2a3841174eceebfe2c509a4dc2d1",
        head: "bf5eb87ba27c49a0c5ce6ea0d1e22a791658f0cf",
        merge: "7a3e35db4270409ce3f1cd8b341b83df72b7d067",
        checker: "d1b183641e0034958572fd9d11ea0f424bd7d938",
        workflow_digest: "a54e07e3521a0ae2e914cce901f6c070f4a877ca008bb97f535d10e35015a289",
        artifact: 17336050709,
        zip_digest: "sha256:3dbc836f170c15e5f59711701295bb0e4d487fb73c68184a44063c5daea5f5f4",
        proof_step: SANDBOX_STEP,
        fork: Some(Fork {
            repo: "ElonSG/L4H-20261211-234612-AFE0-PolynomialRepetitionsForBeamSplitterUnitaryDesign",
            repo_id: 1503769293,
            branch: "feat/lean-proof",
        }),
    },
    Registration {
        repo: "lean4human/L4H-20261211-234406-3660-HaarMomentAndStochasticGapEquivalence",
        repo_id: 1493304759,
        number: 3,
        pr_id: 5929787631,
        contributor_id: 293525633,
        run: 50555419118,
        attempt: 1,
        workflow: 450507771,
        suite: 136615421003,
        job: 155993706105,
        base: "3a147be1ac6208e52b7c91111797e525be9745b9",
        head: "bc2131ec17a27a0b02c36595b5a9fd28f48eaf0e",
        merge: "feb81d19c27c3a2cddab9ec8aab2f6ab5a11370c",
        checker: "d1b183641e0034958572fd9d11ea0f424bd7d938",
        workflow_digest: "a54e07e3521a0ae2e914cce901f6c070f4a877ca008bb97f535d10e35015a289",
        artifact: 17337551626,
        zip_digest: "sha256:89edaabfa6ed078eb29fb0b274fd0a45ceb79d6b8ddda91668b336e8d499b6e3",
        proof_step: SANDBOX_STEP,
        fork: Some(Fork {
            repo: "ElonSG/L4H-20261211-234406-3660-HaarMomentAndStochasticGapEquivalence",
            repo_id: 1503794298,
            branch: "feat/lean-proof",
        }),
    },
    Registration {
        repo: "lean4human-staging/L4H-20261213-113405-5C7C-AdditiveDisplacementForSignedIntervals",
        repo_id: 1494949400,
        number: 2,
        pr_id: 6013636655,
        contributor_id: 1593871,
        run: 51451263977,
        attempt: 1,
        workflow: 452211758,
        suite: 139024901394,
        job: 158993236070,
        base: "6dc33ce7141135b4f55039086465e2b7407c9f7c",
        head: "24b560950f5ca73dc89e14791e4782bbfef3774d",
        merge: "6971085494eb9fab4a2c72dedc9c6e5254d5c2ee",
        checker: "84009d86218d9cbd7ae39fa138402d8f2b212e07",
        workflow_digest: "bd410478fb806f7fd65b7938e032d97800add62935327dadf7dce21d8c490a0a",
        artifact: 17711464345,
        zip_digest: "sha256:a8b494a3529edd7c2b5666b3513edd755dd20934410b34b8da0edc13cc8b664f",
        proof_step: SANDBOX_STEP,
        fork: Some(Fork {
            repo: "loning/L4H-20261213-113405-5C7C-AdditiveDisplacementForSignedIntervals",
            repo_id: 1509226289,
            branch: "feat/lean-proof",
        }),
    },
];

pub fn run_paper_recovery(
    g: &mut impl Github,
    event: &Value,
    repo: &str,
    git_repo: &Path,
    event_name: &str,
    workflow_ref: &str,
) -> Result<()> {
    require(
        event_name == "workflow_dispatch"
            && workflow_ref
                == format!(
                    "{repo}/{}@refs/heads/main",
                    paper::install::RECOVERY_WORKFLOW
                )
            && event["repository"]["full_name"] == repo
            && event["repository"]["default_branch"] == "main"
            && (event["ref"] == "refs/heads/main" || event["ref"] == "main")
            && event["workflow_run"].is_null()
            && event["pull_request"].is_null()
            && event["inputs"]
                .as_object()
                .is_some_and(|inputs| inputs.len() == 3),
        "historical recovery requires its protected default-branch workflow dispatch",
    )?;
    let input = |key| {
        event["inputs"][key]
            .as_str()
            .and_then(|value| {
                value
                    .parse::<u64>()
                    .ok()
                    .filter(|number| value == number.to_string())
            })
            .filter(|number| *number > 0)
            .ok_or_else(|| format!("historical proof recovery requires a positive {key}"))
    };
    let (number, run, attempt) = (
        input("pull_request")?,
        input("proof_run")?,
        input("proof_attempt")?,
    );
    let pin = REGISTERED
        .iter()
        .find(|pin| {
            pin.repo == repo
                && event["repository"]["id"] == pin.repo_id
                && (pin.number, pin.run, pin.attempt) == (number, run, attempt)
        })
        .ok_or("original execution lacks a reviewed recovery registration")?;
    recover(g, git_repo, pin).map_err(|error| {
        format!("historical proof {repo} PR #{number} run {run} attempt {attempt}: {error}")
    })
}

fn recover(g: &mut impl Github, git_repo: &Path, pin: &Registration<'_>) -> Result<()> {
    let (route, pr, checked) = verify_inputs(g, git_repo, pin)?;
    publish_route(g, route, pin.number, &pr, &checked)
}

/// Inspect the original inputs before the owner opens a maintenance window.
/// A later protected dispatch always re-reads the provider evidence.
pub fn inspect_paper_recovery(
    g: &mut impl Github,
    git_repo: &Path,
    repo: &str,
    run: &str,
) -> Result<Value> {
    let pin = REGISTERED
        .iter()
        .find(|pin| pin.repo == repo && pin.run.to_string() == run)
        .ok_or("original execution lacks a reviewed recovery registration")?;
    let (_, _, checked) = verify_inputs(g, git_repo, pin)?;
    Ok(checked.record)
}

fn verify_inputs<'a>(
    g: &mut impl Github,
    git_repo: &Path,
    pin: &Registration<'a>,
) -> Result<(Route<'a>, Value, Evidence)> {
    let repo = pin.repo;
    let repository = api(g, &format!("repos/{repo}"))?;
    require(
        repository["id"] == pin.repo_id
            && repository["full_name"] == repo
            && repository["default_branch"] == "main",
        "recovery repository differs from the registered default repository",
    )?;
    let branch = api(g, &format!("repos/{repo}/branches/main"))?;
    let tip = branch["commit"]["sha"]
        .as_str()
        .filter(|sha| crate::sha(sha) && branch["protected"] == true)
        .ok_or("default branch is not provider-confirmed as protected")?;
    let mut pr = api(g, &format!("repos/{repo}/pulls/{}", pin.number))?;
    require(
        pr["number"] == pin.number
            && pr["id"] == pin.pr_id
            && pr["user"]["id"] == pin.contributor_id
            && pr["merged"] == true
            && pr["state"] == "closed"
            && pr["draft"] == false
            && pr["base"]["repo"]["id"] == pin.repo_id
            && pr["base"]["repo"]["full_name"] == repo
            && pr["base"]["ref"] == "main"
            && pin.matches_head(&pr["head"]["repo"])
            && pin.fork.is_none_or(|fork| {
                pr["base"]["sha"] == pin.base
                    && pr["head"]["ref"] == fork.branch
                    && pr["head"]["user"]["id"] == pin.contributor_id
            })
            && pr["head"]["sha"] == pin.head
            && pr["merge_commit_sha"] == pin.merge,
        "original PR, its checked head or its actual protected merge differs from registration",
    )?;
    require_ancestor(g, repo, pin.merge, tip)?;
    require_ancestor(g, repo, pin.base, pin.merge)?;

    let route = Route {
        repo,
        paper_revision: Some(pin.checker),
        historical: true,
    };
    let execution = paper::Execution {
        run_id: pin.run,
        run_attempt: pin.attempt,
        workflow_id: pin.workflow,
        artifact_digest: pin.zip_digest.into(),
        run_url: format!("https://github.com/{repo}/actions/runs/{}", pin.run),
    };
    let checked = read_original_paper(g, route, pin.number, &pr, &execution, Some(pin))?;
    let original: paper::Plan =
        serde_json::from_value(checked.plan.clone()).map_err(|error| error.to_string())?;
    require(
        original.identity.base == pin.base,
        "original plan base differs from its registered Git input",
    )?;
    // Use the registered event base and preserved author login for reconstruction.
    // The live PR author was authenticated above by its stable numeric ID.
    pr["base"]["sha"] = json!(pin.base);
    pr["user"]["login"] = json!(original.identity.contributor);
    let mut event = json!({"number":pin.number,"repository":repository,"pull_request":pr});
    paper::replay_recovery_plan(
        git_repo,
        &event,
        pin.checker,
        pin.workflow_digest,
        pin.merge,
        &original,
    )
    .map_err(|error| format!("original and landed proof Git inputs: {error}"))?;
    authenticate_paper_source(g, route, &checked.plan)
        .map_err(|error| format!("original source admission: {error}"))?;
    Ok((route, event["pull_request"].take(), checked))
}

fn require_ancestor(g: &mut impl Github, repo: &str, older: &str, newer: &str) -> Result<()> {
    if older != newer {
        let comparison = api(
            g,
            &format!("repos/{repo}/compare/{older}...{newer}?per_page=1"),
        )?;
        require(
            comparison["base_commit"]["sha"] == older
                && comparison["merge_base_commit"]["sha"] == older,
            "original base or merge is outside the protected default-branch history",
        )?;
    }
    Ok(())
}

pub(super) fn require_ordinary_publisher_quiescent(g: &mut impl Github, repo: &str) -> Result<()> {
    let path = format!("repos/{repo}/actions/workflows/paper-publish.yml");
    let workflow = api(g, &path)?;
    require(
        workflow["path"] == paper::PUBLISH_WORKFLOW && workflow["state"] == "disabled_manually",
        "disable the ordinary paper publisher for the recovery window",
    )?;
    for status in ["requested", "waiting", "pending", "queued", "in_progress"] {
        let runs = api(g, &format!("{path}/runs?status={status}&per_page=1"))?;
        require(
            runs["total_count"] == 0 && list(&runs, "workflow_runs")?.is_empty(),
            "ordinary paper publisher still has active executions",
        )?;
    }
    Ok(())
}

impl Registration<'_> {
    fn matches_head(&self, repo: &Value) -> bool {
        match self.fork {
            None => repo["id"] == self.repo_id && repo["full_name"] == self.repo,
            Some(fork) => {
                repo["id"] == fork.repo_id
                    && repo["full_name"] == fork.repo
                    && repo["fork"] == true
                    && repo["owner"]["id"] == self.contributor_id
            }
        }
    }

    pub(super) fn check_artifact(
        &self,
        g: &mut impl Github,
        run: &Value,
        pr: &Value,
        artifact: &Value,
    ) -> Result<()> {
        let head = self.fork.map_or(self.repo_id, |fork| fork.repo_id);
        let links = list(run, "pull_requests")?;
        let associated = links.first().is_some_and(|original| {
            original["id"] == self.pr_id
                && original["number"] == self.number
                && original["base"]["repo"]["id"] == self.repo_id
                && original["base"]["ref"] == "main"
                && original["base"]["sha"] == self.base
                && original["head"]["repo"]["id"] == head
                && original["head"]["ref"] == pr["head"]["ref"]
                && original["head"]["sha"] == self.head
        });
        let bound = &artifact["workflow_run"];
        require(
            run["check_suite_id"] == self.suite
                && (self.fork.is_none() || self.matches_head(&run["head_repository"]))
                && run["head_sha"] == self.head
                && pr["head"]["ref"].as_str().is_some()
                && run["head_branch"] == pr["head"]["ref"]
                && paper::policy::recovery_origin(paper::policy::RecoveryOrigin {
                    topic: self.repo_id,
                    head,
                    fork: self.fork.is_some(),
                    pull_head: pr["head"]["repo"]["id"].as_u64(),
                    run_topic: run["repository"]["id"].as_u64(),
                    run_head: run["head_repository"]["id"].as_u64(),
                    zip_topic: bound["repository_id"].as_u64(),
                    zip_head: bound["head_repository_id"].as_u64(),
                    association_count: links.len(),
                    association_matches: associated,
                }),
            "original attempt differs from the registered PR, head or check suite",
        )?;

        let jobs = api(
            g,
            &format!(
                "repos/{}/actions/runs/{}/attempts/{}/jobs?per_page=100",
                self.repo, self.run, self.attempt
            ),
        )?;
        let rows = list(&jobs, "jobs")?;
        require(
            jobs["total_count"].as_u64() == Some(rows.len() as u64),
            "incomplete original job inventory",
        )?;
        let job = only_named(rows, "Paper contribution checks")?;
        require(
            job["id"] == self.job
                && job["run_id"] == self.run
                && job["run_attempt"] == self.attempt
                && job["head_sha"] == self.head
                && job["status"] == "completed"
                && job["conclusion"] == "success",
            "original proof job differs from the registered successful job",
        )?;
        let check = api(g, &format!("repos/{}/check-runs/{}", self.repo, self.job))?;
        require(
            check["id"] == self.job
                && check["head_sha"] == self.head
                && check["check_suite"]["id"] == self.suite
                && check["app"]["id"] == 15368,
            "original proof job lacks the GitHub Actions check suite binding",
        )?;
        let steps = list(job, "steps")?;
        for (name, number) in [(self.proof_step, 16), (UPLOAD_STEP, 18)] {
            let step = only_named(steps, name)?;
            require(
                step["number"] == number
                    && step["status"] == "completed"
                    && step["conclusion"] == "success",
                "registered proof or receipt upload step did not succeed",
            )?;
        }
        let upload = only_named(steps, UPLOAD_STEP)?;
        let started = timestamp(&upload["started_at"])?;
        let completed = timestamp(&upload["completed_at"])?;
        let created = timestamp(&artifact["created_at"])?;
        require(
            artifact["id"] == self.artifact
                && artifact["expired"] == false
                && bound["id"] == self.run
                && bound["head_branch"] == run["head_branch"]
                && bound["head_sha"] == self.head
                && (started..=completed).contains(&created)
                && completed <= timestamp(&pr["merged_at"])?,
            "original artifact or upload window differs from the registered execution",
        )
    }
}

fn timestamp(value: &Value) -> Result<DateTime<FixedOffset>> {
    value
        .as_str()
        .and_then(|stamp| DateTime::parse_from_rfc3339(stamp).ok())
        .ok_or_else(|| "missing or invalid GitHub timestamp".into())
}

fn only_named<'a>(rows: &'a [Value], name: &str) -> Result<&'a Value> {
    let mut matching = rows.iter().filter(|row| row["name"] == name);
    match (matching.next(), matching.next()) {
        (Some(row), None) => Ok(row),
        _ => Err(format!("expected exactly one original {name}")),
    }
}

pub(super) fn check_release(
    g: &mut impl Github,
    repo: &str,
    tag: &str,
    anchor: &str,
    saved: Option<&Value>,
) -> Result<()> {
    let published = saved.is_some_and(|release| release["draft"] == false);
    if let Some(saved) = saved {
        require(
            saved["author"]["login"] == "github-actions[bot]"
                && saved["tag_name"] == tag
                && saved["target_commitish"] == anchor
                && saved["draft"].is_boolean(),
            "historical proof tag has a conflicting release",
        )?;
    }
    let reference = format!("refs/tags/{tag}");
    let tag_path = format!("repos/{repo}/git/ref/tags/{tag}");
    let Some(bytes) = g.call(&["api".into(), tag_path])? else {
        return require(
            !published,
            "historical proof release is missing its Git tag",
        );
    };
    let tag: Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    require(
        tag["ref"] == reference
            && tag["object"]["type"] == "commit"
            && tag["object"]["sha"] == anchor,
        "historical proof tag differs from its original protected base",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paper::tests::{FIXTURE_KERNEL_REPORT, RecoveryFixture, recovery_fixture, result};
    use mathesis_verifier::Verdict;
    use std::{
        collections::{BTreeMap, BTreeSet},
        fs,
        io::{Cursor, Write},
        time::Instant,
    };

    const PROOF_STEP: &str = "Check the submitted proof against the fixed target";
    const RELEASE_ID: u64 = 11;
    const ORDINARY_WORKFLOW: &str = "actions/workflows/paper-publish.yml";

    // Persist the provider state between independent recovery calls. A missing
    // asset body represents GitHub's zero-byte upload starter.
    #[derive(Clone)]
    struct RecoveryProvider {
        root: String,
        reads: BTreeMap<String, Vec<u8>>,
        tag: String,
        tag_anchor: Option<String>,
        release: Option<Value>,
        assets: BTreeMap<u64, (String, Option<Vec<u8>>)>,
        downloaded_assets: BTreeSet<u64>,
        next_asset_id: u64,
        interrupt_plan_upload: bool,
        ordinary_state: &'static str,
        ordinary_run_active: bool,
        calls: usize,
        zip_reads: usize,
        writes: Vec<(String, String)>,
    }

    impl RecoveryProvider {
        fn new(pin: &Registration<'_>, zip: Vec<u8>) -> Self {
            let Registration {
                repo,
                repo_id,
                number,
                pr_id,
                contributor_id,
                run,
                attempt,
                workflow,
                suite,
                job,
                base,
                head,
                merge,
                artifact,
                zip_digest,
                ..
            } = *pin;
            let repository = json!({"id":repo_id,"full_name":repo,"default_branch":"main"});
            let (head_repo, branch, pr_base) = match pin.fork {
                Some(fork) => (
                    json!({"id":fork.repo_id,"full_name":fork.repo,"fork":true,
                           "owner":{"id":contributor_id}}),
                    fork.branch,
                    base,
                ),
                // A same-repository PR may report a newer base after the check.
                None => (repository.clone(), "proof", merge),
            };
            let run_path = format!("actions/runs/{run}");
            let attempt_path = format!("{run_path}/attempts/{attempt}");
            let mut reads = [
                (String::new(), repository.clone()),
                ("branches/main".into(), json!({"protected":true,"commit":{"sha":merge}})),
                (format!("pulls/{number}"), json!({
                    "number":number,"id":pr_id,"state":"closed","draft":false,"merged":true,
                    "merged_at":"2026-12-22T17:56:27Z","merge_commit_sha":merge,
                    "user":{"id":contributor_id,"login":"renamed-contributor"},
                    "head":{"repo":head_repo,"ref":branch,"sha":head,"user":{"id":contributor_id}},
                    "base":{"repo":repository,"ref":"main","sha":pr_base}
                })),
                (format!("compare/{base}...{merge}?per_page=1"),
                 json!({"base_commit":{"sha":base},"merge_base_commit":{"sha":base}})),
                (attempt_path.clone(), json!({
                    "id":run,"run_attempt":attempt,"workflow_id":workflow,"path":paper::PROOF_WORKFLOW,
                    "event":"pull_request_target","status":"completed","conclusion":"success",
                    "html_url":format!("https://github.com/{repo}/actions/runs/{run}"),
                    "head_sha":head,"head_branch":branch,"check_suite_id":suite,"pull_requests":[],
                    "repository":repository,"head_repository":head_repo
                })),
                ("actions/workflows/paper-proof.yml".into(),
                 json!({"id":workflow,"path":paper::PROOF_WORKFLOW})),
                (format!("{run_path}/artifacts?per_page=100"), json!({"total_count":1,"artifacts":[{
                    "name":format!("paper-proof-{number}-{attempt}"),"id":artifact,"expired":false,
                    "digest":zip_digest,"size_in_bytes":zip.len(),"created_at":"2026-12-17T16:05:15Z",
                    "workflow_run":{"id":run,"repository_id":repo_id,"head_repository_id":head_repo["id"],
                                    "head_sha":head,"head_branch":branch}
                }]})),
                (format!("{attempt_path}/jobs?per_page=100"), json!({"total_count":1,"jobs":[{
                    "name":"Paper contribution checks","id":job,"run_id":run,"run_attempt":attempt,
                    "head_sha":head,"status":"completed","conclusion":"success","steps":[
                        {"name":pin.proof_step,"number":16,"status":"completed","conclusion":"success"},
                        {"name":UPLOAD_STEP,"number":18,"status":"completed","conclusion":"success",
                         "started_at":"2026-12-17T16:05:15Z","completed_at":"2026-12-17T16:05:16Z"}
                    ]
                }]})),
                (format!("check-runs/{job}"),
                 json!({"id":job,"head_sha":head,"check_suite":{"id":suite},"app":{"id":15368},
                        "pull_requests":[]})),
            ]
            .into_iter()
            .map(|(path, row)| (path, serde_json::to_vec(&row).unwrap()))
            .collect::<BTreeMap<_, _>>();
            reads.insert(format!("actions/artifacts/{artifact}/zip"), zip);
            Self {
                root: format!("repos/{repo}"),
                reads,
                tag: format!("paper-proof-pr-{number}-{head}"),
                tag_anchor: None,
                release: None,
                assets: BTreeMap::new(),
                downloaded_assets: BTreeSet::new(),
                next_asset_id: 1,
                interrupt_plan_upload: true,
                ordinary_state: "active",
                ordinary_run_active: false,
                calls: 0,
                zip_reads: 0,
                writes: vec![],
            }
        }

        fn admission(fixture: &RecoveryFixture) -> BTreeMap<String, Vec<u8>> {
            let admission = &fixture.admission;
            let identity = &fixture.original.identity;
            let base = &identity.base;
            let repository =
                json!({"id":123,"full_name":identity.repository,"default_branch":"main"});
            let owner = json!({"id":87,"login":"fixture-maintainer","type":"User"});
            let mut reads = [
                (
                    "pulls/3".into(),
                    json!({
                        "number":3,"merged":true,"merged_by":owner,"merge_commit_sha":admission,
                        "base":{"repo":repository,"ref":"main"},"head":{"sha":admission}
                    }),
                ),
                (
                    "collaborators/fixture-maintainer/permission".into(),
                    json!({"user":owner,"permission":"maintain"}),
                ),
                (
                    format!("compare/{admission}...{base}"),
                    json!({"merge_base_commit":{"sha":admission}}),
                ),
            ]
            .into_iter()
            .map(|(path, row)| (path, serde_json::to_vec(&row).unwrap()))
            .collect::<BTreeMap<_, _>>();
            let (proposal, audit) = paper::source_review::paths("add-zero");
            reads.insert(
                "pulls/3/files?per_page=100&page=1".into(),
                serde_json::to_vec(&json!([
                    {"filename":proposal,"status":"added"},
                    {"filename":audit,"status":"added"}
                ]))
                .unwrap(),
            );
            for path in [paper::REGISTRY, &proposal, &audit] {
                let blob = format!("{admission}:{path}");
                let raw = crate::git(fixture.root.path(), &["cat-file", "blob", &blob], 64 * 1024)
                    .unwrap();
                reads.insert(format!("contents/{path}?ref={admission}"), raw);
            }
            reads
        }

        fn release_data(&self) -> Option<Value> {
            self.release.clone().map(|mut release| {
                release["assets"] = json!(
                    self.assets
                        .iter()
                        .map(|(id, (name, bytes))| {
                            let (state, size) = bytes
                                .as_ref()
                                .map_or(("starter", 0), |bytes| ("uploaded", bytes.len()));
                            json!({"id":id,"name":name,"state":state,"size":size})
                        })
                        .collect::<Vec<_>>()
                );
                release
            })
        }

        fn edit(&mut self, path: &str, update: impl FnOnce(&mut Value)) {
            let bytes = self.reads.get_mut(path).unwrap();
            let mut row = serde_json::from_slice(bytes).unwrap();
            update(&mut row);
            *bytes = serde_json::to_vec(&row).unwrap();
        }

        fn write_release(&mut self, args: &[String]) -> Result<Option<Vec<u8>>> {
            let (method, path) = (args[2].as_str(), args[3].as_str());
            self.writes.push((method.into(), path.into()));
            match method {
                "POST" if path == format!("{}/releases", self.root) => {
                    assert!(self.release.is_none(), "duplicate draft creation");
                    let field = |prefix: &str| {
                        args.iter()
                            .find_map(|arg| arg.strip_prefix(prefix))
                            .unwrap()
                    };
                    assert!(args.iter().any(|arg| arg == "draft=true"));
                    self.release = Some(json!({
                        "id":RELEASE_ID,"draft":true,"tag_name":field("tag_name="),
                        "target_commitish":field("target_commitish="),
                        "body":fs::read_to_string(field("body=@")).unwrap(),
                        "author":{"login":"github-actions[bot]"},"html_url":"https://github.com/fixture"
                    }));
                    Ok(self
                        .release_data()
                        .map(|release| serde_json::to_vec(&release).unwrap()))
                }
                "POST" => {
                    let prefix = format!(
                        "https://uploads.github.com/{}/releases/{RELEASE_ID}/assets?name=",
                        self.root
                    );
                    let name = path
                        .strip_prefix(&prefix)
                        .expect("upload to the original draft");
                    assert_eq!(self.release.as_ref().unwrap()["draft"], true);
                    assert!(self.assets.values().all(|(existing, _)| existing != name));
                    assert_eq!(args[6], "--input");
                    let id = self.next_asset_id;
                    self.next_asset_id += 1;
                    if self.interrupt_plan_upload && name == "plan.json" {
                        self.interrupt_plan_upload = false;
                        self.assets.insert(id, (name.into(), None));
                        return Err("upload outcome uncertain".into());
                    }
                    self.assets
                        .insert(id, (name.into(), Some(fs::read(&args[7]).unwrap())));
                    Ok(Some(vec![]))
                }
                "DELETE" => {
                    let id = path
                        .strip_prefix(&format!("{}/releases/assets/", self.root))
                        .unwrap()
                        .parse::<u64>()
                        .unwrap();
                    assert!(self.assets.remove(&id).unwrap().1.is_none());
                    Ok(Some(vec![]))
                }
                "PATCH" => {
                    assert_eq!(path, format!("{}/releases/{RELEASE_ID}", self.root));
                    assert!(args.iter().any(|arg| arg == "draft=false"));
                    assert_eq!(self.assets.len(), 4);
                    assert!(
                        self.assets
                            .keys()
                            .all(|id| self.downloaded_assets.contains(id))
                    );
                    let draft = self.release.as_mut().unwrap();
                    assert_eq!(draft["draft"], true);
                    draft["draft"] = json!(false);
                    self.tag_anchor = Some(draft["target_commitish"].as_str().unwrap().into());
                    Ok(Some(vec![]))
                }
                _ => panic!("unexpected recovery write: {args:?}"),
            }
        }

        fn reject_without_writes(
            &mut self,
            fixture: &RecoveryFixture,
            pin: &Registration<'_>,
            reason: &str,
        ) {
            let previous = self.writes.len();
            let error = recover(self, fixture.root.path(), pin).unwrap_err();
            assert!(error.contains(reason), "{error}");
            assert_eq!(self.writes.len(), previous);
        }
    }

    impl Github for RecoveryProvider {
        fn call(&mut self, args: &[String]) -> Result<Option<Vec<u8>>> {
            self.calls += 1;
            assert_eq!(args[0], "api");
            if args[1] == "--method" {
                return self.write_release(args);
            }
            let path = args[1].strip_prefix(&self.root).unwrap();
            let path = path.strip_prefix('/').unwrap_or(path);
            if path.ends_with("/zip") {
                self.zip_reads += 1;
            }
            let response = if path == format!("releases/{RELEASE_ID}") {
                self.release_data()
            } else if let Some(tag) = path.strip_prefix("releases/tags/") {
                assert_eq!(tag, self.tag);
                self.release_data()
                    .filter(|release| release["draft"] == false)
            } else if path == "releases?per_page=100&page=1" {
                Some(Value::Array(self.release_data().into_iter().collect()))
            } else if let Some(tag) = path.strip_prefix("git/ref/tags/") {
                assert_eq!(tag, self.tag);
                self.tag_anchor.as_ref().map(|anchor| {
                    json!({
                        "ref":format!("refs/tags/{tag}"), "object":{"type":"commit","sha":anchor}
                    })
                })
            } else if let Some(id) = path.strip_prefix("releases/assets/") {
                let id = id.parse::<u64>().unwrap();
                self.downloaded_assets.insert(id);
                return Ok(self.assets.get(&id).map(|(_, bytes)| {
                    bytes
                        .as_ref()
                        .expect("starter must not be downloaded")
                        .clone()
                }));
            } else if path == ORDINARY_WORKFLOW {
                Some(json!({"path":paper::PUBLISH_WORKFLOW,"state":self.ordinary_state}))
            } else if let Some(query) =
                path.strip_prefix("actions/workflows/paper-publish.yml/runs?")
            {
                let runs = if self.ordinary_run_active && query == "status=in_progress&per_page=1" {
                    vec![json!({"id":1})]
                } else {
                    vec![]
                };
                Some(json!({"total_count":runs.len(),"workflow_runs":runs}))
            } else {
                let bytes = self
                    .reads
                    .get(path)
                    .unwrap_or_else(|| panic!("unexpected read: {args:?}"));
                return Ok(Some(bytes.clone()));
            };
            Ok(response.map(|value| serde_json::to_vec(&value).unwrap()))
        }
    }

    // The provider-only cases stop at an intentionally wrong ZIP. They never
    // need a Git checkout or a real artifact to distinguish admission from denial.
    fn dispatch(provider: &mut RecoveryProvider, event: &Value) -> String {
        let repo = event["repository"]["full_name"].as_str().unwrap();
        let workflow = format!(
            "{repo}/{}@refs/heads/main",
            paper::install::RECOVERY_WORKFLOW
        );
        let error = run_paper_recovery(
            provider,
            event,
            repo,
            Path::new("."),
            "workflow_dispatch",
            &workflow,
        )
        .unwrap_err();
        assert!(provider.writes.is_empty(), "{error}");
        error
    }

    fn dispatch_event(pin: &Registration<'_>) -> Value {
        json!({
            "repository":{"full_name":pin.repo,"id":pin.repo_id,"default_branch":"main"},
            "ref":"refs/heads/main",
            "inputs":{"pull_request":pin.number.to_string(),"proof_run":pin.run.to_string(),
                      "proof_attempt":pin.attempt.to_string()}
        })
    }

    fn assert_reaches_zip(mut provider: RecoveryProvider, event: &Value) {
        let error = dispatch(&mut provider, event);
        assert!(error.contains("size or checksum mismatch"), "{error}");
        assert_eq!(provider.zip_reads, 1);
        assert_eq!(provider.calls, 10);
    }

    fn fork_registration() -> Registration<'static> {
        REGISTERED
            .into_iter()
            .find(|pin| pin.run == 50094357943)
            .unwrap()
    }

    #[test]
    fn staged_historical_recovery_binds_the_original_fork_and_attempt() {
        let pin = REGISTERED
            .iter()
            .find(|pin| pin.run == 51451263977)
            .expect("the original staged 5C7C proof has an exact recovery registration");
        let fork = pin
            .fork
            .expect("the proof was submitted from the author's fork");
        assert_eq!((pin.repo_id, pin.number, pin.attempt), (1494949400, 2, 1));
        assert_eq!((fork.repo_id, fork.branch), (1509226289, "feat/lean-proof"));
        assert_eq!(pin.checker, "84009d86218d9cbd7ae39fa138402d8f2b212e07");
        let event = dispatch_event(pin);
        let provider = RecoveryProvider::new(pin, b"wrong ZIP".to_vec());
        assert_reaches_zip(provider.clone(), &event);
        let mut changed = provider;
        changed.edit("actions/runs/51451263977/attempts/1", |row| {
            row["head_repository"]["id"] = json!(1494949400);
        });
        assert!(dispatch(&mut changed, &event).contains("original attempt differs"));
        assert_eq!(changed.zip_reads, 0);
    }

    #[test]
    fn historical_dispatch_binds_the_original_fork_and_optional_pr_link() {
        let pin = &fork_registration();
        let fork = pin.fork.unwrap();
        assert_eq!(
            pin.repo,
            "lean4human/L4H-20261211-061833-6285-TwoMoveZeroSumScoresEqualAntagonisticPayoffDifferences"
        );
        assert_eq!(
            (pin.repo_id, pin.pr_id, pin.contributor_id),
            (1492273152, 5890278501, 50111876)
        );
        assert_eq!((pin.number, pin.attempt, pin.workflow), (3, 1, 449420063));
        assert_eq!(
            (pin.suite, pin.job, pin.artifact),
            (135393399137, 154449006174, 17136466722)
        );
        assert_eq!(pin.merge, "953ab7ac4c304fe4e72b87cd803cca2fc208d415");
        assert_eq!((fork.repo_id, fork.branch), (1500873014, "feat/lean-proof"));
        assert_eq!(
            fork.repo,
            format!("AlyciaBHZ/{}", pin.repo.split_once('/').unwrap().1)
        );
        assert_eq!(pin.checker, "d1b183641e0034958572fd9d11ea0f424bd7d938");
        assert_eq!(
            pin.workflow_digest,
            "a54e07e3521a0ae2e914cce901f6c070f4a877ca008bb97f535d10e35015a289"
        );
        assert_eq!(
            pin.zip_digest,
            "sha256:bdaef35d4f76ced944f2ceb0c6291ccf714dab71311ee038892aae1d5cb0eb53"
        );
        let event = dispatch_event(pin);
        let provider = RecoveryProvider::new(pin, b"wrong ZIP".to_vec());
        let mut inspection = provider.clone();
        let inspect = |g: &mut RecoveryProvider, run: &str| {
            inspect_paper_recovery(g, Path::new("."), pin.repo, run).unwrap_err()
        };
        assert!(inspect(&mut inspection, "50094357944").contains("registration"));
        assert_eq!(inspection.calls, 0);
        assert!(inspect(&mut inspection, "50094357943").contains("checksum mismatch"));
        assert_eq!(inspection.zip_reads, 1);
        assert!(inspection.writes.is_empty());
        let attempt = "actions/runs/50094357943/attempts/1";
        let link = json!({
            "id":5890278501_u64,"number":3,
            "base":{"repo":{"id":1492273152},"ref":"main","sha":"bda027589ed9831f48656ee2e404d3baf5a25587"},
            "head":{"repo":{"id":1500873014},"ref":"feat/lean-proof","sha":"2c96c52d1229d08ad77b06c57b31e5d497cd95cc"}
        });
        assert_reaches_zip(provider.clone(), &event);
        let mut linked = provider.clone();
        linked.edit(attempt, |run| run["pull_requests"] = json!([link]));
        assert_reaches_zip(linked.clone(), &event);

        let reject = |mut changed: RecoveryProvider, case: &str| {
            let error = dispatch(&mut changed, &event);
            assert_eq!(changed.zip_reads, 0, "{case}: {error}");
            assert!(changed.calls > 0 && changed.calls < 10, "{case}: {error}");
        };
        let mut absent = provider.clone();
        absent.edit(attempt, |run| {
            run.as_object_mut().unwrap().remove("pull_requests");
        });
        reject(absent, "missing pull_requests");
        for links in [Value::Null, json!({}), json!([{}]), json!([link, link])] {
            let mut changed = provider.clone();
            changed.edit(attempt, |run| run["pull_requests"] = links);
            reject(changed, "invalid or ambiguous PR association");
        }
        for (field, wrong) in [
            ("/id", json!(1)),
            ("/number", json!(4)),
            ("/base/repo/id", json!(fork.repo_id)),
            ("/base/ref", json!("dev")),
            ("/base/sha", json!(pin.merge)),
            ("/head/repo/id", json!(pin.repo_id)),
            ("/head/ref", json!("other")),
            ("/head/sha", json!(pin.base)),
        ] {
            let mut changed = linked.clone();
            changed.edit(attempt, |run| {
                *run["pull_requests"][0].pointer_mut(field).unwrap() = wrong;
            });
            reject(changed, field);
        }

        for (input, value) in [
            ("proof_run", json!("50094357944")),
            ("proof_attempt", json!("2")),
            ("pull_request", json!("03")),
            ("head_repository", json!(fork.repo)),
            ("extra", json!("")),
        ] {
            let mut wrong = event.clone();
            wrong["inputs"][input] = value;
            let mut untouched = provider.clone();
            let error = dispatch(&mut untouched, &wrong);
            assert_eq!(untouched.calls, 0, "{input}: {error}");
        }
    }

    #[test]
    fn historical_dispatch_rejects_conflicting_fork_evidence_before_download() {
        let pin = &fork_registration();
        let event = dispatch_event(pin);
        let provider = RecoveryProvider::new(pin, b"wrong ZIP".to_vec());
        let pr = "pulls/3";
        let attempt = "actions/runs/50094357943/attempts/1";
        let jobs = "actions/runs/50094357943/attempts/1/jobs?per_page=100";
        let check = "check-runs/154449006174";
        let artifacts = "actions/runs/50094357943/artifacts?per_page=100";
        let fork = pin.fork.unwrap();
        for (path, field, wrong) in [
            ("", "/id", json!(fork.repo_id)),
            ("branches/main", "/protected", json!(false)),
            (pr, "/id", json!(1)),
            (pr, "/user/id", json!(1)),
            (pr, "/merged", json!(false)),
            (pr, "/merged_at", json!("2026-12-17T16:05:15Z")),
            (pr, "/merge_commit_sha", json!(pin.head)),
            (pr, "/base/repo/id", json!(fork.repo_id)),
            (pr, "/base/repo/full_name", json!(fork.repo)),
            (pr, "/base/sha", json!(pin.merge)),
            (pr, "/head/repo", Value::Null),
            (pr, "/head/repo/id", json!(pin.repo_id)),
            (pr, "/head/repo/full_name", json!(pin.repo)),
            (pr, "/head/repo/fork", json!(false)),
            (pr, "/head/repo/owner/id", json!(1)),
            (pr, "/head/user/id", json!(1)),
            (pr, "/head/ref", json!("main")),
            (pr, "/head/sha", json!(pin.base)),
            (attempt, "/repository/id", json!(fork.repo_id)),
            (attempt, "/head_repository/id", json!(pin.repo_id)),
            (attempt, "/head_repository/full_name", json!(pin.repo)),
            (attempt, "/head_repository/fork", json!(false)),
            (attempt, "/head_repository/owner/id", json!(1)),
            (attempt, "/head_branch", json!("main")),
            (attempt, "/head_sha", json!(pin.base)),
            (attempt, "/run_attempt", json!(2)),
            (attempt, "/workflow_id", json!(1)),
            (attempt, "/event", json!("pull_request")),
            (attempt, "/check_suite_id", json!(1)),
            (jobs, "/total_count", json!(2)),
            (jobs, "/jobs/0/id", json!(1)),
            (jobs, "/jobs/0/name", json!("Mathesis paper proof")),
            (jobs, "/jobs/0/run_attempt", json!(2)),
            (jobs, "/jobs/0/head_sha", json!(pin.base)),
            (jobs, "/jobs/0/steps/0/name", json!(PROOF_STEP)),
            (jobs, "/jobs/0/steps/0/number", json!(15)),
            (jobs, "/jobs/0/steps/0/conclusion", json!("skipped")),
            (jobs, "/jobs/0/steps/1/number", json!(17)),
            (jobs, "/jobs/0/steps/1/conclusion", json!("failure")),
            (check, "/app/id", json!(1)),
            (check, "/check_suite/id", json!(1)),
            (artifacts, "/artifacts/0/id", json!(1)),
            (artifacts, "/artifacts/0/digest", json!("sha256:other")),
            (artifacts, "/artifacts/0/expired", json!(true)),
            (
                artifacts,
                "/artifacts/0/created_at",
                json!("2026-12-17T16:05:14Z"),
            ),
            (
                artifacts,
                "/artifacts/0/created_at",
                json!("2026-12-17T16:05:17Z"),
            ),
            (artifacts, "/artifacts/0/workflow_run/id", json!(1)),
            (
                artifacts,
                "/artifacts/0/workflow_run/repository_id",
                json!(fork.repo_id),
            ),
            (
                artifacts,
                "/artifacts/0/workflow_run/head_repository_id",
                json!(pin.repo_id),
            ),
            (
                artifacts,
                "/artifacts/0/workflow_run/head_branch",
                json!("main"),
            ),
            (
                artifacts,
                "/artifacts/0/workflow_run/head_sha",
                json!(pin.base),
            ),
        ] {
            let mut changed = provider.clone();
            changed.edit(path, |row| *row.pointer_mut(field).unwrap() = wrong);
            let error = dispatch(&mut changed, &event);
            assert_eq!(changed.zip_reads, 0, "{path}{field}: {error}");
            assert!(changed.calls < 10, "{path}{field}: {error}");
        }

        for index in [0_usize, 1] {
            let mut duplicate = provider.clone();
            duplicate.edit(jobs, |row| {
                let steps = row["jobs"][0]["steps"].as_array_mut().unwrap();
                steps.push(steps[index].clone());
            });
            let error = dispatch(&mut duplicate, &event);
            assert_eq!(duplicate.zip_reads, 0, "duplicate step {index}: {error}");
        }

        // Agreement among live responses cannot replace the reviewed branch.
        let mut moved = provider;
        moved.edit(pr, |row| row["head"]["ref"] = json!("other"));
        moved.edit(attempt, |row| row["head_branch"] = json!("other"));
        moved.edit(artifacts, |row| {
            row["artifacts"][0]["workflow_run"]["head_branch"] = json!("other");
        });
        let error = dispatch(&mut moved, &event);
        assert_eq!(moved.zip_reads, 0, "{error}");
    }

    #[test]
    fn historical_dispatch_separates_same_author_forks_on_the_same_branch() {
        let originals = [
            (50544140354_u64, 1493350753, 1503717419),
            (50548220423, 1493305551, 1503746926),
            (50551403450, 1493306235, 1503769293),
            (50555419118, 1493304759, 1503794298),
        ];
        for (run, topic, head) in originals {
            let pin = REGISTERED
                .iter()
                .find(|pin| pin.run == run)
                .unwrap_or_else(|| panic!("missing original execution {run}"));
            let fork = pin.fork.unwrap();
            assert_eq!((pin.repo_id, fork.repo_id), (topic, head));
            assert_eq!(
                (pin.contributor_id, fork.branch),
                (293525633, "feat/lean-proof")
            );
            let event = dispatch_event(pin);
            let provider = RecoveryProvider::new(pin, b"wrong ZIP".to_vec());
            assert_reaches_zip(provider.clone(), &event);
            for (other_run, _, other_head) in originals {
                if other_run == run {
                    continue;
                }
                let mut wrong_run = event.clone();
                wrong_run["inputs"]["proof_run"] = json!(other_run.to_string());
                let mut untouched = provider.clone();
                assert!(dispatch(&mut untouched, &wrong_run).contains("registration"));
                assert_eq!(untouched.calls, 0);

                let mut mixed = provider.clone();
                mixed.edit(
                    &format!("actions/runs/{run}/artifacts?per_page=100"),
                    |row| {
                        row["artifacts"][0]["workflow_run"]["head_repository_id"] =
                            json!(other_head);
                    },
                );
                assert!(dispatch(&mut mixed, &event).contains("original attempt differs"));
                assert_eq!(mixed.zip_reads, 0);
            }
        }
    }

    #[test]
    fn historical_registrations_require_the_original_step_and_same_repo_by_default() {
        for pin in &REGISTERED {
            assert_eq!(
                pin.proof_step,
                "Check the exact proof in the offline sandbox"
            );
            if pin.fork.is_some() {
                assert!(matches!(
                    pin.run,
                    50094357943
                        | 50544140354
                        | 50548220423
                        | 50551403450
                        | 50555419118
                        | 51451263977
                ));
                continue;
            }
            let event = dispatch_event(pin);
            let provider = RecoveryProvider::new(pin, b"wrong ZIP".to_vec());
            assert_reaches_zip(provider.clone(), &event);
            let run = format!("actions/runs/{}", pin.run);
            for (path, field) in [
                (format!("pulls/{}", pin.number), "/head/repo/id"),
                (format!("pulls/{}", pin.number), "/head/repo/full_name"),
                (format!("{run}/attempts/1"), "/head_repository/id"),
                (
                    format!("{run}/artifacts?per_page=100"),
                    "/artifacts/0/workflow_run/head_repository_id",
                ),
            ] {
                let mut changed = provider.clone();
                changed.edit(&path, |row| {
                    *row.pointer_mut(field).unwrap() = if field.ends_with("full_name") {
                        json!("another/paper")
                    } else {
                        json!(1500873014)
                    };
                });
                let error = dispatch(&mut changed, &event);
                assert_eq!(changed.zip_reads, 0, "{path}{field}: {error}");
            }
        }
    }

    #[test]
    fn historical_recovery_resumes_the_original_draft_and_replays_read_only() {
        let fixture = recovery_fixture();
        let identity = &fixture.original.identity;
        let plan = serde_json::to_vec_pretty(&fixture.original).unwrap();
        let mut receipt = result(&fixture.original, Verdict::Proved);
        receipt.receipt.checked_at = "2026-12-17T16:05:14Z".parse().unwrap();
        let receipt = serde_json::to_vec_pretty(&receipt).unwrap();
        let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
        for (name, bytes) in [
            ("plan.json", plan.as_slice()),
            ("proof-output/receipt.json", receipt.as_slice()),
            ("proof-output/kernel.log", FIXTURE_KERNEL_REPORT.as_bytes()),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(bytes).unwrap();
        }
        let zip = zip.finish().unwrap().into_inner();
        let digest = format!("sha256:{}", super::super::hash(&zip));
        // This registration selects only the immutable synthetic archive.
        let mut pin = Registration {
            repo: &identity.repository,
            repo_id: 123,
            fork: None,
            proof_step: PROOF_STEP,
            number: identity.pull_request,
            pr_id: 70,
            contributor_id: identity.contributor_id,
            run: 8,
            attempt: 2,
            workflow: 9,
            suite: 80,
            job: 81,
            base: &identity.base,
            head: &identity.head,
            merge: &fixture.merge,
            checker: &identity.harness_revision,
            workflow_digest: &fixture.workflow_digest,
            artifact: 10,
            zip_digest: &digest,
        };
        let admission = RecoveryProvider::admission(&fixture);
        let exercise = |pin: &Registration<'_>| {
            let mut provider = RecoveryProvider::new(pin, zip.clone());
            provider.reads.extend(admission.clone());
            exercise_publication(provider, &fixture, pin, &plan, &receipt)
        };
        let same_repo = exercise(&pin);
        pin.fork = Some(Fork {
            repo: "fixture-contributor/paper",
            repo_id: 456,
            branch: "feat/lean-proof",
        });
        let fork = exercise(&pin);
        assert_eq!(fork, same_repo, "fork recovery changed provider work");

        // Keep the original ZIP and its digest valid while changing the claimed checker.
        pin.checker = pin.base;
        let mut wrong_checker = RecoveryProvider::new(&pin, zip);
        wrong_checker.reject_without_writes(&fixture, &pin, "trusted PR, checker and run identity");
        assert_eq!(wrong_checker.zip_reads, 1);
    }

    fn exercise_publication(
        mut provider: RecoveryProvider,
        fixture: &RecoveryFixture,
        pin: &Registration<'_>,
        plan: &[u8],
        receipt: &[u8],
    ) -> Vec<(usize, usize)> {
        let identity = &fixture.original.identity;
        let mut measurements = vec![];
        let mut inspection = provider.clone();
        let (_, _, checked) = verify_inputs(&mut inspection, fixture.root.path(), pin).unwrap();
        assert!(inspection.writes.is_empty());
        assert_eq!(checked.record["execution"]["run_id"], pin.run);
        assert_eq!(checked.record["execution"]["run_attempt"], pin.attempt);
        assert_eq!(
            checked.record["execution"]["artifact_digest"],
            pin.zip_digest
        );
        let mut run = |provider: &mut RecoveryProvider,
                       phase: &str,
                       limit: usize,
                       expected: usize| {
            let calls = provider.calls;
            let writes = provider.writes.len();
            let started = Instant::now();
            let result = recover(provider, fixture.root.path(), pin);
            let elapsed = started.elapsed();
            let calls = provider.calls - calls;
            let writes = provider.writes.len() - writes;
            let origin = if pin.fork.is_some() { "fork" } else { "same" };
            eprintln!(
                "recovery origin={origin} phase={phase} calls={calls} writes={writes} elapsed_us={}",
                elapsed.as_micros()
            );
            assert!(calls <= limit, "{origin} {phase} took {calls} calls");
            assert_eq!(writes, expected, "{origin} {phase}");
            measurements.push((calls, writes));
            result
        };
        provider.reject_without_writes(fixture, pin, "disable the ordinary paper publisher");

        provider.ordinary_state = "disabled_manually";
        // One-page fixture: 10 execution reads plus 7 admission reads. Allow
        // at most 28 more calls for a write, 13 through interruption, 10 on replay.
        let mut clean = provider.clone();
        clean.interrupt_plan_upload = false;
        run(&mut clean, "publish", 45, 6).unwrap();
        let body = clean.release.as_ref().unwrap()["body"].as_str().unwrap();
        assert_eq!(serde_json::from_str::<Value>(body).unwrap(), checked.record);
        assert_eq!(clean.release.as_ref().unwrap()["draft"], false);
        assert_eq!(clean.tag_anchor.as_deref(), Some(pin.base));
        assert!(
            run(&mut provider, "interrupted", 30, 3)
                .unwrap_err()
                .contains("upload outcome uncertain")
        );
        let draft = provider.release.clone().unwrap();
        assert_eq!(draft["id"], RELEASE_ID);
        assert_eq!(draft["draft"], true);
        assert_eq!(
            draft["tag_name"],
            format!("paper-proof-pr-7-{}", identity.head)
        );
        assert_eq!(draft["target_commitish"], identity.base);
        assert_ne!(draft["target_commitish"], fixture.merge);
        assert_eq!(provider.assets.len(), 2);
        assert_eq!(
            provider.assets[&1],
            ("receipt.json".to_owned(), Some(receipt.to_vec()))
        );
        assert_eq!(provider.assets[&2], ("plan.json".to_owned(), None));

        provider.ordinary_run_active = true;
        provider.reject_without_writes(fixture, pin, "still has active executions");
        provider.ordinary_run_active = false;
        provider.tag_anchor = Some(identity.head.clone());
        provider.reject_without_writes(
            fixture,
            pin,
            "tag differs from its original protected base",
        );
        provider.tag_anchor = None;

        let writes_before_resume = provider.writes.len();
        provider.downloaded_assets.clear();
        run(&mut provider, "resume", 45, 5).unwrap();
        let root = &provider.root;
        let upload = |name| {
            format!("https://uploads.github.com/{root}/releases/{RELEASE_ID}/assets?name={name}")
        };
        assert_eq!(
            &provider.writes[writes_before_resume..],
            [
                ("DELETE".to_owned(), format!("{root}/releases/assets/2")),
                ("POST".to_owned(), upload("plan.json")),
                ("POST".to_owned(), upload("kernel.log")),
                ("POST".to_owned(), upload("record.json")),
                ("PATCH".to_owned(), format!("{root}/releases/{RELEASE_ID}")),
            ]
        );
        let published = provider.release.clone().unwrap();
        let mut expected = draft;
        expected["draft"] = json!(false);
        assert_eq!(published, expected);
        assert_eq!(clean.release.as_ref(), Some(&published));
        assert_eq!(provider.tag_anchor.as_deref(), Some(identity.base.as_str()));
        assert_eq!(provider.assets.len(), 4);
        assert_eq!(
            provider.assets[&1],
            ("receipt.json".to_owned(), Some(receipt.to_vec()))
        );
        let assets: BTreeMap<_, _> = provider
            .assets
            .values()
            .map(|(name, bytes)| (name.as_str(), bytes.as_deref().unwrap()))
            .collect();
        assert_eq!(assets["plan.json"], plan);
        assert_eq!(assets["kernel.log"], FIXTURE_KERNEL_REPORT.as_bytes());
        let record_bytes = published["body"].as_str().unwrap().as_bytes();
        assert_eq!(assets["record.json"], record_bytes);
        let record: Value = serde_json::from_slice(record_bytes).unwrap();
        assert_eq!(record["schema"], paper::RECORD_SCHEMA);
        assert_eq!(record["outcome"], "proved");
        assert_eq!(
            record["contribution"],
            serde_json::from_slice::<Value>(receipt).unwrap()
        );
        assert_eq!(
            record["execution"],
            json!({
                "run_id":8,"run_attempt":2,"workflow_id":9,"artifact_digest":pin.zip_digest,
                "run_url":format!("https://github.com/{}/actions/runs/8", identity.repository)
            })
        );

        provider.ordinary_state = "active";
        let published_writes = provider.writes.len();
        provider.downloaded_assets.clear();
        run(&mut provider, "public", 27, 0).unwrap();
        assert_eq!(provider.writes.len(), published_writes);
        assert_eq!(provider.downloaded_assets.len(), 4);
        let mut wrong_record = record;
        wrong_record["execution"]["artifact_digest"] = json!("sha256:other");
        provider.release.as_mut().unwrap()["body"] = json!(wrong_record.to_string());
        provider.reject_without_writes(fixture, pin, "existing proof record differs");
        provider.release = Some(published);
        let (_, kernel) = provider
            .assets
            .values_mut()
            .find(|(name, _)| name == "kernel.log")
            .unwrap();
        kernel.as_mut().unwrap().push(b'\n');
        provider.reject_without_writes(fixture, pin, "original release evidence bytes differ");
        measurements
    }
}
