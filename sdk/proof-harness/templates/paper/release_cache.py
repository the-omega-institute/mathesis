"""Stage the latest published trureturing compiler shards for Lake's local cache."""
from collections import defaultdict
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
from urllib.parse import quote
from urllib.request import urlopen

REPO = "https://github.com/the-omega-institute/trureturing"
API = "repos/the-omega-institute/trureturing"
TAG = re.compile(r"lean-modules-([a-f0-9]{40})")
SHA256 = re.compile(r"[a-f0-9]{64}")


def read_json(path, optional=False):
    response = subprocess.run(["gh", "api", f"{API}/{path}"], capture_output=True, timeout=60)
    if optional and response.returncode and b"(HTTP 404)" in response.stderr:
        return None
    response.check_returncode()
    return json.loads(response.stdout)


def download(tag, name, size, digest, path):
    if (not re.fullmatch(r"lean-modules-[a-f0-9]{40}(?:-part-[0-9]+)?", tag)
            or not re.fullmatch(r"[A-Za-z0-9_.-]+", name)
            or not SHA256.fullmatch(digest) or size <= 0):
        raise ValueError("invalid published Release asset")
    url = f"{REPO}/releases/download/{tag}/{quote(name)}"
    actual = hashlib.sha256()
    with urlopen(url, timeout=60) as response, path.open("wb") as output:
        while block := response.read(1024 * 1024):
            if output.tell() + len(block) > size:
                raise ValueError("Release asset exceeds its published size")
            actual.update(block)
            output.write(block)
        if output.tell() != size or actual.hexdigest() != digest:
            raise ValueError("Release asset differs from its published digest or size")


def latest_index(directory):
    # Several products publish in this repository. Only the compiler's completed
    # index is a cache. Follow protected dev in first-parent order, so a late
    # historical publication cannot displace a newer compiler Release.
    branch = read_json("branches/dev")
    tip = branch["commit"]["sha"]
    if not branch["protected"] or not re.fullmatch("[a-f0-9]{40}", tip):
        raise ValueError("missing protected compiler publication branch")
    refs = subprocess.check_output(
        ["git", "ls-remote", "--refs", REPO, "refs/tags/lean-modules-*"], text=True, timeout=60)
    sources = set()
    for line in refs.splitlines():
        sha, ref = line.split()
        match = TAG.fullmatch(ref.removeprefix("refs/tags/"))
        if match and sha == match[1]:
            sources.add(sha)
    subprocess.run(["git", "init", "--bare", "--quiet", directory], check=True)
    depth = 128
    while sources:
        subprocess.run(["git", "-C", directory, "fetch", "--quiet", "--filter=tree:0",
                        "--no-tags", f"--depth={depth}", REPO, tip], check=True, timeout=90)
        history = subprocess.check_output(
            ["git", "-C", directory, "rev-list", "--first-parent", tip], text=True).splitlines()
        for sha in history:
            if sha not in sources:
                continue
            sources.remove(sha)
            tag = f"lean-modules-{sha}"
            release = read_json(f"releases/tags/{tag}", optional=True)
            if not release or release["draft"] or release["prerelease"] or release["tag_name"] != tag:
                continue
            assets = {asset["name"]: asset for asset in release["assets"] if asset["state"] == "uploaded"}
            index = assets.get("index.json")
            if index is None:
                continue
            # Older verified publications carry the same promotion as a receipt.
            receipt = json.dumps({"index_digest": index["digest"], "version": tag},
                                 separators=(",", ":")).encode()
            promoted = assets.get("published.json", {}).get("digest") == "sha256:" + hashlib.sha256(receipt).hexdigest()
            if index["label"] == "verified-compiler-index" or promoted:
                path = directory / "index.json"
                download(tag, "index.json", index["size"], index["digest"].removeprefix("sha256:"), path)
                data = json.loads(path.read_bytes())
                if (data["schema"], data["kind"], data["source"], data["version"]) != (
                        "lean-module-shards-v1", "compiler", sha, tag):
                    raise ValueError("published index differs from its Release")
                return data
        shallow = directory / "shallow"
        if not shallow.is_file() or history[-1] not in shallow.read_text().splitlines():
            break
        depth *= 2
    return None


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
                if not all(part.replace("'", "_").isidentifier() for part in name.split(".")):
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
        index = latest_index(directory)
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
            download(row["version"], row["asset"], row["bytes"], row["sha256"], archive)
            count += stage_shard(archive, names, official_packages, staging)
            archive.unlink()
        staging.rename(destination)
        print(f"Staged {count} Lake mappings from {index['version']} for trureturing {official['rev']}")


if __name__ == "__main__":
    try:
        prepare(Path(sys.argv[1]).resolve())
    except Exception as error:
        # Failure to read the optional cache leaves the image unseeded.
        print(f"trureturing Release cache unavailable: {error}. Building from pinned sources.", file=sys.stderr)
