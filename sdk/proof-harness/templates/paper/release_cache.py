"""Stage published trureturing compiler shards covering the requested Lake modules."""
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


def compiler_index(directory, release):
    tag = release["tag_name"]
    match = TAG.fullmatch(tag)
    if not match or release["draft"] or release["prerelease"]:
        return None
    asset = next((row for row in release["assets"] if row["name"] == "index.json"
                  and row["state"] == "uploaded"), None)
    if not asset:
        return None
    path = directory / "index.json"
    download(tag, "index.json", asset["size"], asset["digest"].removeprefix("sha256:"), path)
    data = json.loads(path.read_bytes())
    if (data.get("schema") == "lean-module-shards-v1" and data.get("kind") == "compiler"
            and data.get("version") == tag and data.get("source") == match[1]):
        return data
    return None


def latest_index(directory, roots, revision):
    if not re.fullmatch(r"[0-9a-f]{40}", revision):
        raise ValueError("expected a locked Trureturing commit")
    pinned_tag = "lean-modules-" + revision
    best = None
    best_coverage = 0
    try:
        pinned = json.loads(subprocess.check_output(
            ["gh", "api", f"{API}/releases/tags/{pinned_tag}"], stderr=subprocess.PIPE, timeout=60))
    except subprocess.CalledProcessError as error:
        if b"(HTTP 404)" not in (error.stderr or b""):
            raise
    else:
        if pinned["tag_name"] != pinned_tag:
            raise ValueError("Release lookup returned a different tag")
        best = compiler_index(directory, pinned)
        if best is not None:
            best_coverage = len(roots.intersection(best["targets"]))
            if best_coverage == len(roots):
                return best
    # A source may lack a publication or include a root that was only cached
    # by a different version. Prefer the fixed source on equal coverage.
    page = 1
    while True:
        releases = json.loads(subprocess.check_output(
            ["gh", "api", f"{API}/releases?per_page=20&page={page}"], timeout=60))
        for release in releases:
            if release["tag_name"] == pinned_tag:
                continue
            data = compiler_index(directory, release)
            if data is not None:
                coverage = len(roots.intersection(data["targets"]))
                if coverage == len(roots):
                    return data
                if coverage > best_coverage:
                    best, best_coverage = data, coverage
        if len(releases) < 20:
            break
        page += 1
    return best if best_coverage else None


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
        roots = set((env / "library-module.txt").read_text().splitlines())
        index = latest_index(directory, roots, official["rev"])
        if index is None:
            print("No published trureturing compiler index covers the requested modules")
            return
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
