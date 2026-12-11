#!/usr/bin/env bash
# <build>: offline build and tests inside the isolated container (ADR 0016).
# Order: isolation probe, audit, clippy, build, test. A failure at any step stops
# the run; nothing is compiled unless the probe and the audit have passed.
# Refuses to run as root (ADR 0016). The work is in lib.sh (sc_main_build).
# Usage: tools/supply-chain/build.sh [PROJECT_DIR]   (default: the repository root)
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
sc_main_build "$@"
