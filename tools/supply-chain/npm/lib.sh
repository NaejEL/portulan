#!/usr/bin/env bash
# Shared helpers of the npm supply-chain tooling (ADR 0013, ADR 0016, SPEC front-end-v1).
# Sourced, not run. Every entry script holds one call to an fe_main_* function below,
# whose first statement is the refusal to run as root.

set -euo pipefail

FE_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(cd "$FE_DIR/../../.." && pwd)"
CACHE="$REPO/.cache/front"

# Pinned images (AC7). To update a digest, see docs/supply-chain-npm.md.
NODE_IMAGE='node@sha256:f3690d9da7fcdea20facb2f14f08cbd0f6e442164d8b4bae44f11e850597b48f'                 # node:24-bookworm-slim
PW_IMAGE='mcr.microsoft.com/playwright@sha256:d25b33f3d4d72b7cdc149823ebe8ced8df5d9cd2ceb543cfc92e1bfac071d2e5' # v1.65.2-noble

# The routing table read for the host's default gateway.
FE_ROUTE_FILE=/proc/net/route
declare -a FE_STAGE_DIRS=()

fe_die() { echo "FAIL: $*" >&2; exit 1; }
fe_uid() { id -u; }
fe_user() { printf '%s:%s\n' "$(fe_uid)" "$(id -g)"; }

fe_refuse_root() {
  [ "$(fe_uid)" != 0 ] \
    || fe_die "this script must not run as root: the containers run with the invoking user's UID (ADR 0016). Run it as your normal user, without sudo."
}

fe_need_docker() {
  command -v docker >/dev/null || fe_die "docker is required (ADR 0016)"
  docker info >/dev/null 2>&1 || fe_die "the docker daemon is not reachable"
}

fe_dirs() { mkdir -p "$CACHE/npm-cache" "$CACHE/node_modules" "$CACHE/dist" "$CACHE/out/shots" "$CACHE/state"; }

# git without the user's or the system's configuration.
fe_git() {
  env -u GIT_DIR -u GIT_WORK_TREE -u GIT_INDEX_FILE -u GIT_CEILING_DIRECTORIES \
    GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 git "$@"
}

# The files of the front end's inputs: tracked files plus untracked files that are not
# ignored, minus deleted ones, minus node_modules/dist/.npm-cache. NUL-separated.
fe_stage_list() {
  LC_ALL=C comm -z -23 \
    <(cd "$REPO" && fe_git ls-files -z --cached --others --exclude-standard -- \
        front schemas/collector-output.schema.json docs/api/core-http-api.md docs/supply-chain-npm.md \
        | LC_ALL=C sort -z -u) \
    <(cd "$REPO" && fe_git ls-files -z --deleted | LC_ALL=C sort -z -u) \
    | awk -v RS='\0' -v ORS='\0' '
        { n = split($0, c, "/"); skip = 0
          for (i = 1; i <= n; i++) if (c[i] == ".git" || c[i] == "node_modules" || c[i] == "dist" || c[i] == ".npm-cache") skip = 1
          if (!skip && $0 != "") print }'
}

# fe_stage: a copy of the inputs, without any .git entry. Prints the directory.
fe_stage() {
  local dest
  mkdir -p "$CACHE"
  dest="$(mktemp -d "$CACHE/stage.XXXXXX")" || return 1
  fe_stage_list | tar -C "$REPO" --null --no-recursion -T - -cf - | tar -C "$dest" -xf - \
    || { rm -rf "$dest"; return 1; }
  find "$dest" -name .git -prune -exec rm -rf {} +
  echo "$dest"
}

fe_cleanup_stages() {
  local d
  for d in ${FE_STAGE_DIRS[@]+"${FE_STAGE_DIRS[@]}"}; do rm -rf "$d"; done
  return 0
}

# The host's default gateway, read at run time (never hard-coded). A route without a
# gateway (point-to-point interface) is skipped.
fe_host_gateway() {
  local hex
  hex="$(awk 'NR>1 && $2=="00000000" && $3!="00000000" {print $3; exit}' "$FE_ROUTE_FILE")"
  [ -n "$hex" ] || fe_die "no default route with a gateway on the host: the isolation probe reads it and proves the container cannot reach it."
  printf '%d.%d.%d.%d\n' "0x${hex:6:2}" "0x${hex:4:2}" "0x${hex:2:2}" "0x${hex:0:2}"
}

fe_require_cache() {
  fe_need_docker
  [ -d "$CACHE/node_modules" ] && [ -n "$(ls -A "$CACHE/node_modules" 2>/dev/null)" ] \
    || fe_die "cache missing: no node_modules. Run: bash tools/supply-chain/npm/fetch.sh"
}

# fe_node_none MOUNT_ARGS... -- COMMAND...: a Node container with no network, the
# repository mounted read-only at /repo and the container scripts at /sc.
fe_node_none() {
  local -a mounts=()
  while [ "$#" -gt 0 ] && [ "$1" != -- ]; do mounts+=("$1"); shift; done
  shift
  docker run --rm --network none --read-only --cap-drop ALL --security-opt no-new-privileges \
    --pids-limit 512 --user "$(fe_user)" --tmpfs /tmp:rw,exec,mode=1777,size=512m \
    -v "$REPO:/repo:ro" -v "$FE_DIR/container:/sc:ro" -v "$REPO/deny.toml:/policy/deny.toml:ro" \
    -v "$FE_DIR/fixtures:/fx:ro" ${mounts[@]+"${mounts[@]}"} \
    -w /tmp --entrypoint env "$NODE_IMAGE" \
    -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/tmp/home "$@"
}

# ------------------------------------------------------------ entry points

fe_main_fetch() {
  local stage
  fe_refuse_root
  trap fe_cleanup_stages EXIT
  fe_need_docker
  fe_dirs
  stage="$(fe_stage)"; FE_STAGE_DIRS+=("$stage")
  # The only networked step. No host mount but the read-only copy of the sources
  # (without .git), the read-only scripts, and the cache/state directories under .cache/.
  docker run --rm --network bridge --read-only --cap-drop ALL --security-opt no-new-privileges \
    --pids-limit 1024 --user "$(fe_user)" --tmpfs /tmp:rw,exec,mode=1777,size=2g \
    -v "$stage:/src:ro" -v "$FE_DIR/container:/sc:ro" \
    -v "$CACHE/npm-cache:/npmcache:rw" -v "$CACHE/node_modules:/deps:rw" -v "$CACHE/state:/state:rw" \
    -w /tmp --entrypoint env "$NODE_IMAGE" \
    -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/tmp/home npm_config_cache=/npmcache \
    npm_config_ignore_scripts=true npm_config_update_notifier=false npm_config_fund=false \
    npm_config_maxsockets=4 npm_config_fetch_retries=6 npm_config_fetch_timeout=120000 \
    bash /sc/fetch-in.sh --src /src --project front --deps /deps --stamp /state/audit.stamp
  echo "fetch: done. Cache in $CACHE (not committed)."
}

fe_main_lock() {
  local stage
  fe_refuse_root
  trap fe_cleanup_stages EXIT
  fe_need_docker
  fe_dirs
  stage="$(fe_stage)"; FE_STAGE_DIRS+=("$stage")
  rm -f "$CACHE/state/new-lock.json"
  docker run --rm --network bridge --read-only --cap-drop ALL --security-opt no-new-privileges \
    --pids-limit 1024 --user "$(fe_user)" --tmpfs /tmp:rw,exec,mode=1777,size=1g \
    -v "$stage:/src:ro" -v "$FE_DIR/container:/sc:ro" \
    -v "$CACHE/npm-cache:/npmcache:rw" -v "$CACHE/state:/state:rw" \
    -w /tmp --entrypoint env "$NODE_IMAGE" \
    -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/tmp/home npm_config_cache=/npmcache \
    npm_config_ignore_scripts=true npm_config_update_notifier=false npm_config_fund=false \
    bash /sc/lock-in.sh
  if ! cmp -s "$CACHE/state/new-lock.json" "$REPO/front/package-lock.json"; then
    cp "$CACHE/state/new-lock.json" "$REPO/front/package-lock.json"
    echo "lock: front/package-lock.json updated. Run: bash tools/supply-chain/npm/fetch.sh"
  else
    echo "lock: front/package-lock.json unchanged."
  fi
}

fe_main_build() {
  local stage gw
  fe_refuse_root
  trap fe_cleanup_stages EXIT
  fe_require_cache
  gw="$(fe_host_gateway)"
  fe_dirs
  stage="$(fe_stage)"; FE_STAGE_DIRS+=("$stage")
  rm -f "$CACHE/out/component.xml"
  docker run --rm --network none --read-only --cap-drop ALL --security-opt no-new-privileges \
    --pids-limit 1024 --user "$(fe_user)" --tmpfs /tmp:rw,exec,mode=1777,size=1g \
    -v "$stage:/src:ro" -v "$FE_DIR/container:/sc:ro" -v "$REPO/deny.toml:/policy/deny.toml:ro" \
    -v "$CACHE/node_modules:/nm/node_modules:ro" -v "$CACHE/state:/state:ro" \
    -v "$CACHE/out:/out:rw" -v "$CACHE/dist:/dist:rw" \
    -w /tmp --entrypoint env "$NODE_IMAGE" \
    -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/tmp/home \
    bash /sc/build-in.sh --gateway "$gw"
}

fe_main_e2e() {
  local stage gw
  fe_refuse_root
  trap fe_cleanup_stages EXIT
  fe_require_cache
  [ -s "$CACHE/dist/index.html" ] || fe_die "no build output. Run: bash tools/supply-chain/npm/build.sh"
  gw="$(fe_host_gateway)"
  fe_dirs
  stage="$(fe_stage)"; FE_STAGE_DIRS+=("$stage")
  rm -f "$CACHE/out/e2e.xml"
  docker run --rm --network none --ipc=host --read-only --cap-drop ALL --security-opt no-new-privileges \
    --pids-limit 4096 --user "$(fe_user)" --tmpfs /tmp:rw,exec,mode=1777,size=2g \
    -v "$stage:/src:ro" -v "$FE_DIR/container:/sc:ro" \
    -v "$CACHE/node_modules:/nm/node_modules:ro" -v "$CACHE/dist:/dist:ro" -v "$CACHE/out:/out:rw" \
    -w /tmp --entrypoint env "$PW_IMAGE" \
    -i PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin HOME=/tmp/home \
    PLAYWRIGHT_BROWSERS_PATH=/ms-playwright E2E_OUT=/out E2E_DIST=/dist \
    bash /sc/e2e-in.sh --gateway "$gw"
}

# serve.sh [SCENARIO] [--port N] [MOCK ARGS...]
fe_main_serve() {
  local stage scenario=problems port=4173
  local -a extra=()
  fe_refuse_root
  trap fe_cleanup_stages EXIT
  fe_need_docker
  if [ "$#" -gt 0 ] && [[ "$1" != --* ]]; then scenario="$1"; shift; fi
  while [ "$#" -gt 0 ]; do
    case "$1" in
      --port) port="$2"; shift 2 ;;
      *) extra+=("$1"); shift ;;
    esac
  done
  [[ "$port" =~ ^[0-9]+$ ]] || fe_die "--port needs a number"
  [ -s "$CACHE/dist/index.html" ] || fe_die "no build output. Run: bash tools/supply-chain/npm/build.sh"
  stage="$(fe_stage)"; FE_STAGE_DIRS+=("$stage")
  echo "Portulan front end and mock API, scenario '$scenario': http://127.0.0.1:$port/  (Ctrl-C to stop)"
  docker run --rm --init --network bridge -p "127.0.0.1:$port:4173" --read-only --cap-drop ALL \
    --security-opt no-new-privileges --user "$(fe_user)" --tmpfs /tmp:rw,exec,mode=1777,size=256m \
    -v "$stage:/src:ro" -v "$CACHE/dist:/dist:ro" \
    -w /tmp --entrypoint env "$NODE_IMAGE" \
    -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/tmp/home \
    node /src/front/mock/server.mjs --host 0.0.0.0 --port 4173 --scenario "$scenario" --dist /dist \
    ${extra[@]+"${extra[@]}"}
}

fe_main_check_all() {
  fe_refuse_root
  # shellcheck source=check-all-checks.sh
  source "$FE_DIR/check-all-checks.sh"
}
