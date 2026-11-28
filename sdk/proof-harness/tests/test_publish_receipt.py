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
    def fixture(self, maintenance=False, stale=False, unrelated=False, corrupt=False, existing=False,
                auto=False, changed_base=False, draft=False, closed_request=False, missing_digest=False,
                wrong_run_revision=False):
        pr = {"merged": not auto, "merge_commit_sha": "d" * 40, "state": "open", "draft": draft,
              "head": {"sha": "a" * 40}, "base": {"repo": {"full_name": REPO}, "ref": "main",
                                                     "sha": ("c" if changed_base else "b") * 40},
              "user": {"login": "original-author", "id": 42}}
        identity = {"repository": REPO, "pull_request": 7, "head": "a" * 40,
                    "base": "b" * 40, "contributor": "original-author", "contributor_id": 42}
        plan = {"identity": identity, "maintenance": maintenance and auto,
                "shards": [{"title": "A real target", "request": 97}]}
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
        if missing_digest:
            del artifact["digest"]
        run = {"workflow_id": 99 if unrelated else 9, "event": "pull_request_target",
               "conclusion": "success", "head_sha": ("b" if wrong_run_revision else "a") * 40,
               "id": 8, "run_attempt": 1, "repository": {"full_name": REPO},
               "path": ".github/workflows/proof.yml",
               "html_url": f"https://github.com/{REPO}/actions/runs/8"}
        calls = []

        def api(path):
            if path.endswith("/pulls/7"):
                return pr
            if "/pulls/7/files" in path:
                return [{"filename": "README.md" if maintenance else "proofs/request-97/Solution.lean"}]
            if path.endswith("/workflows/proof.yml"):
                return {"id": 9}
            if "/artifacts?" in path:
                return {"artifacts": [artifact]}
            if path.endswith("/actions/runs/8"):
                return run
            if path.endswith("/trureturing-requests/issues/97"):
                return {"state": "closed" if closed_request else "open", "title": "[Formalization] A target"}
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
            if args[:3] == ("api", "--method", "PUT"):
                self.assertIn("sha=" + identity["head"], args)
                pr["merged"] = True
                return json.dumps({"merged": True})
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
            event.write_text(json.dumps({"workflow_run": {"id": 8}} if auto else {"number": 7}))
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

    def test_auto_admission_preserves_the_receipt_without_needing_a_second_workflow(self):
        calls = self.fixture(auto=True)
        self.assertEqual(sum(call[:3] == ("api", "--method", "PUT") for call in calls), 1)
        self.assertEqual(sum(call[:2] == ("release", "create") for call in calls), 1)

    def test_maintenance_is_never_automatically_merged(self):
        calls = self.fixture(auto=True, maintenance=True)
        self.assertFalse(any(call[:3] == ("api", "--method", "PUT") for call in calls))

    def test_current_target_base_and_non_draft_pr_are_required(self):
        for options in [{"changed_base": True}, {"draft": True}]:
            with self.subTest(options=options), self.assertRaisesRegex(ValueError, "recheck before admission"):
                self.fixture(auto=True, **options)

    def test_closed_request_is_not_automatically_admitted(self):
        with self.assertRaisesRegex(ValueError, "no longer open"):
            self.fixture(auto=True, closed_request=True)

    def test_workflow_run_name_alone_does_not_authorize_admission(self):
        with self.assertRaisesRegex(ValueError, "Not a successful trusted"):
            self.fixture(auto=True, unrelated=True)

    def test_missing_artifact_checksum_is_not_trusted(self):
        with self.assertRaisesRegex(ValueError, "Missing result artifact checksum"):
            self.fixture(missing_digest=True)

    def test_run_api_identifies_the_candidate_separately_from_the_trusted_base(self):
        # Real PR #2: the run API identified its candidate, while the plan's
        # trusted base was a different revision. A base-only match is stale.
        with self.assertRaisesRegex(ValueError, "No successful trusted check"):
            self.fixture(wrong_run_revision=True)
        calls = self.fixture(auto=True, wrong_run_revision=True)
        self.assertFalse(any(call[:3] == ("api", "--method", "PUT") for call in calls))


if __name__ == "__main__":
    unittest.main()
