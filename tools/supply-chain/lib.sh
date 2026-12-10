#!/usr/bin/env bash
# Shared helpers for the supply-chain scripts (ADR 0013, ADR 0016). Sourced, not run.

set -euo pipefail

SC_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(cd "$SC_DIR/../.." && pwd)"
CACHE="$REPO/.cache"
STORE="$CACHE/store"      # mounted at /cache inside containers
# One tag per checkout (hash of its absolute path): a fetch in another clone must not
# move this tag and leave this checkout's .cache/image.id without an image.
IMAGE_TAG="portulan-supply-chain:local-$(printf '%s' "$REPO" | sha256sum | cut -c1-12)"

# Extra `docker run` arguments. Always empty in production; check-all.sh sets it to
# prove that the probe rejects a container that is not isolated. A shell array
# cannot be inherited from the environment.
declare -a SC_EXTRA_DOCKER_ARGS=()

# Fixture setup, selected explicitly by check-all.sh and by nothing else. Empty in
# production: the audit then uses the cached RustSec database and crates.io only,
# whatever files the audited tree contains. Values: advisory-synthetic | git-dep.
# Assigned here so that a value in the caller's environment is never used.
SC_FIXTURE=""

sc_die() { echo "FAIL: $*" >&2; exit 1; }

sc_need_docker() {
  command -v docker >/dev/null || sc_die "docker is required (ADR 0016)"
  docker info >/dev/null 2>&1 || sc_die "the docker daemon is not reachable"
}

# The exact Rust version, read from rust-toolchain.toml (single source of truth).
sc_pinned_rustc() {
  local v
  v="$(sed -n 's/^channel *= *"\([0-9][0-9.]*\)".*/\1/p' "$REPO/rust-toolchain.toml")"
  [[ "$v" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || sc_die "rust-toolchain.toml must pin one exact version"
  echo "$v"
}

# Build the image (network used here: base image pull and `cargo install`).
# The base is pinned by digest in the Dockerfile; the result is referred to by its
# content-addressed image ID, stored in the cache.
sc_build_image() {
  mkdir -p "$CACHE"
  docker build --iidfile "$CACHE/image.id" -t "$IMAGE_TAG" \
    -f "$SC_DIR/Dockerfile" "$SC_DIR" >&2
}

sc_image_id() {
  local id
  [ -s "$CACHE/image.id" ] || return 1
  id="$(cat "$CACHE/image.id")"
  [[ "$id" =~ ^sha256:[0-9a-f]{64}$ ]] || return 1
  docker image inspect "$id" >/dev/null 2>&1 || return 1
  echo "$id"
}

# Fail early, with a clear message, when the fetch step has not been run.
sc_require_cache() {
  sc_need_docker
  sc_image_id >/dev/null || sc_die "cache missing or incomplete: the build image is absent. Run tools/supply-chain/fetch.sh"
  [ -d "$STORE/vendor" ] && [ -s "$STORE/cargo-config.toml" ] \
    || sc_die "cache missing or incomplete: no vendored dependencies. Run tools/supply-chain/fetch.sh"
  [ -d "$STORE/advisory-dbs" ] && [ -n "$(ls -A "$STORE/advisory-dbs")" ] \
    || sc_die "cache missing or incomplete: no advisory database. Run tools/supply-chain/fetch.sh"
}

# Name of the dedicated Docker volume that holds target/ for a project: one volume
# per absolute project path (hash of the path), so names cannot collide.
sc_target_volume() {
  local p key
  p="$(cd "$1" && pwd)"
  key="$(printf '%s' "$p" | sha256sum | cut -c1-16)"
  echo "portulan-target-$key"
}

# Create the volume if needed and hand it to the invoking user. A new named volume
# is owned by root; the build runs as the invoking UID and must be able to write.
# No network, no capability but CHOWN, nothing else mounted.
sc_ensure_target_volume() {
  local vol="$1" image="$2"
  docker volume create "$vol" >/dev/null
  docker run --rm --network none --read-only --cap-drop ALL --cap-add CHOWN \
    --security-opt no-new-privileges --user 0:0 -v "$vol:/target" \
    --entrypoint chown "$image" "$(id -u):$(id -g)" /target
}

# Copy a project into a fresh directory, without .git and without local state.
# Prints the directory.
sc_stage() {
  local project="$1" dest
  mkdir -p "$CACHE"
  dest="$(mktemp -d "$CACHE/stage.XXXXXX")"
  tar -C "$project" \
    --exclude=./.git --exclude=./.cache --exclude=./target --exclude=./factory-logs \
    --exclude=./.harness --exclude=./.claude --exclude=./specs \
    -cf - . | tar -C "$dest" -xf -
  echo "$dest"
}

# The host's default gateway, read from the host routing table (never hard-coded).
# A default route without a gateway (point-to-point interface such as a VPN tunnel)
# shows 00000000: it is skipped, since 0.0.0.0 would make the probe test loopback.
sc_host_gateway() {
  local hex
  hex="$(awk 'NR>1 && $2=="00000000" && $3!="00000000" {print $3; exit}' /proc/net/route)"
  [ -n "$hex" ] || sc_die "no default route with a gateway on the host: cannot read the gateway for the isolation probe"
  printf '%d.%d.%d.%d\n' "0x${hex:6:2}" "0x${hex:4:2}" "0x${hex:2:2}" "0x${hex:0:2}"
}

# sc_run_fetch_container NETWORK PROJECT_DIR [ARGS...]
# Runs /sc/fetch.sh inside the fetch container. fetch.sh always passes NETWORK=bridge
# and no ARGS. check-all.sh passes NETWORK=none and the explicit options of
# container/fetch.sh (synthetic index and lockfiles) to test the yanked block.
# Network on (when asked), but: no host mount except the read-only sources copy
# (without .git), the cache and the read-only scripts/policy; no secret, no socket;
# same four environment variables as the build.
sc_run_fetch_container() {
  local network="$1" project="$2"; shift 2
  local image stage rc=0
  image="$(sc_image_id)"
  mkdir -p "$STORE"
  stage="$(sc_stage "$project")"
  trap 'rm -rf "$stage"' EXIT INT TERM
  docker run --rm --network "$network" --read-only --cap-drop ALL \
    --security-opt no-new-privileges \
    --user "$(id -u):$(id -g)" --tmpfs /tmp:rw,exec,mode=1777 \
    -v "$stage:/src:ro" \
    -v "$SC_DIR/container:/sc:ro" \
    -v "$REPO/deny.toml:/policy/deny.toml:ro" \
    -v "$STORE:/cache:rw" \
    -w /src \
    --entrypoint env "$image" \
    -i PATH=/opt/toolchain/bin:/opt/tools/bin:/usr/bin:/bin HOME=/tmp/home \
    CARGO_HOME=/tmp/cargo-home CARGO_TARGET_DIR=/tmp/target \
    bash /sc/fetch.sh "$@" || rc=$?
  rm -rf "$stage"
  trap - EXIT INT TERM
  return "$rc"
}

# sc_run_container NETWORK PROJECT_DIR MODE [ARGS...]
# Runs /sc/run.sh MODE inside the isolated container. The build and audit scripts
# always pass NETWORK=none. Sources are a read-only copy without .git, the cache is
# read-only, target/ is a dedicated named volume outside the sources.
sc_run_container() {
  local network="$1" project="$2" mode="$3"; shift 3
  local image gateway stage vol rc=0
  image="$(sc_image_id)"
  gateway="$(sc_host_gateway)"
  vol="$(sc_target_volume "$project")"
  sc_ensure_target_volume "$vol" "$image"
  stage="$(sc_stage "$project")"
  docker run --rm --network "$network" --read-only --cap-drop ALL \
    --security-opt no-new-privileges --pids-limit 1024 \
    --user "$(id -u):$(id -g)" --tmpfs /tmp:rw,exec,mode=1777 \
    -v "$stage:/src:ro" \
    -v "$SC_DIR/container:/sc:ro" \
    -v "$REPO/deny.toml:/policy/deny.toml:ro" \
    -v "$STORE:/cache:ro" \
    -v "$vol:/target:rw" \
    -w /src \
    ${SC_EXTRA_DOCKER_ARGS[@]+"${SC_EXTRA_DOCKER_ARGS[@]}"} \
    --entrypoint env "$image" \
    -i PATH=/opt/toolchain/bin:/opt/tools/bin:/usr/bin:/bin HOME=/tmp/home \
    CARGO_HOME=/tmp/cargo-home CARGO_TARGET_DIR=/target \
    bash /sc/run.sh "$mode" --rustc "$(sc_pinned_rustc)" --gateway "$gateway" \
    --host-home "$HOME" --fixture "$SC_FIXTURE" -- "$@" || rc=$?
  rm -rf "$stage"
  return "$rc"
}
