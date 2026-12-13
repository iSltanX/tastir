#!/usr/bin/env bash
# The M2 gate demo (docs/roadmap.md §M2): a bilingual deck an agent generated (demos/m2-slides/deck.html),
# what the check reveals that a screenshot does not, the annotated image, and a verified repair.
#   1. measure the deck (scene + Chromium screenshot)
#   2. check it against the contract its author's own declared system gives (demos/m2-slides/deck.contract.json)
#      and draw the annotated image over the screenshot
#   3. a repair that must be REFUSED: the off-scale slide title set to 64px pushes the cards below (ADR-0007)
#   4. a repair that must be ACCEPTED: the slide-4 badges' Arabic ink re-centred in their own box by moving
#      bottom padding (border-box: the box keeps its size), verified by re-measurement and on the raster
# Needs the probe's dependency (npm --prefix probe ci), Chromium headless shell build 1255 and the research
# Python (numpy, Pillow). Outputs in demos/m2-slides/out/ (ignored by git).
# Usage: bash scripts/m2-gate.sh
set -euo pipefail
cd "$(dirname "$0")/.."
# This checkout's probe, not one installed on this machine, which `tastir` would find first.
export TASTIR_PROBE="${TASTIR_PROBE:-$PWD/probe/src/cli.ts}"
D=demos/m2-slides
OUT=$D/out
PY="${PYTHON:-${TASTIR_RESEARCH_ROOT:-research}/.venv/bin/python}"
mkdir -p "$OUT"
cargo build -q --locked -p tastir-cli
L=./target/debug/tastir
VIEW=(--viewport 1280x2880 --dpr 2)
step() { printf '\n== %s\n' "$*"; }

step "measure the deck"
"$L" measure "$D/deck.html" "${VIEW[@]}" --screenshot "$OUT/deck@2x.png" --out "$OUT/deck.scene.json"

step "check it against its declared system, and annotate the screenshot"
set +e
"$L" check "$OUT/deck.scene.json" "$D/deck.contract.json" --annotate "$OUT/deck.annotated.svg" \
  --background "$OUT/deck@2x.png" > "$OUT/deck.findings.json"
status=$?
set -e
[ "$status" -eq 1 ] || { echo "expected violations (exit 1), got $status" >&2; exit 1; }
"$PY" -I - "$OUT/deck.findings.json" <<'PYEOF'
import json, sys
f = json.load(open(sys.argv[1]))
bad = sorted((x["rule"], x["elements"][0]) for x in f["findings"] if x["outcome"]["status"] == "violation")
print("summary", f["summary"])
for rule, el in bad:
    print("  violation", rule, el)
B = "html > body > section:nth-of-type(4) > div > div:nth-of-type(4) > span:nth-of-type("
want = {("type.sizes", "html > body > section:nth-of-type(2) > div > div:nth-of-type(3) > h2"),
        ("type.sizes", "html > body > section:nth-of-type(3) > div > div:nth-of-type(3) > h2")} \
     | {("badge.block.ink", B + f"{k})") for k in (1, 2, 3)}
assert set(bad) == want, f"unexpected violations: {bad}"
PYEOF

P="html > body > "
step "a repair that must be refused: the slide-2 title to 64px moves the content below it"
set +e
"$L" repair "$D/deck.html" --element "${P}section:nth-of-type(2) > div > div:nth-of-type(3) > h2" \
  --property font-size --value 64px "${VIEW[@]}" --out "$D/deck.titles.html" \
  --report "$OUT/repair-titles.report.json" > /dev/null
status=$?
set -e
[ "$status" -eq 1 ] || { echo "the title repair should have been refused (exit 1), got $status" >&2; exit 1; }
"$PY" -I -c "import json,sys; r=json.load(open(sys.argv[1])); print('verdict', r['verdict'])" "$OUT/repair-titles.report.json"

step "a repair that must be accepted: re-centre the slide-4 badges' ink in their own box"
"$L" repair "$D/deck.html" --request "$D/badges.request.json" "${VIEW[@]}" --out "$D/deck.badges.html" \
  --report "$OUT/repair-badges.report.json" --after-scene "$OUT/deck.badges.scene.json" \
  --screenshot-before "$OUT/before@2x.png" --screenshot-after "$OUT/after@2x.png" > /dev/null
"$PY" -I -c "import json,sys; r=json.load(open(sys.argv[1])); print('verdict', r['verdict'], '| side effects', len(r['verification'].get('side_effects', [])))" "$OUT/repair-badges.report.json"

step "the contract on the repaired deck: the badges now pass (container: self, contract 0.3)"
"$L" check "$OUT/deck.badges.scene.json" "$D/deck.contract.json" > "$OUT/deck.badges.findings.json" || true
"$PY" -I - "$OUT/deck.badges.findings.json" <<'PYEOF'
import json, sys
f = json.load(open(sys.argv[1]))
badges = [x["outcome"]["status"] for x in f["findings"] if x["rule"] == "badge.block.ink"]
print("badge.block.ink after the repair:", badges)
assert badges == ["pass", "pass", "pass"], badges
PYEOF

step "the badges on the Chromium raster, before and after (|offset| <= 0.75 px after)"
"$PY" -I tools/m2_gate_badges.py "$OUT/deck.scene.json" "$OUT/before@2x.png" "$OUT/deck.badges.scene.json" "$OUT/after@2x.png" 2

printf '\nM2 gate demo: all steps passed\n'
