#!/usr/bin/env bash
set -euo pipefail

checker=$1
image=$2
baseline=$image
if [[ -d "$image/mathlib/environment" ]]; then baseline="$image/mathlib"; fi

interface=$(ip -o route show default | awk 'NR == 1 { print $5 }')
rx_counter="/sys/class/net/$interface/statistics/rx_bytes"
rx_start=$(cat "$rx_counter")
started=$SECONDS
tag=mathesis-proof-environment
harness=$checker/target/release/mathesis-proof-harness
published=$("$harness" paper-base-image "$baseline")
if [[ -n "$published" ]] && docker pull --platform linux/amd64 "$published"; then
    docker tag "$published" "$tag"
    outcome="image hit: $published"
else
    outcome="cold build"
    if [[ -n "$published" ]]; then
        echo "Published foundation could not be pulled: $published"
    fi
    recipe="$checker/templates/Dockerfile"
    if [[ -f "$image/Dockerfile" ]]; then recipe="$image/Dockerfile"; fi
    docker build --platform linux/amd64 -f "$recipe" -t "$tag" "$baseline"
fi
printf 'Mathlib foundation %s, %s seconds, %s runner ingress bytes\n' \
    "$outcome" "$((SECONDS - started))" "$(( $(cat "$rx_counter") - rx_start ))" | tee -a "$GITHUB_STEP_SUMMARY"

if [[ "$baseline" != "$image" ]]; then
    python3 "$checker/templates/paper/release_cache.py" "$image"
    docker build --platform linux/amd64 -f "$checker/templates/paper/Dockerfile" -t "$tag" "$image"
fi
