"""Stage published trureturing compiler shards covering the requested Lake modules."""
from collections import defaultdict
from functools import cache
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
from time import monotonic
from urllib.error import URLError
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
    fetch_verified(url, size, digest, path)


def fetch_verified(url, size, digest, path):
    started = monotonic()
    actual = hashlib.sha256()
    with urlopen(url, timeout=60) as response, path.open("wb") as output:
        while block := response.read(1024 * 1024):
            if output.tell() + len(block) > size:
                raise ValueError("Release asset exceeds its published size")
            actual.update(block)
            output.write(block)
        if output.tell() != size or actual.hexdigest() != digest:
            raise ValueError("Release asset differs from its published digest or size")
    print(f"Downloaded {url.rsplit('/', 1)[-1]}: {size} bytes in {monotonic() - started:.3f}s")


def release_metadata(path):
    try:
        output = subprocess.check_output(["gh", "api", f"{API}/{path}"], stderr=subprocess.PIPE, timeout=60)
    except subprocess.CalledProcessError as error:
        if b"(HTTP 404)" in (error.stderr or b""):
            return None
        raise
    return json.loads(output)


def promoted(release, index, source):
    if index.get("label") == "verified-compiler-index":
        return True
    # Older publications record the selected index digest in a promotion asset.
    marker = next((asset for asset in release["assets"] if asset["name"] == "published.json"
                   and asset["state"] == "uploaded"), None)
    if marker:
        payload = json.dumps({"index_digest": index["digest"], "version": release["tag_name"]},
                             sort_keys=True, separators=(",", ":")).encode()
        return marker["digest"] == "sha256:" + hashlib.sha256(payload).hexdigest()
    ref = release_metadata("git/ref/heads/lean-modules-published")
    return (ref is not None and ref["ref"] == "refs/heads/lean-modules-published"
            and ref["object"]["type"] == "commit" and ref["object"]["sha"] == source)


def compiler_index(directory, release):
    tag = release["tag_name"]
    match = TAG.fullmatch(tag)
    if not match or release["draft"] or release["prerelease"]:
        return None
    asset = next((row for row in release["assets"] if row["name"] == "index.json"
                  and row["state"] == "uploaded"), None)
    if not asset or not promoted(release, asset, match[1]):
        return None
    path = directory / "index.json"
    download(tag, "index.json", asset["size"], asset["digest"].removeprefix("sha256:"), path)
    data = json.loads(path.read_bytes())
    if (data.get("schema") == "lean-module-shards-v1" and data.get("kind") == "compiler"
            and data.get("version") == tag and data.get("source") == match[1]):
        return data
    return None


def compiler_environment(directory, release, index):
    if "compiler_environment" in index:
        return index["compiler_environment"]
    # Compiler publications predating this index field store it in the plan.
    asset = next((row for row in release["assets"] if row["name"] == "compiler-plan-v2.json"
                  and row["state"] == "uploaded"), None)
    if asset is None:
        return None
    path = directory / asset["name"]
    download(index["version"], asset["name"], asset["size"], asset["digest"].removeprefix("sha256:"), path)
    plan = json.loads(path.read_bytes())
    if (plan.get("source"), plan.get("version"), plan.get("kind")) != (
            index["source"], index["version"], "compiler"):
        raise ValueError("compiler plan differs from the selected index")
    return plan.get("compiler_dag", {}).get("environment")


def matching_modules(index, keys):
    targets = index["targets"]
    return {name for name, row in keys.items() if name in targets and targets[name]["key"] == row["key"]}


def indexed_closure(index, roots):
    targets = index["targets"]
    wanted = set()
    pending = list(roots)
    while pending:
        name = pending.pop()
        if name in targets and name not in wanted:
            wanted.add(name)
            pending.extend(targets[name]["deps"])
    return wanted


QUERY_TOOLS_RELEASE = (
    "v0.1.1-dev.g09d5efb593bb2caf72452f51624807792609619d",
    2732072,
    "9eb8512c4bc31ca6af5d5f2a0468d9721359e895dd78830e14995c6e1f0fd00f",
)


def paper_key_reader(image, directory, roots):
    @cache
    def inputs():
        tag, size, digest = QUERY_TOOLS_RELEASE
        archive = directory / "trureturing-tools.tar.gz"
        fetch_verified(f"{REPO}-tools/releases/download/{tag}/{archive.name}", size, digest, archive)
        with tarfile.open(archive, "r:gz") as bundle:
            bundle.extractall(directory, filter="data")
        dockerfile = Path(__file__).with_name("Dockerfile")
        started = monotonic()
        source_image = subprocess.check_output([
            "docker", "build", "--platform", "linux/amd64", "--target", "sources", "--quiet",
            "-f", dockerfile, image,
        ], text=True).strip()
        print(f"Prepared locked sources for compiler keys in {monotonic() - started:.3f}s")
        return source_image

    @cache
    def query(environment):
        source_image = inputs()
        started = monotonic()
        output = subprocess.check_output([
            "docker", "run", "--rm", "--platform", "linux/amd64", "--network=none", "--read-only",
            "--mount", f"type=bind,src={directory / 'tools'},dst=/tools,readonly",
            "--entrypoint", "python3", source_image, "-B", "/tools/scripts/worktree/lean_module_cache.py",
            "--repository", "/opt/lean-workspace/.lake/packages/trureturing",
            "paper-inputs", "--environment", environment, *sorted(roots),
        ], timeout=120)
        rows = json.loads(output)
        print(f"Computed {len(rows)} transitive module keys in {monotonic() - started:.3f}s")
        return rows

    return query


def latest_index(directory, roots, revision, query_keys, mathlib_revision):
    if not re.fullmatch(r"[0-9a-f]{40}", revision):
        raise ValueError("expected a locked Trureturing commit")
    pinned_tag = "lean-modules-" + revision
    best, selected = None, set()
    pinned = release_metadata(f"releases/tags/{pinned_tag}")
    if pinned is not None:
        if pinned["tag_name"] != pinned_tag:
            raise ValueError("Release lookup returned a different tag")
        best = compiler_index(directory, pinned)
        if best is not None:
            selected = indexed_closure(best, roots)
            if roots <= selected:
                return best, selected
    # A release listing also contains reports, volumes and other products.
    # Bound both metadata pages and the number of compiler indexes evaluated.
    candidates = 0
    failures = (OSError, URLError, ValueError, KeyError, subprocess.SubprocessError)
    for page in (1, 2):
        try:
            releases = release_metadata(f"releases?per_page=20&page={page}") or []
        except failures as error:
            print(f"Release listing unavailable: {error}", file=sys.stderr)
            break
        for release in releases:
            if release["tag_name"] == pinned_tag:
                continue
            try:
                index = compiler_index(directory, release)
                if index is None:
                    continue
                candidates += 1
                if index.get("mathlib") == mathlib_revision:
                    environment = compiler_environment(directory, release, index)
                    if environment:
                        keys = query_keys(json.dumps(environment, separators=(",", ":")))
                        matched = matching_modules(index, keys)
                        if len(matched) > len(selected):
                            best, selected = index, matched
                        if roots <= matched and len(matched) == len(keys):
                            return index, matched
            except failures as error:
                print(f"Cannot use {release['tag_name']}: {error}", file=sys.stderr)
            if candidates == 3:
                return best, selected
        if len(releases) < 20:
            break
    return best, selected


def selected_shards(index, modules):
    shards = defaultdict(set)
    for name in modules:
        shards[index["targets"][name]["shard"]].add(name)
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
        started = monotonic()
        query = paper_key_reader(image, directory, roots)
        index, modules = latest_index(directory, roots, official["rev"], query, packages["mathlib"]["rev"])
        print(f"Selected {len(modules)} Trureturing modules in {monotonic() - started:.3f}s")
        if not modules:
            print("No published trureturing compiler index covers the requested modules")
            return
        staging = directory / "stage"
        staging.mkdir()
        count = 0
        for shard, names in selected_shards(index, modules).items():
            row = index["shards"][shard]
            if row.get("artifact_kind") != "compiler" or not names <= set(row["members"]):
                raise ValueError("compiler shard differs from published targets")
            archive = directory / "shard.tar.gz"
            download(row["version"], row["asset"], row["bytes"], row["sha256"], archive)
            started = monotonic()
            staged = stage_shard(archive, names, official_packages, staging)
            print(f"Staged {staged} mappings from {row['asset']} in {monotonic() - started:.3f}s")
            count += staged
            archive.unlink()
        staging.rename(destination)
        print(f"Staged {count} Lake mappings from {index['version']} for trureturing {official['rev']}")


if __name__ == "__main__":
    try:
        prepare(Path(sys.argv[1]).resolve())
    except Exception as error:
        # Failure to read the optional cache leaves the image unseeded.
        print(f"trureturing Release cache unavailable: {error}. Building from pinned sources.", file=sys.stderr)
