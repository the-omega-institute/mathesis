import hashlib
import io
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "templates/paper"))
import release_cache as cache


class ReleaseCacheTests(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.image = self.root / "image"
        env = self.image / "environment"
        env.mkdir(parents=True)
        self.packages = [{"name": "trureturing", "url": cache.REPO, "rev": "a" * 40},
                         {"name": "mathlib", "rev": "b" * 40}]
        (env / "lake-manifest.json").write_text(json.dumps({"packages": self.packages}))
        (env / "library-module.txt").write_text("D5.Root\nD5.Unpublished\n")
        self.archive = self.root / "shard.tar.gz"
        self.rows = {"D5.Root": {"shard": "primary", "deps": ["D5.Base"]},
                     "D5.Base": {"shard": "primary", "deps": []},
                     "D5.Unrelated": {"shard": "unrelated", "deps": []}}
        self.shard = {"artifact_kind": "compiler", "version": "older", "members": list(self.rows),
                      "asset": "shard.tar.gz", "bytes": 1, "sha256": "c" * 64}
        self.index = {"targets": self.rows, "shards": {"primary": self.shard},
                      "version": "latest", "mathlib": "c" * 40, "kind": "compiler"}
        latest = patch.object(cache, "latest_index", return_value=(self.index, {"D5.Root", "D5.Base"}))
        self.latest = latest.start()
        self.addCleanup(latest.stop)
        download = patch.object(cache, "download", side_effect=lambda *args: shutil.copyfile(self.archive, args[-1]))
        self.download = download.start()
        self.addCleanup(download.stop)

    def test_downloads_only_selected_shard_and_stages_portable_outputs(self):
        files = {}
        members = {}
        for i, name in enumerate(self.rows, 1):
            dep_hash = f"{i:016x}"
            path = name.replace(".", "/")
            outputs = {"m": False, "o": [dep_hash + ".olean"], "i": dep_hash + ".ilean", "c": dep_hash + ".c"}
            trace = {"outputs": outputs, "depHash": dep_hash, "synthetic": False}
            data = {f"lib/lean/{path}.trace": json.dumps(trace).encode(), f"lib/lean/{path}.olean": b"o",
                    f"lib/lean/{path}.ilean": b"i", f"ir/{path}.c": b"c"}
            members[name] = {"build": ".", "paths": list(data)}
            files.update(data)
        with tarfile.open(self.archive, "w:gz") as bundle:
            for path, content in {"shard-members.json": json.dumps(members).encode(), **files}.items():
                entry = tarfile.TarInfo(path)
                entry.size = len(content)
                bundle.addfile(entry, io.BytesIO(content))
        cache.prepare(self.image)
        self.assertEqual(self.latest.call_args.args[1:3], ({"D5.Root", "D5.Unpublished"}, "a" * 40))
        self.assertEqual(self.download.call_count, 1)
        self.assertEqual(self.download.call_args.args[0], "older")
        stage = self.image / "release-cache/trureturing"
        mappings = [json.loads(line) for line in (stage / "outputs.jsonl").read_text().splitlines()]
        self.assertEqual({row[0] for row in mappings[1:]}, {"0000000000000001", "0000000000000002"})
        self.assertFalse((stage / "0000000000000003.olean").exists())

    def test_absent_publication_leaves_no_partial_cache(self):
        self.latest.return_value = None, set()
        cache.prepare(self.image)
        self.download.assert_not_called()
        self.assertFalse((self.image / "release-cache").exists())

    def test_interrupted_download_leaves_no_partial_cache(self):
        self.download.side_effect = OSError("unavailable")
        with self.assertRaisesRegex(OSError, "unavailable"):
            cache.prepare(self.image)
        self.assertFalse((self.image / "release-cache").exists())


class PublicReleaseTests(unittest.TestCase):
    def test_staged_index_requires_producer_promotion(self):
        source = "a" * 40
        asset = dict(name="index.json", state="uploaded", size=1, digest="sha256:" + "b" * 64)
        release = dict(tag_name="lean-modules-" + source, draft=False, prerelease=False, assets=[asset])
        ref = dict(ref="refs/heads/lean-modules-published", object=dict(type="commit", sha="c"*40))
        with patch.object(cache.subprocess, "check_output", return_value=json.dumps(ref)) as lookup, patch.object(cache, "download") as download:
            self.assertIsNone(cache.compiler_index(Path("."), release))
            download.assert_not_called()
            self.assertEqual(lookup.call_args.args[0][-1], f"{cache.API}/git/ref/heads/lean-modules-published")
            ref["object"]["sha"] = source
            lookup.return_value = json.dumps(ref)
            self.assertTrue(cache.promoted(release, asset, source))
        marker = dict(name="published.json", state="uploaded", digest="sha256:" + "c" * 64)
        release["assets"].append(marker)
        with patch.object(cache.subprocess, "check_output") as lookup:
            self.assertFalse(cache.promoted(release, asset, source))
            payload = ('{"index_digest":"' + asset["digest"] + '","version":"' + release["tag_name"] + '"}').encode()
            marker["digest"] = "sha256:" + hashlib.sha256(payload).hexdigest()
            self.assertTrue(cache.promoted(release, asset, source))
            lookup.assert_not_called()

    def test_prefers_published_index_at_the_locked_source(self):
        revision = "a" * 40
        tag = "lean-modules-" + revision
        index = dict(schema="lean-module-shards-v1", kind="compiler", source=revision,
                     version=tag, targets={"D5.Root": {"key": "c" * 64, "deps": []}})
        asset = dict(name="index.json", state="uploaded", size=100, label="verified-compiler-index",
                     digest="sha256:" + "e" * 64)
        release = dict(tag_name=tag, draft=False, prerelease=False, assets=[asset])
        with TemporaryDirectory() as directory, patch.object(
            cache.subprocess, "check_output", return_value=json.dumps(release)
        ) as lookup, patch.object(
            cache, "download", side_effect=lambda *args: args[-1].write_text(json.dumps(index))
        ):
            self.assertEqual(cache.latest_index(Path(directory), {"D5.Root"}, revision, self.fail, "mathlib"), (index, {"D5.Root"}))
            self.assertEqual([call.args[0][-1] for call in lookup.call_args_list],
                             [f"{cache.API}/releases/tags/{tag}"])

    def test_release_order_skips_other_products_drafts_and_unfinished_indexes(self):
        tag = "lean-modules-" + "a" * 40
        asset = dict(name="index.json", state="uploaded", label="verified-compiler-index", digest="sha256:" + "e" * 64, size=100)
        published = dict(tag_name=tag, draft=False, prerelease=False, assets=[asset])
        first = [dict(published, tag_name="truth-release-newer"), dict(published, draft=True),
                 dict(published, prerelease=True), dict(published, tag_name=tag + "-report"),
                 dict(published, assets=[])] * 4
        other = dict(published, tag_name="lean-modules-" + "b" * 40)
        data = dict(schema="lean-module-shards-v1", kind="compiler", version=tag, source="a" * 40, mathlib="mathlib", compiler_environment=["test"], targets={"D5.Root": {"key": "root"}})
        missing_pin = subprocess.CalledProcessError(1, "gh", stderr=b"gh: Not Found (HTTP 404)")
        with TemporaryDirectory() as temp, patch.object(
                cache.subprocess, "check_output", side_effect=[missing_pin, json.dumps(first), json.dumps([published, other])]
        ) as listing, patch.object(
                cache, "download", side_effect=lambda *args: args[-1].write_text(json.dumps(data))
        ) as fetch:
            self.assertEqual(cache.latest_index(Path(temp), {"D5.Root"}, "d" * 40,
                                               lambda _: {"D5.Root": {"key": "root"}}, "mathlib"), (data, {"D5.Root"}))
            self.assertEqual(listing.call_count, 3)
            self.assertEqual(fetch.call_args.args[0], tag)

    def test_cross_commit_uses_transitive_keys_even_when_direct_root_changed(self):
        keys = {"D5.Root": {"key": "1"}, "D5.Shared": {"key": "2"}, "D5.Other": {"key": "3"}}
        index = {"targets": {"D5.Root": {"key": "old"}, "D5.Shared": {"key": "2"},
                             "D5.Other": {"key": "3"}, "D5.Unrelated": {"key": "4"}}}
        self.assertEqual(cache.matching_modules(index, keys), {"D5.Shared", "D5.Other"})
        index["targets"]["D5.Root"]["key"] = "1"
        self.assertEqual(cache.matching_modules(index, keys), set(keys))

    def test_complete_transitive_keys_beat_a_newer_partial_release(self):
        root, shared = "D5.Root", "D5.Shared"
        keys = {name: {"key": name} for name in (root, shared)}
        partial = {"targets": {root: {"key": "changed"}, shared: keys[shared]}, "mathlib": "m"}
        complete = {"targets": keys, "mathlib": "m"}
        releases = [{"tag_name": "recent"}, {"tag_name": "older"}]
        with TemporaryDirectory() as temp, patch.object(
            cache, "release_metadata", side_effect=[None, releases]
        ), patch.object(cache, "compiler_index", side_effect=[partial, complete]), patch.object(
            cache, "compiler_environment", return_value=["publisher"]
        ):
            index, matched = cache.latest_index(Path(temp), {root}, "d" * 40, lambda _: keys, "m")
        self.assertEqual(index, complete)
        self.assertEqual(matched, {root, shared})

    def test_partial_match_survives_an_unavailable_later_plan(self):
        keys = {"D5.Root": {"key": "root"}, "D5.Base": {"key": "base"}}
        partial = {"targets": {"D5.Base": keys["D5.Base"]}, "mathlib": "m"}
        releases = [{"tag_name": "partial"}, {"tag_name": "expired"}]
        with TemporaryDirectory() as temp, patch.object(
            cache, "release_metadata", side_effect=[None, releases]
        ), patch.object(cache, "compiler_index", return_value=partial), patch.object(
            cache, "compiler_environment", side_effect=[["publisher"], OSError("gone")]
        ):
            index, matched = cache.latest_index(Path(temp), {"D5.Root"}, "d" * 40, lambda _: keys, "m")
        self.assertEqual(index, partial)
        self.assertEqual(matched, {"D5.Base"})

    def test_historical_plan_is_bound_to_its_index(self):
        tag = "lean-modules-" + "a" * 40
        index = {"source": "a" * 40, "version": tag, "kind": "compiler"}
        release = {"assets": [{"name": "compiler-plan-v2.json", "state": "uploaded", "size": 999,
                               "digest": "sha256:" + "c" * 64}]}
        plan = dict(index, compiler_dag={"environment": ["lean", ["partition"], ""]})
        with TemporaryDirectory() as temp, patch.object(cache, "download", side_effect=lambda *args:
                args[-1].write_text(json.dumps(plan))) as fetch:
            self.assertEqual(cache.compiler_environment(Path(temp), release, index), plan["compiler_dag"]["environment"])
            self.assertEqual(fetch.call_args.args[:4], (tag, "compiler-plan-v2.json", 999, "c" * 64))
            plan["source"] = "b" * 40
            with self.assertRaisesRegex(ValueError, "plan differs"):
                cache.compiler_environment(Path(temp), release, index)

    def test_rejects_index_from_a_different_source(self):
        revision = "f" * 40
        tag = "lean-modules-" + revision
        release = dict(tag_name=tag, draft=False, prerelease=False, assets=[
            dict(name="index.json", state="uploaded", size=100, label="verified-compiler-index", digest="sha256:" + "e" * 64)])
        wrong = dict(schema="lean-module-shards-v1", kind="compiler", version=tag,
                     source="a" * 40, mathlib="mathlib", compiler_environment=["test"], targets={"D5.Root": {"key": "root"}})
        with TemporaryDirectory() as directory, patch.object(
            cache.subprocess, "check_output", side_effect=[json.dumps(release), "[]"]
        ), patch.object(cache, "download", side_effect=lambda *args: args[-1].write_text(json.dumps(wrong))):
            self.assertEqual(cache.latest_index(Path(directory), {"D5.Root"}, revision, self.fail, "mathlib"), (None, set()))

    def test_reader_reuses_locked_sources_and_deduplicates_environments(self):
        keys = {"D5.Root": {"key": "root"}}
        with TemporaryDirectory() as temp, patch.object(cache, "fetch_verified") as fetch, patch.object(
            cache.tarfile, "open"
        ), patch.object(cache.subprocess, "check_output", side_effect=[
            "sha256:test-image", json.dumps(keys), json.dumps({})
        ]) as invoke:
            directory = Path(temp)
            query = cache.paper_key_reader(directory / "image", directory, {"D5.Root", "D5.Other"})
            self.assertEqual(query('["first"]'), keys)
            self.assertEqual(query('["first"]'), keys)
            self.assertEqual(query('["second"]'), {})
            url, size, digest, archive = fetch.call_args.args
            tag, expected_size, expected_digest = cache.QUERY_TOOLS_RELEASE
            self.assertEqual(url, f"{cache.REPO}-tools/releases/download/{tag}/trureturing-tools.tar.gz")
            self.assertEqual((size, digest, archive), (expected_size, expected_digest, directory / "trureturing-tools.tar.gz"))
            build, first, second = [entry.args[0] for entry in invoke.call_args_list]
            self.assertEqual(build[1:7], ["build", "--platform", "linux/amd64", "--target", "sources", "--quiet"])
            self.assertIn("--network=none", first)
            self.assertIn("--read-only", first)
            self.assertEqual(first[first.index("--entrypoint") + 1:first.index("-B")], ["python3", "sha256:test-image"])
            self.assertEqual(first[-7:], ["--repository", "/opt/lean-workspace/.lake/packages/trureturing",
                                         "paper-inputs", "--environment", '["first"]', "D5.Other", "D5.Root"])
            self.assertEqual(second[-3:], ['["second"]', "D5.Other", "D5.Root"])

    def test_asset_digest_is_verified_before_use(self):
        with TemporaryDirectory() as temp, patch.object(cache, "urlopen", return_value=io.BytesIO(b"cache")):
            with self.assertRaisesRegex(ValueError, "digest"):
                cache.download("lean-modules-" + "d" * 40, "example.tar.gz", 5, "f" * 64, Path(temp) / "asset")
