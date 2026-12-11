#!/usr/bin/env bash
# <lock>: adds to Cargo.lock the entries that the manifests need, in the supply-chain
# image, with the network and no secret. No version already locked changes, and
# Cargo.lock is the only file written. Run fetch.sh afterwards, so that the yanked
# check covers the new packages.
# Refuses to run as root (ADR 0016). The work is in lib.sh (sc_main_lock).
# Usage: tools/supply-chain/lock.sh
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
sc_main_lock "$@"
