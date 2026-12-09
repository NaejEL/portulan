#!/usr/bin/env bash
# Runs inside the fetch container: network on, no secrets (ADR 0016).
# Fills the uncommitted cache: vendored dependencies and the RustSec database.
set -euo pipefail

mkdir -p "$HOME" "$CARGO_HOME"

# `cargo vendor` downloads and unpacks the crates listed in the lockfiles. It
# does not run build scripts or procedural macros. The root workspace has no
# dependency; the cfg-if fixture is synced so that fetch -> cache -> offline
# build is exercised for real.
rm -rf /cache/vendor
cargo vendor --locked --manifest-path /src/Cargo.toml \
  --sync /src/tools/supply-chain/fixtures/cfg-if-dep/Cargo.toml \
  /cache/vendor >/cache/cargo-config.toml

# The RustSec advisory database (path and URL come from /policy/deny.toml).
cargo deny --manifest-path /src/Cargo.toml --config /policy/deny.toml fetch db
