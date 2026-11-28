"""Admit checked proof PRs and preserve their original, independently checked evidence.

Runs only from pinned trusted source. Tokens never enter the Lean sandbox.
"""
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import zipfile

REPO = "mathesis-papers/contribute"
CAP = 64 * 1024 * 1024


def gh(*args, binary=False):
    return subprocess.check_output(["gh", *args], text=not binary)


def api(path):
    return json.loads(gh("api", path))


def producer(run, workflow_id):
    return (run.get("workflow_id") == workflow_id
            and run.get("event") == "pull_request_target"
            and run.get("path") == ".github/workflows/proof.yml"
            and run.get("repository", {}).get("full_name") == REPO
            and run.get("conclusion") == "success")


def checked_evidence(artifact, run, number, pr):
    if (artifact["name"] != f"contribution-{number}-{run['run_attempt']}"
            or artifact["expired"] or artifact["size_in_bytes"] > CAP):
        return None
    expected = artifact.get("digest", "")
    if not re.fullmatch(r"sha256:[0-9a-f]{64}", expected):
        raise ValueError("Missing result artifact checksum")
    raw = gh("api", f"repos/{REPO}/actions/artifacts/{artifact['id']}/zip", binary=True)
    if len(raw) > CAP or expected != "sha256:" + hashlib.sha256(raw).hexdigest():
        raise ValueError("Result artifact size or checksum mismatch")
    with zipfile.ZipFile(io.BytesIO(raw)) as archive:
        names = {"plan.json", "proof-output/receipt.json", "proof-output/kernel.log"}
        if not names.issubset(archive.namelist()):
            return None
        if (any(archive.namelist().count(name) != 1 for name in names)
                or sum(archive.getinfo(name).file_size for name in names) > CAP):
            raise ValueError("Duplicate or oversized uncompressed result")
        plan_raw = archive.read("plan.json")
        receipt_raw = archive.read("proof-output/receipt.json")
        kernel_log = archive.read("proof-output/kernel.log")
    plan, receipt = json.loads(plan_raw), json.loads(receipt_raw)
    if plan.get("maintenance"):
        return None
    if receipt.get("comparison", {}).get("report_digest") != hashlib.sha256(kernel_log).hexdigest():
        raise ValueError("Kernel execution report checksum mismatch")
    identity = plan["identity"]
    if (identity.get("repository") != REPO or identity.get("pull_request") != number
            or identity.get("head") != pr["head"]["sha"]
            or identity.get("contributor_id") != pr["user"]["id"]
            # The run API names the candidate here, even though GITHUB_SHA
            # inside pull_request_target names the trusted base workflow.
            or identity.get("head") != run["head_sha"]):
        return None
    with tempfile.TemporaryDirectory(prefix="proof-check-") as temporary:
        folder = Path(temporary)
        (folder / "plan.json").write_bytes(plan_raw)
        (folder / "receipt.json").write_bytes(receipt_raw)
        subprocess.run([os.environ["MATHESIS_PROOF_HARNESS"], "aggregate",
                        str(folder / "plan.json"), str(folder / "receipt.json")], check=True)
    record = {"schema": "mathesis.accepted-proof.v1", "contribution": receipt,
              "execution": {"run_id": run["id"], "run_url": run["html_url"],
                            "workflow_id": run["workflow_id"], "artifact_digest": expected}}
    return plan, plan_raw, receipt_raw, kernel_log, record


def publish(number, pr, evidence):
    plan, plan_raw, receipt_raw, kernel_log, record = evidence
    if not pr.get("merged"):
        raise ValueError("The intake PR has not merged")
    with tempfile.TemporaryDirectory(prefix="proof-receipt-") as temporary:
        folder = Path(temporary)
        (folder / "plan.json").write_bytes(plan_raw)
        (folder / "receipt.json").write_bytes(receipt_raw)
        (folder / "kernel.log").write_bytes(kernel_log)
        notes = json.dumps(record, indent=2, ensure_ascii=False) + "\n"
        (folder / "record.json").write_text(notes)
        tag = f"proof-pr-{number}-{plan['identity']['head']}"
        existing = subprocess.run(["gh", "api", f"repos/{REPO}/releases/tags/{tag}"],
                                  capture_output=True, text=True)
        if existing.returncode == 0:
            saved = json.loads(existing.stdout)
            if saved.get("body", "").strip() != notes.strip():
                raise ValueError("Existing proof record differs; refusing replacement")
            print(saved["html_url"])
            return
        gh("release", "create", tag, str(folder / "receipt.json"),
           str(folder / "plan.json"), str(folder / "record.json"), str(folder / "kernel.log"), "--repo", REPO,
           "--target", pr["merge_commit_sha"], "--title",
           f"Checked proof: {plan['shards'][0]['title']}", "--notes-file", str(folder / "record.json"))


def admit(event):
    """Only the actual successful proof producer can request automatic intake."""
    run_id = event["workflow_run"]["id"]
    run = api(f"repos/{REPO}/actions/runs/{run_id}")
    workflow_id = api(f"repos/{REPO}/actions/workflows/proof.yml")["id"]
    if not producer(run, workflow_id):
        raise ValueError("Not a successful trusted proof workflow")
    artifacts = api(f"repos/{REPO}/actions/runs/{run_id}/artifacts?per_page=100")["artifacts"]
    for artifact in artifacts:
        match = re.fullmatch(r"contribution-([1-9][0-9]*)-[1-9][0-9]*", artifact["name"])
        if not match:
            continue
        number = int(match[1])
        pr = api(f"repos/{REPO}/pulls/{number}")
        if pr["base"]["repo"]["full_name"] != REPO or pr["base"]["ref"] != "main":
            raise ValueError("Unexpected proof repository or destination branch")
        evidence = checked_evidence(artifact, run, number, pr)
        if evidence is None:
            continue
        plan = evidence[0]
        if not pr.get("merged"):
            if (pr.get("state") != "open" or pr.get("draft")
                    or pr["base"]["sha"] != plan["identity"]["base"]):
                raise ValueError("Proof PR or trusted target base changed; recheck before admission")
            request = api(f"repos/the-omega-institute/trureturing-requests/issues/{plan['shards'][0]['request']}")
            if (request.get("state") != "open" or "pull_request" in request
                    or not request.get("title", "").startswith("[Formalization]")):
                raise ValueError("The canonical formalization request is no longer open")
            # The SHA and protected-branch checks prevent a new candidate revision
            # from slipping between verification and merge. Maintenance never enters here.
            merged = json.loads(gh("api", "--method", "PUT", f"repos/{REPO}/pulls/{number}/merge",
                                   "-f", f"sha={plan['identity']['head']}", "-f", "merge_method=squash"))
            if not merged.get("merged"):
                raise ValueError("Protected proof admission was refused")
            pr = api(f"repos/{REPO}/pulls/{number}")
            if pr["head"]["sha"] != plan["identity"]["head"]:
                raise ValueError("Merged proof revision differs from the checked source")
        # GITHUB_TOKEN merges do not trigger another workflow. Preserve evidence
        # here as well as providing the manual/closed-event recovery publisher.
        publish(number, pr, evidence)
        return
    print("No proof receipt: catalog or maintenance requires owner review")


def main():
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    if "workflow_run" in event:
        admit(event)
        return
    number = event.get("number") or int(event.get("inputs", {}).get("pull_request", 0))
    if not isinstance(number, int) or number <= 0:
        raise ValueError("A merged proof PR is required")
    pr = api(f"repos/{REPO}/pulls/{number}")
    if not pr.get("merged") or pr["base"]["repo"]["full_name"] != REPO:
        raise ValueError("The intake PR has not merged")
    files = api(f"repos/{REPO}/pulls/{number}/files?per_page=100")
    if not any(row["filename"].startswith("proofs/") for row in files):
        print("Maintenance merge; no proof receipt or credit issued")
        return
    workflow_id = api(f"repos/{REPO}/actions/workflows/proof.yml")["id"]
    for page in range(1, 11):
        artifacts = api(f"repos/{REPO}/actions/artifacts?per_page=100&page={page}")["artifacts"]
        for artifact in artifacts:
            if not artifact["name"].startswith(f"contribution-{number}-") or artifact["expired"]:
                continue
            run = api(f"repos/{REPO}/actions/runs/{artifact['workflow_run']['id']}")
            if not producer(run, workflow_id):
                continue
            evidence = checked_evidence(artifact, run, number, pr)
            if evidence is not None:
                publish(number, pr, evidence)
                return
        if len(artifacts) < 100:
            break
    raise ValueError("No successful trusted check for the exact merged proof; no record published")


if __name__ == "__main__":
    main()
