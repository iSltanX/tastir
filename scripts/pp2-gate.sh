#!/usr/bin/env bash
# The PP.2 acceptance in Chromium (docs/roadmap.md §MP, ADR-0017), runnable locally: on pages
# generated from contracts `tastir plan` wrote, no two lines of the extended D1 corpus collide at the
# planned line height (and the common defaults are measured beside it), and the line estimates match
# Chromium's lines for at least 95% of the paragraphs, within one line. Needs the probe's dependency
# (npm --prefix probe ci), Chromium headless shell build 1255, and the research Python (numpy,
# Pillow, fontTools). Downloads nothing; writes only in the work directory.
# Usage: bash scripts/pp2-gate.sh [<work dir>] [<summary.json>]
set -euo pipefail
cd "$(dirname "$0")/.."
RESEARCH="${TASTIR_RESEARCH_ROOT:-research}"
PY="${PYTHON:-$RESEARCH/.venv/bin/python}"
work="${1:-$(mktemp -d)}"
cargo build -q --release --locked -p tastir-cli
"$PY" -I tools/pp2_gate.py prepare "$work" --tastir target/release/tastir
node probe/tools/plan-measure.ts "$work/jobs.json" "$work/measured"
"$PY" -I tools/pp2_gate.py analyze "$work" ${2:+--out "$2"}
