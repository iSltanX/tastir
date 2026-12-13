#!/usr/bin/env bash
# The ink gate, runnable locally: bash scripts/ink-gate.sh
# `tastir measure` on conformance/ink-pages/text-setting.html, whose texts CSS sets in the ways that put letters
# elsewhere than the font alone would (wrapping, justification, letter spacing, zoom, a synthesised bold…). Every
# text must have its ink where Chromium drew it (0.75 px, the raster at DPR 4), or have it unknown, as the page says:
# never a number that is off. The conformance suite cannot see such an error, since its oracle reads the same
# definition of the conversion as the core; the raster can.
# Needs the probe's dependency (npm --prefix probe ci) and Chromium headless shell build 1255. Nothing is written in
# the repository.
set -euo pipefail
cd "$(dirname "$0")/.."
# This checkout's probe, not one installed on this machine, which `tastir` would find first.
export TASTIR_PROBE="${TASTIR_PROBE:-$PWD/probe/src/cli.ts}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
PAGE=conformance/ink-pages/text-setting.html
cargo build -q --locked -p tastir-cli
TASTIR="${TASTIR:-${CARGO_TARGET_DIR:-target}/debug/tastir}"
"$TASTIR" measure "$PAGE" --viewport 1200x1680 --dpr 4 --screenshot "$work/page.png" --out "$work/scene.json" 2> "$work/notes.txt" \
  || { cat "$work/notes.txt" >&2; exit 1; }
node probe/tools/ink-gate.ts "$PAGE" "$work/scene.json" "$work/page.png" --dpr 4
