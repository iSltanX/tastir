#!/usr/bin/env bash
# The MP gate demo (docs/roadmap.md §MP, «من النية إلى الصفحة»): a bilingual intent -> a planned contract
# with a derivation for every value -> a page an agent built from that contract -> measured and checked with
# no violation, at both planned breakpoints -> and the planned safe line height beside the common defaults
# (1.2 and normal) on the same page: the contract names the defaults, and the picture shows why.
#   1. plan the intent (demos/mp-intent-to-page/intent.json) with the ui profile; the plan report and the
#      contract must be byte-identical to the committed ones (planning is deterministic)
#   2. measure the agent's page (page.html) at 1280 and at 390 css px, check it against the planned contract:
#      no abstention, and the only violation is the KNOWN GAP below, named so the run turns clean when it is fixed
# KNOWN GAP (found by this demo, 2026-12-10): `plan` sets the secondary script at the role size x the
#   harmonization factor (body Latin 18 x 0.8402 = 15.124 px), but the planned contract has no token for that
#   size, so the profile's `text.size` rule (a step of the type scale) names the faithful English paragraph
#   #note as a violation. Latin inside an Arabic role element (the English heading line) is not checked at all.
#   3. the same page with the body line height set to 1.2 and to normal: measured and checked (the contract
#      names body.line-height as violated), and a side-by-side picture of the vocalized verse
# Needs the probe's dependency (npm --prefix probe ci), Chromium headless shell build 1255 and the research
# Python (Pillow). Outputs in demos/mp-intent-to-page/out/, and the two default-line-height variants beside the
# page (page.default-*.html); both are ignored by git (demos/mp-intent-to-page/.gitignore).
# Usage: bash scripts/mp-gate.sh
set -euo pipefail
cd "$(dirname "$0")/.."
D=demos/mp-intent-to-page
OUT=$D/out
PY="${PYTHON:-${LUTEA_RESEARCH_ROOT:-research}/.venv/bin/python}"
mkdir -p "$OUT"
cargo build -q --release --locked -p lutea-cli
L=./target/release/lutea
step() { printf '\n== %s\n' "$*"; }

step "plan the intent: every value has a derivation, and the output is the committed one"
"$L" plan "$D/intent.json" --profile examples/profiles/ui.profile.json --out "$OUT/plan.json" --contract "$OUT/contract.json"
cmp "$OUT/plan.json" "$D/plan.json"
cmp "$OUT/contract.json" "$D/contract.json"
"$L" validate "$D/contract.json" "$D/plan.json"

KNOWN_GAP=(--expect-only 'text.size@#note')
check_clean() { # <name> <viewport>: measure and check the page; no abstention, only the known gap
  local name=$1 viewport=$2 status
  "$L" measure "$D/page.html" --viewport "$viewport" --dpr 2 --screenshot "$OUT/$name@2x.png" --out "$OUT/$name.scene.json"
  set +e
  "$L" check "$OUT/$name.scene.json" "$D/contract.json" --annotate "$OUT/$name.annotated.svg" \
    --background "$OUT/$name@2x.png" > "$OUT/$name.findings.json"
  status=$?
  set -e
  "$PY" -I tools/mp_gate.py findings "$OUT/$name.findings.json" "${KNOWN_GAP[@]}"
  [ "$status" -le 1 ] || { echo "$name: lutea check exited $status" >&2; exit 1; }
}

step "the agent's page at the wide breakpoint (1280 css px): measured and checked against the planned contract"
check_clean wide 1280x1100
step "the agent's page at the compact breakpoint (390 css px)"
check_clean compact 390x1700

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
