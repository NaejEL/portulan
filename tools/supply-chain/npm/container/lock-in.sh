#!/usr/bin/env bash
# Regenerates the lockfile (network, scripts disabled). Run by lock.sh.
set -euo pipefail
mkdir -p "$HOME" /tmp/work
cp -a /src/front /tmp/work/front
cd /tmp/work/front
npm install --package-lock-only --ignore-scripts --no-audit --no-fund
cp package-lock.json /state/new-lock.json
