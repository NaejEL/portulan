#!/usr/bin/env bash
# Probe of the commands declared by the modules in modules/. Run it after
# `bash tools/supply-chain/executor-shell-fetch.sh`, which loads the pinned images.
#
# It reads each modules/*/manifest.json (standard json module only), takes every collection
# whose request is a `run` with no parameter and whose first word is not `sudo`, and runs its
# argv, with no shell, in the Debian (node), OpenWrt and Alpine images pinned in
# executors/shell/tests/images.env. It checks nothing about the executor: it shows what the
# declared commands print in real userlands, to compare with the recorded answers.
#
# Prints `RESULT <image label> <module>/<collection> exit=<code> lines=<n>` and up to five
# `SAMPLE` lines of the output. Exits 0 only if every run happened and, in the Debian image,
# linux_host/packages_dpkg has exit 0 and lines above 0, linux_host/filesystems has exit 0 and
# lines above 1, and linux_host/pause has exit 0. Every other result is information.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../../.."

ENV_FILE="executors/shell/tests/images.env"
# shellcheck disable=SC1090
. "$ENV_FILE"

# image label, then the pinned image
LABELS=(debian openwrt alpine)
IMAGES=("$IMG_DEBIAN_BASE" "$IMG_OPENWRT" "$IMG_ALPINE_BASE")

SEP=$'\x1f'

# One line per collection: <module>/<collection>, then the argv, all separated by US.
COMMANDS=$(python3 -I -c '
import glob, json, sys
for path in sorted(glob.glob("modules/*/manifest.json")):
    with open(path, encoding="utf-8") as f:
        manifest = json.load(f)
    for collection in manifest["collections"]:
        argv = collection["request"].get("run")
        if argv is None or collection.get("parameters") or argv[0] == "sudo":
            continue
        print("\x1f".join([manifest["name"] + "/" + collection["name"]] + argv))
')

failed=0
declare -A EXIT LINES

for i in "${!LABELS[@]}"; do
  label=${LABELS[$i]}
  image=${IMAGES[$i]}
  if [[ ! "$image" =~ @sha256:[0-9a-f]{64}$ ]]; then
    echo "image of $label is not pinned by digest: $image" >&2
    exit 1
  fi
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    IFS=$SEP read -r -a words <<<"$line"
    name=${words[0]}
    argv=("${words[@]:1}")
    code=0
    output=$(docker run --rm --network none --pull never --user 1000:1000 --read-only \
      --tmpfs /tmp --cap-drop ALL --security-opt no-new-privileges --memory 512m \
      --pids-limit 256 --entrypoint "${argv[0]}" "$image" "${argv[@]:1}" 2>/dev/null) || code=$?
    count=$(printf '%s' "$output" | grep -c '' || true)
    echo "RESULT $label $name exit=$code lines=$count"
    printf '%s\n' "$output" | head -n 5 | sed 's/^/SAMPLE /' || true
    EXIT["$label $name"]=$code
    LINES["$label $name"]=$count
    # Exit code 125 is the container runtime itself failing: the run did not happen.
    if [ "$code" -eq 125 ]; then
      echo "the run did not happen: $label $name" >&2
      failed=1
    fi
  done <<<"$COMMANDS"
done

expect() {
  local key="debian linux_host/$1"
  if [ -z "${EXIT[$key]+x}" ]; then
    echo "missing result: $key" >&2
    failed=1
    return
  fi
  if [ "${EXIT[$key]}" -ne 0 ] || [ "${LINES[$key]}" -le "$2" ]; then
    echo "unexpected result: $key exit=${EXIT[$key]} lines=${LINES[$key]}" >&2
    failed=1
  fi
}

expect packages_dpkg 0
expect filesystems 1
expect pause -1

exit "$failed"
