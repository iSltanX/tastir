#!/usr/bin/env bash
# The PP.3 acceptance, "plan → draw → check" (docs/roadmap.md §MP, ADR-0018), runnable locally:
# pages generated from contracts `tastir plan` wrote, for each domain profile in Arabic and in
# Arabic with Latin, right-to-left and mirrored, are measured in Chromium and checked with zero
# violations and zero abstentions; and each of the defects drawn on purpose is caught. Needs
# the probe's dependency (npm --prefix probe ci), Chromium headless shell build 1255 and Python 3.
# Downloads nothing; writes only in the work directory.
# Usage: bash scripts/pp3-gate.sh [<work dir>] [<summary.json>]
set -euo pipefail
cd "$(dirname "$0")/.."
# This checkout's probe, not one installed on this machine, which `tastir` would find first.
export TASTIR_PROBE="${TASTIR_PROBE:-$PWD/probe/src/cli.ts}"
PY="${PYTHON:-python3}"
work="${1:-$(mktemp -d)}"
cargo build -q --release --locked -p tastir-cli
"$PY" -I tools/pp3_gate.py "$work" --tastir target/release/tastir ${2:+--out "$2"}
