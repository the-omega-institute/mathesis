# Sources are fetched before any selected package is compiled. Candidate proof
# code and GitHub credentials are absent from all build stages.
FROM mathesis-proof-environment AS sources
COPY --chown=65532:65532 environment/lean-toolchain environment/lakefile.toml environment/lake-manifest.json environment/mathesis-libraries.json environment/library-module.txt ./
RUN python3 - <<'PY'
import json
import pathlib
import re
import subprocess

for pkg in json.loads(pathlib.Path("lake-manifest.json").read_text())["packages"]:
    name, rev, url = (pkg[key] for key in ("name", "rev", "url"))
    if not re.fullmatch(r"[\w-]+", name, re.ASCII) or not re.fullmatch("[0-9a-f]{40}", rev):
        raise SystemExit("invalid package name or revision")
    if pkg["type"] != "git" or not url.startswith("https://"):
        raise SystemExit("expected a pinned public Git source")
    directory = pathlib.Path(".lake/packages", name)
    def git(*args):
        return subprocess.check_output(["git", "-c", "protocol.allow=never", "-c",
            "protocol.https.allow=always", "-C", directory, *args], text=True)
    if not directory.exists():
        subprocess.run(["git", "init", "--quiet", directory], check=True)
        git("remote", "add", "origin", url)
        git("fetch", "--quiet", "--no-tags", "--depth=1", "origin", rev)
        git("checkout", "--quiet", "--detach", rev)
    if git("rev-parse", "HEAD").strip() != rev:
        raise SystemExit(f"{name} differs from its locked commit")
PY

# Compile the requested modules and the imports Lake needs for them. Copy
# their Lean artifacts into a fresh runtime based on the admitted toolchain.
FROM sources AS compiled
RUN --network=none --mount=type=bind,target=/tmp/input set -eu; \
    for seed in /tmp/input/release-cache/*; do \
      [ -f "$seed/outputs.jsonl" ] || continue; \
      lake cache unstage "$seed" "${seed##*/}" || echo "Release cache unavailable for ${seed##*/}"; \
    done; \
    set --; \
    while IFS= read -r module; do set -- "$@" "+$module"; done < library-module.txt; \
    test "$#" -gt 0; \
    LAKE_RESTORE_ARTIFACTS=1 lake build "$@"

FROM sources AS prepared
RUN --network=none --mount=from=compiled,source=/opt/lean-workspace/.lake/packages,target=/tmp/compiled,ro python3 - <<'PY'
import json
import os
import pathlib
import shutil

manifest = json.loads(pathlib.Path("lake-manifest.json").read_text())
packages = {p["name"]: p for p in manifest["packages"]}
libs = json.loads(pathlib.Path("mathesis-libraries.json").read_text())["libraries"]
owners = {root: lib["package"] for lib in libs for root in lib["roots"]}
build_dir = pathlib.Path(".lake/build/lib/lean")
base = pathlib.Path("/tmp/compiled")
for module in pathlib.Path("library-module.txt").read_text().splitlines():
    pkg = packages[owners[module.split(".")[0]]]
    directory = base / pkg["name"] / (pkg.get("subDir") or "") / build_dir
    if not (directory / (module.replace(".", "/") + ".olean")).is_file():
        raise SystemExit(f"Lake did not build {module} in {pkg['name']}")

out = pathlib.Path("/tmp/prepared-packages")
out.mkdir()
for name, pkg in packages.items():
    subdir = pkg.get("subDir") or ""
    package = pathlib.Path(name) / subdir
    # Lake checks the generated C and optional LLVM bitcode before it reuses
    # a module's trace under lib/lean. Preserve these outputs and their hashes.
    for directory in (build_dir, pathlib.Path(".lake/build/ir")):
        location = package / directory
        built = base / location
        original = pathlib.Path(".lake/packages") / location
        for file in built.rglob("*"):
            if file.is_symlink():
                raise SystemExit(f"unexpected symbolic link in compiled artifacts: {file}")
            if directory != build_dir and not file.name.endswith((".c", ".c.hash", ".bc", ".bc.hash")):
                continue
            relative = file.relative_to(built)
            if file.is_file() and not (original / relative).exists():
                target = out / location / relative
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(file, target)
    location = package / build_dir
    if subdir and (out / location).is_dir():
        # The verifier addresses a package's Lean artifacts by its Lake name.
        alias = out / name / build_dir
        alias.parent.mkdir(parents=True, exist_ok=True)
        alias.symlink_to(os.path.relpath(out / location, alias.parent), target_is_directory=True)
PY

FROM sources
COPY --from=prepared --chown=65532:65532 /tmp/prepared-packages/ .lake/packages/
