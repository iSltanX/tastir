#!/usr/bin/env bash
# Conformance gate, runnable locally: bash scripts/conformance.sh
# The Python needs `pip install -r oracle/requirements.txt` (locally: PYTHON=research/.venv/bin/python).
# Node.js runs the wasm32 build. The research archive is read from research/ or $LUTEA_RESEARCH_ROOT.
set -euo pipefail
cd "$(dirname "$0")/.."
PY="${PYTHON:-python3}"
RESEARCH="${LUTEA_RESEARCH_ROOT:-research}"
WASM=target/wasm32-unknown-unknown/release/lutea_wasm.wasm
RECORDS="$(mktemp -d)"
trap 'rm -rf "$RECORDS"' EXIT

step() { printf '\n== %s\n' "$*"; }

step "every conformance document is a valid Lutea document"
cargo run -q --locked -p lutea-cli -- validate conformance/documents/*.json

step "build the Rust implementation, native and wasm32"
cargo build -q --release --locked -p lutea-cli
cargo build -q --release --locked -p lutea-wasm --target wasm32-unknown-unknown

if [ -d "$RESEARCH/archive" ] && [ -d "$RESEARCH/decisive" ]; then
  step "generated files are consistent with a fresh generation, and the oracle agrees with Rust (research archive present)"
  LUTEA_RESEARCH_ROOT="$RESEARCH" LUTEA_RUST_IMPL="target/release/lutea conformance-impl" \
    "$PY" -I conformance/generate.py --check
else
  step "generator consistency check: not run (the local research archive is absent)"
fi

step "the oracle passes every case"
"$PY" conformance/run.py --impl "$PY -I oracle"

step "the Rust implementation (native) passes every case it supports"
"$PY" conformance/run.py --impl "target/release/lutea conformance-impl" --record "$RECORDS/native.jsonl"

step "the Rust implementation (wasm32, in Node) passes every case it supports"
"$PY" conformance/run.py --impl "node tools/conformance-wasm.mjs $WASM" --record "$RECORDS/wasm.jsonl"

step "native and wasm32 answers are identical, byte for byte"
cmp "$RECORDS/native.jsonl" "$RECORDS/wasm.jsonl"
echo "identical: $(wc -l < "$RECORDS/native.jsonl" | tr -d ' ') response lines, sha256 $(
  "$PY" -c 'import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],"rb").read()).hexdigest())' "$RECORDS/native.jsonl")"

step "the runner rejects a deliberately wrong implementation"
if "$PY" conformance/run.py --impl "$PY -I conformance/impls/broken.py" > /dev/null; then
  echo "the broken implementation passed: the runner is not checking" >&2
  exit 1
fi
echo "rejected, as it must be"

printf '\nconformance: all steps passed\n'
