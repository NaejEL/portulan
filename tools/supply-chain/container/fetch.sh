#!/usr/bin/env bash
# Runs inside the fetch container: network on, no secrets (ADR 0016).
# Fills the uncommitted cache: vendored dependencies and the RustSec database.
# Before vendoring anything it checks that no locked crate is yanked (ADR 0021).
# Usage: fetch.sh [--index-dir DIR] [--lock FILE]...
# The options exist for check-all.sh only (a synthetic index and synthetic lockfiles,
# with no network); the fetch step passes none. Without --lock the lockfiles are the
# ones that this script vendors.
set -euo pipefail

index_args=() locks=()
while [ $# -gt 0 ]; do
  case "$1" in
    --index-dir) index_args=(--index-dir "$2"); shift 2 ;;
    --lock) locks+=("$2"); shift 2 ;;
    *) echo "FAIL: unknown option $1" >&2; exit 1 ;;
  esac
done
[ "${#locks[@]}" -gt 0 ] || locks=(/src/Cargo.lock /src/tools/supply-chain/fixtures/cfg-if-dep/Cargo.lock)

mkdir -p "$HOME" "$CARGO_HOME"

# The previous vendored sources go first: if the yanked check blocks, the cache is
# left incomplete, so that the build refuses ("cache missing or incomplete") until a
# clean fetch, instead of building from a stale copy of a yanked crate.
rm -rf /cache/vendor /cache/cargo-config.toml
python3 /sc/yanked.py ${index_args[@]+"${index_args[@]}"} "${locks[@]}"

# `cargo vendor` downloads and unpacks the crates listed in the lockfiles. It
# does not run build scripts or procedural macros. The root workspace has no
# dependency; the cfg-if fixture is synced so that fetch -> cache -> offline
# build is exercised for real.
cargo vendor --locked --manifest-path /src/Cargo.toml \
  --sync /src/tools/supply-chain/fixtures/cfg-if-dep/Cargo.toml \
  /cache/vendor >/cache/cargo-config.toml

# The RustSec advisory database (path and URL come from /policy/deny.toml).
cargo deny --manifest-path /src/Cargo.toml --config /policy/deny.toml fetch db
