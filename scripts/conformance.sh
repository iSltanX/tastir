#!/usr/bin/env bash
# Conformance gate, runnable locally: bash scripts/conformance.sh
# The Python needs `pip install -r oracle/requirements.txt` (locally: PYTHON=research/.venv/bin/python).
set -euo pipefail
cd "$(dirname "$0")/.."
PY="${PYTHON:-python3}"

step() { printf '\n== %s\n' "$*"; }

step "every conformance document is a valid Lutea document"
cargo run -q --locked -p lutea-cli -- validate conformance/documents/*.json

if [ -d research/archive ] && [ -d research/decisive ]; then
  step "generated files are consistent with a fresh generation (research archive present)"
  "$PY" -I conformance/generate.py --check
else
  step "generator consistency check: not run (the local research archive is absent)"
fi

step "the oracle passes every case"
"$PY" conformance/run.py --impl "$PY -I oracle"

step "the runner rejects a deliberately wrong implementation"
if "$PY" conformance/run.py --impl "$PY -I conformance/impls/broken.py" > /dev/null; then
  echo "the broken implementation passed: the runner is not checking" >&2
  exit 1
fi
echo "rejected, as it must be"

printf '\nconformance: all steps passed\n'
