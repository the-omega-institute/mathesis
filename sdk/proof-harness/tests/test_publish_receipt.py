"""Receipt publication boundaries; these fixtures never execute or certify Lean."""
import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import zipfile

SPEC = importlib.util.spec_from_file_location(
    "publisher", Path(__file__).parent.parent / "templates/publish-receipt.py")
PUBLISHER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PUBLISHER)
REPO = PUBLISHER.REPO


class PublicationTests(unittest.TestCase):
    def fixture(self, maintenance=False, stale=False, unrelated=False, corrupt=False, existing=False):
        pr = {"merged": True, "merge_commit_sha": "d" * 40,
              "head": {"sha": "a" * 40}, "base": {"repo": {"full_name": REPO}},
              "user": {"login": "original-author", "id": 42}}
        identity = {"repository": REPO, "pull_request": 7, "head": "a" * 40,
                    "base": "b" * 40, "contributor": "original-author", "contributor_id": 42}
        plan = {"identity": identity, "maintenance": False, "shards": [{"title": "A real target"}]}
        if stale:
            plan["identity"]["head"] = "c" * 40
        archive = io.BytesIO()
        with zipfile.ZipFile(archive, "w") as output:
            output.writestr("plan.json", json.dumps(plan))
            output.writestr("proof-output/receipt.json", json.dumps({"fixture": True,"comparison":{"report_digest":hashlib.sha256(b"fixture kernel log").hexdigest()}}))
            output.writestr("proof-output/kernel.log", b"fixture kernel log")
        raw = archive.getvalue()
        artifact = {"id": 1, "name": "contribution-7-1", "expired": False,
                    "size_in_bytes": len(raw), "workflow_run": {"id": 8},
                    "digest": "sha256:" + ("0" * 64 if corrupt else hashlib.sha256(raw).hexdigest())}
        run = {"workflow_id": 99 if unrelated else 9, "event": "pull_request_target",
               "conclusion": "success", "head_sha": "b" * 40,
               "html_url": f"https://github.com/{REPO}/actions/runs/8"}
        calls = []

        def api(path):
            if path.endswith("/pulls/7"):
                return pr
            if "/pulls/7/files" in path:
                return [{"filename": "README.md" if maintenance else "proofs/request-97/Solution.lean"}]
            if path.endswith("/workflows/proof.yml"):
                return {"id": 9}
            if "/actions/artifacts?" in path:
                return {"artifacts": [artifact]}
            if path.endswith("/actions/runs/8"):
                return run
            raise AssertionError(path)

        def gh(*args, binary=False):
            calls.append(args)
            if args == ("api", f"repos/{REPO}/actions/artifacts/1/zip"):
                self.assertTrue(binary)
                return raw
            if args[:2] == ("release", "create"):
                notes = Path(args[-1]).read_text()
                self.assertEqual(json.loads(notes)["execution"]["run_id"], 8)
                return "published"
            raise AssertionError(args)

        def execute(args, **kwargs):
            if args[0] == "trusted-harness":
                self.assertEqual(args[1], "aggregate")
                self.assertEqual(json.loads(Path(args[2]).read_text())["identity"], identity)
                return subprocess.CompletedProcess(args, 0)
            self.assertEqual(args[:2], ["gh", "api"])
            return subprocess.CompletedProcess(args, 0 if existing else 1,
                                               stdout=json.dumps({"body": "different evidence"}))

        with tempfile.TemporaryDirectory() as folder:
            event = Path(folder) / "event.json"
            event.write_text(json.dumps({"number": 7}))
            with patch.dict(os.environ, {"GITHUB_EVENT_PATH": str(event),
                                         "MATHESIS_PROOF_HARNESS": "trusted-harness"}), \
                    patch.object(PUBLISHER, "api", side_effect=api), \
                    patch.object(PUBLISHER, "gh", side_effect=gh), \
                    patch.object(PUBLISHER.subprocess, "run", side_effect=execute):
                PUBLISHER.main()
        return calls

    def test_maintenance_never_publishes_a_proof(self):
        self.assertEqual(self.fixture(maintenance=True), [])

    def test_accepted_fixture_preserves_raw_record_after_trusted_aggregation(self):
        calls = self.fixture()
        self.assertEqual(sum(call[:2] == ("release", "create") for call in calls), 1)

    def test_stale_submission_is_not_a_success(self):
        with self.assertRaisesRegex(ValueError, "No successful trusted check"):
            self.fixture(stale=True)

    def test_unrelated_green_workflow_is_not_a_proof(self):
        with self.assertRaisesRegex(ValueError, "No successful trusted check"):
            self.fixture(unrelated=True)

    def test_artifact_corruption_is_not_archived(self):
        with self.assertRaisesRegex(ValueError, "checksum mismatch"):
            self.fixture(corrupt=True)

    def test_existing_evidence_cannot_be_replaced(self):
        with self.assertRaisesRegex(ValueError, "refusing replacement"):
            self.fixture(existing=True)


if __name__ == "__main__":
    unittest.main()
