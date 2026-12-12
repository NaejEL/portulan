#!/usr/bin/env bash
# <e2e>: offline. End-to-end tests and screenshots in the pinned Playwright image.
# Usage: bash tools/supply-chain/npm/e2e.sh
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
fe_main_e2e "$@"
