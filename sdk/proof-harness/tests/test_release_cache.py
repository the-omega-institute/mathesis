import io
import json
from pathlib import Path
import shutil
import sys
import tarfile
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import Mock, patch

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
        self.shard = {"artifact_kind": "compiler", "version": "older", "members": list(self.rows)}
        self.index = {"targets": self.rows, "shards": {"primary": self.shard},
                      "version": "latest", "mathlib": "c" * 40, "kind": "compiler"}
        self.remote = Mock()
        self.remote.latest.return_value = self.index
        self.remote.download.side_effect = lambda _row, target: shutil.copyfile(self.archive, target)
        patcher = patch.object(cache, "publisher", return_value=self.remote)
        patcher.start()
        self.addCleanup(patcher.stop)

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
        self.remote.latest.assert_called_once_with()
        self.assertEqual(self.remote.download.call_count, 1)
        self.assertEqual(self.remote.download.call_args.args[0]["version"], "older")
        stage = self.image / "release-cache/trureturing"
        mappings = [json.loads(line) for line in (stage / "outputs.jsonl").read_text().splitlines()]
        self.assertEqual({row[0] for row in mappings[1:]}, {"0000000000000001", "0000000000000002"})
        self.assertFalse((stage / "0000000000000003.olean").exists())

    def test_absent_publication_leaves_no_partial_cache(self):
        self.remote.latest.return_value = None
        cache.prepare(self.image)
        self.remote.download.assert_not_called()
        self.assertFalse((self.image / "release-cache").exists())

    def test_interrupted_download_leaves_no_partial_cache(self):
        self.remote.download.side_effect = OSError("unavailable")
        with self.assertRaisesRegex(OSError, "unavailable"):
            cache.prepare(self.image)
        self.assertFalse((self.image / "release-cache").exists())
