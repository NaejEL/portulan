#!/usr/bin/env bash
# Offline build, inside the Node container (--network none). Order: isolation probe,
# audit-stamp check, licence check, tsc, component tests, production build.
# A failure at any step stops the run; nothing is compiled before the probe passes.
set -euo pipefail
gateway=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --gateway) gateway="$2"; shift 2 ;;
    *) echo "unknown option $1" >&2; exit 2 ;;
  esac
done
# shellcheck source=probe.sh
source /sc/probe.sh
fe_probe "$gateway" "HOME,PATH"

mkdir -p "$HOME"
cur="$(sha256sum /src/front/package-lock.json | cut -d' ' -f1)"
if [ ! -s /state/audit.stamp ] || [ "$(cat /state/audit.stamp)" != "$cur" ]; then
  echo "audit stamp missing or stale: run tools/supply-chain/npm/fetch.sh" >&2
  exit 1
fi
echo "== audit stamp: OK ($cur)"

node /sc/licences.mjs /nm/node_modules --policy /policy/deny.toml
echo "== licence check: PASS"

mkdir -p /tmp/work
cp -a /src/front /tmp/work/front
[ -d /src/schemas ] && cp -a /src/schemas /tmp/work/schemas
[ -d /src/docs ] && cp -a /src/docs /tmp/work/docs
# node_modules is a real directory of links to the read-only cache: tools write their scratch files
# (for example Vite's compiled config) into it, which lands in the container's own /tmp.
mkdir /tmp/work/front/node_modules
for entry in /nm/node_modules/* /nm/node_modules/.[!.]*; do
  [ -e "$entry" ] && ln -s "$entry" /tmp/work/front/node_modules/
done
cd /tmp/work/front

./node_modules/.bin/tsc --noEmit -p tsconfig.json
echo "== tsc: PASS (strict)"

rm -f /out/component.xml
./node_modules/.bin/vitest run --reporter=default --reporter=junit --outputFile.junit=/out/component.xml
echo "== component tests: PASS"

./node_modules/.bin/vite build --outDir /dist --emptyOutDir
echo "== vite build: PASS"
