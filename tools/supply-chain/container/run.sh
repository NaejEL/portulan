#!/usr/bin/env bash
# Runs inside the isolated, network-less container (ADR 0016).
# Usage: run.sh MODE --rustc VERSION --gateway IP --host-home DIR --fixture KIND -- [MODE ARGS]
# Modes: probe | audit | build | unsafe FILE | yanked [--index-dir DIR] LOCKFILE...
#        | selftest
# The yanked mode exists for check-all.sh: it runs the same yanked.py as the fetch
# container, after the probe, against a synthetic index (ADR 0021). The selftest mode
# is for check-all.sh too: it runs probe functions on loopback.
# KIND is empty in production. Only check-all.sh sets it, to select a fixture setup
# (advisory-synthetic | git-dep). The audited tree never selects anything by its
# content: with an empty KIND the audit always uses the cached RustSec database and
# crates.io.
# The isolation probe always runs first. Nothing is compiled if it fails.
set -euo pipefail

die() { echo "FAIL: $*" >&2; exit 1; }

mode="${1:?mode}"; shift
rustc_expected="" gateway="" host_home="" fixture=""
while [ $# -gt 0 ]; do
  case "$1" in
    --rustc) rustc_expected="$2"; shift 2 ;;
    --gateway) gateway="$2"; shift 2 ;;
    --host-home) host_home="$2"; shift 2 ;;
    --fixture) fixture="$2"; shift 2 ;;
    --) shift; break ;;
    *) die "unknown option $1" ;;
  esac
done
case "$fixture" in ""|advisory-synthetic|git-dep) ;; *) die "unknown fixture setup '$fixture'" ;; esac

source /sc/probe.sh
probe_network "$gateway"
probe_secrets "$host_home"
echo "isolation probe: PASS"
[ "$mode" != probe ] || exit 0
[ "$mode" != yanked ] || exec python3 /sc/yanked.py "$@"

# Tree-level cargo configuration could redirect crates.io to another source (for
# example a local directory that keeps the genuine checksum of Cargo.lock), which
# would bypass the crates.io-only policy. It is refused anywhere in the tree, before
# anything is compiled.
# Any entry named .cargo is refused whatever its type (directory, file or symlink):
# find does not follow a symlinked .cargo, but cargo reads it.
cfg_found="$(find /src -name .cargo 2>/dev/null | head -n1)"
[ -z "$cfg_found" ] || die "tree-level cargo configuration is refused ($cfg_found): it could redirect crates.io to another source. Remove it."

mkdir -p "$HOME" "$CARGO_HOME" "$CARGO_TARGET_DIR"
# Dependencies come from the read-only cache only.
cp /cache/cargo-config.toml "$CARGO_HOME/config.toml"
# The source-replacement keys are also given on the command line, which has the highest
# precedence in cargo for those keys. This does not protect against every kind of tree
# configuration (a `paths` array, for example, is joined across sources, not overridden):
# the protection against tree-level configuration is the .cargo refusal above.
# The explicit --fixture setups (check-all only) keep their own controlled sources.
cargo_pin=()
if [ -z "$fixture" ]; then
  cargo_pin=(--config 'source.crates-io.replace-with="vendored-sources"'
             --config 'source.vendored-sources.directory="/cache/vendor"')
fi

rustc_actual="$(rustc --version)"
echo "$rustc_actual"
[[ "$rustc_actual" == "rustc $rustc_expected "* ]] \
  || die "rustc is '$rustc_actual', rust-toolchain.toml pins $rustc_expected"
cargo-deny --version

# Policy audit: advisories, licences, sources (deny.toml). Offline: the advisory
# database comes from the cache.
run_audit() {
  local work=/tmp/work config=/tmp/deny.toml
  # [patch] and [replace] in any Cargo.toml of the tree are refused (ADR 0021):
  # cargo-deny does not see them. The scan reads the original tree, before anything
  # is set up.
  python3 /sc/overrides.py /src
  cp -a /src "$work"
  cd "$work"
  # Fixtures without a lockfile get one here (in the copy), so that the audit itself
  # always runs --locked --offline.

  # Fixture packages served by a local directory source need a checksum file.
  if [ "$fixture" = advisory-synthetic ]; then
    [ -d local-source ] || die "fixture setup advisory-synthetic needs local-source/"
    local d
    mkdir -p .cargo
    cp fixture-cargo-config.toml .cargo/config.toml
    for d in local-source/*/; do echo '{"files":{},"package":null}' >"$d.cargo-checksum.json"; done
  fi

  # cargo-deny takes a lock inside its database directory, so it works on a copy
  # of the read-only cache, in the container's tmpfs.
  sed -e 's#^db-path *=.*#db-path = "/tmp/advisory-dbs"#' /policy/deny.toml >"$config"
  if [ "$fixture" != advisory-synthetic ]; then
    cp -a /cache/advisory-dbs /tmp/advisory-dbs
  else
    [ -d advisory-db ] || die "fixture setup advisory-synthetic needs advisory-db/"
    # Synthetic advisory database: a local git repository. cargo-deny refuses
    # file:// URLs ("advisory database url doesn't have a domain name"), so the
    # repository is served on the container's loopback by `git daemon`, as
    # git://localhost/. No traffic leaves the container.
    mkdir -p /tmp/gitroot
    git -c init.defaultBranch=main init -q /tmp/gitroot/advisory-db
    cp -a advisory-db/. /tmp/gitroot/advisory-db/
    git -C /tmp/gitroot/advisory-db add -A
    git -C /tmp/gitroot/advisory-db -c user.name=fixture -c user.email=fixture@example.invalid \
      commit -q -m "synthetic advisory database"
    git daemon --reuseaddr --listen=127.0.0.1 --listen=::1 --port=9418 \
      --base-path=/tmp/gitroot --export-all --detach --pid-file=/tmp/git-daemon.pid
    sed -i -e 's#^db-urls *=.*#db-urls = ["git://localhost/advisory-db"]#' "$config"
    cargo deny --manifest-path "$work/Cargo.toml" --config "$config" fetch db
    kill "$(cat /tmp/git-daemon.pid)"
  fi
  if [ "$fixture" = git-dep ]; then
    [ -d git-dep-src ] || die "fixture setup git-dep needs git-dep-src/"
    # A local git repository: a source outside the allow-list, reachable offline.
    git -c init.defaultBranch=main init -q /tmp/portulan-fixture-git-dep
    cp -a git-dep-src/. /tmp/portulan-fixture-git-dep/
    git -C /tmp/portulan-fixture-git-dep add -A
    git -C /tmp/portulan-fixture-git-dep -c user.name=fixture -c user.email=fixture@example.invalid \
      commit -q -m "fixture dependency"
  fi

  [ -f Cargo.lock ] || cargo generate-lockfile "${cargo_pin[@]}"
  cargo deny --locked --offline --manifest-path "$work/Cargo.toml" --config "$config" \
    check advisories licenses sources
  cd /
}

# The unsafe rules, whatever a member's manifest says (ADR 0016):
# 1. every workspace member must take the workspace lints, with no lint table of its
#    own (lints.py, before anything is compiled);
# 2. clippy gets the same two rules on its command line: unsafe_code is denied (an
#    `#[allow(unsafe_code)]` on an item still overrides it, which is the documented
#    way to allow unsafe), and undocumented_unsafe_blocks is forbidden, so that an
#    `allow` of it in a source file is an error.
clippy_flags=(-D warnings -D unsafe_code -F clippy::undocumented_unsafe_blocks)
check_member_lints() {
  cargo metadata "${cargo_pin[@]}" --locked --offline --no-deps --format-version 1 \
    | python3 /sc/lints.py
}

# Run by check-all.sh only (mode selftest): the TCP test of probe conditions (c) and (d)
# cannot be made to fail for real without a network, so it is shown on loopback to
# reject a peer that answers; and condition (d) is shown to reject a missing or
# malformed gateway.
selftest() {
  local port=18080 closed=18081 out rc listener
  python3 -c '
import socket, sys, time
s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
s.bind(("127.0.0.1", int(sys.argv[1]))); s.listen(5); time.sleep(60)' "$port" &
  listener=$!
  sleep 1
  echo "selftest: conditions (c) and (d) cannot be made to fail for real without a network; probe_tcp is run on loopback instead"
  rc=0; out="$( (probe_tcp 127.0.0.1 "$port") 2>&1 )" || rc=$?
  echo "$out"
  [ "$rc" -ne 0 ] && [[ "$out" == *"PROBE FAIL: a TCP connection to 127.0.0.1:$port succeeded"* ]] \
    || die "probe_tcp did not reject a peer that accepts the connection"
  echo "selftest (tcp-listening) PASS: a connection that succeeds is rejected"
  rc=0; out="$( (probe_tcp 127.0.0.1 "$closed") 2>&1 )" || rc=$?
  echo "$out"
  [ "$rc" -ne 0 ] && [[ "$out" == *"refused the connection"* ]] \
    || die "probe_tcp did not reject a peer that refuses the connection"
  echo "selftest (tcp-refused) PASS: a refused connection is rejected"
  local bad
  for bad in "" "not-an-address"; do
    rc=0; out="$( (probe_network "$bad") 2>&1 )" || rc=$?
    echo "$out"
    [ "$rc" -ne 0 ] && [[ "$out" == *"PROBE FAIL: (d)"* ]] \
      || die "probe_network accepted the gateway '$bad'"
    echo "selftest (gateway '$bad') PASS: condition (d) rejects it"
  done
  kill "$listener" 2>/dev/null || true
}

case "$mode" in
  audit)
    run_audit
    ;;
  metadata)
    cd /src
    cargo metadata "${cargo_pin[@]}" --offline --no-deps --format-version 1
    ;;
  build)
    run_audit
    echo "audit: PASS"
    cd /src
    check_member_lints
    cargo clippy "${cargo_pin[@]}" --locked --offline --workspace --all-targets -- "${clippy_flags[@]}"
    cargo build "${cargo_pin[@]}" --locked --offline --workspace
    cargo test "${cargo_pin[@]}" --locked --offline --workspace
    ;;
  unsafe)
    # Compile a candidate lib.rs inside a copy of the real workspace, so that it
    # inherits the real workspace lints. Only the library target of portulan-core is
    # compiled: a binary or an integration test of the crate that uses the real
    # library would not compile against a candidate, for a reason unrelated to unsafe.
    candidate="/src/$1"
    [ -f "$candidate" ] || die "no such candidate file: $1"
    cp -a /src /tmp/ws
    cp "$candidate" /tmp/ws/core/src/lib.rs
    cd /tmp/ws
    check_member_lints
    cargo clippy "${cargo_pin[@]}" --locked --offline -p portulan-core --lib -- "${clippy_flags[@]}"
    ;;
  selftest)
    # Test-only mode, selected by check-all.sh and by nothing else. The real probe has
    # already passed above. These checks run the same probe functions on loopback.
    selftest
    ;;
  *) die "unknown mode $mode" ;;
esac
