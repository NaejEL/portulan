#!/usr/bin/env bash
# Runs inside the fetch container: network on, no secrets (ADR 0016).
# Fills the uncommitted cache: vendored dependencies and the RustSec database.
# Order (the cache is replaced at the very end, on success only):
#   1. refuse [patch] and [replace] in any manifest of the tree (ADR 0039, ADR 0021);
#   2. check that no locked crate is yanked (ADR 0021);
#   3. vendor into a new directory inside the cache;
#   4. fetch the RustSec advisory database;
#   5. swap the new vendored sources and cargo-config.toml into place.
# A fetch that cannot decide (index unreachable) or that fails keeps the previous
# valid cache (ADR 0039). Only a positive answer, a locked version that the index
# marks as yanked, removes the vendored sources, so that the build refuses until a
# clean fetch (ADR 0021).
# Usage: fetch.sh [--index-dir DIR] [--lock FILE]... [--probe-gateway IP]
# The options exist for check-all.sh only (a synthetic index and synthetic lockfiles,
# with no network; a network probe run by this container itself). The fetch step passes
# none. Without --lock the lockfiles are the ones that this script vendors.
set -euo pipefail

index_args=() locks=() probe_gateway=""
while [ $# -gt 0 ]; do
  case "$1" in
    --index-dir) index_args=(--index-dir "$2"); shift 2 ;;
    --lock) locks+=("$2"); shift 2 ;;
    --probe-gateway) probe_gateway="$2"; shift 2 ;;
    *) echo "FAIL: unknown option $1" >&2; exit 1 ;;
  esac
done
[ "${#locks[@]}" -gt 0 ] || locks=(/src/Cargo.lock /src/tools/supply-chain/fixtures/cfg-if-dep/Cargo.lock)

if [ -n "$probe_gateway" ]; then
  # A test started with no network proves its own isolation: the network conditions
  # of the probe run in this very container, before anything else. The other
  # conditions of the build probe do not apply (the cache is mounted writable).
  source /sc/probe.sh
  probe_network "$probe_gateway"
  echo "isolation probe: PASS (network conditions only: the cache is writable in this container)"
fi

mkdir -p "$HOME" "$CARGO_HOME"
# A temporary directory never survives a fetch, whatever its outcome.
trap 'rm -rf /cache/vendor.new /cache/vendor.old /cache/cargo-config.new' EXIT
rm -rf /cache/vendor.new /cache/vendor.old /cache/cargo-config.new

# [patch] and [replace] are refused before anything is downloaded: `cargo vendor`
# would follow them. The same script as the audit's. Nothing in the cache changes.
python3 /sc/overrides.py /src

# The yanked check. Exit 3: a locked version is yanked, so the cache is made unusable.
# Exit 1 or 2: the check could not decide, so the previous cache is kept.
yanked_rc=0
python3 /sc/yanked.py ${index_args[@]+"${index_args[@]}"} "${locks[@]}" || yanked_rc=$?
if [ "$yanked_rc" -eq 3 ]; then
  rm -rf /cache/vendor /cache/cargo-config.toml
  exit 1
fi
[ "$yanked_rc" -eq 0 ] || exit 1

# `cargo vendor` downloads and unpacks the crates listed in the lockfiles. It
# does not run build scripts or procedural macros. The root workspace's
# dependencies (serde and serde_json, see docs/supply-chain.md) are vendored from its
# lockfile; the cfg-if fixture is synced so that fetch -> cache -> offline
# build is exercised for real. It prints the source-replacement configuration with
# the directory it was given: the temporary one, which the swap corrects.
cargo vendor --locked --manifest-path /src/Cargo.toml \
  --sync /src/tools/supply-chain/fixtures/cfg-if-dep/Cargo.toml \
  /cache/vendor.new >/cache/cargo-config.new

# The RustSec advisory database (path and URL come from /policy/deny.toml).
cargo deny --manifest-path /src/Cargo.toml --config /policy/deny.toml fetch db

# Everything succeeded: swap.
sed -i 's#/cache/vendor\.new#/cache/vendor#g' /cache/cargo-config.new
if grep -q 'vendor\.new' /cache/cargo-config.new; then
  echo "FAIL: the vendoring configuration still names the temporary directory" >&2
  exit 1
fi
[ ! -d /cache/vendor ] || mv /cache/vendor /cache/vendor.old
mv /cache/vendor.new /cache/vendor
mv /cache/cargo-config.new /cache/cargo-config.toml
rm -rf /cache/vendor.old
