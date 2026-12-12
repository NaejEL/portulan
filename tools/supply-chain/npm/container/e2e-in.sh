#!/usr/bin/env bash
# End-to-end tests, inside the pinned Playwright image (--network none).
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
fe_probe "$gateway" "E2E_DIST,E2E_OUT,HOME,PATH,PLAYWRIGHT_BROWSERS_PATH"

mkdir -p "$HOME" /tmp/work /out/shots
cp -a /src/front /tmp/work/front
[ -d /src/schemas ] && cp -a /src/schemas /tmp/work/schemas
[ -d /src/docs ] && cp -a /src/docs /tmp/work/docs
# node_modules is a real directory of links to the read-only cache: tools write their scratch files into it.
mkdir /tmp/work/front/node_modules
for entry in /nm/node_modules/* /nm/node_modules/.[!.]*; do
  [ -e "$entry" ] && ln -s "$entry" /tmp/work/front/node_modules/
done
cd /tmp/work/front
rm -f /out/e2e.xml
./node_modules/.bin/playwright test --config e2e/playwright.config.ts
echo "== e2e tests: PASS"
