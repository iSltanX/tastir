#!/usr/bin/env bash
# Re-run the deterministic research experiments from the project and compare each output with
# the archived original evidence. The archive itself is never written: runs happen in a mirror.
# Run: bash research/reproduce.sh   (needs research/.venv: bash research/env/setup.sh)
set -uo pipefail
P="$(cd "$(dirname "$0")/.." && pwd)"               # project root (this script lives in research/)
SRC_A="$P/research/archive"                         # archived originals (read-only since 2026-12-09)
PY="$P/research/.venv/bin/python"
OUT="${OUT:-$(mktemp -d)}"; mkdir -p "$OUT"
export PYTHONDONTWRITEBYTECODE=1
# The archive is read-only, so the experiments run in a writable mirror under $OUT/work/research,
# laid out exactly like research/ (relative paths keep working). From the base package only the
# reference repos (sources/, 793M) and tool binaries (tools/, 32M) are left out: no experiment here
# reads them. reproduce.py copies experiments/ and fixtures/ with their modes, so they must be writable.
W="$OUT/work/research"; rm -rf "$OUT/work"; mkdir -p "$W"
rsync -a --exclude /visual-geometry/sources --exclude /visual-geometry/tools --exclude __pycache__ "$SRC_A/" "$W/archive/" \
  && rsync -a --exclude target --exclude __pycache__ "$P/research/decisive/" "$W/decisive/" \
  && chmod -R u+w "$W" || { echo "FAIL  mirror setup"; exit 1; }   # rsync -a copies the read-only modes
A="$W/archive"
# Originals to compare against. The four source folders were deleted on 2026-12-09 after the
# comparison against them passed 17/17; the archived copies are now the reference.
OB="$SRC_A/study-b/results"; OFR="$SRC_A/final-review/experiments"; OA="$SRC_A/study-a/evidence/2026-12-09-independent-study"
pass=0; fail=0
same() { if cmp -s "$1" "$2"; then echo "PASS  $3"; pass=$((pass+1)); else echo "FAIL  $3  ($1 vs $2)"; fail=$((fail+1)); fi; }
samejson() { if "$PY" -I -c "import json,sys; sys.exit(0 if json.load(open(sys.argv[1]))==json.load(open(sys.argv[2])) else 1)" "$1" "$2"; then echo "PASS  $3"; pass=$((pass+1)); else echo "FAIL  $3"; fail=$((fail+1)); fi; }

# 1. Study B (outputs written into results/ of the mirror, then compared with the originals)
# Study B scripts import their sibling module lattice.py, so they run without -I (script dir on sys.path).
cd "$A/study-b"
"$PY" exp_lattice.py > /dev/null && samejson results/lattice.json "$OB/lattice.json" "study-b exp_lattice -> lattice.json"
"$PY" exp_glyph.py   > /dev/null && samejson results/glyph.json   "$OB/glyph.json"   "study-b exp_glyph -> glyph.json"
# exp_corpus scans the machine's system fonts: compared, but a mismatch on another machine is expected
"$PY" exp_corpus.py  > /dev/null && samejson results/corpus.json  "$OB/corpus.json"  "study-b exp_corpus -> corpus.json (machine fonts)"

# 2. Study A (stdout only; compared with the archived JSON evidence)
cd "$A/study-a/evidence/2026-12-09-independent-study"
"$PY" -I e1_scale_mdl.py   > "$OUT/e1.json"  && samejson "$OUT/e1.json"  "$OA/e1-scale-mdl.json"        "study-a E1 (MDL)"
(cd . && "$PY" -c "import sys; sys.path.insert(0,'.'); exec(open('e1b_peer_fusion.py').read())" > "$OUT/e1b.json") && samejson "$OUT/e1b.json" "$OA/e1b-peer-fusion.json" "study-a E1b (peer fusion)"
"$PY" -I e2_ink_bounds.py  > "$OUT/e2.json"  && samejson "$OUT/e2.json"  "$OA/e2-font-extents-vs-ink.json" "study-a E2 (extents vs ink)"
"$PY" -I e4_compare.py && samejson e4-compare.json "$OA/e4-compare.json" "study-a E4 compare (from saved browser+core data)"
cargo build -q --release --offline --manifest-path e3-rust-spike/Cargo.toml --target-dir "$OUT/e3target" 2>/dev/null \
  && "$OUT/e3target/release/e3spike" e4-browser.json > "$OUT/e4-core.json" \
  && samejson "$OUT/e4-core.json" "$OA/e4-core.json" "study-a E3 Rust spike re-run on E4 cases -> e4-core.json"

# 3. Final review (repro-A stdout, X1, X3, X2 analysis on the saved raw capture)
cd "$A/final-review/experiments/repro-A"
"$PY" -I e1_scale_mdl.py > "$OUT/fr-e1.out" && same "$OUT/fr-e1.out" "$OFR/repro-A/out/e1.stdout" "final-review repro-A e1.stdout"
"$PY" -c "import sys; sys.path.insert(0,'.'); exec(open('e1b_peer_fusion.py').read())" > "$OUT/fr-e1b.out" && same "$OUT/fr-e1b.out" "$OFR/repro-A/out/e1b.stdout" "final-review repro-A e1b.stdout"
"$PY" -I e2_ink_bounds.py > "$OUT/fr-e2.out" && same "$OUT/fr-e2.out" "$OFR/repro-A/out/e2.stdout" "final-review repro-A e2.stdout"
cd "$A/final-review/experiments/independent"
"$PY" -I x1_scale_realism.py > /dev/null && samejson results/x1_scale_realism.json "$OFR/independent/results/x1_scale_realism.json" "final-review X1"
"$PY" -I x3_ink_practical.py > /dev/null && samejson results/x3_ink_practical.json "$OFR/independent/results/x3_ink_practical.json" "final-review X3"
"$PY" -I x2_analyze.py > /dev/null && samejson results/x2_analysis.json "$OFR/independent/results/x2_analysis.json" "final-review X2 analysis (saved raw capture)"

# 4. Base package quick path (its own comparator; exit 0 = six result files identical)
"$PY" -I "$A/visual-geometry/reproduce.py" "$OUT/base-quick" > "$OUT/base-quick.log" 2>&1 \
  && { echo "PASS  base package reproduce.py (quick path, 6 files)"; pass=$((pass+1)); } \
  || { echo "FAIL  base package reproduce.py (see $OUT/base-quick.log)"; fail=$((fail+1)); }

# 5. Decisive experiments (D1 needs only Rust+Python; D2 analysis runs on the saved capture)
cd "$W/decisive/d1-kernel-parity"
cp "$P/research/decisive/d1-kernel-parity/results/native.json" "$OUT/d1-native-before.json"
cargo build -q --release --offline --manifest-path rust/Cargo.toml --target-dir "$OUT/d1target" \
  && "$OUT/d1target/release/d1native" corpus.json ../../archive/visual-geometry/type/fonts "$OUT/d1-native.json" 2>/dev/null \
  && same "$OUT/d1-native.json" "$OUT/d1-native-before.json" "D1 Rust kernel output reproducible (byte-identical)"
cd "$W/decisive/d2-arabic-ink-in-browser"
cp "$P/research/decisive/d2-arabic-ink-in-browser/results/d2-summary.json" "$OUT/d2-before.json"
"$PY" -I analyze.py > /dev/null && samejson results/d2-summary.json "$OUT/d2-before.json" "D2 analysis reproducible (saved capture)"

echo "passed=$pass failed=$fail  scratch=$OUT"
