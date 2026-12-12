#!/usr/bin/env bash
# check-all.sh, AC4: run the audit against a local registry stub (no network).
#   audit-stub-in.sh advisory|empty
set -euo pipefail
mode="$1"
mkdir -p "$HOME" /tmp/work
cp -a /fx/advisory/project/. /tmp/work/
node /fx/advisory/registry-stub.mjs 4873 "$mode" &
stub=$!
trap 'kill "$stub" 2>/dev/null || true' EXIT
for _ in 1 2 3 4 5 6 7 8 9 10; do
  (exec 3<>/dev/tcp/127.0.0.1/4873) 2>/dev/null && break
  sleep 0.3
done
cd /tmp/work
npm_config_registry=http://127.0.0.1:4873/ node /sc/audit.mjs
