#!/usr/bin/env bash
# <build>: offline. Isolation probe, audit-stamp check, licence check, tsc, component
# tests, production build, all in a container with no network.
# Usage: bash tools/supply-chain/npm/build.sh
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
fe_main_build "$@"
