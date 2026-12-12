#!/usr/bin/env bash
# The checks behind check-all.sh. Sourced by fe_main_check_all (lib.sh), never run alone.
# Prints one line per supply-chain criterion: FE-AC<n>: PASS or FE-AC<n>: FAIL <reason>.

fe_need_docker
fe_dirs
LOGS="$CACHE/out"
STAMP="$CACHE/state/audit.stamp"
STAMP_SAVED=""
fe_restore_stamp() {
  if [ -n "$STAMP_SAVED" ]; then printf '%s\n' "$STAMP_SAVED" >"$STAMP"; STAMP_SAVED=""; fi
}
trap 'fe_restore_stamp; fe_cleanup_stages' EXIT

ac_pass() { printf 'FE-AC%s: PASS\n' "$1"; }
FAILED=0
ac_fail() { printf 'FE-AC%s: FAIL %s\n' "$1" "$2"; FAILED=1; }
# ac_result N REASON: PASS when REASON is empty.
ac_result() { if [ -z "$2" ]; then ac_pass "$1"; else ac_fail "$1" "$2"; fi; }

# The install fixture is fetched with no network. $1 = "control" runs it with scripts allowed.
fe_fixture_fetch() {
  local control="${1:-}"
  local -a envs=(npm_config_update_notifier=false npm_config_fund=false)
  local -a opts=()
  if [ "$control" = control ]; then opts+=(--allow-scripts); else envs+=(npm_config_ignore_scripts=true); fi
  docker run --rm --network none --read-only --cap-drop ALL --security-opt no-new-privileges \
    --pids-limit 512 --user "$(fe_user)" --tmpfs /tmp:rw,exec,mode=1777,size=512m \
    -v "$FE_DIR/fixtures/install-script:/src:ro" -v "$FE_DIR/container:/sc:ro" \
    -w /tmp --entrypoint env "$NODE_IMAGE" \
    -i PATH=/usr/local/bin:/usr/bin:/bin HOME=/tmp/home npm_config_cache=/tmp/npmcache "${envs[@]}" \
    bash /sc/fetch-in.sh --src /src --project project --offline --no-audit ${opts[@]+"${opts[@]}"}
}

# ---------------------------------------------------------------- AC1
r=""
out="$(fe_node_none -- node /sc/check-manifest.mjs ac1 2>&1)" || r="$(printf '%s' "$out" | head -n3 | tr '\n' ';')"
if ! fe_git -C "$REPO" ls-files --error-unmatch front/package-lock.json >/dev/null 2>&1; then
  if [ -n "$(fe_git -C "$REPO" ls-files --others --exclude-standard front/package-lock.json)" ]; then
    echo "info: front/package-lock.json exists but is not committed yet; it must be tracked at delivery" >&2
  else
    r="$r front/package-lock.json is missing"
  fi
fi
ac_result 1 "$r"

# ---------------------------------------------------------------- AC2
r=""
grep -qx 'ignore-scripts=true' "$REPO/front/.npmrc" 2>/dev/null \
  || r="front/.npmrc is missing or lacks the line ignore-scripts=true"
if out="$(fe_fixture_fetch 2>&1)"; then
  n="$(printf '%s\n' "$out" | sed -n 's/^install markers: //p' | tail -n1)"
  [ "$n" = 0 ] || r="$r; the install-script fixture wrote $n marker file(s) with scripts disabled"
else
  r="$r; the fetch procedure failed on the install-script fixture: $(printf '%s' "$out" | tail -n2 | tr '\n' ' ')"
fi
if out="$(fe_fixture_fetch control 2>&1)"; then
  n="$(printf '%s\n' "$out" | sed -n 's/^install markers: //p' | tail -n1)"
  [ "${n:-0}" -ge 1 ] || r="$r; control run wrote no marker: the fixture proves nothing"
else
  r="$r; control run failed: $(printf '%s' "$out" | tail -n2 | tr '\n' ' ')"
fi
out="$(fe_node_none -- node /sc/check-manifest.mjs ac2doc 2>&1)" || r="$r; $(printf '%s' "$out" | head -n2 | tr '\n' ' ')"
ac_result 2 "${r#; }"

# ---------------------------------------------------------------- AC3
r=""
c="$CACHE/ac3-clone"
rm -rf "$c"
mkdir -p "$c"
if fe_git clone -q --no-hardlinks "$REPO" "$c/repo" >/dev/null 2>&1; then
  # Overlay the working tree (tracked, modified and untracked-but-not-ignored files), so the
  # check also works before the delivery commit.
  LC_ALL=C comm -z -23 \
    <(cd "$REPO" && fe_git ls-files -z --cached --others --exclude-standard | LC_ALL=C sort -z -u) \
    <(cd "$REPO" && fe_git ls-files -z --deleted | LC_ALL=C sort -z -u) \
    | tar -C "$REPO" --null --no-recursion -T - -cf - | tar -C "$c/repo" -xf -
  before="$(fe_git -C "$c/repo" status --porcelain)"
  if bash "$c/repo/tools/supply-chain/npm/fetch.sh" >"$LOGS/ac3-fetch.log" 2>&1; then
    after="$(fe_git -C "$c/repo" status --porcelain)"
    [ "$before" = "$after" ] || r="fetch changed git status in the clone"
  else
    r="fetch failed in a fresh clone (see $LOGS/ac3-fetch.log)"
  fi
else
  r="git clone failed"
fi
# A failed clone is kept under .cache/ (ignored) for inspection; the next run removes it.
[ -n "$r" ] || rm -rf "$c"
ac_result 3 "$r"

# ---------------------------------------------------------------- the cache for AC4 and AC6
if [ ! -s "$STAMP" ]; then
  echo "info: no audit stamp: running fetch.sh (network)" >&2
  bash "$FE_DIR/fetch.sh" >"$LOGS/fetch.log" 2>&1 || echo "info: fetch.sh failed, see $LOGS/fetch.log" >&2
fi

# ---------------------------------------------------------------- AC4
r=""
rc=0
out="$(fe_node_none -- bash /sc/audit-stub-in.sh advisory 2>&1)" || rc=$?
if [ "$rc" = 0 ]; then r="the audit passed against a synthetic advisory"
elif ! printf '%s' "$out" | grep -q 'fixture-vulnerable'; then r="the audit failed without naming the package: $(printf '%s' "$out" | tail -n2 | tr '\n' ' ')"; fi
rc=0
out="$(fe_node_none -- bash /sc/audit-stub-in.sh empty 2>&1)" || rc=$?
[ "$rc" = 0 ] || r="$r; the audit failed against an empty answer: $(printf '%s' "$out" | tail -n2 | tr '\n' ' ')"
if [ -s "$STAMP" ]; then
  STAMP_SAVED="$(cat "$STAMP")"
  rm -f "$STAMP"
  rc=0; out="$(bash "$FE_DIR/build.sh" 2>&1)" || rc=$?
  { [ "$rc" != 0 ] && printf '%s' "$out" | grep -q 'audit stamp missing or stale'; } || r="$r; build did not refuse a missing stamp"
  printf '%s\n' "not-the-lockfile-hash" >"$STAMP"
  rc=0; out="$(bash "$FE_DIR/build.sh" 2>&1)" || rc=$?
  { [ "$rc" != 0 ] && printf '%s' "$out" | grep -q 'audit stamp missing or stale'; } || r="$r; build did not refuse a stale stamp"
  fe_restore_stamp
else
  r="$r; no audit stamp to test (fetch did not complete)"
fi
ac_result 4 "${r#; }"

# ---------------------------------------------------------------- AC5
r=""
for cs in refused-gpl refused-none refused-and pass-or pass-and; do
  rc=0
  fe_node_none -- node /sc/licences.mjs "/fx/licence/$cs" >/dev/null 2>&1 || rc=$?
  case "$cs" in
    refused-*) [ "$rc" = 1 ] || r="$r; $cs was not refused (exit $rc)" ;;
    pass-*) [ "$rc" = 0 ] || r="$r; $cs was refused (exit $rc)" ;;
  esac
done
ac_result 5 "${r#; }"

# ---------------------------------------------------------------- AC6
r=""
before="$(fe_git -C "$REPO" status --porcelain)"
rc=0
log="$LOGS/build.log"
bash "$FE_DIR/build.sh" >"$log" 2>&1 || rc=$?
if [ "$rc" != 0 ]; then r="build.sh exited $rc (see $log)"; else
  last=0
  for m in 'isolation probe: PASS' '== audit stamp: OK' '== licence check: PASS' '== tsc: PASS' '== component tests: PASS' '== vite build: PASS'; do
    ln="$(grep -n -m1 -F -- "$m" "$log" | cut -d: -f1 || true)"
    if [ -z "$ln" ]; then r="$r; log lacks '$m'"; elif [ "$ln" -le "$last" ]; then r="$r; '$m' is out of order"; else last="$ln"; fi
  done
  [ -s "$CACHE/dist/index.html" ] || r="$r; no dist/index.html"
  grep -q '"strict": *true' "$REPO/front/tsconfig.json" || r="$r; tsconfig.json is not strict"
  [ -s "$CACHE/out/component.xml" ] || r="$r; no component.xml"
fi
after="$(fe_git -C "$REPO" status --porcelain)"
[ "$before" = "$after" ] || r="$r; git status changed during the build"
ac_result 6 "${r#; }"

# ---------------------------------------------------------------- AC7
r=""
for v in "$NODE_IMAGE" "$PW_IMAGE"; do
  [[ "$v" =~ @sha256:[0-9a-f]{64}$ ]] || r="$r; image $v is not pinned by digest"
done
unpinned="$(cd "$FE_DIR" && awk '
  FNR == 1 { buf = "" }
  { line = $0
    if (line ~ /^[ \t]*#/) next
    if (sub(/\\$/, "", line)) { buf = buf line; next }
    full = buf line; buf = ""
    if (full ~ /docker[ ]run/ && full !~ /\$\{?(NODE_IMAGE|PW_IMAGE)\}?/) print FILENAME ": " full
  }' ./*.sh container/*.sh)"
[ -z "$unpinned" ] || r="$r; a container start names no pinned image: $unpinned"
if grep -rEn '^[[:space:]]*FROM[[:space:]]' "$FE_DIR" --include='Dockerfile*' 2>/dev/null | grep -qv '@sha256:'; then r="$r; a FROM is not pinned"; fi
grep -q 'docker pull' "$REPO/docs/supply-chain-npm.md" 2>/dev/null || r="$r; docs/supply-chain-npm.md has no digest-update command"
ac_result 7 "${r#; }"

# ---------------------------------------------------------------- AC8
r=""
out="$(fe_node_none -- node /sc/check-manifest.mjs ac8 2>&1)" || r="$(printf '%s' "$out" | head -n3 | tr '\n' ';')"
if [ -s "$CACHE/dist/index.html" ]; then
  fonts="$(find "$CACHE/dist" \( -name '*.woff' -o -name '*.woff2' -o -name '*.ttf' -o -name '*.otf' \) | head -n3)"
  [ -z "$fonts" ] || r="$r; font files in dist: $fonts"
else
  r="$r; no dist to inspect"
fi
ac_result 8 "$r"

# ---------------------------------------------------------------- AC9
r=""
base="$(fe_git -C "$REPO" merge-base HEAD main 2>/dev/null || true)"
if [ -z "$base" ]; then r="no merge-base with main"; else
  changed="$( { fe_git -C "$REPO" diff --name-only "$base" HEAD
                fe_git -C "$REPO" diff --name-only HEAD
                fe_git -C "$REPO" ls-files --others --exclude-standard; } | sort -u)"
  while IFS= read -r f; do
    [ -n "$f" ] || continue
    case "$f" in
      front/*|tools/supply-chain/npm/*|docs/api/core-http-api.md|docs/supply-chain-npm.md) ;;
      # The specification file itself is edited by the orchestrator, not by the build.
      specs/SPEC-front-end-v1.md) echo "info: $f is outside the scope (the orchestrator's own change)" >&2 ;;
      *) r="$r; out of scope: $f" ;;
    esac
  done <<<"$changed"
fi
bad="$(fe_git -C "$REPO" ls-files front | grep -E '(^|/)(node_modules|dist|\.npm-cache)/' | head -n3 || true)"
[ -z "$bad" ] || r="$r; tracked build artefacts: $bad"
if grep -rn "prototypes""/" "$REPO/front" "$FE_DIR" >/dev/null 2>&1; then r="$r; a prototype path is referenced"; fi
ac_result 9 "${r#; }"

# Any FAIL line makes the whole run fail.
[ "$FAILED" = 0 ] || exit 1
