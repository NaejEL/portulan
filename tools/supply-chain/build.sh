#!/usr/bin/env bash
# <build>: offline build and tests inside the isolated container (ADR 0016).
# Order: isolation probe, audit, clippy, build, test. A failure at any step stops
# the run; nothing is compiled unless the probe and the audit have passed.
# Usage: tools/supply-chain/build.sh [PROJECT_DIR]   (default: the repository root)
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

project="$(cd "${1:-$REPO}" && pwd)"
sc_require_cache
sc_run_container none "$project" build
