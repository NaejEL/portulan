#!/usr/bin/env bash
# <fetch>: the only step that uses the network (ADR 0016).
# 1. builds the image if it is absent or if the Dockerfile changed since it was built
#    (base pinned by digest, cargo-deny at an exact version);
# 2. in a container with network but no secrets: refuses [patch] and [replace] (ADR 0039),
#    checks that no locked crate is yanked (ADR 0021; a yanked crate blocks the fetch),
#    vendors the dependencies and fetches the RustSec advisory database, both into the
#    uncommitted cache. The previous cache is replaced only when all of that succeeded.
# Refuses to run as root (ADR 0016). The work is in lib.sh (sc_main_fetch).
# Usage: tools/supply-chain/fetch.sh [--rebuild-image]
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
sc_main_fetch "$@"
