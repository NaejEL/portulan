#!/usr/bin/env bash
# Serves the built front end and the mock API on 127.0.0.1.
# Usage: bash tools/supply-chain/npm/serve.sh [problems|healthy|loading|empty] [--port N] [--fault NAME]
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
fe_main_serve "$@"
