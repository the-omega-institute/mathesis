#!/bin/sh
# Verify the committed registry through the selected native tools.
set -eu
cd "$(git rev-parse --show-toplevel)"
revision=$(git rev-parse HEAD)
work=$(mktemp -d)
cleanup() {
    rm "$work/facts.json" "$work/snapshot.json" "$work/inventory.json" 2>/dev/null || true
    rmdir "$work"
}
trap cleanup EXIT

# The native Git reader pins the registry bytes and candidate tree to HEAD.
{
    jq -nc --arg revision "$revision" '{mode:"config",config:".chrono-harness/config.json",base:$revision,candidate:$revision}'
    printf '%s\n' '{"op":"checked-out-snapshot","endpoint":"candidate"}' '{"op":"candidate-inventory"}'
    jq -c '{op:"checkout-excluding",artifacts:(.artifacts|map(.path))}' .chrono-harness/config.json
} | chrono-harness git-facts-v1 > "$work/facts.json"
jq -es --arg revision "$revision" '
    length==4 and all(.[]; has("Ok")) and
    (.[3].Ok | .head==$revision and .tracked==[] and .untracked==[] and
        all(.index_flags[]; .tag=="H"))
' "$work/facts.json" >/dev/null
jq -s '.[1].Ok' "$work/facts.json" > "$work/snapshot.json"
jq -s '.[2].Ok' "$work/facts.json" > "$work/inventory.json"
# The owning judge validates the complete native configuration and filemap.
jq '{operation:"snapshot",entry:".chrono-harness/config.json",documents:.values}' "$work/snapshot.json" |
    chrono-judge-registration worktree-inputs-v1 | jq -e '.effective_config==".chrono-harness/config.json"' >/dev/null

# Verify inventory coverage against the actual committed candidate, including
# the instruction symlink's type. The native facts carry the tree identity.
jq -e --slurpfile snapshot "$work/snapshot.json" '
    .entries as $inventory |
    ($snapshot[0].values[".chrono-harness/FILEMAP.json"].files) as $files |
    (($inventory|keys|sort)==($files|map(.path)|sort)) and
    all($files[]; . as $file |
        ($inventory[$file.path].mode=="120000") == ($file|has("symlink")))
' "$work/inventory.json" >/dev/null

jq '{filemap:.values[".chrono-harness/FILEMAP.json"],projects:.values[".chrono-harness/projects.json"]}' "$work/snapshot.json" |
    chrono-judge-registration execution-declarations-v1 |
    jq -e '.methods|has("Ok")' >/dev/null

# Exercise cross-project edges through the published Rust filemap judge.
check_selection() {
    source_path=$1
    expected_tests=$2
    jq --arg path "$source_path" '
        {base:[],candidate:[.values[".chrono-harness/FILEMAP.json"].files[] |
            .path as $file | .edges[] | {from:("file:"+$file),kind,to}],
            seeds:[{id:"changed-file",node:("file:"+$path),reference:$path,reason:"changed"}],
            reachable_only:true}
    ' "$work/snapshot.json" | chrono-judge-filemap closure-v1 |
        jq -e --argjson expected "$expected_tests" '.selected_tests|sort==$expected' >/dev/null
}
check_selection web/src/test/research-citations.json '["test:api-tests","test:web-tests"]'
check_selection api/crates/verifier/src/lib.rs '["test:api-tests","test:sdk-catalog-tests","test:sdk-contribute-tests","test:sdk-operations-tests","test:sdk-projection-tests","test:sdk-proof-harness-tests","test:verifier-tests"]'
check_selection api/crates/layer2-core/src/lib.rs '["test:api-tests","test:sdk-catalog-tests","test:sdk-operations-tests"]'
check_selection infra/verifier/lean-toolchain '["test:api-tests","test:sdk-proof-harness-tests","test:verifier-tests","test:web-tests"]'
check_selection sdk/catalog/projection/Cargo.toml '["test:sdk-catalog-tests","test:sdk-contribute-tests","test:sdk-operations-tests","test:sdk-projection-tests","test:sdk-proof-harness-tests"]'
printf 'Mathesis registry verified at %s\n' "$revision"
