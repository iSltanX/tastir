#!/usr/bin/env bash
# One command for all collection-tool tests (local pages only; no network, no installs).
# Needs: node on PATH (>= 24.16), a built tastir (TASTIR_BIN or target/release/tastir in this tree or a parent).
set -euo pipefail
cd "$(dirname "$0")"
PY="${PYTHON:-python3}"
"$PY" -m unittest discover -s tests -t . -v
node --test tests/label-core.test.js tests/label-smoke.test.mjs
