# Extended only by a checker-pinned profile. The original Mathlib build and
# the offline Comparator runtime come from the fixed-target image.
FROM mathesis-proof-environment
COPY --chown=65532:65532 environment/lean-toolchain environment/lakefile.toml environment/lake-manifest.json environment/mathesis-libraries.json environment/library-module.txt ./
RUN set -eu; \
    package=.lake/packages/trureturing; \
    revision=$(awk '/^\[\[require\]\]/ { found=0 } $0 == "name = \"trureturing\"" { found=1 } found && $1 == "rev" { gsub(/"/, "", $3); print $3 }' lakefile.toml); \
    url=$(awk '/^\[\[require\]\]/ { found=0 } $0 == "name = \"trureturing\"" { found=1 } found && $1 == "git" { gsub(/"/, "", $3); print $3 }' lakefile.toml); \
    echo "$revision" | grep -Eq '^[0-9a-f]{40}$'; \
    git init -q "$package"; \
    git -C "$package" remote add origin "$url"; \
    git -C "$package" fetch -q --depth 1 --filter=blob:none origin "$revision"; \
    git -C "$package" sparse-checkout set --cone D5; \
    git -C "$package" checkout -q --detach "$revision"; \
    test "$(git -C "$package" rev-parse HEAD)" = "$revision"; \
    set --; \
    while IFS= read -r module; do set -- "$@" "+$module"; done < library-module.txt; \
    test "$#" -gt 0; \
    lake build "$@"; \
    while IFS= read -r module; do \
        test -f "$package/.lake/build/lib/lean/$(echo "$module" | tr . /).olean"; \
    done < library-module.txt
