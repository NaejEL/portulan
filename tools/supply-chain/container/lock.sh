#!/usr/bin/env bash
# Runs inside the lock container: network on, no secret (ADR 0016). The sources are a
# copy in /work that the container may write; only Cargo.lock is taken back.
# `cargo metadata` resolves the manifests: it adds to Cargo.lock the entries that are
# missing and does not change a version that is already locked.
set -euo pipefail

mkdir -p "$HOME" "$CARGO_HOME"
# The same refusal as the audit and the fetch: cargo would follow a [patch] entry.
python3 /sc/overrides.py /work
cargo metadata --format-version 1 >/dev/null
