#!/usr/bin/env bash
# Prints one line per supply-chain criterion: FE-AC<n>: PASS or FE-AC<n>: FAIL <reason>.
# Runs the real fetch (network) when the cache is absent, the real build, and the fixtures.
# Usage: bash tools/supply-chain/npm/check-all.sh
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
fe_main_check_all "$@"
