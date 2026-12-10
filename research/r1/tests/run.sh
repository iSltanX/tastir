#!/usr/bin/env bash
# R1 tests, runnable locally: bash research/r1/tests/run.sh [--browser]
#   PYTHON=<python with numpy, scipy, fontTools>   (default: research/.venv/bin/python)
#   --browser  also regenerates the stimuli with `tastir measure` (needs target/release/tastir,
#              probe/node_modules and Chromium headless shell build 1255) and compares them byte for byte
# Everything here runs on simulation and on the stimulus geometry: there is no human data to test on.
set -euo pipefail
cd "$(dirname "$0")/.."
PY="${PYTHON:-../.venv/bin/python}"

step() { printf '\n== %s\n' "$*"; }

step "golden vectors of QUEST+ are current"
"$PY" -m r1.golden --check

step "the app's data bundle is current"
"$PY" -m r1.appdata --check

if [ -f simulation/results/simulation.json ]; then
  step "the simulation report is current (SIMULATION, not data)"
  "$PY" -m r1.simreport --check
fi

step "Python: QUEST+, stimuli, analysis (unittest)"
"$PY" -m unittest discover -s tests -t . -v 2>&1 | tail -n 4

step "JavaScript: QUEST+ port against the golden vectors, session logic, end-to-end in headless Chromium"
node --test app/test/*.test.cjs 2>&1 | grep -E '^ℹ (tests|pass|fail|skipped)'

if [ "${1:-}" = "--browser" ]; then
  step "the stimuli regenerate identically from tastir measure"
  "$PY" -I r1/stimuli.py --check
fi

printf '\nr1: all steps passed\n'
