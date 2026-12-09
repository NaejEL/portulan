#!/usr/bin/env bash
# <audit>: cargo-deny on advisories, licences and sources, offline, inside the
# isolated container (ADR 0016). Policy: deny.toml at the repository root.
# Usage: tools/supply-chain/audit.sh [PROJECT_DIR]   (default: the repository root)
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

project="$(cd "${1:-$REPO}" && pwd)"
sc_require_cache
sc_run_container none "$project" audit
