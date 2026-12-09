#!/usr/bin/env bash
# <fetch>: the only step that uses the network (ADR 0016).
# 1. builds the image if absent (base pinned by digest, cargo-deny at an exact version);
# 2. in a container with network but no secrets: vendors the dependencies and
#    fetches the RustSec advisory database, both into the uncommitted cache.
# Usage: tools/supply-chain/fetch.sh [--rebuild-image]
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

sc_need_docker
if [ "${1:-}" = "--rebuild-image" ] || ! sc_image_id >/dev/null; then
  sc_build_image
fi
image="$(sc_image_id)"

mkdir -p "$STORE"
stage="$(sc_stage "$REPO")"
trap 'rm -rf "$stage"' EXIT

# Network on, but: no host mount except the read-only sources copy (without .git),
# the cache and the read-only scripts/policy; no secret, no socket; same four
# environment variables as the build.
docker run --rm --read-only --cap-drop ALL --security-opt no-new-privileges \
  --user "$(id -u):$(id -g)" --tmpfs /tmp:rw,exec,mode=1777 \
  -v "$stage:/src:ro" \
  -v "$SC_DIR/container:/sc:ro" \
  -v "$REPO/deny.toml:/policy/deny.toml:ro" \
  -v "$STORE:/cache:rw" \
  -w /src \
  --entrypoint env "$image" \
  -i PATH=/opt/toolchain/bin:/opt/tools/bin:/usr/bin:/bin HOME=/tmp/home \
  CARGO_HOME=/tmp/cargo-home CARGO_TARGET_DIR=/tmp/target \
  bash /sc/fetch.sh
echo "fetch: done. Cache in $STORE (not committed)."
