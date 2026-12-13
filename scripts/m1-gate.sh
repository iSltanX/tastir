#!/usr/bin/env bash
# The M1 gate (docs/roadmap.md §M1), runnable locally: `tastir measure` on the D2 buttons page must
# reproduce D2 from the product path (ink edge error p95 <= 0.6 px against the Chromium raster, and
# the same Arabic ink scatter). Needs the local research archive, the probe's dependency
# (npm --prefix probe ci) and Chromium headless shell build 1255. Writes nothing in research/.
# Usage: bash scripts/m1-gate.sh [<summary.json>]
set -euo pipefail
cd "$(dirname "$0")/.."
# This checkout's probe, not one installed on this machine, which `tastir` would find first.
export TASTIR_PROBE="${TASTIR_PROBE:-$PWD/probe/src/cli.ts}"
RESEARCH="${TASTIR_RESEARCH_ROOT:-research}"
PY="${PYTHON:-$RESEARCH/.venv/bin/python}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cp "$RESEARCH/decisive/d2-arabic-ink-in-browser/results/page.html" "$work/page.html"
cargo build -q --locked -p tastir-cli
./target/debug/tastir measure "$work/page.html" --viewport 2440x900 --dpr 4 --out "$work/scene.json"
"$PY" -I tools/m1_gate.py "$work/scene.json" --research "$RESEARCH" ${1:+--out "$1"}
