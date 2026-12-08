import io
import json
from pathlib import Path
import shutil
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
        self.latest.assert_called_once()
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
    def test_first_completed_compiler_index_in_source_order(self):
        old, new, parallel = (char * 40 for char in "abc")
        refs = "".join(f"{sha}\trefs/tags/lean-modules-{sha}\n" for sha in (old, new, parallel))
        # A report or a concurrently staged compiler release can be newer.
        refs += f"{new}\trefs/tags/lean-modules-{new}-report\n"
        tag = "lean-modules-" + old
        published = dict(schema="lean-module-shards-v1", kind="compiler", source=old, version=tag)
        published_asset = dict(name="index.json", state="uploaded", label="verified-compiler-index",
                               digest="sha256:" + "e" * 64, size=100)
        def metadata(path, optional=False):
            if path == "branches/dev":
                return {"protected": True, "commit": {"sha": new}}
            if path.endswith(new):
                return dict(tag_name="lean-modules-" + new, draft=False, prerelease=False, assets=[])
            self.assertEqual(path, "releases/tags/" + tag)
            return dict(tag_name=tag, draft=False, prerelease=False, assets=[published_asset])
        with TemporaryDirectory() as temp, patch.object(cache, "read_json", side_effect=metadata), \
             patch.object(cache.subprocess, "check_output", side_effect=[refs, f"{new}\n{old}\n"]), \
             patch.object(cache.subprocess, "run"), \
             patch.object(cache, "download", side_effect=lambda *args: args[-1].write_text(json.dumps(published))):
            self.assertEqual(cache.latest_index(Path(temp)), published)

    def test_asset_digest_is_verified_before_use(self):
        with TemporaryDirectory() as temp, patch.object(cache, "urlopen", return_value=io.BytesIO(b"cache")):
            with self.assertRaisesRegex(ValueError, "digest"):
                cache.download("lean-modules-" + "d" * 40, "example.tar.gz", 5, "f" * 64, Path(temp) / "asset")
