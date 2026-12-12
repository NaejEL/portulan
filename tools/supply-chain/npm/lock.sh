#!/usr/bin/env bash
# Maintenance: regenerates front/package-lock.json from front/package.json in a networked
# container (scripts disabled). Run fetch.sh afterwards.
# Usage: bash tools/supply-chain/npm/lock.sh
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
fe_main_lock "$@"
