#!/usr/bin/env bash
# The MP gate demo (docs/roadmap.md §MP, «من النية إلى الصفحة»): a bilingual intent -> a planned contract
# with a derivation for every value -> a page an agent built from that contract -> measured and checked with
# no violation, at both planned breakpoints -> and the planned safe line height beside the common defaults
# (1.2 and normal) on the same page: the contract names the defaults, and the picture shows why.
#   1. plan the intent (demos/mp-intent-to-page/intent.json) with the ui profile; the plan report and the
#      contract must be byte-identical to the committed ones (planning is deterministic)
#   2. measure the agent's page (page.html) at 1280 and at 390 css px, check it against the planned contract:
#      no violation and no abstention. The gap this demo first found (2026-12-10) is closed (ADR-0017 §8): the
#      contract holds the secondary script's size as a token of each role (font.harmonized-size.<role>, body
#      Latin 18 x 0.8403 = 15.125 px), and the profile's `text.size` judges the Latin runs against those
#      tokens, the Latin set in an inner element of an Arabic role (the English heading line, «Tastir») included
#   3. two defects on purpose, each in a copy of the page, that the check must name and nothing else: the English
#      paragraph #note at 18 px (a step of the scale, not its harmonized size), and the English heading line in
#      #title at 35 px (the Arabic heading's size, in an inner element)
#   4. the same page with the body line height set to 1.2 and to normal: measured and checked (the contract
#      names body.line-height as violated), and a side-by-side picture of the vocalized verse
# Needs the probe's dependency (npm --prefix probe ci), Chromium headless shell build 1255 and the research
# Python (Pillow). Outputs in demos/mp-intent-to-page/out/ (the two defect copies too), and the two
# default-line-height variants beside the page (page.default-*.html); both are ignored by git
# (demos/mp-intent-to-page/.gitignore).
# Usage: bash scripts/mp-gate.sh
set -euo pipefail
cd "$(dirname "$0")/.."
# This checkout's probe, not one installed on this machine, which `tastir` would find first.
export TASTIR_PROBE="${TASTIR_PROBE:-$PWD/probe/src/cli.ts}"
D=demos/mp-intent-to-page
OUT=$D/out
PY="${PYTHON:-${TASTIR_RESEARCH_ROOT:-research}/.venv/bin/python}"
mkdir -p "$OUT"
cargo build -q --release --locked -p tastir-cli
L=./target/release/tastir
step() { printf '\n== %s\n' "$*"; }

step "plan the intent: every value has a derivation, and the output is the committed one"
"$L" plan "$D/intent.json" --profile examples/profiles/ui.profile.json --out "$OUT/plan.json" --contract "$OUT/contract.json"
cmp "$OUT/plan.json" "$D/plan.json"
cmp "$OUT/contract.json" "$D/contract.json"
"$L" validate "$D/contract.json" "$D/plan.json"

check_page() { # <page> <name> <viewport> <findings options>: measure and check a page against the contract
  local page=$1 name=$2 viewport=$3 status
  shift 3
  "$L" measure "$page" --viewport "$viewport" --dpr 2 --screenshot "$OUT/$name@2x.png" --out "$OUT/$name.scene.json"
  set +e
  "$L" check "$OUT/$name.scene.json" "$D/contract.json" --annotate "$OUT/$name.annotated.svg" \
    --background "$OUT/$name@2x.png" > "$OUT/$name.findings.json"
  status=$?
  set -e
  "$PY" -I tools/mp_gate.py findings "$OUT/$name.findings.json" "$@"
  [ "$status" -le 1 ] || { echo "$name: tastir check exited $status" >&2; exit 1; }
}

step "the agent's page at the wide breakpoint (1280 css px): measured and checked against the planned contract"
check_page "$D/page.html" wide 1280x1100 --expect-clean
step "the agent's page at the compact breakpoint (390 css px)"
check_page "$D/page.html" compact 390x1700 --expect-clean

step "defects on purpose: the English paragraph at a step of the scale, the English heading line at the Arabic size"
"$PY" -I tools/mp_gate.py witness "$D/page.html" "$OUT/page.wrong-note.html" "#note { font-size: 18px !important; }"
check_page "$OUT/page.wrong-note.html" wrong-note 1280x1100 --expect-only 'text.size@#note'
"$PY" -I tools/mp_gate.py witness "$D/page.html" "$OUT/page.wrong-title.html" "#title .en { font-size: 35px !important; }"
check_page "$OUT/page.wrong-title.html" wrong-title 1280x1100 --expect-only 'text.size@#title'

step "the same page at the common defaults (body line height 1.2 and normal), at the compact breakpoint where the vocalized text wraps"
for lh in 1.2 normal; do
  name="default-$lh"
  "$PY" -I tools/mp_gate.py variant "$D/page.html" "$D/page.$name.html" "$lh"
  "$L" measure "$D/page.$name.html" --viewport 390x1700 --dpr 2 --screenshot "$OUT/$name@2x.png" --out "$OUT/$name.scene.json"
  "$L" check "$OUT/$name.scene.json" "$D/contract.json" > "$OUT/$name.findings.json" || true
  "$PY" -I tools/mp_gate.py findings "$OUT/$name.findings.json" --expect-rule body.line-height
done

step "the vocalized paragraphs side by side at 390 css px: planned, 1.2, normal"
for id in lead verse; do
  "$PY" -I tools/mp_gate.py compare "$OUT/compare-$id.png" "#$id" \
    "planned (contract): 40 px" "$OUT/compact.scene.json" "$OUT/compact@2x.png" \
    "line-height: 1.2 (21.6 px)" "$OUT/default-1.2.scene.json" "$OUT/default-1.2@2x.png" \
    "line-height: normal" "$OUT/default-normal.scene.json" "$OUT/default-normal@2x.png"
done

printf '\nMP gate demo: all steps passed\n'
