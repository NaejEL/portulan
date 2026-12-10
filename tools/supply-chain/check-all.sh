#!/usr/bin/env bash
# <check-all>: runs the checks behind AC1 to AC17 of the specification
# specs/SPEC-rust-supply-chain-safeguards.md (lines AC<n>) and those of
# specs/SPEC-rust-supply-chain-patch-and-yanked.md (lines PY-AC<n>, ADR 0021), and
# prints one PASS/FAIL line per criterion. PY-X<n> lines are extra checks that match
# no acceptance criterion of the spec. Exits 0 only if every check passes.
# Needs the cache: run fetch.sh first.
# Logs of each check: .cache/logs/
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
set +e

cd "$REPO"
LOGS="$CACHE/logs"
rm -rf "$LOGS"; mkdir -p "$LOGS"
sc_require_cache || exit 1
FIXTURES=tools/supply-chain/fixtures
DOC=docs/supply-chain.md
failures=0

# Restore the cache if a check moved it away and was interrupted.
restore_cache() {
  [ -d "$STORE.away" ] && { rm -rf "$STORE"; mv "$STORE.away" "$STORE"; }
  [ -d "$STORE/vendor.away" ] && { rm -rf "$STORE/vendor"; mv "$STORE/vendor.away" "$STORE/vendor"; }
  return 0
}
OV="$CACHE/py-scratch"
# Remove the containers that reference a target volume (only this tooling creates
# them; a run interrupted before its container started can leave one in the Created
# state), then the volume. Fails with a message if the volume cannot be removed.
remove_target_volume() {
  local vol="$1" ids out
  ids="$(docker ps -aq --filter "volume=$vol")"
  [ -z "$ids" ] || docker rm -f $ids >/dev/null 2>&1
  if ! out="$(docker volume rm -f "$vol" 2>&1)"; then
    echo "check-all: cannot remove the target volume $vol: $out" >&2
    return 1
  fi
}
# Clean-up at exit, interrupted or not: leftover containers of the target volumes
# (fixtures, the root workspace and the throw-away copies) and the fixture volumes.
remove_fixture_volumes() {
  local d v ids
  for d in "$REPO/$FIXTURES"/*/; do
    v="$(sc_target_volume "$d")"
    remove_target_volume "$v" >/dev/null 2>&1
  done
  # (the scratch directories are gone by now: the volume name is derived quietly)
  for v in "$(sc_target_volume "$REPO")" "$(sc_target_volume "$CACHE/ac3-scratch" 2>/dev/null)" "$(sc_target_volume "$OV" 2>/dev/null)"; do
    ids="$(docker ps -aq --filter "volume=$v" 2>/dev/null)"
    [ -z "$ids" ] || docker rm -f $ids >/dev/null 2>&1
  done
  return 0
}
trap 'restore_cache; remove_fixture_volumes' EXIT

# ---------------------------------------------------------------- checks

ac1() {
  local json
  json="$(sc_run_container none "$REPO" metadata | grep '^{')" || return 1
  [ "$(grep -o '"manifest_path"' <<<"$json" | wc -l)" -eq 1 ] \
    && grep -q '"kind":\["lib"\]' <<<"$json" \
    && grep -q '"dependencies":\[\]' <<<"$json" \
    && grep -q '"name":"portulan-core"' <<<"$json" \
    && [ "$(grep -c . core/src/lib.rs)" -eq "$(grep -c '^//!' core/src/lib.rs)" ]
}

ac2() {
  git ls-files --error-unmatch Cargo.lock \
    && [ "$(grep -c '^\[\[package\]\]' Cargo.lock)" -eq 1 ] \
    && grep -q '^name = "portulan-core"' Cargo.lock
}

# The scratch copy lives at a fixed path, so that each run reuses the same target
# volume and leaves nothing behind (no stage.* directory, no volume).
ac3() {
  local scratch="$CACHE/ac3-scratch" before="$CACHE/ac3-lock.before" rc=0
  rm -rf "$scratch" "$before"
  mv "$(sc_stage "$REPO")" "$scratch" || return 1
  cp "$scratch/Cargo.lock" "$before"
  printf '\n[dependencies]\ncfg-if = "1"\n' >>"$scratch/core/Cargo.toml"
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
  # Reuse the image already built, so that the check does not rebuild it.
  mkdir -p "$clone/.cache" && cp "$CACHE/image.id" "$clone/.cache/image.id" || rc=1
  [ "$rc" -eq 0 ] && { bash "$clone/tools/supply-chain/fetch.sh" || rc=1; }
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
py_ac15() {
  local rc=0
  mv "$STORE" "$STORE.away" || return 1
  cp -a "$STORE.away" "$STORE" || { restore_cache; return 1; }
  [ -d "$STORE/vendor/cfg-if" ] || { restore_cache; echo "the stale cache holds no vendored crate"; return 1; }
  sc_run_container none "$REPO/$PYF" probe || rc=1
  if sc_run_fetch_container none "$REPO/$PYF" --index-dir /src/index --lock /src/locks/yanked/Cargo.lock; then
    echo "fetch passed on a yanked version"; rc=1
  fi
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
# Every yanked case ran after the isolation probe of a --network none container.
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

# ---------------------------------------------------------------- runner

check() {
  local id="$1" label="$2" fn="$3" rc
  ( set -e; "$fn" ) >"$LOGS/$id.log" 2>&1; rc=$?
  if [ "$rc" -eq 0 ]; then printf 'PASS %s - %s\n' "$id" "$label"
  else printf 'FAIL %s - %s (log: .cache/logs/%s.log)\n' "$id" "$label" "$id"; failures=$((failures + 1)); fi
}

sc_need_docker
sc_require_cache
check AC1  "workspace shape: one lib crate, no dependency" ac1
check AC2  "Cargo.lock committed, one package" ac2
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

if [ "$failures" -eq 0 ]; then echo "check-all: PASS"; exit 0; fi
echo "check-all: FAIL ($failures check(s) failed)"; exit 1
