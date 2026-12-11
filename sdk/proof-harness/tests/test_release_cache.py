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
        latest = patch.object(cache, "latest_index", return_value=self.index)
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
        self.assertEqual(self.latest.call_args.args[1:], ({"D5.Root", "D5.Unpublished"}, "a" * 40))
        self.assertEqual(self.download.call_count, 1)
        self.assertEqual(self.download.call_args.args[0], "older")
        stage = self.image / "release-cache/trureturing"
        mappings = [json.loads(line) for line in (stage / "outputs.jsonl").read_text().splitlines()]
        self.assertEqual({row[0] for row in mappings[1:]}, {"0000000000000001", "0000000000000002"})
        self.assertFalse((stage / "0000000000000003.olean").exists())

    def test_absent_publication_leaves_no_partial_cache(self):
        self.latest.return_value = None
        cache.prepare(self.image)
        self.download.assert_not_called()
        self.assertFalse((self.image / "release-cache").exists())

    def test_interrupted_download_leaves_no_partial_cache(self):
        self.download.side_effect = OSError("unavailable")
        with self.assertRaisesRegex(OSError, "unavailable"):
            cache.prepare(self.image)
        self.assertFalse((self.image / "release-cache").exists())


class PublicReleaseTests(unittest.TestCase):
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
            self.assertEqual(cache.latest_index(Path(directory), {"D5.Root"}, revision), index)
            self.assertEqual([call.args[0][-1] for call in lookup.call_args_list],
                             [f"{cache.API}/releases/tags/{tag}"])

    def test_release_order_skips_other_products_drafts_and_unfinished_indexes(self):
        tag = "lean-modules-" + "a" * 40
        asset = dict(name="index.json", state="uploaded", digest="sha256:" + "e" * 64, size=100)
        published = dict(tag_name=tag, draft=False, prerelease=False, assets=[asset])
        first = [dict(published, tag_name="truth-release-newer"), dict(published, draft=True),
                 dict(published, prerelease=True), dict(published, tag_name=tag + "-report"),
                 dict(published, assets=[])] * 4
        other = dict(published, tag_name="lean-modules-" + "b" * 40)
        data = dict(schema="lean-module-shards-v1", kind="compiler", version=tag, source="a" * 40, targets={"D5.Root": {}})
        missing_pin = subprocess.CalledProcessError(1, "gh", stderr=b"gh: Not Found (HTTP 404)")
        with TemporaryDirectory() as temp, patch.object(
                cache.subprocess, "check_output", side_effect=[missing_pin, json.dumps(first), json.dumps([published, other])]
        ) as listing, patch.object(
                cache, "download", side_effect=lambda *args: args[-1].write_text(json.dumps(data))
        ) as fetch:
            self.assertEqual(cache.latest_index(Path(temp), {"D5.Root"}, "d" * 40), data)
            self.assertEqual(listing.call_count, 3)
            self.assertEqual(fetch.call_args.args[0], tag)

    def test_older_complete_index_beats_newer_partial_index(self):
        root = "D5.Dencil"
        other_root = "D5.Other"
        history = [[], [other_root], [root, other_root]]
        tags = ["lean-modules-" + letter * 40 for letter in "abc"]
        asset = dict(name="index.json", state="uploaded", digest="sha256:" + "e" * 64, size=100)
        releases = [dict(tag_name=tag, draft=False, prerelease=False, assets=[asset]) for tag in tags]
        indexes = {
            tag: dict(schema="lean-module-shards-v1", kind="compiler", version=tag, source=tag.removeprefix("lean-modules-"),
                      targets=dict.fromkeys(roots))
            for tag, roots in zip(tags, history)
        }

        def fetch_index(tag, name, size, digest, path):
            self.assertEqual((name, size, digest), ("index.json", 100, "e" * 64))
            path.write_text(json.dumps(indexes[tag]))

        with TemporaryDirectory() as temp, patch.object(
                cache.subprocess, "check_output", side_effect=[json.dumps(releases[0]), json.dumps(releases)]
        ) as listing, patch.object(cache, "download", side_effect=fetch_index) as fetch:
            directory = Path(temp)
            selected = cache.latest_index(directory, {root, other_root}, "a" * 40)
            self.assertEqual(selected, indexes[tags[2]])
            self.assertEqual([call.args[0] for call in fetch.call_args_list], tags)
            listing.assert_called_with(
                ["gh", "api", f"{cache.API}/releases?per_page=20&page=1"], timeout=60
            )

    def test_rejects_index_from_a_different_source(self):
        revision = "f" * 40
        tag = "lean-modules-" + revision
        release = dict(tag_name=tag, draft=False, prerelease=False, assets=[
            dict(name="index.json", state="uploaded", size=100, digest="sha256:" + "e" * 64)])
        wrong = dict(schema="lean-module-shards-v1", kind="compiler", version=tag,
                     source="a" * 40, targets={"D5.Root": {}})
        with TemporaryDirectory() as directory, patch.object(
            cache.subprocess, "check_output", side_effect=[json.dumps(release), "[]"]
        ), patch.object(cache, "download", side_effect=lambda *args: args[-1].write_text(json.dumps(wrong))):
            self.assertIsNone(cache.latest_index(Path(directory), {"D5.Root"}, revision))

    def test_asset_digest_is_verified_before_use(self):
        with TemporaryDirectory() as temp, patch.object(cache, "urlopen", return_value=io.BytesIO(b"cache")):
            with self.assertRaisesRegex(ValueError, "digest"):
                cache.download("lean-modules-" + "d" * 40, "example.tar.gz", 5, "f" * 64, Path(temp) / "asset")
