#!/usr/bin/env bash
# <check-all>: runs every acceptance check of the supply-chain specifications and prints
# one PASS/FAIL line per criterion. Exits 0 only if every check passes.
# Needs the cache: run fetch.sh first. Refuses to run as root (ADR 0016).
# The work is in lib.sh (sc_main_check_all), which runs check-all-checks.sh (the
# header of that file lists the specifications and the lines).
# Usage: tools/supply-chain/check-all.sh
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
sc_main_check_all "$@"
