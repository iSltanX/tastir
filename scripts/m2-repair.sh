#!/usr/bin/env bash
# P2.2 acceptance (docs/roadmap.md §M2), runnable locally: the repair loop on the product path.
#   1. It restores the reference image in HTML: the research drift page, repaired by `tastir repair`,
#      renders 0 pixels away from the clean page (7,933 before), as the cross-format experiment did.
#   2. It rejects an edit that moves a sibling, changes a wrap or clips (conformance/repair/cases.json,
#      Arabic cases no fewer than Latin ones), and accepts the repairs that move the text alone.
#   3. It repairs the D2 buttons by the `ink` target: after the repair, the ink of every label is
#      centred on the block axis within the contract's tolerance, measured on the new Chromium raster.
# Needs the local research archive, the probe's dependency (npm --prefix probe ci), Chromium headless
# shell build 1255, and a Python with numpy and Pillow (the research venv). Writes nothing in research/
# and nothing in the repository: every page is a copy in a temporary directory.
# Usage: bash scripts/m2-repair.sh [<directory for the summaries>]
set -euo pipefail
cd "$(dirname "$0")/.."
# This checkout's probe, not one installed on this machine, which `tastir` would find first.
export TASTIR_PROBE="${TASTIR_PROBE:-$PWD/probe/src/cli.ts}"
RESEARCH="${TASTIR_RESEARCH_ROOT:-research}"
PY="${PYTHON:-$RESEARCH/.venv/bin/python}"
OUT="${1:-}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
[ -n "$OUT" ] && mkdir -p "$OUT"

step() { printf '\n== %s\n' "$*"; }

cargo build -q --locked -p tastir-cli
L=./target/debug/tastir

step "1. the research drift page, repaired in HTML, renders as the reference (research: 7,933 -> 0 pixels)"
VG="$RESEARCH/archive/visual-geometry"
cp "$VG/fixtures/clean.html" "$VG/fixtures/drift.html" "$work/"
$L measure "$work/clean.html" --viewport 720x440 --screenshot "$work/clean.png" --out "$work/clean.scene.json"
echo "our reference against the research's reference image:"
node probe/tools/pixel-diff.ts "$work/clean.png" "$VG/fixtures/clean.png" --expect 0
$L repair "$work/drift.html" --request conformance/repair/research-drift.request.json --viewport 720x440 \
  --screenshot-before "$work/drift.png" --screenshot-after "$work/repaired.png" \
  --before-scene "$work/drift.scene.json" --after-scene "$work/repaired.scene.json" \
  --report "$work/research.report.json"
echo "before the repair:"
node probe/tools/pixel-diff.ts "$work/clean.png" "$work/drift.png" --expect 7933
echo "after the repair:"
node probe/tools/pixel-diff.ts "$work/clean.png" "$work/repaired.png" --expect 0
echo "and tastir verify on the two scenes: the three edited elements changed, nothing else"
$L verify "$work/drift.scene.json" "$work/repaired.scene.json" \
  --target '#panel-1' --target '#title' --target '#label-2' --out "$work/research.verify.json"
if $L verify "$work/drift.scene.json" "$work/repaired.scene.json" --out "$work/no-targets.verify.json"; then
  echo "verify accepted three moved elements that were not declared targets" >&2
  exit 1
fi
echo "(without the targets, the same scenes are rejected, as they must be)"
[ -n "$OUT" ] && cp "$work/research.report.json" "$work/research.verify.json" "$OUT/"

step "2. edits that move a sibling, change a wrap or clip are rejected (Arabic and Latin)"
mkdir -p "$work/cases/conformance"
cp -R conformance/repair conformance/fonts "$work/cases/conformance/"
"$PY" -I tools/m2_repair_cases.py "$L" "$work/cases/conformance/repair" ${OUT:+--out "$OUT/cases.json"}

step "3. the D2 buttons, centred by ink on the block axis, measured on the new Chromium raster"
cp "$RESEARCH/decisive/d2-arabic-ink-in-browser/results/page.html" "$work/d2.html"
args=()
for font in plex_ar noto_ar plex_la; do
  for size in 14 16 20; do
    for i in $(seq 0 15); do
      args+=(--center "#$font-$size-$i > span > span:nth-of-type(1)" --in "#$font-$size-$i")
    done
  done
done
$L repair "$work/d2.html" "${args[@]}" --axis block --target ink --tolerance 0.75 \
  --reason "examples/buttons/labels.contract.json, rule label.block.ink" \
  --viewport 2440x900 --dpr 4 \
  --screenshot-before "$work/d2-before.png" --screenshot-after "$work/d2-after.png" \
  --before-scene "$work/d2-before.scene.json" --after-scene "$work/d2-after.scene.json" \
  --report "$work/d2.report.json"
"$PY" -I tools/m2_repair.py --before-scene "$work/d2-before.scene.json" --after-scene "$work/d2-after.scene.json" \
  --before-png "$work/d2-before.png" --after-png "$work/d2-after.png" --research "$RESEARCH" \
  ${OUT:+--out "$OUT/d2.json"}
[ -n "$OUT" ] && cp "$work/d2.report.json" "$OUT/"

printf '\nP2.2 repair: all steps passed\n'
