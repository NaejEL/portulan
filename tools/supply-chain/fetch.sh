#!/usr/bin/env bash
# <fetch>: the only step that uses the network (ADR 0016).
# 1. builds the image if absent (base pinned by digest, cargo-deny at an exact version);
# 2. in a container with network but no secrets: checks that no locked crate is
#    yanked (ADR 0021; a yanked crate blocks the fetch), vendors the dependencies and
#    fetches the RustSec advisory database, both into the uncommitted cache.
# Usage: tools/supply-chain/fetch.sh [--rebuild-image]
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

sc_need_docker
if [ "${1:-}" = "--rebuild-image" ] || ! sc_image_id >/dev/null; then
  sc_build_image
fi

sc_run_fetch_container bridge "$REPO"
echo "fetch: done. Cache in $STORE (not committed)."
