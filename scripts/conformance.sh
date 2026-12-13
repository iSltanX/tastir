#!/usr/bin/env bash
# Conformance gate, runnable locally: bash scripts/conformance.sh
# The Python needs `pip install -r oracle/requirements.txt` (locally: PYTHON=research/.venv/bin/python).
# Node.js runs the wasm32 build. The research archive is read from research/ or $TASTIR_RESEARCH_ROOT.
# The Python binding (PyO3) is built by maturin into a virtual environment, .venv-py by default
# ($TASTIR_PY_ENV): python3.12 -m venv .venv-py && .venv-py/bin/pip install maturin==1.16.0.
# Without that environment the binding's step is skipped, loudly; TASTIR_PY_REQUIRED=1 (CI) makes
# the skip a failure.
set -euo pipefail
cd "$(dirname "$0")/.."
PY="${PYTHON:-python3}"
RESEARCH="${TASTIR_RESEARCH_ROOT:-research}"
WASM=target/wasm32-unknown-unknown/release/tastir_wasm.wasm
PYENV="${TASTIR_PY_ENV:-.venv-py}"
RECORDS="$(mktemp -d)"
trap 'rm -rf "$RECORDS"' EXIT

step() { printf '\n== %s\n' "$*"; }

step "every conformance document is a valid Tastir document"
cargo run -q --locked -p tastir-cli -- validate conformance/documents/*.json

step "build the Rust implementation, native and wasm32"
cargo build -q --release --locked -p tastir-cli
cargo build -q --release --locked -p tastir-wasm --target wasm32-unknown-unknown

if [ -d "$RESEARCH/archive" ] && [ -d "$RESEARCH/decisive" ]; then
  step "generated files are consistent with a fresh generation, and the oracle agrees with Rust (research archive present)"
  TASTIR_RESEARCH_ROOT="$RESEARCH" TASTIR_RUST_IMPL="target/release/tastir conformance-impl" \
    "$PY" -I conformance/generate.py --check
else
  step "generator consistency check: not run (the local research archive is absent)"
fi

step "the oracle passes every case"
"$PY" conformance/run.py --require-all --impl "$PY -I oracle"

step "the Rust implementation (native) passes every case"
"$PY" conformance/run.py --require-all --impl "target/release/tastir conformance-impl" --record "$RECORDS/native.jsonl"

step "the Rust implementation (wasm32, in Node) passes every case"
"$PY" conformance/run.py --require-all --impl "node tools/conformance-wasm.mjs $WASM" --record "$RECORDS/wasm.jsonl"

step "native and wasm32 answers are identical, byte for byte"
cmp "$RECORDS/native.jsonl" "$RECORDS/wasm.jsonl"
echo "identical: $(wc -l < "$RECORDS/native.jsonl" | tr -d ' ') response lines, sha256 $(
  "$PY" -c 'import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],"rb").read()).hexdigest())' "$RECORDS/native.jsonl")"

step "the Rust implementation through the MCP server (tastir mcp --conformance, JSON-RPC) passes every case"
"$PY" conformance/run.py --require-all --impl "$PY -I tools/conformance-mcp.py target/release/tastir" --record "$RECORDS/mcp.jsonl"

step "native and MCP answers are identical, byte for byte"
cmp "$RECORDS/native.jsonl" "$RECORDS/mcp.jsonl"
echo "identical: $(wc -l < "$RECORDS/mcp.jsonl" | tr -d ' ') response lines, sha256 $(
  "$PY" -c 'import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],"rb").read()).hexdigest())' "$RECORDS/mcp.jsonl")"

if [ -x "$PYENV/bin/maturin" ]; then
  step "build the Python binding (crates/tastir-py, PyO3 0.30, abi3) into $PYENV"
  PYENV_ABS="$(cd "$PYENV" && pwd)"
  VIRTUAL_ENV="$PYENV_ABS" PATH="$PYENV_ABS/bin:$PATH" maturin develop --release --locked -m crates/tastir-py/Cargo.toml

  step "the Python binding passes every case"
  "$PY" conformance/run.py --require-all --impl "$PYENV_ABS/bin/python -I tools/conformance-py.py" --record "$RECORDS/python.jsonl"

  step "native and Python answers are identical, byte for byte"
  cmp "$RECORDS/native.jsonl" "$RECORDS/python.jsonl"
  echo "identical: $(wc -l < "$RECORDS/python.jsonl" | tr -d ' ') response lines, sha256 $(
    "$PY" -c 'import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],"rb").read()).hexdigest())' "$RECORDS/python.jsonl")"
elif [ "${TASTIR_PY_REQUIRED:-0}" = "1" ]; then
  echo "the Python binding's environment ($PYENV, with maturin) is missing and TASTIR_PY_REQUIRED=1" >&2
  exit 1
else
  step "the Python binding: SKIPPED, not passed (no environment with maturin at $PYENV; see the header of this script)"
fi

step "the JavaScript face of the core refuses what it must (packages/core/test)"
node --test packages/core/test/*.test.mjs

step "the runner's own tests: what it must catch, and --require-all"
"$PY" -I conformance/run_test.py

step "the runner rejects a deliberately wrong implementation"
if "$PY" conformance/run.py --impl "$PY -I conformance/impls/broken.py" > /dev/null; then
  echo "the broken implementation passed: the runner is not checking" >&2
  exit 1
fi
echo "rejected, as it must be"

printf '\nconformance: all steps passed\n'
