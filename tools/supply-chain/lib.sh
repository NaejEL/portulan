#!/usr/bin/env bash
# Shared helpers for the supply-chain scripts (ADR 0013, ADR 0016, ADR 0039). Sourced,
# not run. Every entry script (fetch.sh, audit.sh, build.sh, lock.sh, check-all.sh)
# holds one call to a sc_main_* function below, whose first statement is the refusal
# to run as root.

set -euo pipefail

SC_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(cd "$SC_DIR/../.." && pwd)"
CACHE="$REPO/.cache"
STORE="$CACHE/store"      # mounted at /cache inside containers
# One tag per checkout (hash of its absolute path): a fetch in another clone must not
# move this tag and leave this checkout's .cache/image.id without an image.
IMAGE_TAG="portulan-supply-chain:local-$(printf '%s' "$REPO" | sha256sum | cut -c1-12)"
# SHA-256 of the Dockerfile the image was built from, recorded next to image.id.
IMAGE_DOCKERFILE_SUM="$CACHE/image.dockerfile.sha256"

# Test-only settings. Each one is assigned here and is never read from the caller's
# environment: a value in the environment is never used. Only check-all.sh sets them,
# inside its own process, and an entry script is a new process that sources this file
# again, so nothing set by check-all.sh reaches it.

# Extra `docker run` arguments. Always empty in production; check-all.sh sets it to
# prove that the probe rejects a container that is not isolated. A shell array
# cannot be inherited from the environment.
declare -a SC_EXTRA_DOCKER_ARGS=()
# Extra NAME=value words placed after `env -i` of the build container, to prove that
# the probe rejects a variable outside the four allowed.
declare -a SC_EXTRA_ENV=()
# Label arguments added to every container started in this process, so that
# check-all.sh can remove its own containers and no other.
declare -a SC_LABEL_ARGS=()
# Staged directories created in this process, removed by sc_cleanup_stages.
declare -a SC_STAGE_DIRS=()
# Fixture setup, selected explicitly by check-all.sh and by nothing else. Empty in
# production: the audit then uses the cached RustSec database and crates.io only,
# whatever files the audited tree contains. Values: advisory-synthetic | git-dep.
SC_FIXTURE=""
# 1: stage the project as a plain copy, keeping any .git entry (a test of the probe).
SC_STAGE_RAW=0
# The routing table read for the host's default gateway.
SC_ROUTE_FILE=/proc/net/route

sc_die() { echo "FAIL: $*" >&2; exit 1; }

# The invoking user's UID: the only place of the tooling that reads it. check-all.sh
# redefines this function, in a subshell, to show the refusal of root.
sc_uid() { id -u; }

# The `--user` argument of every container: the invoking UID and GID.
sc_user() { printf '%s:%s\n' "$(sc_uid)" "$(id -g)"; }

# ADR 0016: the containers run as the invoking user's UID. Running as root would make
# that UID 0.
sc_refuse_root() {
  [ "$(sc_uid)" != 0 ] \
    || sc_die "this script must not run as root: the containers run with the invoking user's UID (ADR 0016), and UID 0 would make them root. Run it as your normal user, without sudo."
}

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
# content-addressed image ID, stored in the cache, next to the SHA-256 of the
# Dockerfile it was built from.
sc_build_image() {
  mkdir -p "$CACHE"
  docker build --iidfile "$CACHE/image.id" -t "$IMAGE_TAG" \
    -f "$SC_DIR/Dockerfile" "$SC_DIR" >&2 || return 1
  sha256sum "$SC_DIR/Dockerfile" | cut -d' ' -f1 >"$IMAGE_DOCKERFILE_SUM"
}

sc_image_id() {
  local id
  [ -s "$CACHE/image.id" ] || return 1
  id="$(cat "$CACHE/image.id")"
  [[ "$id" =~ ^sha256:[0-9a-f]{64}$ ]] || return 1
  docker image inspect "$id" >/dev/null 2>&1 || return 1
  echo "$id"
}

# 0 when the Dockerfile has not changed since the image was built. An absent record
# counts as a change.
sc_image_current() {
  [ -s "$IMAGE_DOCKERFILE_SUM" ] || return 1
  [ "$(cat "$IMAGE_DOCKERFILE_SUM")" = "$(sha256sum "$SC_DIR/Dockerfile" | cut -d' ' -f1)" ]
}

# Fail early, with a clear message, when the fetch step has not been run.
sc_require_cache() {
  sc_need_docker
  sc_image_id >/dev/null || sc_die "cache missing or incomplete: the build image is absent. Run tools/supply-chain/fetch.sh"
  sc_image_current || sc_die "the build image does not match the Dockerfile. Run tools/supply-chain/fetch.sh"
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

# Create the volume if needed and make sure the invoking user owns it. A new named
# volume is owned by root, and the build runs as the invoking UID and must be able to
# write. The check runs as the invoking user. Only when the volume is not owned by
# that user does the one root container of the tooling start: no network, read-only
# root, capability CHOWN only, nothing mounted but the volume. It prints one line
# when it runs.
sc_ensure_target_volume() {
  local vol="$1" image="$2" user uid
  user="$(sc_user)" || return 1
  uid="$(sc_uid)" || return 1
  docker volume create "$vol" >/dev/null || return 1
  if docker run --rm --network none --read-only --cap-drop ALL \
      --security-opt no-new-privileges --user "$user" \
      ${SC_LABEL_ARGS[@]+"${SC_LABEL_ARGS[@]}"} \
      -v "$vol:/target" --entrypoint sh "$image" \
      -c '[ "$(stat -c %u /target)" = "$1" ] && [ -w /target ]' _ "$uid" >/dev/null 2>&1; then
    return 0
  fi
  docker run --rm --network none --read-only --cap-drop ALL --cap-add CHOWN \
    --security-opt no-new-privileges --user 0:0 \
    ${SC_LABEL_ARGS[@]+"${SC_LABEL_ARGS[@]}"} \
    -v "$vol:/target" --entrypoint chown "$image" "$user" /target || return 1
  echo "target volume: ownership set"
}

# git, with the user's and the system's configuration left out, so that the list of
# staged files does not change with it, and without any repository selected by the
# environment.
sc_git() {
  env -u GIT_DIR -u GIT_WORK_TREE -u GIT_INDEX_FILE -u GIT_CEILING_DIRECTORIES \
    GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 git "$@"
}

# 0 when the project is inside a git work tree and is not itself ignored by it.
sc_stage_uses_git() {
  local project="$1"
  sc_git -C "$project" rev-parse --show-toplevel >/dev/null 2>&1 || return 1
  ! sc_git -C "$project" check-ignore -q "$project" 2>/dev/null
}

# The files git lists for a project: tracked files plus untracked files that are not
# ignored (ADR 0039), minus tracked files deleted from the work tree, minus the
# local state that never enters a container (ADR 0042), and minus any entry that has
# a component named .git. NUL-separated.
sc_stage_list() {
  local project="$1"
  LC_ALL=C comm -z -23 \
    <(cd "$project" && sc_git ls-files -z --cached --others --exclude-standard | LC_ALL=C sort -z -u) \
    <(cd "$project" && sc_git ls-files -z --deleted | LC_ALL=C sort -z -u) \
    | awk -v RS='\0' -v ORS='\0' '
        { n = split($0, c, "/"); skip = 0
          for (i = 1; i <= n; i++) if (c[i] == ".git") skip = 1
          if (c[1] == ".cache" || c[1] == "target" || c[1] == "factory-logs" \
              || c[1] == ".harness" || c[1] == ".claude" || c[1] == "specs") skip = 1
          if (!skip && $0 != "") print }'
}

# Copy a project into a fresh directory, without any .git entry (at any depth) and
# without local state. Prints the directory. The copy holds what git lists (tracked
# files and untracked files that are not ignored) when the project is inside a work
# tree and is not itself ignored; otherwise (a project outside any repository, or in
# an ignored directory such as the throw-away copies under .cache/) it is the whole
# directory. A nested repository is listed by git as one directory and is staged
# empty. A directory that cannot be read makes the staging fail.
sc_stage() {
  local project="$1" dest
  mkdir -p "$CACHE" || return 1
  dest="$(mktemp -d "$CACHE/stage.XXXXXX")" || return 1
  if [ "$SC_STAGE_RAW" = 1 ]; then
    tar -C "$project" --exclude=./.cache --exclude=./target -cf - . | tar -C "$dest" -xf - \
      || { rm -rf "$dest"; return 1; }
    echo "$dest"
    return 0
  fi
  if sc_stage_uses_git "$project"; then
    sc_stage_list "$project" | tar -C "$project" --null --no-recursion -T - -cf - | tar -C "$dest" -xf - \
      || { rm -rf "$dest"; return 1; }
  else
    tar -C "$project" \
      --exclude=.git --exclude=./.cache --exclude=./target --exclude=./factory-logs \
      --exclude=./.harness --exclude=./.claude --exclude=./specs \
      -cf - . | tar -C "$dest" -xf - \
      || { rm -rf "$dest"; return 1; }
  fi
  # Whatever the way of copying, no .git entry stays.
  find "$dest" -name .git -prune -exec rm -rf {} + || { rm -rf "$dest"; return 1; }
  echo "$dest"
}

sc_cleanup_stages() {
  local d
  for d in ${SC_STAGE_DIRS[@]+"${SC_STAGE_DIRS[@]}"}; do rm -rf "$d"; done
  return 0
}

# The host's default gateway, read from the host routing table (never hard-coded).
# A default route without a gateway (point-to-point interface such as a VPN tunnel)
# shows 00000000: it is skipped, since 0.0.0.0 would make the probe test loopback.
# A host with no default route does not build (ADR 0039).
sc_host_gateway() {
  local hex
  hex="$(awk 'NR>1 && $2=="00000000" && $3!="00000000" {print $3; exit}' "$SC_ROUTE_FILE")"
  [ -n "$hex" ] || sc_die "no default route with a gateway on the host: the build needs one, because the isolation probe reads the host's gateway and proves that the container cannot reach it. Connect the host to a network that has a default route, then run it again."
  printf '%d.%d.%d.%d\n' "0x${hex:6:2}" "0x${hex:4:2}" "0x${hex:2:2}" "0x${hex:0:2}"
}

# sc_run_fetch_container NETWORK PROJECT_DIR [ARGS...]
# Runs /sc/fetch.sh inside the fetch container. fetch.sh always passes NETWORK=bridge
# and no ARGS. check-all.sh passes NETWORK=none and the explicit options of
# container/fetch.sh (synthetic index, lockfiles, probe) to test the fetch.
# Network on (when asked), but: no host mount except the read-only sources copy
# (without .git), the cache and the read-only scripts/policy; no secret, no socket;
# same four environment variables as the build.
sc_run_fetch_container() {
  local network="$1" project="$2"; shift 2
  local image stage user rc=0
  image="$(sc_image_id)" || return 1
  user="$(sc_user)" || return 1
  mkdir -p "$STORE" || return 1
  stage="$(sc_stage "$project")" || return 1
  SC_STAGE_DIRS+=("$stage")
  docker run --rm --network "$network" --read-only --cap-drop ALL \
    --security-opt no-new-privileges \
    --user "$user" --tmpfs /tmp:rw,exec,mode=1777 \
    ${SC_LABEL_ARGS[@]+"${SC_LABEL_ARGS[@]}"} \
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
  return "$rc"
}

# sc_run_lock_container PROJECT_DIR
# Resolves the lockfile in a container that has the network and no secret: a copy of
# the sources that the container may write, the read-only scripts, nothing else. The
# only file taken back is Cargo.lock, and only when it changed.
sc_run_lock_container() {
  local project="$1" image stage user rc=0
  image="$(sc_image_id)" || return 1
  user="$(sc_user)" || return 1
  stage="$(sc_stage "$project")" || return 1
  SC_STAGE_DIRS+=("$stage")
  docker run --rm --network bridge --read-only --cap-drop ALL \
    --security-opt no-new-privileges \
    --user "$user" --tmpfs /tmp:rw,exec,mode=1777 \
    ${SC_LABEL_ARGS[@]+"${SC_LABEL_ARGS[@]}"} \
    -v "$stage:/work:rw" \
    -v "$SC_DIR/container:/sc:ro" \
    -w /work \
    --entrypoint env "$image" \
    -i PATH=/opt/toolchain/bin:/opt/tools/bin:/usr/bin:/bin HOME=/tmp/home \
    CARGO_HOME=/tmp/cargo-home CARGO_TARGET_DIR=/tmp/target \
    bash /sc/lock.sh || rc=$?
  if [ "$rc" -eq 0 ] && ! cmp -s "$stage/Cargo.lock" "$project/Cargo.lock"; then
    cp "$stage/Cargo.lock" "$project/Cargo.lock" || rc=1
  fi
  rm -rf "$stage"
  return "$rc"
}

# sc_run_container NETWORK PROJECT_DIR MODE [ARGS...]
# Runs /sc/run.sh MODE inside the isolated container. The build and audit scripts
# always pass NETWORK=none. Sources are a read-only copy without .git, the cache is
# read-only, target/ is a dedicated named volume outside the sources.
sc_run_container() {
  local network="$1" project="$2" mode="$3"; shift 3
  local image gateway stage vol user rc=0
  image="$(sc_image_id)" || return 1
  gateway="$(sc_host_gateway)" || return 1
  user="$(sc_user)" || return 1
  vol="$(sc_target_volume "$project")" || return 1
  stage="$(sc_stage "$project")" || return 1
  SC_STAGE_DIRS+=("$stage")
  sc_ensure_target_volume "$vol" "$image" || { rm -rf "$stage"; return 1; }
  docker run --rm --network "$network" --read-only --cap-drop ALL \
    --security-opt no-new-privileges --pids-limit 1024 \
    --user "$user" --tmpfs /tmp:rw,exec,mode=1777 \
    ${SC_LABEL_ARGS[@]+"${SC_LABEL_ARGS[@]}"} \
    -v "$stage:/src:ro" \
    -v "$SC_DIR/container:/sc:ro" \
    -v "$REPO/deny.toml:/policy/deny.toml:ro" \
    -v "$STORE:/cache:ro" \
    -v "$vol:/target:rw" \
    -w /src \
    ${SC_EXTRA_DOCKER_ARGS[@]+"${SC_EXTRA_DOCKER_ARGS[@]}"} \
    --entrypoint env "$image" \
    -i ${SC_EXTRA_ENV[@]+"${SC_EXTRA_ENV[@]}"} \
    PATH=/opt/toolchain/bin:/opt/tools/bin:/usr/bin:/bin HOME=/tmp/home \
    CARGO_HOME=/tmp/cargo-home CARGO_TARGET_DIR=/target \
    bash /sc/run.sh "$mode" --rustc "$(sc_pinned_rustc)" --gateway "$gateway" \
    --host-home "$HOME" --fixture "$SC_FIXTURE" -- "$@" || rc=$?
  rm -rf "$stage"
  return "$rc"
}

# ------------------------------------------------------------ entry points
# Each entry script holds one call to one of these. The first statement of each is
# the refusal to run as root, so that no container starts for UID 0.

# sc_project_arg [DIR]: the absolute path of the project directory (default: the root).
sc_project_arg() { (cd "${1:-$REPO}" && pwd); }

sc_main_fetch() {
  sc_refuse_root
  trap sc_cleanup_stages EXIT
  sc_need_docker
  if [ "${1:-}" = "--rebuild-image" ] || ! sc_image_id >/dev/null || ! sc_image_current; then
    sc_build_image || exit 1
  fi
  sc_run_fetch_container bridge "$REPO" || exit 1
  echo "fetch: done. Cache in $STORE (not committed)."
}

sc_main_audit() {
  local project
  sc_refuse_root
  trap sc_cleanup_stages EXIT
  project="$(sc_project_arg "${1:-}")" || exit 1
  sc_require_cache
  sc_host_gateway >/dev/null || exit 1
  sc_run_container none "$project" audit || exit 1
}

sc_main_build() {
  local project
  sc_refuse_root
  trap sc_cleanup_stages EXIT
  project="$(sc_project_arg "${1:-}")" || exit 1
  sc_require_cache
  sc_host_gateway >/dev/null || exit 1
  sc_run_container none "$project" build || exit 1
}

sc_main_lock() {
  sc_refuse_root
  trap sc_cleanup_stages EXIT
  sc_need_docker
  sc_image_id >/dev/null || sc_die "the build image is absent. Run tools/supply-chain/fetch.sh"
  sc_image_current || sc_die "the build image does not match the Dockerfile. Run tools/supply-chain/fetch.sh"
  sc_run_lock_container "$REPO" || exit 1
  echo "lock: done. Run tools/supply-chain/fetch.sh so that the yanked check covers the new packages."
}

sc_main_check_all() {
  sc_refuse_root
  # shellcheck source=check-all-checks.sh
  source "$SC_DIR/check-all-checks.sh"
}
