#!/usr/bin/env bash
# The fetch procedure, run inside a Node container. Used by fetch.sh (network) and by
# check-all.sh on fixtures (no network).
#   fetch-in.sh --src DIR --project SUBDIR [--deps DIR] [--stamp FILE] [--offline] [--allow-scripts] [--no-audit]
# --allow-scripts is for check-all.sh's control run only: it proves that a fixture's
# scripts would write their markers if they were not disabled.
set -euo pipefail
src=/src project=front deps="" stamp="" offline=0 allow=0 audit=1
while [ "$#" -gt 0 ]; do
  case "$1" in
    --src) src="$2"; shift 2 ;;
    --project) project="$2"; shift 2 ;;
    --deps) deps="$2"; shift 2 ;;
    --stamp) stamp="$2"; shift 2 ;;
    --offline) offline=1; shift ;;
    --allow-scripts) allow=1; shift ;;
    --no-audit) audit=0; shift ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
mkdir -p "$HOME" /tmp/work
cp -a "$src/." /tmp/work/
cd "/tmp/work/$project"
args=(ci --no-audit --no-fund)
[ "$offline" = 1 ] && args+=(--offline)
if [ "$allow" = 1 ]; then
  unset npm_config_ignore_scripts
else
  args+=(--ignore-scripts)
fi
npm "${args[@]}"
echo "install markers: $(find /tmp/work -maxdepth 3 -name 'MARKER-*' | wc -l)"
if [ "$audit" = 1 ]; then
  node /sc/audit.mjs
fi
if [ -n "$deps" ]; then
  find "$deps" -mindepth 1 -delete
  cp -a node_modules/. "$deps"/
fi
if [ -n "$stamp" ]; then
  sha256sum package-lock.json | cut -d' ' -f1 >"$stamp"
  echo "audit stamp written: $(cat "$stamp")"
fi
