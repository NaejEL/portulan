#!/usr/bin/env bash
# Offline acceptance run of the shell executor test bench. Changes to the repository root and
# runs executors/shell/tests/run.sh with the same arguments; its exit code is the result.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
exec bash executors/shell/tests/run.sh "$@"
