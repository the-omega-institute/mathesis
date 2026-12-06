# The baseline contains the admitted Lean, Mathlib and Comparator.
FROM mathesis-proof-environment AS sources
COPY --chown=65532:65532 environment/lean-toolchain environment/lakefile.toml environment/lake-manifest.json environment/mathesis-libraries.json environment/library-module.txt ./
RUN python3 - <<'PY'
import json
import pathlib
import re
import subprocess

manifest = json.loads(pathlib.Path("lake-manifest.json").read_text())
sources = {
    "trureturing": ("https://github.com/the-omega-institute/trureturing", "D5"),
    "omegamath": ("https://github.com/the-omega-institute/omegamath", "src"),
}
for pkg in manifest["packages"]:
    if pkg["name"] not in sources:
        continue
    url, directory = sources[pkg["name"]]
    revision = pkg["rev"]
    if pkg["url"].removesuffix(".git") != url or not re.fullmatch("[0-9a-f]{40}", revision):
        raise SystemExit("invalid pinned upstream package")
    path = pathlib.Path(".lake/packages", pkg["name"])
    subprocess.run(["git", "init", "--quiet", path], check=True)
    def git(*args):
        return subprocess.check_output(["git", "-C", path, *args], text=True)
    git("remote", "add", "origin", pkg["url"])
    git("fetch", "--quiet", "--depth=1", "--filter=blob:none", "origin", revision)
    git("sparse-checkout", "set", "--cone", directory)
    git("checkout", "--quiet", "--detach", revision)
    if git("rev-parse", "HEAD").strip() != revision:
        raise SystemExit("upstream checkout does not match the proof plan")
PY

# Compile the selected modules without network or credentials. Only their Lean
# artifacts are carried forward; the runtime toolchain comes from the baseline.
FROM sources AS compiled
RUN --network=none set -eu; \
    set --; \
    while IFS= read -r module; do set -- "$@" "+$module"; done < library-module.txt; \
    test "$#" -gt 0; \
    lake build "$@"; \
    while IFS= read -r module; do \
        file=$(printf '%s' "$module" | tr . /); \
        test -f ".lake/packages/trureturing/.lake/build/lib/lean/$file.olean"; \
    done < library-module.txt
RUN mkdir -p /tmp/prepared-packages && cd .lake/packages && \
    for package in trureturing omegamath; do \
        lib="$package/.lake/build/lib/lean"; \
        if [ -d "$lib" ]; then cp -R --parents "$lib" /tmp/prepared-packages/; fi; \
    done

FROM sources
COPY --from=compiled --chown=65532:65532 /tmp/prepared-packages/ .lake/packages/
