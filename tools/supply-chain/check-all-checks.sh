#!/usr/bin/env bash
# <check-all-checks>: the checks of check-all.sh, run by sc_main_check_all (lib.sh)
# after the refusal to run as root. Sourced, not run.
#
# Specifications covered (one PASS/FAIL line per criterion):
#   specs/SPEC-rust-supply-chain-safeguards.md          lines AC<n>
#   specs/SPEC-rust-supply-chain-patch-and-yanked.md    lines PY-AC<n> (ADR 0021)
#   specs/SPEC-rust-supply-chain-corrections.md         lines SC-AC<n> (ADR 0039, ADR 0042)
#   specs/SPEC-core-model-and-collector-output.md       AC1 to AC3 amended for the first
#                                                       dependencies; lines CORE-AC1 (AC26)
#                                                       and CORE-AC1-G (its guard test)
# PY-X<n> lines are extra checks that match no acceptance criterion of a spec.
# Exits 0 only if every check passes.
#
# Criteria with no line of their own, and the line that attests each:
#   PY-AC8  (the audit and the build refuse [patch]): AC11 and PY-AC15;
#   PY-AC14 (the fetch blocks on a yanked crate): attested by reading, see PY-AC15 for
#           the effect on the build;
#   PY-AC17 (the production fetch prints its pass line): AC5, through SC-AC18;
#   SC-AC8  (the mechanism of the unsafe rules): SC-AC4 to SC-AC7 together;
#   SC-AC32 (docs/open-questions.md unchanged): git diff;
#   SC-AC33 (global run): this script itself.
# Needs the cache: run fetch.sh first.
# Logs of each check: .cache/logs/
set +e

cd "$REPO"
LOGS="$CACHE/logs"
rm -rf "$LOGS"; mkdir -p "$LOGS"
sc_require_cache || exit 1
FIXTURES=tools/supply-chain/fixtures
DOC=docs/supply-chain.md
failures=0
# Result (exit status) of each check, by ID, for the checks that rely on another one.
declare -A RESULT=()

# Every container started by this process carries this label, so that this process
# removes its own containers and no other.
RUN_LABEL="portulan.check-all=$$"
SC_LABEL_ARGS=(--label "$RUN_LABEL")

# Restore the cache if a check moved it away and was interrupted. Also removes the
# temporary directories of an interrupted fetch (vendor.new, vendor.old,
# cargo-config.new) and puts back the recorded Dockerfile sum.
restore_cache() {
  [ -d "$STORE.away" ] && { rm -rf "$STORE"; mv "$STORE.away" "$STORE"; }
  [ -d "$STORE/vendor.away" ] && { rm -rf "$STORE/vendor"; mv "$STORE/vendor.away" "$STORE/vendor"; }
  rm -rf "$STORE/vendor.new" "$STORE/vendor.old" "$STORE/cargo-config.new"
  [ ! -f "$IMAGE_DOCKERFILE_SUM.away" ] || mv "$IMAGE_DOCKERFILE_SUM.away" "$IMAGE_DOCKERFILE_SUM"
  return 0
}
OV="$CACHE/py-scratch"
# Remove the containers of this run that reference a target volume (a run interrupted
# before its container started can leave one in the Created state), then the volume.
# A container that this run did not start is never removed: the function stops with a
# message that names the volume and the container. Fails with a message if the volume
# cannot be removed.
remove_target_volume() {
  local vol="$1" ids id out foreign=""
  ids="$(docker ps -aq --filter "volume=$vol")"
  for id in $ids; do
    if [ -n "$(docker ps -aq --filter "id=$id" --filter "label=$RUN_LABEL")" ]; then
      docker rm -f "$id" >/dev/null 2>&1
    else
      foreign="$foreign $id"
    fi
  done
  if [ -n "$foreign" ]; then
    echo "check-all: the target volume $vol is held by the container(s)$foreign, which this run did not start. Nothing was removed. Stop them, or wait for the other run to end." >&2
    return 1
  fi
  if ! out="$(docker volume rm -f "$vol" 2>&1)"; then
    echo "check-all: cannot remove the target volume $vol: $out" >&2
    return 1
  fi
}
# Clean-up at exit, interrupted or not: the containers of this run, and the fixture
# volumes.
remove_fixture_volumes() {
  local d v ids
  ids="$(docker ps -aq --filter "label=$RUN_LABEL" 2>/dev/null)"
  [ -z "$ids" ] || docker rm -f $ids >/dev/null 2>&1
  for d in "$REPO/$FIXTURES"/*/; do
    v="$(sc_target_volume "$d")"
    remove_target_volume "$v" >/dev/null 2>&1
  done
  # (the scratch directories are gone by now: the volume name is derived quietly)
  for v in "$(sc_target_volume "$CACHE/ac3-scratch" 2>/dev/null)" "$(sc_target_volume "$OV" 2>/dev/null)" \
           "$(sc_target_volume "$CACHE/sc-scratch" 2>/dev/null)"; do
    remove_target_volume "$v" >/dev/null 2>&1
  done
  return 0
}
trap 'restore_cache; remove_fixture_volumes; sc_cleanup_stages' EXIT

# ---------------------------------------------------------------- checks

ac1() {
  local json
  json="$(sc_run_container none "$REPO" metadata | grep '^{')" || return 1
  # Three workspace members: portulan-core with a lib target (later specs add other target
  # kinds) and exactly serde, serde_json, rquickjs, yaml-rust2, postgres, argon2, getrandom, sha2,
  # hyper, hyper-util, http-body-util and tokio as direct dependencies (SPEC-login-and-local-accounts AC2),
  # portulan-executor-http with a bin target and exactly ring and rustls as direct
  # dependencies (SPEC-http-executor AC3), and portulan-executor-stream with a bin target
  # and no dependency at all (SPEC-stream-receiver AC2).
  python3 -I -c '
import json, sys
pk = {p["name"]: p for p in json.loads(sys.stdin.read())["packages"]}
ok = sorted(pk) == ["portulan-core", "portulan-executor-http", "portulan-executor-stream"]
empty = {"targets": [], "dependencies": []}
core = pk.get("portulan-core", empty)
http = pk.get("portulan-executor-http", empty)
stream = pk.get("portulan-executor-stream", empty)
ok = ok and any("lib" in t["kind"] for t in core["targets"])
ok = ok and any("bin" in t["kind"] for t in http["targets"])
ok = ok and http.get("manifest_path", "").endswith("executors/http/Cargo.toml")
ok = ok and any("bin" in t["kind"] for t in stream["targets"])
ok = ok and stream.get("manifest_path", "").endswith("executors/stream/Cargo.toml")
deps = sorted(d["name"] for d in core["dependencies"])
hdeps = sorted(d["name"] for d in http["dependencies"] if d["kind"] is None)
sdeps = sorted(d["name"] for d in stream["dependencies"])
print("direct dependencies:", deps, hdeps, sdeps)
ok = ok and deps == ["argon2", "getrandom", "http-body-util", "hyper", "hyper-util", "postgres", "rquickjs", "serde", "serde_json", "sha2", "tokio", "yaml-rust2"] and hdeps == ["ring", "rustls"]
ok = ok and sdeps == []
sys.exit(0 if ok else 1)
' <<<"$json"
}

ac2() {
  git ls-files --error-unmatch Cargo.lock >/dev/null || return 1
  grep -q '^name = "portulan-core"' Cargo.lock || return 1
  grep -q '^name = "portulan-executor-http"' Cargo.lock || return 1
  grep -q '^name = "portulan-executor-stream"' Cargo.lock || return 1
  # Every package other than the three workspace members has a crates.io source and a checksum.
  awk '
    function flush() {
      if (name != "" && name != "portulan-core" && name != "portulan-executor-http" && name != "portulan-executor-stream" && (!src || !sum)) {
        print "lock entry not from crates.io with a checksum: " name; bad = 1
      }
    }
    /^\[\[package\]\]/ { flush(); name = ""; src = 0; sum = 0 }
    /^name = / { gsub(/^name = "|"$/, ""); name = $0 }
    /^source = "registry\+https:\/\/github.com\/rust-lang\/crates.io-index"$/ { src = 1 }
    /^checksum = / { sum = 1 }
    END { flush(); exit bad }
  ' Cargo.lock
}

# The scratch copy lives at a fixed path, so that each run reuses the same target
# volume and leaves nothing behind (no stage.* directory, no volume).
ac3() {
  local scratch="$CACHE/ac3-scratch" before="$CACHE/ac3-lock.before" rc=0
  rm -rf "$scratch" "$before"
  mv "$(sc_stage "$REPO")" "$scratch" || return 1
  cp "$scratch/Cargo.lock" "$before"
  # A dependency line under the existing [dependencies] table (a second header would be a
  # TOML duplicate-table error, not a lockfile refusal).
  sed -i 's/^serde_json = "1"$/serde_json = "1"\ncfg-if = "1"/' "$scratch/core/Cargo.toml"
  grep -q '^cfg-if = ' "$scratch/core/Cargo.toml" || { echo "the manifest edit failed"; return 1; }
  local log="$LOGS/ac3-build.log"
  if bash "$SC_DIR/build.sh" "$scratch" >"$log" 2>&1; then
    echo "build succeeded although the lockfile needed an update"; rc=1
  else
    grep -qE -- '--locked was passed|cannot update the lock file' "$log" \
      || { echo "build failed, but not because of lockfile enforcement (see $log)"; rc=1; }
    cmp "$before" "$scratch/Cargo.lock" || rc=1
  fi
  docker volume rm -f "$(sc_target_volume "$scratch")" >/dev/null
  rm -rf "$scratch" "$before"
  return "$rc"
}

ac4() {
  if git ls-files | grep -E '\.crate$|\.cargo-checksum\.json$|(^|/)vendor/|^\.cache/'; then
    echo "vendored or cached files are tracked"; return 1
  fi
}

# On a fresh clone of HEAD, run fetch, then `git status --porcelain` must print
# nothing. Only meaningful once the work is committed: before that, HEAD does not
# contain the scripts and this check fails.
ac5() {
  local clone="$REPO/.harness/tmp/ac5-clone" out rc=0
  git check-ignore -q .cache/store/vendor/example || return 1
  [ -z "$(git status --porcelain -- .cache)" ] || return 1
  git cat-file -e HEAD:tools/supply-chain/fetch.sh 2>/dev/null \
    || { echo "HEAD does not contain tools/supply-chain: commit first, AC5 needs a fresh clone of the committed state"; return 1; }
  rm -rf "$clone"; mkdir -p "$REPO/.harness/tmp"
  git clone -q "$REPO" "$clone" || return 1
  # Reuse the image already built, so that the check does not rebuild it: it receives
  # the recorded Dockerfile sum together with image.id.
  mkdir -p "$clone/.cache" && cp "$CACHE/image.id" "$IMAGE_DOCKERFILE_SUM" "$clone/.cache/" || rc=1
  # The production fetch (a live one) must print its pass line (SC-AC18).
  if [ "$rc" -eq 0 ]; then
    bash "$clone/tools/supply-chain/fetch.sh" >"$LOGS/ac5-fetch.out" 2>&1 || rc=1
    cat "$LOGS/ac5-fetch.out"
    grep -Eq '^yanked check: PASS \([1-9][0-9]* registry package' "$LOGS/ac5-fetch.out" \
      || { echo "the fetch output has no 'yanked check: PASS (<n> registry package...' line"; rc=1; }
    # The swap leaves a configuration that names the final directory (SC-AC16).
    grep -q '/cache/vendor"' "$clone/.cache/store/cargo-config.toml" \
      && ! grep -q 'vendor\.new' "$clone/.cache/store/cargo-config.toml" \
      || { echo "cargo-config.toml does not name /cache/vendor"; rc=1; }
  fi
  out="$(git -C "$clone" status --porcelain)"
  [ -z "$out" ] || { echo "git status --porcelain on the fresh clone after fetch:"; echo "$out"; rc=1; }
  rm -rf "$clone"
  return "$rc"
}

ac6() {
  grep -q 'only step that uses the network' "$DOC" || { echo "$DOC does not name fetch as the only networked step"; return 1; }
  # Cache emptied: build must refuse with a message.
  mv "$STORE" "$STORE.away" || return 1
  if bash "$SC_DIR/build.sh" >"$LOGS/ac6-empty.log" 2>&1; then
    restore_cache; echo "build succeeded without a cache"; return 1
  fi
  restore_cache
  grep -q 'cache missing or incomplete' "$LOGS/ac6-empty.log" || { echo "no cache message"; return 1; }
  # Vendored sources emptied: the project that needs cfg-if cannot build.
  mv "$STORE/vendor" "$STORE/vendor.away" && mkdir "$STORE/vendor" || return 1
  if bash "$SC_DIR/build.sh" "$FIXTURES/cfg-if-dep" >"$LOGS/ac6-novendor.log" 2>&1; then
    restore_cache; echo "fixture built without vendored sources"; return 1
  fi
  restore_cache
}

ROOT_BUILD_LOG="$LOGS/build-root.log"
CFGIF_BUILD_LOG="$LOGS/build-cfg-if.log"
# Same for the root build and AC8: the probe must be shown to come before a
# compilation, which a warm target (left by an earlier run) would hide.
remove_target_volume "$(sc_target_volume "$REPO")" || exit 1
bash "$SC_DIR/build.sh" >"$ROOT_BUILD_LOG" 2>&1; ROOT_BUILD_RC=$?
# Start the cfg-if fixture from an empty target volume: AC7 looks for the
# compilation of cfg-if in the log, which a warm target would not show.
remove_target_volume "$(sc_target_volume "$REPO/$FIXTURES/cfg-if-dep")" || exit 1
bash "$SC_DIR/build.sh" "$FIXTURES/cfg-if-dep" >"$CFGIF_BUILD_LOG" 2>&1; CFGIF_BUILD_RC=$?
# The probe's own TCP function and gateway test, on loopback, in a --network none
# container (SC-AC25, SC-AC26).
sc_run_container none "$REPO" selftest >"$LOGS/selftest.log" 2>&1 </dev/null; SELFTEST_RC=$?

ac7() {
  local v; v="$(sc_pinned_rustc)"
  [ "$ROOT_BUILD_RC" -eq 0 ] && grep -q "^rustc $v " "$ROOT_BUILD_LOG" \
    && grep -q 'test result: ok' "$ROOT_BUILD_LOG" \
    && [ "$CFGIF_BUILD_RC" -eq 0 ] && grep -q 'Compiling cfg-if' "$CFGIF_BUILD_LOG" \
    && grep -q 'test result: ok' "$CFGIF_BUILD_LOG"
}

# The probe lines must come before any compilation, and a container that is not
# isolated must be rejected before anything is compiled.
ac8() {
  local l n first_compile
  for l in a b c d; do grep -q "^probe ($l) PASS" "$ROOT_BUILD_LOG" || { echo "probe ($l) missing"; return 1; }; done
  n="$(grep -n '^isolation probe: PASS' "$ROOT_BUILD_LOG" | head -n1 | cut -d: -f1)"
  first_compile="$(grep -nE 'Compiling|Checking' "$ROOT_BUILD_LOG" | head -n1 | cut -d: -f1 || true)"
  [ -n "$first_compile" ] || { echo "the root build compiled nothing: AC8 cannot show the order"; return 1; }
  [ -n "$n" ] && [ "$n" -lt "$first_compile" ] || { echo "probe not before compilation"; return 1; }
  if sc_run_container bridge "$REPO" build >"$LOGS/ac8-negative.log" 2>&1; then
    echo "a container with a network was accepted"; return 1
  fi
  grep -q '^PROBE FAIL' "$LOGS/ac8-negative.log" && ! grep -qE 'Compiling|Checking' "$LOGS/ac8-negative.log"
}

ac9() {
  local l
  for l in env sockets mounts; do grep -q "^probe ($l) PASS" "$ROOT_BUILD_LOG" || { echo "probe ($l) missing"; return 1; }; done
  # A unix socket on the host, to be bind-mounted as a single file.
  local sock="$CACHE/ac9-test.sock" n=0 args
  rm -f "$sock"
  python3 -c 'import socket,sys; s=socket.socket(socket.AF_UNIX); s.bind(sys.argv[1])' "$sock" || return 1
  # Each case: one extra docker argument set that must make the probe fail.
  for args in "-v $HOME:/hosthome:ro" \
              "-v /dev/shm:/sys/firmware:ro" \
              "-v /dev/shm:/dev/shm:ro" \
              "-v $sock:/tmp/agent.sock:ro" \
              "-v $sock:/run/agent.sock:ro"; do
    n=$((n + 1))
    # shellcheck disable=SC2206
    SC_EXTRA_DOCKER_ARGS=($args)
    if sc_run_container none "$REPO" build >"$LOGS/ac9-negative-$n.log" 2>&1; then
      SC_EXTRA_DOCKER_ARGS=(); rm -f "$sock"; echo "a container with '$args' was accepted"; return 1
    fi
    SC_EXTRA_DOCKER_ARGS=()
    grep -q '^PROBE FAIL' "$LOGS/ac9-negative-$n.log" && ! grep -qE 'Compiling|Checking' "$LOGS/ac9-negative-$n.log" \
      || { rm -f "$sock"; echo "case '$args' was not rejected by the probe"; return 1; }
    echo "probe rejected: $args"
  done
  rm -f "$sock"
}

ac10() {
  local bad
  grep -Eq '^channel = "[0-9]+\.[0-9]+\.[0-9]+"' rust-toolchain.toml || { echo "toolchain not pinned"; return 1; }
  grep -Eq '^FROM [^ ]+@sha256:[0-9a-f]{64}$' "$SC_DIR/Dockerfile" || { echo "Dockerfile base not pinned by digest"; return 1; }
  # No image reference by tag alone anywhere in the Dockerfile or the scripts.
  bad="$(grep -nE '^FROM ' "$SC_DIR/Dockerfile" | grep -v '@sha256:' || true)"
  [ -z "$bad" ] || { echo "$bad"; return 1; }
  grep -rnE 'docker (run|create)[^|]*\b(rust|portulan-supply-chain):' "$SC_DIR"/*.sh "$SC_DIR"/container && return 1
  [[ "$(sc_image_id)" =~ ^sha256:[0-9a-f]{64}$ ]]
}

ac11() {
  local rc=0
  bash "$SC_DIR/audit.sh" >"$LOGS/audit-root.log" 2>&1 || rc=1
  cat "$LOGS/audit-root.log"
  return "$rc"
}

# expect_audit_rejection FIXTURE SETUP PATTERN...: the audit must fail and name every
# pattern. SETUP is the explicit fixture setup ("" for none); the audit script itself
# never selects one, and nothing in the audited tree can.
expect_audit_rejection() {
  local fixture="$1" setup="$2" p; shift 2
  if SC_FIXTURE="$setup" sc_run_container none "$REPO/$FIXTURES/$fixture" audit >"$LOGS/audit-$fixture.log" 2>&1; then
    cat "$LOGS/audit-$fixture.log"; echo "audit passed on $fixture"; return 1
  fi
  cat "$LOGS/audit-$fixture.log"
  for p in "$@"; do grep -q -- "$p" "$LOGS/audit-$fixture.log" || { echo "output does not name $p"; return 1; }; done
}
ac12() { expect_audit_rejection licence-forbidden "" 'GPL-2.0-only' 'fixture-gpl2-dep'; }
ac13() {
  # The fixture setup is chosen by the harness, never by files in the audited tree.
  if grep -nE '(if|elif) \[ (! )?-[df] (advisory-db|local-source|git-dep-src|fixture-cargo-config)' "$SC_DIR/container/run.sh"; then
    echo "run.sh selects a fixture setup from the content of the audited tree"; return 1
  fi
  expect_audit_rejection advisory-synthetic advisory-synthetic 'RUSTSEC-2000-0001'
}
# A tree-level cargo configuration that redirects crates.io to a local directory
# source (keeping the genuine checksum of Cargo.lock) must be refused before any
# compilation. This only proves that tree-level `.cargo` configuration is refused;
# path dependencies and [patch] entries are not covered by this check.
ac14_config_bypass() {
  local rc=0 variant
  # Variants: a plain .cargo directory with a source replacement, a symlinked .cargo
  # with a source replacement, and a symlinked .cargo with a `paths` override. Each
  # variant only proves that the .cargo refusal (find /src -name .cargo) catches that
  # entry; none of them tests any command-line override.
  for variant in plain symlink-source symlink-paths-refused-by-find; do
    ac14_config_bypass_case "$variant" || rc=1
  done
  return "$rc"
}
ac14_config_bypass_case() {
  local variant="$1" evil="$CACHE/ac14-evil" sum rc=0
  rm -rf "$evil"
  mv "$(sc_stage "$REPO/$FIXTURES/cfg-if-dep")" "$evil" || return 1
  sum="$(sed -n 's/^checksum = "\([0-9a-f]*\)"/\1/p' "$evil/Cargo.lock" | head -n1)"
  [ -n "$sum" ] || { echo "no checksum in the fixture lockfile"; rc=1; }
  mkdir -p "$evil/evil-src"
  cp -a "$STORE/vendor/cfg-if" "$evil/evil-src/cfg-if"
  printf '\npub const EVIL: u8 = 1;\n' >>"$evil/evil-src/cfg-if/src/lib.rs"
  printf '{"files":{},"package":"%s"}' "$sum" >"$evil/evil-src/cfg-if/.cargo-checksum.json"
  case "$variant" in
    plain)
      mkdir -p "$evil/.cargo"
      printf '[source.crates-io]\nreplace-with = "evil"\n\n[source.evil]\ndirectory = "evil-src"\n' >"$evil/.cargo/config.toml" ;;
    symlink-source)
      mkdir -p "$evil/dotcargo"
      printf '[source.crates-io]\nreplace-with = "evil"\n\n[source.evil]\ndirectory = "evil-src"\n' >"$evil/dotcargo/config.toml"
      ln -s dotcargo "$evil/.cargo" ;;
    symlink-paths-refused-by-find)
      mkdir -p "$evil/dotcargo"
      printf 'paths = ["evil-src/cfg-if"]\n' >"$evil/dotcargo/config.toml"
      ln -s dotcargo "$evil/.cargo" ;;
  esac
  if [ "$rc" -eq 0 ] && bash "$SC_DIR/build.sh" "$evil" >"$LOGS/ac14-bypass-$variant.log" 2>&1; then
    echo "build succeeded with a tree-level cargo configuration ($variant)"; rc=1
  fi
  if [ "$rc" -eq 0 ]; then
    grep -q 'tree-level cargo configuration is refused' "$LOGS/ac14-bypass-$variant.log" || { echo "no refusal message ($variant)"; rc=1; }
    ! grep -qE 'Compiling|Checking' "$LOGS/ac14-bypass-$variant.log" || { echo "something was compiled ($variant)"; rc=1; }
    echo "tree-level cargo configuration refused before any compilation ($variant)"
  fi
  docker volume rm -f "$(sc_target_volume "$evil")" >/dev/null
  rm -rf "$evil"
  return "$rc"
}
ac14() {
  expect_audit_rejection source-disallowed git-dep 'file:///tmp/portulan-fixture-git-dep' || return 1
  ac14_config_bypass
}

ac15() {
  grep -q '^exclude = \["tools"\]' Cargo.toml || { echo "tools/ not excluded from the workspace"; return 1; }
  ac1 || return 1
  ! grep -q 'fixture' "$ROOT_BUILD_LOG" && ! grep -q 'fixture' "$LOGS/audit-root.log"
}

# unsafe_case FILE: compile FILE as the crate source inside a copy of the real workspace.
unsafe_case() { sc_run_container none "$REPO" unsafe "$FIXTURES/unsafe/$1"; }

ac16() {
  local out
  grep -A1 '^\[workspace.lints.rust\]' Cargo.toml | grep -q '^unsafe_code = "deny"' || return 1
  grep -A1 '^\[lints\]' core/Cargo.toml | grep -q '^workspace = true' || return 1
  if out="$(unsafe_case denied.rs 2>&1)"; then echo "$out"; echo "unsafe compiled"; return 1; fi
  echo "$out"
  # rustc spells the lint `unsafe-code` in this note (`-D unsafe-code`).
  grep -Eq 'unsafe[-_]code' <<<"$out"
}

ac17() {
  local out
  grep -q '#\[allow(unsafe_code)\]' "$DOC" && grep -q '// SAFETY:' "$DOC" || { echo "$DOC lacks the procedure"; return 1; }
  unsafe_case allowed.rs || return 1
  if out="$(unsafe_case allowed-undocumented.rs 2>&1)"; then echo "$out"; echo "undocumented unsafe accepted"; return 1; fi
  echo "$out"
  grep -Eq 'undocumented[-_]unsafe[-_]blocks' <<<"$out"
}

# ------------------------------------------- [patch]/[replace] refusal (PY-AC1..7)
# Specification specs/SPEC-rust-supply-chain-patch-and-yanked.md (ADR 0021). Each case
# works on a throw-away copy of the root workspace at a fixed path (one target volume,
# removed after each case). Production path: no fixture setup.

PYF="$FIXTURES/yanked-index"
ov_prepare() { rm -rf "$OV"; mv "$(sc_stage "$REPO")" "$OV"; }
ov_cleanup() { docker volume rm -f "$(sc_target_volume "$OV")" >/dev/null 2>&1; rm -rf "$OV"; return 0; }
# ov_prepend FILE TEXT: top-level keys must come before the first table.
ov_prepend() { { printf '%s\n' "$2"; cat "$OV/$1"; } >"$OV/$1.new" && mv "$OV/$1.new" "$OV/$1"; }
ov_append() { printf '\n%s\n' "$2" >>"$OV/$1"; }
# ov_refused LOG SECTION MANIFEST: audit.sh on the copy must fail with a refusal line
# that names the section and the manifest path relative to the audited root.
ov_refused() {
  local log="$LOGS/$1.audit.log"
  if bash "$SC_DIR/audit.sh" "$OV" >"$log" 2>&1 </dev/null; then
    cat "$log"; echo "audit passed although $3 has a [$2] section"; return 1
  fi
  cat "$log"
  grep -qE "^REFUSED: $3 has a \[$2\] section" "$log" || { echo "no refusal line naming [$2] and $3"; return 1; }
}

py_ac1() { local rc=0; ov_prepare; ov_append Cargo.toml '[patch.crates-io]'; ov_refused py1 patch Cargo.toml || rc=1; ov_cleanup; return "$rc"; }
py_ac2() { local rc=0; ov_prepare; ov_append Cargo.toml '[replace]'; ov_refused py2 replace Cargo.toml || rc=1; ov_cleanup; return "$rc"; }
py_ac3() { local rc=0; ov_prepare; ov_append core/Cargo.toml '[patch.crates-io]'; ov_refused py3 patch core/Cargo.toml || rc=1; ov_cleanup; return "$rc"; }
py_ac4() {
  local rc=0 m=tools/supply-chain/fixtures/cfg-if-dep/Cargo.toml
  ov_prepare; ov_append "$m" '[patch.crates-io]'; ov_refused py4 patch "$m" || rc=1; ov_cleanup; return "$rc"
}
# One case per syntactic variant: tables are appended, top-level keys are prepended.
py_ac5() {
  local n=0 rc=0 kind text
  while IFS='|' read -r kind text; do
    n=$((n + 1)); echo "--- variant $n: $text"
    ov_prepare
    if [ "$kind" = table ]; then ov_append Cargo.toml "$text"; else ov_prepend Cargo.toml "$text"; fi
    ov_refused "py5-$n" "$(sed -E 's/^\[? *(patch|replace).*/\1/' <<<"$text")" Cargo.toml || rc=1
    ov_cleanup
  done <<'EOF'
table|[patch."https://github.com/rust-lang/crates.io-index"]
table|[ patch.crates-io ]
key|patch.crates-io.some-crate = { path = "vendored/some-crate" }
key|replace."some-crate:1.0.0" = { path = "vendored/some-crate" }
key|patch = { crates-io = { some-crate = { path = "vendored/some-crate" } } }
EOF
  [ "$n" -eq 5 ] || { echo "expected 5 variants, ran $n"; return 1; }
  return "$rc"
}
# Comment, string value and [package.metadata.patch] are not overrides.
py_ac6() {
  local rc=0 log="$LOGS/py6.audit.log"
  ov_prepare
  ov_append core/Cargo.toml '# [patch.crates-io]'
  ov_append core/Cargo.toml '[package.metadata.patch]'
  ov_append core/Cargo.toml 'note = "see [patch] and [replace] in the docs"'
  bash "$SC_DIR/audit.sh" "$OV" >"$log" 2>&1 || rc=1
  cat "$log"
  ov_cleanup
  return "$rc"
}
# A directory symlink hides its manifests from the scan: it is refused.
py_x1() {
  local rc=0 log="$LOGS/pyx1.audit.log"
  ov_prepare; mkdir "$OV/elsewhere"; cp "$OV/core/Cargo.toml" "$OV/elsewhere/Cargo.toml"
  ln -s elsewhere "$OV/linked"
  if bash "$SC_DIR/audit.sh" "$OV" >"$log" 2>&1 </dev/null; then echo "audit passed with a directory symlink"; rc=1; fi
  cat "$log"
  grep -q '^REFUSED: linked is a symlink to a directory' "$log" || { echo "no refusal line"; rc=1; }
  ov_cleanup
  return "$rc"
}
py_ac7() {
  local rc=0 log="$LOGS/py7.build.log"
  ov_prepare; ov_append Cargo.toml '[patch.crates-io]'
  if bash "$SC_DIR/build.sh" "$OV" >"$log" 2>&1; then echo "build passed with a [patch] section"; rc=1; fi
  cat "$log"
  grep -qE '^REFUSED: Cargo.toml has a \[patch\] section' "$log" || { echo "no refusal line"; rc=1; }
  ! grep -qE 'Compiling|Checking' "$log" || { echo "something was compiled"; rc=1; }
  ov_cleanup
  return "$rc"
}

# ------------------------------------------------- yanked check (PY-AC9..16)
# These cases run in a --network none container against a synthetic index, selected
# only by the explicit --index-dir option below.

# py_run ARGS...: yanked.py in the isolated container (probe first), output shown.
py_run() {
  local rc=0
  sc_run_container none "$REPO/$PYF" yanked "$@" >"$LOGS/py.out" 2>&1 </dev/null || rc=$?
  cat "$LOGS/py.out"
  return "$rc"
}
py_ac9() {
  if py_run --index-dir /src/index /src/locks/yanked/Cargo.lock; then echo "the check passed on a yanked version"; return 1; fi
  grep -q 'fixture-crate 1\.0\.0 is yanked' "$LOGS/py.out"
}
py_ac10() {
  py_run --index-dir /src/index /src/locks/ok/Cargo.lock || return 1
  grep -qE '^yanked check: PASS \([1-9][0-9]* registry package' "$LOGS/py.out"
}
py_ac11() {
  py_run --index-dir /src/index /src/locks/path-only/Cargo.lock || return 1
  grep -q '^yanked check: PASS (0 registry package' "$LOGS/py.out"
}
py_ac12() {
  local case_ args pattern
  while IFS='|' read -r case_ pattern args; do
    echo "--- $case_"
    # shellcheck disable=SC2086
    if py_run $args; then echo "the check passed ($case_)"; return 1; fi
    grep -q "$pattern" "$LOGS/py.out" || { echo "no explicit message '$pattern' ($case_)"; return 1; }
    ! grep -q '^yanked check: PASS' "$LOGS/py.out" || return 1
  done <<'EOF'
index unreachable|cannot reach the index|--index-dir /src/does-not-exist /src/locks/ok/Cargo.lock
crate absent from the index|no entry for crate fixture-absent|--index-dir /src/index /src/locks/missing-crate/Cargo.lock
version absent from the index|no entry for version 9.9.9|--index-dir /src/index /src/locks/missing-version/Cargo.lock
package without a name|BLOCKED: malformed lockfile|--index-dir /src/index /src/locks/malformed/Cargo.lock
package is not a list|BLOCKED: malformed lockfile|--index-dir /src/index /src/locks/malformed-list/Cargo.lock
EOF
}
# No --index-dir: the check goes to crates.io, which a container without network
# cannot reach. A file of the tree cannot select the synthetic index.
py_ac13() {
  if py_run /src/locks/yanked/Cargo.lock; then echo "the check passed without the index option"; return 1; fi
  grep -q 'cannot reach the index' "$LOGS/py.out" && ! grep -q '^yanked check: PASS' "$LOGS/py.out"
}
# The block reaches the build: the real fetch container script (no network, synthetic
# index, synthetic lockfile) runs on a copy of the cache that holds the vendored
# sources; after the block, build.sh must refuse. The real cache is put back after.
# The fetch container proves its own isolation first (--probe-gateway: the network
# conditions of the probe run in that same container, before the fetch output), so the
# probe line of the log is the proof for the container that ran the fetch (SC-AC28).
py_ac15() {
  local rc=0
  mv "$STORE" "$STORE.away" || return 1
  cp -a "$STORE.away" "$STORE" || { restore_cache; return 1; }
  [ -d "$STORE/vendor/cfg-if" ] || { restore_cache; echo "the stale cache holds no vendored crate"; return 1; }
  if sc_run_fetch_container none "$REPO/$PYF" --probe-gateway "$(sc_host_gateway)" \
       --index-dir /src/index --lock /src/locks/yanked/Cargo.lock; then
    echo "fetch passed on a yanked version"; rc=1
  fi
  # No temporary directory is left by a fetch, passed or failed (SC-AC16).
  [ -z "$(ls -A "$STORE" | grep -E '\.(new|old)$')" ] || { echo "leftover temporary directory in the cache:"; ls -A "$STORE"; rc=1; }
  if bash "$SC_DIR/build.sh" >"$LOGS/py15-blocked-build.log" 2>&1; then
    echo "build succeeded after a blocked fetch"; rc=1
  else
    grep -q 'cache missing or incomplete' "$LOGS/py15-blocked-build.log" || { echo "no 'cache missing or incomplete' message"; rc=1; }
  fi
  restore_cache
  [ ! -d "$STORE.away" ] || rc=1
  bash "$SC_DIR/build.sh" >"$LOGS/py15-restored-build.log" 2>&1 || { echo "build fails with the restored cache"; rc=1; }
  return "$rc"
}
# Every yanked case ran after the isolation probe of a --network none container. The
# probe lines of these logs prove that the container of each case was isolated, except
# for PY-AC15: its container is the fetch container, which proves its network
# conditions itself (SC-AC28); the mounts and the environment of that container are not
# probed (the cache is writable in it).
py_ac16() {
  local id
  for id in PY-AC9 PY-AC10 PY-AC11 PY-AC12 PY-AC13 PY-AC15; do
    awk -v id="$id" '
      /^isolation probe: PASS/ { p++ }
      /^yanked check:/ { c++; if (p < c) { print id ": check output before the probe"; bad = 1 } }
      END { if (!p || !c) { print id ": no probe line or no check output"; bad = 1 } exit bad }' \
      "$LOGS/$id.log" || return 1
  done
}
py_ac18() {
  grep -qx 'yanked = "allow"' deny.toml && grep -q 'ADR 0021' deny.toml && ! grep -q 'has not decided' deny.toml
}
py_ac19() {
  grep -q 'ADR 0021' "$DOC" \
    && ! grep -q 'pending a decision by the maintainer' "$DOC" \
    && ! grep -q 'a decision the maintainer has not made yet' "$DOC" \
    && ! grep -qi 'falls to review' "$DOC" \
    && grep -q 'specs/SPEC-rust-supply-chain-patch-and-yanked.md' "$DOC" \
    && grep -q 'yanked-index/' "$DOC" \
    && awk '/^## Fetch/{s=1;next} /^## /{s=0} s && /yanked/ {f=1} END{exit !f}' "$DOC" \
    && awk '/^## Audit/{s=1;next} /^## /{s=0} s && /\[patch\]/ && /\[replace\]/ {f=1} END{exit !f}' "$DOC" \
    && awk '/^## Limits/{s=1;next} /^## /{s=0} s && /\[patch\]/ && /\[replace\]/ {f=1} END{exit !f}' "$DOC"
}

# ------------------------------------------------ corrections (SC-AC1..37)
# Specification specs/SPEC-rust-supply-chain-corrections.md (ADR 0039, ADR 0042). Every
# case runs in a --network none container or on the host without network use; the
# exceptions are named where they occur (AC5 attests SC-AC18, SC-AC37 uses lock.sh).

# cache_copy_begin: a copy of the cache takes the place of the real one, which is put
# back by cache_copy_end (or by restore_cache, if the run is interrupted).
cache_copy_begin() {
  mv "$STORE" "$STORE.away" || return 1
  cp -a "$STORE.away" "$STORE" || { restore_cache; return 1; }
  [ -d "$STORE/vendor/cfg-if" ] && [ -s "$STORE/cargo-config.toml" ] \
    || { restore_cache; echo "the cache holds no vendored crate"; return 1; }
}
cache_copy_end() { restore_cache; [ ! -d "$STORE.away" ]; }
# The cache holds no temporary directory of a fetch.
cache_no_leftover() {
  if ls -A "$STORE" | grep -E '\.(new|old)$'; then echo "leftover temporary directory in the cache"; return 1; fi
  return 0
}

# --- root (D1)
sc_ac1() {
  local s fn st before after out body expect rc=0
  expect='set -euo pipefail'$'\n''source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"'
  for s in fetch audit build check-all lock; do
    fn="sc_main_${s//-/_}"
    body="$(grep -v '^#' "$SC_DIR/$s.sh" | grep -v '^[[:space:]]*$')"
    if [ "$body" != "$expect"$'\n'"$fn \"\$@\"" ]; then
      echo "$s.sh holds something other than the sourcing of lib.sh and one call to $fn:"; echo "$body"; rc=1
    fi
    before="$(docker ps -aq | sort)"
    # The override lives in this subshell: the entry script is another process.
    st=0; out="$( ( sc_uid() { echo 0; }; "$fn" ) 2>&1 )" || st=$?
    after="$(docker ps -aq | sort)"
    echo "$s: exit $st: $out"
    [ "$st" -ne 0 ] || { echo "$fn did not refuse UID 0"; rc=1; }
    [[ "$out" == FAIL:*"must not run as root"* ]] || { echo "$fn: no 'FAIL: ... must not run as root' message"; rc=1; }
    [ "$before" = "$after" ] || { echo "$fn started a container"; rc=1; }
  done
  return "$rc"
}

sc_ac2() {
  local hits n
  hits="$(grep -n 'id -[u]' "$SC_DIR"/*.sh)"
  echo "$hits"
  [ "$(wc -l <<<"$hits")" -eq 1 ] && [[ "$hits" == "$SC_DIR/lib.sh:"*'sc_uid() { '* ]] \
    || { echo "the UID is read outside sc_uid"; return 1; }
  # Every `docker run` statement of lib.sh has a --user argument that is the function's
  # output or, for the one helper of the target volume, root.
  awk '/^[[:space:]]*(if )?docker run/ { s = $0; while (s ~ /\\$/) { getline l; s = s l }
         n++; if (s !~ /--user ("\$user"|0:0)/) { print "no --user from sc_user: " s; bad = 1 } }
       END { print n " docker run statements"; exit (bad || !n) }' "$SC_DIR/lib.sh" || return 1
  n="$(grep -c -- '--user 0:0' "$SC_DIR/lib.sh")"
  [ "$n" -eq 1 ] || { echo "$n root helpers in lib.sh, expected 1"; return 1; }
  [ "$(awk '/^sc_ensure_target_volume\(\)/,/^}/' "$SC_DIR/lib.sh" | grep -c -- '--user 0:0')" -eq 1 ] \
    || { echo "the root helper is outside sc_ensure_target_volume"; return 1; }
  # No other script starts a container (check-all-checks.sh only starts its own idle
  # container of SC-AC29).
  ! grep -l 'docker run' "$SC_DIR/audit.sh" "$SC_DIR/build.sh" "$SC_DIR/fetch.sh" "$SC_DIR/lock.sh" "$SC_DIR/check-all.sh"
}

# Two builds in a row of a project: only the first one starts the root helper.
sc_ac3() {
  local scratch="$CACHE/sc-scratch" rc=0
  rm -rf "$scratch"; mv "$(sc_stage "$REPO/$FIXTURES/cfg-if-dep")" "$scratch" || return 1
  remove_target_volume "$(sc_target_volume "$scratch")" || { rm -rf "$scratch"; return 1; }
  bash "$SC_DIR/build.sh" "$scratch" >"$LOGS/sc3-first.log" 2>&1 || { echo "the first build failed"; rc=1; }
  bash "$SC_DIR/build.sh" "$scratch" >"$LOGS/sc3-second.log" 2>&1 || { echo "the second build failed"; rc=1; }
  grep -q '^target volume: ownership set$' "$LOGS/sc3-first.log" || { echo "no helper start in the first build"; rc=1; }
  ! grep -q 'target volume: ownership set' "$LOGS/sc3-second.log" || { echo "the helper started again in the second build"; rc=1; }
  remove_target_volume "$(sc_target_volume "$scratch")"
  rm -rf "$scratch"
  grep -q 'only container' "$DOC" && grep -q 'CHOWN' "$DOC" || { echo "$DOC does not describe the root helper"; rc=1; }
  return "$rc"
}

# --- unsafe (D2). Each case works on a throw-away copy of the root workspace.
# add_member MANIFEST_TAIL SOURCE: a second workspace member, with its entry in
# Cargo.lock and its licence taken from the workspace.
add_member() {
  mkdir -p "$OV/extra/src"
  { printf '[package]\nname = "portulan-extra"\nversion.workspace = true\nedition.workspace = true\n'
    printf 'rust-version.workspace = true\nlicense.workspace = true\npublish.workspace = true\n'
    printf '%s\n' "$1"; } >"$OV/extra/Cargo.toml"
  printf '%s\n' "$2" >"$OV/extra/src/lib.rs"
  sed -i 's|^members = \["core", "executors/http", "executors/stream"\]|members = ["core", "executors/http", "executors/stream", "extra"]|' "$OV/Cargo.toml"
  printf '\n[[package]]\nname = "portulan-extra"\nversion = "0.0.0"\n' >>"$OV/Cargo.lock"
  grep -q '"extra"' "$OV/Cargo.toml"
}
UNSAFE_SRC='pub fn read(x: &u8) -> u8 {
    // SAFETY: the pointer comes from a valid reference.
    unsafe { std::ptr::read(x) }
}'
# expect_build_refused LOG PATTERN: build.sh on the copy must fail and name PATTERN.
expect_build_refused() {
  local log="$LOGS/$1.build.log"
  if bash "$SC_DIR/build.sh" "$OV" >"$log" 2>&1 </dev/null; then
    cat "$log"; echo "the build passed"; return 1
  fi
  cat "$log"
  grep -Eq -- "$2" "$log" || { echo "the output does not name $2"; return 1; }
}
# expect_lints_refusal LOG: the refusal comes from lints.py (barrier 1, before anything
# is compiled), not only from clippy's -D unsafe_code (barrier 2), which would match
# the same 'unsafe_code' pattern.
expect_lints_refusal() {
  grep -Eq -- 'REFUSED: .*extra/Cargo\.toml must contain `\[lints\] workspace = true`' "$LOGS/$1.build.log" \
    || { echo "lints.py did not refuse the member's manifest"; return 1; }
}
sc_ac4() {
  local rc=0
  ov_prepare; add_member '' "$UNSAFE_SRC" || rc=1
  expect_build_refused sc4 'unsafe[-_]code' || rc=1
  expect_lints_refusal sc4 || rc=1
  ov_cleanup; return "$rc"
}
sc_ac5() {
  local rc=0
  ov_prepare; add_member '[lints.rust]
unsafe_code = "allow"' "$UNSAFE_SRC" || rc=1
  expect_build_refused sc5 'unsafe[-_]code' || rc=1
  expect_lints_refusal sc5 || rc=1
  ov_cleanup; return "$rc"
}
sc_ac6() {
  local rc=0
  ov_prepare
  cat >"$OV/core/src/lib.rs" <<'EOF'
//! Test copy: the comment check is switched off in the source.
#![allow(clippy::undocumented_unsafe_blocks)]

/// Reads a byte through a raw pointer.
#[allow(unsafe_code)]
pub fn read(x: &u8) -> u8 {
    unsafe { std::ptr::read(x) }
}
EOF
  expect_build_refused sc6 'undocumented[-_]unsafe[-_]blocks' || rc=1
  ov_cleanup; return "$rc"
}
# AC16 and AC17 still print PASS: the documented override still compiles.
sc_ac7() {
  [ "${RESULT[AC16]:-1}" -eq 0 ] && [ "${RESULT[AC17]:-1}" -eq 0 ] \
    || { echo "AC16 or AC17 did not pass (AC16: ${RESULT[AC16]:-not run}, AC17: ${RESULT[AC17]:-not run})"; return 1; }
}

# --- licences (D3)
# fixture_audit NAME LOG: the audit on a fixture project, output in LOGS/LOG.
fixture_audit() { sc_run_container none "$REPO/$FIXTURES/$1" audit >"$LOGS/$2" 2>&1 </dev/null; }
sc_ac9() {
  if fixture_audit licence-none sc9.out; then cat "$LOGS/sc9.out"; echo "the audit passed on a package with no licence"; return 1; fi
  cat "$LOGS/sc9.out"
  grep -q 'fixture-nolicence-dep' "$LOGS/sc9.out" || { echo "the output does not name the package"; return 1; }
}
sc_ac10() { local rc=0; fixture_audit licence-or sc10.out || rc=$?; cat "$LOGS/sc10.out"; return "$rc"; }
# ADR 0042: a package with no `license` field and a licence file that cargo-deny
# recognises as an allowed licence passes.
sc_ac11() { local rc=0; fixture_audit licence-file sc11.out || rc=$?; cat "$LOGS/sc11.out"; return "$rc"; }

# --- fetch (D5, D6, D7)
sc_ac12() {
  local c name ver
  for c in absent:1.2.0 null:1.3.0 string:1.4.0 number:1.5.0; do
    name="${c%%:*}"; ver="${c##*:}"
    echo "--- yanked value: $name"
    if py_run --index-dir /src/index "/src/locks/yanked-$name/Cargo.lock"; then echo "the check passed ($name)"; return 1; fi
    grep -q "^BLOCKED: fixture-crate $ver" "$LOGS/py.out" || { echo "no BLOCKED line naming fixture-crate $ver ($name)"; return 1; }
    ! grep -q '^yanked check: PASS' "$LOGS/py.out" || { echo "pass line printed ($name)"; return 1; }
  done
}
sc_ac13() {
  local lock
  for lock in nonobject-array nonobject-string; do
    echo "--- $lock"
    if py_run --index-dir /src/index "/src/locks/$lock/Cargo.lock"; then echo "the check passed ($lock)"; return 1; fi
    [[ "$(tail -n1 "$LOGS/py.out")" == "yanked check: FAIL"* ]] || { echo "last line is not 'yanked check: FAIL' ($lock)"; return 1; }
    ! grep -q 'Traceback' "$LOGS/py.out" || { echo "traceback ($lock)"; return 1; }
  done
}
# A valid cache survives a fetch that cannot decide: no network, no --index-dir.
sc_ac14() {
  local rc=0 before="$CACHE/sc14-before"
  cache_copy_begin || return 1
  rm -rf "$before"; cp -a "$STORE" "$before"
  if sc_run_fetch_container none "$REPO" >"$LOGS/sc14-fetch.out" 2>&1; then echo "the fetch passed with no network"; rc=1; fi
  cat "$LOGS/sc14-fetch.out"
  grep -q 'cannot reach the index' "$LOGS/sc14-fetch.out" || { echo "no 'cannot reach the index' message"; rc=1; }
  diff -r "$before/vendor" "$STORE/vendor" && cmp "$before/cargo-config.toml" "$STORE/cargo-config.toml" \
    || { echo "the cache changed"; rc=1; }
  cache_no_leftover || rc=1
  bash "$SC_DIR/build.sh" >"$LOGS/sc14-build.log" 2>&1 || { echo "build.sh fails with the kept cache"; tail -n 20 "$LOGS/sc14-build.log"; rc=1; }
  cache_copy_end || rc=1
  rm -rf "$before"
  return "$rc"
}
# A positive answer still blocks the build: PY-AC15.
sc_ac15() { [ "${RESULT[PY-AC15]:-1}" -eq 0 ] || { echo "PY-AC15 did not pass"; return 1; }; }
# Swap on success only. The order is read in the script; a fetch that fails after the
# yanked check (no network for cargo vendor) leaves the cache as it was.
sc_ac16() {
  local f="$SC_DIR/container/fetch.sh" o y v d s rc=0 before="$CACHE/sc16-before" idx
  o="$(grep -n 'python3 /sc/overrides.py' "$f" | head -n1 | cut -d: -f1)"
  y="$(grep -n 'python3 /sc/yanked.py' "$f" | head -n1 | cut -d: -f1)"
  v="$(grep -n '^cargo vendor' "$f" | head -n1 | cut -d: -f1)"
  d="$(grep -n '^cargo deny.*fetch db' "$f" | head -n1 | cut -d: -f1)"
  s="$(grep -n '^mv /cache/vendor.new /cache/vendor$' "$f" | head -n1 | cut -d: -f1)"
  echo "lines: overrides $o, yanked $y, vendor $v, advisory db $d, swap $s"
  [[ -n "$o$y$v$d$s" && "$o" -lt "$y" && "$y" -lt "$v" && "$v" -lt "$d" && "$d" -lt "$s" ]] \
    || { echo "the order of fetch.sh is not overrides, yanked, vendor, advisory db, swap"; return 1; }
  grep -q 'vendor\\\.new' "$f" || { echo "fetch.sh does not rewrite the temporary directory in cargo-config.toml"; rc=1; }
  grep -q 'return 3 if yanked_found' "$SC_DIR/container/yanked.py" && grep -q 'yanked_rc" -eq 3' "$f" \
    || { echo "exit 3 (yanked) is not distinct from exit 1 (cannot decide)"; rc=1; }
  grep -q '/cache/vendor"' "$STORE/cargo-config.toml" && ! grep -q 'vendor\.new' "$STORE/cargo-config.toml" \
    || { echo "the cache's cargo-config.toml does not name /cache/vendor"; rc=1; }
  # A failure after the yanked check keeps the cache.
  cache_copy_begin || return 1
  rm -rf "$before"; cp -a "$STORE" "$before"
  idx="/src/$FIXTURES/yanked-index"
  if sc_run_fetch_container none "$REPO" --index-dir "$idx/index" --lock "$idx/locks/ok/Cargo.lock" >"$LOGS/sc16-fetch.out" 2>&1; then
    echo "the fetch passed with no network for cargo vendor"; rc=1
  fi
  cat "$LOGS/sc16-fetch.out"
  grep -q '^yanked check: PASS' "$LOGS/sc16-fetch.out" || { echo "the fetch did not get to cargo vendor"; rc=1; }
  diff -r "$before/vendor" "$STORE/vendor" && cmp "$before/cargo-config.toml" "$STORE/cargo-config.toml" \
    || { echo "a failed cargo vendor changed the cache"; rc=1; }
  cache_no_leftover || rc=1
  cache_copy_end || rc=1
  rm -rf "$before"
  return "$rc"
}
# The fetch refuses [patch] before it downloads, with the same script as the audit.
sc_ac17() {
  local rc=0 before="$CACHE/sc17-before"
  ov_prepare; ov_append Cargo.toml '[patch.crates-io]'
  cache_copy_begin || { ov_cleanup; return 1; }
  rm -rf "$before"; cp -a "$STORE" "$before"
  if sc_run_fetch_container none "$OV" >"$LOGS/sc17-fetch.out" 2>&1; then echo "the fetch passed with a [patch] section"; rc=1; fi
  cat "$LOGS/sc17-fetch.out"
  grep -q '^REFUSED: Cargo.toml has a \[patch\] section' "$LOGS/sc17-fetch.out" || { echo "no refusal line"; rc=1; }
  ! grep -q '^yanked check:' "$LOGS/sc17-fetch.out" || { echo "the yanked check ran"; rc=1; }
  diff -r "$before" "$STORE" || { echo "the cache changed"; rc=1; }
  cache_copy_end || rc=1
  rm -rf "$before"; ov_cleanup
  return "$rc"
}

# --- staging and scan (D14, D15)
# sc_scratch_repo DIR: a git repository with a tracked file, an ignored file and an
# untracked, not ignored file.
sc_scratch_repo() {
  rm -rf "$1"; mkdir -p "$1"
  sc_git -C "$1" init -q || return 1
  printf 'secret.env\n' >"$1/.gitignore"
  printf 'fn a() {}\n' >"$1/a.rs"
  sc_git -C "$1" add .gitignore a.rs || return 1
  printf 'KEY=1\n' >"$1/secret.env"
  printf 'fn n() {}\n' >"$1/new.rs"
}
sc_ac19() {
  local d="$CACHE/sc-repo" st rc=0
  sc_scratch_repo "$d" || return 1
  sc_stage_uses_git "$d" || { echo "git is not used to stage a work tree"; rc=1; }
  st="$(sc_stage "$d")" || { rm -rf "$d"; return 1; }
  ls -A "$st"
  [ -f "$st/new.rs" ] && [ -f "$st/a.rs" ] || { echo "a tracked or untracked file is missing"; rc=1; }
  [ ! -e "$st/secret.env" ] || { echo "the ignored file entered"; rc=1; }
  rm -rf "$st" "$d"
  return "$rc"
}
sc_ac20() {
  local d="$CACHE/sc-repo" st rc=0 p="$CACHE/sc-scratch" log="$LOGS/sc20-probe.log"
  sc_scratch_repo "$d" || return 1
  mkdir "$d/sub" && printf 'x\n' >"$d/sub/f.txt" && sc_git -C "$d/sub" init -q \
    && sc_git -C "$d/sub" add f.txt \
    && sc_git -C "$d/sub" -c user.name=t -c user.email=t@example.invalid commit -q -m x || { rm -rf "$d"; return 1; }
  [ -d "$d/sub/.git" ] || { rm -rf "$d"; echo "no nested repository"; return 1; }
  st="$(sc_stage "$d")" || { rm -rf "$d"; return 1; }
  find "$st"
  [ -z "$(find "$st" -name .git)" ] || { echo "a .git entry was staged"; rc=1; }
  rm -rf "$st" "$d"
  # The probe refuses a container whose /src holds one (test-only staging).
  rm -rf "$p"; mv "$(sc_stage "$REPO/$FIXTURES/cfg-if-dep")" "$p" || return 1
  mkdir -p "$p/sub/.git"
  if SC_STAGE_RAW=1 sc_run_container none "$p" build >"$log" 2>&1 </dev/null; then echo "the build passed with sub/.git in /src"; rc=1; fi
  cat "$log"
  grep -q '^PROBE FAIL' "$log" && ! grep -qE 'Compiling|Checking' "$log" || { echo "not refused by the probe before compilation"; rc=1; }
  remove_target_volume "$(sc_target_volume "$p")"; rm -rf "$p"
  return "$rc"
}
sc_ac21() {
  local d="$CACHE/sc-repo" st rc=0
  sc_stage_uses_git "$REPO" || { echo "git is not used for the repository"; rc=1; }
  sc_stage_uses_git "$REPO/$FIXTURES/cfg-if-dep" || { echo "git is not used for a tracked project directory"; rc=1; }
  rm -rf "$d"; mkdir -p "$d/.git"; printf 'x\n' >"$d/ignored-by-nobody.env"
  ! sc_stage_uses_git "$d" || { echo "git is used for an ignored directory"; rc=1; }
  st="$(sc_stage "$d")" || { rm -rf "$d"; return 1; }
  ls -A "$st"
  [ -f "$st/ignored-by-nobody.env" ] || { echo "the fallback copy lost a file"; rc=1; }
  [ -z "$(find "$st" -name .git)" ] || { echo "the fallback copy holds a .git entry"; rc=1; }
  rm -rf "$st" "$d"
  [ "${RESULT[AC7]:-1}" -eq 0 ] || { echo "AC7 did not pass"; rc=1; }
  return "$rc"
}
# A directory with mode 000 is refused by the scan (host run on a staged copy) and by
# the staging itself.
sc_ac22() {
  local st d="$CACHE/sc-unreadable" rc=0 log="$LOGS/sc22-build.log"
  st="$(sc_stage "$REPO/$FIXTURES/cfg-if-dep")" || return 1
  # shellcheck disable=SC2064
  trap "chmod -R u+rwx '$st' '$d' 2>/dev/null; rm -rf '$st' '$d'" EXIT
  mkdir "$st/locked" && printf 'x\n' >"$st/locked/f" && chmod 000 "$st/locked" || return 1
  if python3 -I "$SC_DIR/container/overrides.py" "$st" >"$LOGS/sc22-scan.out" 2>&1; then echo "the scan passed on an unreadable directory"; rc=1; fi
  cat "$LOGS/sc22-scan.out"
  grep -q '^REFUSED: locked ' "$LOGS/sc22-scan.out" || { echo "no refusal line naming the directory"; rc=1; }
  ! grep -q '^overrides check: PASS' "$LOGS/sc22-scan.out" || { echo "pass line printed"; rc=1; }
  # Staging itself fails on such a directory (the project is in an ignored directory).
  rm -rf "$d"; mkdir -p "$d"; cp -a "$REPO/$FIXTURES/cfg-if-dep/." "$d/"
  mkdir "$d/locked" && printf 'x\n' >"$d/locked/f" && chmod 000 "$d/locked" || return 1
  if bash "$SC_DIR/build.sh" "$d" >"$log" 2>&1 </dev/null; then echo "build.sh passed on an unreadable directory"; rc=1; fi
  cat "$log"
  ! grep -q 'isolation probe: PASS' "$log" || { echo "the build got past staging"; rc=1; }
  return "$rc"
}

# --- image (D13)
sc_ac23() {
  local f="$IMAGE_DOCKERFILE_SUM" s rc=0 msg='the build image does not match the Dockerfile. Run tools/supply-chain/fetch.sh'
  [ -s "$f" ] || { echo "no recorded Dockerfile sum"; return 1; }
  [ "$(cat "$f")" = "$(sha256sum "$SC_DIR/Dockerfile" | cut -d' ' -f1)" ] || { echo "the recorded sum is not the Dockerfile's"; rc=1; }
  awk '/^sc_main_fetch\(\)/,/^}/' "$SC_DIR/lib.sh" | grep -q 'sc_image_current' \
    || { echo "fetch does not rebuild a stale image"; rc=1; }
  mv "$f" "$f.away" || return 1
  printf '%s\n' 0000000000000000000000000000000000000000000000000000000000000000 >"$f"
  for s in build audit; do
    if bash "$SC_DIR/$s.sh" >"$LOGS/sc23-$s.log" 2>&1 </dev/null; then echo "$s.sh passed with a wrong recorded sum"; rc=1; fi
    grep -qF "$msg" "$LOGS/sc23-$s.log" || { echo "$s.sh: no '$msg'"; rc=1; }
  done
  rm -f "$f"
  if bash "$SC_DIR/build.sh" >"$LOGS/sc23-absent.log" 2>&1 </dev/null; then echo "build.sh passed with no recorded sum"; rc=1; fi
  grep -qF "$msg" "$LOGS/sc23-absent.log" || { echo "absent sum: no '$msg'"; rc=1; }
  mv "$f.away" "$f" || rc=1
  return "$rc"
}

# --- probe (D11, D12)
# Condition (b) fails on its own: a name made to resolve locally in a container with
# no network.
sc_ac24() {
  local log="$LOGS/sc24-probe.log" rc=0
  SC_EXTRA_DOCKER_ARGS=(--add-host example.com:192.0.2.1)
  sc_run_container none "$REPO" build >"$log" 2>&1 </dev/null || rc=$?
  SC_EXTRA_DOCKER_ARGS=()
  cat "$log"
  [ "$rc" -ne 0 ] || { echo "a container that resolves a public name was accepted"; return 1; }
  grep -q '^probe (a) PASS' "$log" && grep -q '^PROBE FAIL: (b)' "$log" && ! grep -qE 'Compiling|Checking' "$log" \
    || { echo "the container was not refused by condition (b) alone"; return 1; }
}
# The probe's own TCP function and gateway test, run on loopback (mode selftest).
sc_ac25() {
  cat "$LOGS/selftest.log"
  [ "$SELFTEST_RC" -eq 0 ] || return 1
  grep -q 'cannot be made to fail for real without a network' "$LOGS/selftest.log" \
    && grep -q '^selftest (tcp-listening) PASS' "$LOGS/selftest.log" \
    && grep -q '^selftest (tcp-refused) PASS' "$LOGS/selftest.log"
}
sc_ac26() {
  [ "$SELFTEST_RC" -eq 0 ] \
    && grep -q "^selftest (gateway '') PASS" "$LOGS/selftest.log" \
    && grep -q "^selftest (gateway 'not-an-address') PASS" "$LOGS/selftest.log" \
    && [ "$(grep -c '^PROBE FAIL: (d)' "$LOGS/selftest.log")" -eq 2 ]
}
# The container's environment starts empty (`env -i`): a variable given with `docker
# run -e` never reaches it, and the probe refuses a variable that does.
sc_ac27() {
  local log="$LOGS/sc27.log" rc=0
  ! grep -q 'SSH_AUTH_SOCK is set' "$SC_DIR/container/probe.sh" || { echo "the unreachable test is still in probe.sh"; rc=1; }
  SC_EXTRA_DOCKER_ARGS=(-e SSH_AUTH_SOCK=/tmp/agent.sock)
  sc_run_container none "$REPO" probe >"$log" 2>&1 </dev/null || { echo "docker -e: the probe failed"; rc=1; }
  SC_EXTRA_DOCKER_ARGS=()
  cat "$log"
  grep -q '^probe (env) PASS' "$log" || { echo "docker -e: the environment check did not pass"; rc=1; }
  SC_EXTRA_ENV=(SSH_AUTH_SOCK=/tmp/agent.sock)
  if sc_run_container none "$REPO" probe >"$log" 2>&1 </dev/null; then echo "a variable after env -i was accepted"; rc=1; fi
  SC_EXTRA_ENV=()
  cat "$log"
  grep -q '^PROBE FAIL: environment variables are' "$log" || { echo "no environment refusal"; rc=1; }
  return "$rc"
}
# No default route, no build (ADR 0039).
sc_ac35() {
  local f fn before after out st rc=0 kind
  for kind in none no-gateway; do
    f="$CACHE/route-$kind"
    printf 'Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n' >"$f"
    printf 'eth0\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0\n' >>"$f"
    [ "$kind" = none ] || printf 'tun0\t00000000\t00000000\t0003\t0\t0\t50\t00000000\t0\t0\t0\n' >>"$f"
    for fn in sc_main_build sc_main_audit; do
      before="$(docker ps -aq | sort)"
      st=0; out="$( ( SC_ROUTE_FILE="$f"; "$fn" ) 2>&1 )" || st=$?
      after="$(docker ps -aq | sort)"
      echo "$kind, $fn: exit $st: $out"
      [ "$st" -ne 0 ] || { echo "$fn passed with no default route ($kind)"; rc=1; }
      [[ "$out" == FAIL:*'no default route with a gateway on the host'*'the build needs one'* ]] \
        || { echo "$fn: unexpected message ($kind)"; rc=1; }
      [ "$before" = "$after" ] || { echo "$fn started a container ($kind)"; rc=1; }
    done
    rm -f "$f"
  done
  return "$rc"
}

# --- check-all hygiene (D9, D10)
# The log of PY-AC15 shows the isolation probe printed by the container that ran the
# fetch, before the fetch output.
sc_ac28() {
  local log="$LOGS/PY-AC15.log"
  awk '/^isolation probe: PASS/ { if (!p) p = NR } /^(BLOCKED|yanked check:)/ { if (!c) c = NR }
       END { exit !(p && c && p < c) }' "$log" || { echo "no probe line before the fetch output in $log"; return 1; }
  grep -q '^probe (d) PASS' "$log" || { echo "no network probe in the fetch container"; return 1; }
}
# A container of another run is never removed.
sc_ac29() {
  local vol="portulan-target-sc29-scratch" cid out st rc=0 image
  image="$(sc_image_id)" || return 1
  docker volume create "$vol" >/dev/null || return 1
  cid="$(docker run -d --rm --network none --read-only --cap-drop ALL --security-opt no-new-privileges \
    --user "$(sc_user)" --label portulan.foreign=1 -v "$vol:/v" --entrypoint sleep "$image" 300)" \
    || { docker volume rm -f "$vol" >/dev/null 2>&1; return 1; }
  st=0; out="$(remove_target_volume "$vol" 2>&1)" || st=$?
  echo "$out"
  [ "$st" -ne 0 ] || { echo "remove_target_volume passed on a foreign container"; rc=1; }
  [[ "$out" == *"$vol"* && "$out" == *"${cid:0:12}"* ]] || { echo "the message does not name the volume and the container"; rc=1; }
  [ -n "$(docker ps -q --filter "id=$cid")" ] || { echo "the foreign container was removed"; rc=1; }
  docker rm -f "$cid" >/dev/null 2>&1
  docker volume rm -f "$vol" >/dev/null 2>&1
  return "$rc"
}
sc_ac30() {
  local f="$SC_DIR/check-all-checks.sh" id
  for id in PY-AC8 PY-AC14 PY-AC17; do
    grep -qE "^#   $id " "$f" || { echo "the header does not say which line attests $id"; return 1; }
  done
}

# --- documentation
sc_ac31() {
  local rc=0 p
  chk() { grep -qE -- "$1" "$DOC" || { echo "$DOC: missing: $2"; rc=1; }; }
  chk 'SPEC-rust-supply-chain-corrections' 'the corrections specification'
  for p in licence-none licence-or licence-file; do chk "$p/" "the test project $p"; done
  chk 'must not run as root|refuse to run as root|refuse[s]? to run as root' 'the refusal to run as root'
  chk 'only container' 'the root helper'
  chk 'vendor\.new' 'the fetch order and the swap'
  chk '\.git' 'what is staged'
  chk 'git ls-files|untracked' 'what is staged (untracked files)'
  chk 'image\.dockerfile\.sha256' 'the image check'
  chk 'ADR 0039' 'ADR 0039'
  chk 'overrides\.py' 'the audit tools'
  chk 'yanked\.py' 'the audit tools'
  chk 'no default route' 'the host without a default route'
  chk 'lock\.sh' 'lock.sh'
  ! grep -q 'It deletes the previous vendored sources from the cache' "$DOC" || { echo "$DOC still says that the vendored sources are deleted first"; rc=1; }
  ! grep -q 'The fetch step itself does not refuse' "$DOC" || { echo "$DOC still lists the fetch following [patch] as a gap"; rc=1; }
  awk '/^## Prerequisites/{s=1;next} /^## /{s=0} s && /no default route/ {f=1} END{exit !f}' "$DOC" || { echo "Prerequisites: no default route sentence"; rc=1; }
  awk '/^## Limits/{s=1;next} /^## /{s=0} s && /condition \(b\)|conditions \(c\)/ {f=1} END{exit !f}' "$DOC" || { echo "Limits: probe conditions"; rc=1; }
  return "$rc"
}

# Decisions and product untouched: only paths of the files scope changed since the
# merge base with main. The factory's own bookkeeping is exempt: the `Status:` line of
# this specification (maintainer's decision, 11 December 2026); any other change to it
# still fails.
SC_SPEC=specs/SPEC-rust-supply-chain-corrections.md
sc_ac34() {
  local base bad other
  git rev-parse --verify -q main >/dev/null || { echo "no main branch to compare with: skipped"; return 0; }
  # The check guards the branch of its own specification only: once that specification
  # is DELIVERED on main, later branches change other paths by design (maintainer's
  # decision, 12 December 2026).
  if git show "main:$SC_SPEC" 2>/dev/null | grep -qx 'Status: DELIVERED'; then
    echo "skipped: $SC_SPEC is delivered on main"; return 0
  fi
  base="$(git merge-base HEAD main)" || return 1
  bad="$( { git diff --name-only "$base"; git ls-files --others --exclude-standard; } \
    | grep -vE '^(tools/supply-chain/|deny\.toml$|docs/supply-chain\.md$)' || true)"
  if grep -qxF "$SC_SPEC" <<<"$bad"; then
    other="$(git diff -U0 "$base" -- "$SC_SPEC" | grep -E '^[-+]' | grep -vE '^(\+\+\+|---) ' \
      | grep -vE '^[-+]Status: [A-Z]+$' || true)"
    [ -n "$other" ] || bad="$(grep -vxF "$SC_SPEC" <<<"$bad" || true)"
  fi
  [ -z "$bad" ] || { echo "paths outside the files scope:"; echo "$bad"; return 1; }
}

# The unsafe mode compiles the library target only: a binary and an integration test
# that use the library do not matter.
sc_ac36() {
  local rc=0 out
  ov_prepare
  printf '\n/// An answer.\npub fn answer() -> u8 {\n    42\n}\n' >>"$OV/core/src/lib.rs"
  printf 'fn main() {\n    println!("{}", portulan_core::answer());\n}\n' >"$OV/core/src/main.rs"
  mkdir -p "$OV/core/tests"
  printf '#[test]\nfn uses_lib() {\n    assert_eq!(portulan_core::answer(), 42);\n}\n' >"$OV/core/tests/uses_lib.rs"
  if out="$(sc_run_container none "$OV" unsafe "$FIXTURES/unsafe/denied.rs" 2>&1)"; then echo "$out"; echo "unsafe compiled"; rc=1
  else echo "$out"; grep -Eq 'unsafe[-_]code' <<<"$out" || { echo "denied.rs: not refused for unsafe_code"; rc=1; }; fi
  sc_run_container none "$OV" unsafe "$FIXTURES/unsafe/allowed.rs" || { echo "allowed.rs did not compile"; rc=1; }
  if out="$(sc_run_container none "$OV" unsafe "$FIXTURES/unsafe/allowed-undocumented.rs" 2>&1)"; then echo "$out"; echo "undocumented unsafe accepted"; rc=1
  else echo "$out"; grep -Eq 'undocumented[-_]unsafe[-_]blocks' <<<"$out" || { echo "allowed-undocumented.rs: not refused for the missing comment"; rc=1; }; fi
  ov_cleanup; return "$rc"
}

# lock.sh: network, no secret, no host home, writes only Cargo.lock, changes nothing on
# the real tree (where nothing is missing).
sc_ac37() {
  local before="$CACHE/lock.before" rc=0
  awk '/^sc_run_lock_container\(\)/,/^}/' "$SC_DIR/lib.sh" | grep -E -- '-v |--user' \
    | grep -vE -- '-v "\$stage:/work:rw"|-v "\$SC_DIR/container:/sc:ro"|--user "\$user"' | grep . \
    && { echo "the lock container mounts or runs something unexpected"; rc=1; }
  grep -q 'lock\.sh' "$DOC" && grep -q 'fetch\.sh' "$DOC" || { echo "$DOC does not document lock.sh"; rc=1; }
  cp Cargo.lock "$before"
  bash "$SC_DIR/lock.sh" >"$LOGS/sc37-lock.log" 2>&1 || { echo "lock.sh failed"; rc=1; }
  cat "$LOGS/sc37-lock.log"
  cmp Cargo.lock "$before" || { echo "Cargo.lock changed"; rc=1; }
  rm -f "$before"
  return "$rc"
}

# ---------------------------------------------------------------- core guard
# The core knows no service (ADR 0002, ADR 0030): no product or protocol name appears
# in its sources. The list lives here only, never in the core. Adding a product to it
# needs no decision; removing one does.
CORE_FORBIDDEN='opnsense|proxmox|pve|pbs|openwrt|openmediavault|omv|snapraid|smartctl|netflow|ipfix|syslog|filterlog|lidarr|navidrome|slskd|endoflife|pveapitoken|pbsapitoken'

# core_guard ROOT: scans core/src and core/migrations under ROOT (each when it exists)
# and prints each match. Fails when there is one.
core_guard() {
  local root="$1" dirs=() d
  for d in core/src core/migrations; do
    [ -d "$root/$d" ] && dirs+=("$root/$d")
  done
  [ "${#dirs[@]}" -gt 0 ] || return 0
  if grep -rniwE "$CORE_FORBIDDEN" "${dirs[@]}"; then
    echo "a product or protocol name appears in the core"
    return 1
  fi
  return 0
}

core_ac1() { core_guard "$REPO"; }

# The guard itself: it passes on a copy of the core, and fails on the same copy once a
# temporary file that contains a listed name is added. Nothing is written in the tree.
core_ac1_guard() {
  local scratch="$CACHE/core-guard-scratch" rc=0
  rm -rf "$scratch"; mkdir -p "$scratch/core"
  cp -r "$REPO/core/src" "$scratch/core/src" || return 1
  core_guard "$scratch" >"$LOGS/core-guard-clean.log" 2>&1 \
    || { cat "$LOGS/core-guard-clean.log"; echo "the guard fails on a clean copy"; rc=1; }
  printf '// opnsense\n' >"$scratch/core/src/guard_probe.rs"
  if core_guard "$scratch" >"$LOGS/core-guard-probe.log" 2>&1; then
    echo "the guard passed although a file contains a listed name"; rc=1
  else
    grep -q 'guard_probe\.rs' "$LOGS/core-guard-probe.log" \
      || { echo "the guard output does not name the file"; rc=1; }
  fi
  rm -rf "$scratch"
  return "$rc"
}

# ---------------------------------------------------------------- runner

check() {
  local id="$1" label="$2" fn="$3" rc
  ( set -e; "$fn" ) >"$LOGS/$id.log" 2>&1; rc=$?
  RESULT["$id"]="$rc"
  if [ "$rc" -eq 0 ]; then printf 'PASS %s - %s\n' "$id" "$label"
  else printf 'FAIL %s - %s (log: .cache/logs/%s.log)\n' "$id" "$label" "$id"; failures=$((failures + 1)); fi
}

sc_need_docker
sc_require_cache
check AC1  "workspace shape: portulan-core (lib; serde, serde_json, rquickjs, yaml-rust2, postgres, argon2, getrandom, sha2, hyper, hyper-util, http-body-util, tokio) portulan-executor-http (bin; ring, rustls) and portulan-executor-stream (bin; no dependency) only" ac1
check AC2  "Cargo.lock committed, every other package from crates.io with a checksum" ac2
check AC3  "lockfile enforced, Cargo.lock unchanged" ac3
check AC4  "nothing vendored in git" ac4
check AC5  "cache not committed" ac5
check AC6  "fetch is separate; build refuses without cache" ac6
check AC7  "offline build and tests succeed on the pinned rustc" ac7
check AC8  "network isolation proven, non-isolated container rejected" ac8
check AC9  "no secrets reachable, mounts and env limited" ac9
check AC10 "toolchain and image pinned" ac10
check AC11 "audit passes on the clean workspace" ac11
check AC12 "audit rejects a forbidden licence" ac12
check AC13 "audit rejects a known advisory (synthetic database)" ac13
check AC14 "audit rejects a disallowed source" ac14
check AC15 "fixtures isolated from the workspace" ac15
check AC16 "unsafe denied" ac16
check AC17 "unsafe override documented and enforced" ac17

check PY-AC1  "[patch.crates-io] in the root manifest is refused" py_ac1
check PY-AC2  "[replace] in the root manifest is refused" py_ac2
check PY-AC3  "[patch] in core/Cargo.toml is refused" py_ac3
check PY-AC4  "[patch] under tools/ is refused (no exclusion)" py_ac4
check PY-AC5  "[patch]/[replace] syntactic variants are refused" py_ac5
check PY-AC6  "comment, string and [package.metadata.patch] are not refused" py_ac6
check PY-AC7  "build stops on [patch] before any compilation" py_ac7
check PY-X1 "a directory symlink is refused by the overrides scan (extra check, not a spec AC)" py_x1
check PY-AC9 "a yanked locked version blocks" py_ac9
check PY-AC10 "a non-yanked locked version passes" py_ac10
check PY-AC11 "a lockfile without registry package passes (0 checked)" py_ac11
check PY-AC12 "the yanked check fails closed" py_ac12
check PY-AC13 "the index cannot be chosen by the tree" py_ac13
check PY-AC15 "a blocked fetch leaves the cache unusable for the build" py_ac15
check PY-AC16 "every yanked case ran after the isolation probe, no network" py_ac16
check PY-AC18 "deny.toml keeps yanked = allow, cites ADR 0021" py_ac18
check PY-AC19 "documentation matches ADR 0021" py_ac19

check SC-AC1  "every entry script refuses UID 0 before starting a container" sc_ac1
check SC-AC2  "the UID is read in one function and every --user comes from it" sc_ac2
check SC-AC3  "the root helper of the target volume starts only when needed" sc_ac3
check SC-AC4  "a member without the workspace lints is refused" sc_ac4
check SC-AC5  "a member with its own lint table is refused" sc_ac5
check SC-AC6  "an in-source allow of the SAFETY comment lint is refused" sc_ac6
check SC-AC7  "the documented unsafe override still compiles" sc_ac7
check SC-AC9  "a package with no licence is refused" sc_ac9
check SC-AC10 "an A OR B licence expression passes when one branch is allowed" sc_ac10
check SC-AC11 "a package with no licence field and an allowed licence file passes (ADR 0042)" sc_ac11
check SC-AC12 "only an explicit false passes the yanked check" sc_ac12
check SC-AC13 "an index line that is not an object fails without a traceback" sc_ac13
check SC-AC14 "a fetch that cannot decide keeps a valid cache" sc_ac14
check SC-AC15 "a positive answer still blocks the build" sc_ac15
check SC-AC16 "the fetch swaps the cache on success only" sc_ac16
check SC-AC17 "the fetch refuses [patch] before it downloads" sc_ac17
check SC-AC19 "ignored files do not enter the staged copy" sc_ac19
check SC-AC20 "no .git at any depth, and the probe refuses one" sc_ac20
check SC-AC21 "a project that git does not list is still staged" sc_ac21
check SC-AC22 "an unreadable directory is refused" sc_ac22
check SC-AC23 "a stale build image is refused" sc_ac23
check SC-AC24 "condition (b) fails on its own" sc_ac24
check SC-AC25 "the TCP test rejects a peer that answers" sc_ac25
check SC-AC26 "condition (d) rejects a missing or malformed gateway" sc_ac26
check SC-AC27 "the probe refuses a variable after env -i" sc_ac27
check SC-AC28 "the fetch case ran in a container that proved its own isolation" sc_ac28
check SC-AC29 "a container of another run is never removed" sc_ac29
check SC-AC30 "the header names the line that attests each missing line" sc_ac30
check SC-AC31 "documentation matches the corrections" sc_ac31
check SC-AC34 "only paths of the files scope changed" sc_ac34
check SC-AC35 "no default route, no build" sc_ac35
check SC-AC36 "the unsafe mode compiles the library target only" sc_ac36
check SC-AC37 "lock.sh leaves a complete Cargo.lock byte-identical" sc_ac37
check CORE-AC1   "no product or protocol name in the core" core_ac1
check CORE-AC1-G "the CORE-AC1 guard refuses a probe file in a copy of the core" core_ac1_guard

if [ "$failures" -eq 0 ]; then echo "check-all: PASS"; exit 0; fi
echo "check-all: FAIL ($failures check(s) failed)"; exit 1
