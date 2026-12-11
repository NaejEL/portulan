#!/usr/bin/env bash
# Network step of the shell executor test bench. Changes to the repository root and runs
# executors/shell/tests/fetch.sh with the same arguments; its exit code is the result.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
exec sh executors/shell/tests/fetch.sh "$@"
