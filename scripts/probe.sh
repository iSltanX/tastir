#!/usr/bin/env bash
# Gate of the browser probe (P1.2), runnable locally: bash scripts/probe.sh
# Needs Node >= 24.16 and, for the browser steps, Chromium headless shell build 1255 (the one playwright-core 1.65.2
# expects: ~/Library/Caches/ms-playwright/chromium_headless_shell-1255). Nothing is downloaded by this script except
# `npm ci` of the one dependency (playwright-core 1.65.2).
#   TASTIR_PROBE_SKIP_SYSTEM_FONTS=1  skips the page that resolves system fonts (about ten seconds on macOS)
#   TASTIR_RESEARCH=<dir>             research archive for the comparison with the saved boxes
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n== %s\n' "$*"; }

step "probe unit tests (no browser, no dependency)"
node --test probe/test/*.test.ts

if [ ! -d probe/node_modules/playwright-core ]; then
  step "installing playwright-core (npm ci in probe/)"
  npm --prefix probe ci
fi

step "hostile pages (browser): saved expectations, invariants, faulty-marker negative controls"
node --test conformance/probe-pages/run.test.ts

RESEARCH="${TASTIR_RESEARCH:-research}"
if [ -d "$RESEARCH/archive" ] && [ -d "$RESEARCH/decisive" ]; then
  step "the probe against the saved research boxes (D2, E4, fixtures, challenges)"
  node probe/tools/compare-saved.ts --research "$RESEARCH"
else
  step "comparison with the saved research boxes: not run (no research archive at $RESEARCH)"
fi

printf '\nprobe: all steps passed\n'
