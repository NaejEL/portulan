#!/usr/bin/env bash
# Offline test bench of the shell executor (ADR 0011: it examines the executor from outside).
# Runs suite.sh in each container of the matrix and checks every answer line, every log line and
# the protocol document on the host with verify.py (python3 -I). It uses no network: every
# container has --network none and --pull never, and the images come from fetch.sh.
#
# Usage: executors/shell/tests/run.sh [--executor 'COMMAND'] [label ...]
#   labels: busybox openwrt dash dash-jq ash-jq (default: all, in this order)
#   --executor  the command that starts the executor inside the container, as seen from the
#               mounted directory executors/shell/ at /ex (default: sh /ex/executor.sh)
# Output: one line PASS <label> or FAIL <label> per label, then run: PASS or run: FAIL.
set -u
HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
EXDIR=$(cd "$HERE/.." && pwd)
REPO=$(cd "$EXDIR/../.." && pwd)
DOC=$REPO/docs/protocol/executor-base.md
# shellcheck source=images.env
. "$HERE/images.env"
FETCH_CMD="bash tools/supply-chain/executor-shell-fetch.sh"
ALL_LABELS="busybox openwrt dash dash-jq ash-jq"
EXECUTOR_CMD='sh /ex/executor.sh'

usage() { echo "usage: run.sh [--executor COMMAND] [label ...]   (labels: $ALL_LABELS)" >&2; exit 2; }
image_of() {
  case $1 in
    busybox) echo "$IMG_BUSYBOX" ;;
    openwrt) echo "$IMG_OPENWRT" ;;
    dash) echo "$IMG_DEBIAN_BASE" ;;
    dash-jq) echo "$IMG_DASH_JQ" ;;
    ash-jq) echo "$IMG_ASH_JQ" ;;
    *) return 1 ;;
  esac
}

labels=()
while [ $# -gt 0 ]; do
  case $1 in
    --executor) [ $# -ge 2 ] || usage; EXECUTOR_CMD=$2; shift 2 ;;
    -*) usage ;;
    *) labels+=("$1"); shift ;;
  esac
done
[ ${#labels[@]} -gt 0 ] || read -r -a labels <<<"$ALL_LABELS"

# Everything is checked before any container starts.
for l in "${labels[@]}"; do
  image_of "$l" >/dev/null || { echo "run: unknown label: $l (known: $ALL_LABELS)" >&2; exit 2; }
done
command -v docker >/dev/null 2>&1 || { echo "run: docker is required" >&2; exit 3; }
command -v python3 >/dev/null 2>&1 || { echo "run: python3 is required on the host for verify.py" >&2; exit 3; }
missing=0
for l in "${labels[@]}"; do
  img=$(image_of "$l")
  if ! docker image inspect "$img" >/dev/null 2>&1; then
    echo "run: missing image $img (label $l). Run, once, with network: $FETCH_CMD" >&2
    missing=1
  fi
done
[ $missing -eq 0 ] || exit 3

overall=0
results=()
for l in "${labels[@]}"; do
  img=$(image_of "$l")
  echo "=== $l ($img)"
  docker run --rm --network none --pull never --user 1000:1000 --read-only \
    --tmpfs /tmp:rw,nosuid,size=256m --cap-drop ALL --security-opt no-new-privileges \
    --memory 512m --pids-limit 256 \
    -v "$EXDIR:/ex:ro" -e "EXECUTOR_CMD=$EXECUTOR_CMD" --entrypoint /bin/sh "$img" \
    -c 'exec sh /ex/tests/suite.sh' </dev/null 2>&1 \
    | python3 -I "$HERE/verify.py" --label "$l" --doc "$DOC"
  st=("${PIPESTATUS[@]}")
  if [ "${st[0]}" -eq 0 ] && [ "${st[1]}" -eq 0 ]; then
    results+=("PASS $l")
  else
    results+=("FAIL $l")
    overall=1
  fi
done

echo "=== summary"
printf '%s\n' "${results[@]}"
if [ $overall -eq 0 ]; then echo "run: PASS"; else echo "run: FAIL"; fi
exit $overall
