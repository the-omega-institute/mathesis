"""Stage the latest published trureturing compiler shards for Lake's local cache."""
from collections import defaultdict
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile

# The publisher owns Release discovery, historical shard locations and digests.
TOOLS = "https://github.com/the-omega-institute/trureturing-tools.git"
REVISION = "60cf57d00e3dd8904867e0ac01601528c44e0ccd"
REPO = "https://github.com/the-omega-institute/trureturing"


def publisher(directory):
    for args in (["init", "-q"], ["remote", "add", "origin", TOOLS],
                 ["sparse-checkout", "set", "tools/scripts"],
                 ["fetch", "-q", "--no-tags", "--depth=1", "--filter=blob:none", "origin", REVISION],
                 ["checkout", "-q", "--detach", REVISION]):
        subprocess.run(["git", "-C", directory, *args], check=True, timeout=120)
    sys.path.insert(0, str(directory / "tools/scripts/worktree"))
    from lean_module_remote import Remote
    return Remote(directory)


def selected_shards(index, roots):
    targets = index["targets"]
    wanted = set()
    pending = list(roots)
    while pending:
        name = pending.pop()
        if name in targets and name not in wanted:
            wanted.add(name)
            pending.extend(targets[name]["deps"])
    shards = defaultdict(set)
    for name in wanted:
        shards[targets[name]["shard"]].add(name)
    return shards


def stage_shard(archive, wanted, packages, staging):
    """Convert ordinary Lean trace outputs to the Lake cache staging format."""
    with tarfile.open(archive, "r|gz") as bundle:
        # Process the compressed stream once, in archive order. Member names
        # never become filesystem paths outside our temporary area.
        header = bundle.next()
        if header is None or header.name != "shard-members.json" or not header.isfile():
            raise ValueError("missing compiler shard inventory")
        members = json.load(bundle.extractfile(header))
        with tempfile.TemporaryDirectory(dir=staging.parent) as scratch:
            scratch = Path(scratch)
            paths = {}
            modules = []
            for name in sorted(wanted):
                row = members[name]
                package = {".": "trureturing", "reg": "reg"}.get(row["build"])
                if package not in packages or row.get("plugin_input") or row.get("extra_builds"):
                    continue
                if not all(part.replace("'","_").isidentifier() for part in name.split(".")):
                    continue
                prefix = Path(row["build"])
                path = name.replace(".", "/")
                plain = {"trace", "olean", "olean.server", "olean.private", "ilean", "ir", "ir.sig", "c"}
                files = {}
                for suffix in plain:
                    relative = (prefix / ("ir" if suffix == "c" else "lib/lean") / f"{path}.{suffix}").as_posix()
                    if relative in row["paths"]:
                        files[suffix] = paths[relative] = scratch / str(len(paths))
                if "trace" in files:
                    modules.append((package, files))
            for entry in bundle:
                if entry.name in paths:
                    if not entry.isfile():
                        raise ValueError("expected a regular compiler output")
                    with paths[entry.name].open("xb") as f:
                        shutil.copyfileobj(bundle.extractfile(entry), f)
            count = 0
            for package, files in modules:
                trace = json.loads(files["trace"].read_bytes())
                outputs = trace["outputs"]
                if trace.get("synthetic") or not re.fullmatch("[0-9a-f]{16}", trace["depHash"]):
                    continue
                # Native bitcode, plugin binaries and custom output layouts
                # need the original platform. Leave those modules to the build.
                if set(outputs) - {"o", "i", "m", "r", "rs", "c"} or type(outputs.get("m")) is not bool:
                    continue
                descriptions = [*outputs["o"], outputs["c"], outputs["i"]]
                descriptions.extend(outputs[key] for key in ("r", "rs") if key in outputs)
                dest = staging / package
                dest.mkdir(exist_ok=True)
                for description in descriptions:
                    match = re.fullmatch(r"[0-9a-f]{16}\.(olean(?:\.server|\.private)?|ilean|c|ir(?:\.sig)?)", description)
                    if not match or match[1] not in files:
                        raise ValueError("unexpected Lake output descriptor")
                    path = dest / description
                    if not path.exists():
                        files[match[1]].replace(path)
                mappings = dest / "outputs.jsonl"
                with mappings.open("a") as f:
                    if f.tell() == 0:
                        print('"2026-03-17"', file=f)
                    print(json.dumps([trace["depHash"], outputs]), file=f)
                count += 1
            return count


def prepare(image):
    env = image / "environment"
    packages = {p["name"]: p for p in json.loads((env / "lake-manifest.json").read_bytes())["packages"]}
    official = packages.get("trureturing", {})
    if official.get("url", "").removesuffix(".git") != REPO:
        return
    official_packages = {name for name, pkg in packages.items()
                         if pkg.get("url", "").removesuffix(".git") == REPO}
    destination = image / "release-cache"
    with tempfile.TemporaryDirectory(dir=image.parent) as temporary:
        directory = Path(temporary)
        remote = publisher(directory)
        index = remote.latest()
        if not index or index.get("kind") != "compiler":
            print("No published trureturing compiler index")
            return
        roots = (env / "library-module.txt").read_text().splitlines()
        staging = directory / "stage"
        staging.mkdir()
        count = 0
        for shard, names in selected_shards(index, roots).items():
            row = index["shards"][shard]
            if row.get("artifact_kind") != "compiler" or not names <= set(row["members"]):
                raise ValueError("compiler shard differs from published targets")
            archive = directory / "shard.tar.gz"
            remote.download(row, archive)
            count += stage_shard(archive, names, official_packages, staging)
            archive.unlink()
        staging.rename(destination)
        print(f"Staged {count} Lake mappings from {index['version']} for trureturing {official['rev']}")


if __name__ == "__main__":
    try:
        prepare(Path(sys.argv[1]).resolve())
    except Exception as error:
        # Failure of the optional publisher client leaves the image unseeded.
        print(f"trureturing Release cache unavailable: {error}. Building from pinned sources.", file=sys.stderr)
