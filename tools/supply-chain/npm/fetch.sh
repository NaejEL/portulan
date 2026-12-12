#!/usr/bin/env bash
# <fetch>: the only networked step. npm ci --ignore-scripts, then a blocking npm audit,
# then the audit stamp. Everything runs in a pinned Node container (ADR 0013, ADR 0016).
# Usage: bash tools/supply-chain/npm/fetch.sh
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
fe_main_fetch "$@"
