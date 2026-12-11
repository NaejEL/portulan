#!/usr/bin/env bash
# <audit>: cargo-deny on advisories, licences and sources, offline, inside the
# isolated container (ADR 0016), and the refusal of [patch] and [replace] (ADR 0021).
# Policy: deny.toml at the repository root.
# Refuses to run as root (ADR 0016). The work is in lib.sh (sc_main_audit).
# Usage: tools/supply-chain/audit.sh [PROJECT_DIR]   (default: the repository root)
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
sc_main_audit "$@"
