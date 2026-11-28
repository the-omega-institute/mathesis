#!/usr/bin/env bash
# This profile belongs only to the disposable GitHub-hosted contribution runner.
# It grants user namespaces without granting host capabilities to submitted Lean.
set -euo pipefail
profile=unconfined
if [ "$(cat /sys/module/apparmor/parameters/enabled 2>/dev/null || true)" = Y ]; then
  if ! command -v apparmor_parser >/dev/null; then
    sudo apt-get update -qq
    sudo apt-get install -y --no-install-recommends apparmor
  fi
  rules=$(mktemp)
  trap 'rm -f "$rules"' EXIT
  printf '%s\n' 'abi <abi/4.0>,' \
    'profile mathesis-proof-userns flags=(unconfined) {' '  userns,' '}' > "$rules"
  sudo apparmor_parser -r "$rules"
  profile=mathesis-proof-userns
fi
echo "MATHESIS_APPARMOR_PROFILE=$profile" >> "$GITHUB_ENV"
