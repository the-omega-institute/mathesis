"""Archive an actual successful fixed-target check after its proof PR merges.

Runs from trusted source. Neither the token nor this process enters Lean's sandbox.
"""
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import zipfile

REPO = "mathesis-papers/contribute"
CAP = 64 * 1024 * 1024


def gh(*args, binary=False):
    return subprocess.check_output(["gh", *args], text=not binary)


def api(path):
    return json.loads(gh("api", path))


def main():
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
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
            if (not artifact["name"].startswith(f"contribution-{number}-")
                    or artifact["expired"] or artifact["size_in_bytes"] > CAP):
                continue
            run_id = artifact["workflow_run"]["id"]
            run = api(f"repos/{REPO}/actions/runs/{run_id}")
            if (run.get("workflow_id") != workflow_id
                    or run.get("event") != "pull_request_target"
                    or run.get("conclusion") != "success"):
                continue
            raw = gh("api", f"repos/{REPO}/actions/artifacts/{artifact['id']}/zip", binary=True)
            expected = artifact.get("digest")
            if len(raw) > CAP or (expected and expected != "sha256:" + hashlib.sha256(raw).hexdigest()):
                raise ValueError("Result artifact size or checksum mismatch")
            with zipfile.ZipFile(io.BytesIO(raw)) as archive:
                names = {"plan.json", "proof-output/receipt.json", "proof-output/kernel.log"}
                if not names.issubset(archive.namelist()):
                    continue
                if any(archive.getinfo(name).file_size > CAP for name in names):
                    raise ValueError("Oversized uncompressed result")
                plan_raw = archive.read("plan.json")
                receipt_raw = archive.read("proof-output/receipt.json")
                kernel_log = archive.read("proof-output/kernel.log")
            plan, receipt = json.loads(plan_raw), json.loads(receipt_raw)
            if receipt.get("comparison", {}).get("report_digest") != hashlib.sha256(kernel_log).hexdigest():
                raise ValueError("Kernel execution report checksum mismatch")
            identity = plan["identity"]
            if (plan.get("maintenance") or identity.get("repository") != REPO
                    or identity.get("pull_request") != number
                    or identity.get("head") != pr["head"]["sha"]
                    or identity.get("contributor_id") != pr["user"]["id"]
                    or identity.get("base") != run["head_sha"]):
                continue
            with tempfile.TemporaryDirectory(prefix="proof-receipt-") as temporary:
                folder = Path(temporary)
                (folder / "plan.json").write_bytes(plan_raw)
                (folder / "receipt.json").write_bytes(receipt_raw)
                (folder / "kernel.log").write_bytes(kernel_log)
                subprocess.run([os.environ["MATHESIS_PROOF_HARNESS"], "aggregate",
                                str(folder / "plan.json"), str(folder / "receipt.json")], check=True)
                record = {"schema": "mathesis.accepted-proof.v1", "contribution": receipt,
                          "execution": {"run_id": run_id, "run_url": run["html_url"],
                                        "workflow_id": workflow_id, "artifact_digest": expected}}
                notes = json.dumps(record, indent=2, ensure_ascii=False) + "\n"
                (folder / "record.json").write_text(notes)
                tag = f"proof-pr-{number}-{identity['head']}"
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
                return
        if len(artifacts) < 100:
            break
    raise ValueError("No successful trusted check for the exact merged proof; no record published")


if __name__ == "__main__":
    main()
