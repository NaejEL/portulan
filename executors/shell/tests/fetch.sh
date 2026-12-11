#!/bin/sh
# The only step of the shell executor bench that uses the network (ADR 0013, ADR 0016).
# Pulls the base images listed in images.env (each by digest), then builds the two derived
# images (a base plus jq). Safe to run twice. run.sh never pulls and never builds.
# Usage: executors/shell/tests/fetch.sh
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
. "$HERE/images.env"

command -v docker >/dev/null 2>&1 || { echo "FAIL: docker is required" >&2; exit 1; }
docker info >/dev/null 2>&1 || { echo "FAIL: the docker daemon is not reachable" >&2; exit 1; }

for img in "$IMG_BUSYBOX" "$IMG_OPENWRT" "$IMG_DEBIAN_BASE" "$IMG_ALPINE_BASE"; do
  case $img in
    *@sha256:????????????????????????????????????????????????????????????????) ;;
    *) echo "FAIL: not a digest reference: $img" >&2; exit 1 ;;
  esac
  echo "fetch: pulling $img"
  docker pull --quiet "$img" >/dev/null
done

# jq is installed by the package manager at fetch time and is never run by the executor
# (its exact version cannot change a result). The bases are pinned by digest.
echo "fetch: building $IMG_DASH_JQ"
printf 'FROM %s\nUSER root\nRUN apt-get update >/dev/null && apt-get install -y --no-install-recommends jq >/dev/null && rm -rf /var/lib/apt/lists/*\n' \
  "$IMG_DEBIAN_BASE" | docker build --quiet -t "$IMG_DASH_JQ" - >/dev/null
echo "fetch: building $IMG_ASH_JQ"
printf 'FROM %s\nRUN apk add --no-cache jq >/dev/null\n' \
  "$IMG_ALPINE_BASE" | docker build --quiet -t "$IMG_ASH_JQ" - >/dev/null

echo "fetch: jq in $IMG_DASH_JQ: $(docker run --rm --network none --pull never --entrypoint jq "$IMG_DASH_JQ" --version)"
echo "fetch: jq in $IMG_ASH_JQ: $(docker run --rm --network none --pull never --entrypoint jq "$IMG_ASH_JQ" --version)"
echo "fetch: done"
