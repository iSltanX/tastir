#!/usr/bin/env bash
# The CI gate, runnable locally: the same steps as .github/workflows/ci.yml.
# Run from anywhere: bash scripts/ci.sh
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n== %s\n' "$*"; }

step "the repository's git configuration is sane (scripts/repo-health.sh)"
bash scripts/repo-health.sh

step "format"
cargo fmt --all -- --check

step "lint (clippy, warnings are errors)"
cargo clippy --workspace --all-targets --locked -- -D warnings

step "tests"
cargo test --workspace --locked

step "core builds for wasm32 (proves it does no I/O)"
cargo build -p tastir-core --target wasm32-unknown-unknown --release --locked

step "the wasm32 module builds, and its ABI (compiled only for wasm32) passes clippy"
cargo build -p tastir-wasm --target wasm32-unknown-unknown --release --locked
cargo clippy -p tastir-wasm --target wasm32-unknown-unknown --locked -- -D warnings

step "schemas are generated from the types"
cargo run -q -p tastir-cli --locked -- schema --check schemas

step "every package carries the workspace's version (tools/check_versions.py)"
"${PYTHON:-$(command -v python3 || command -v python)}" -I tools/check_versions.py

step "dependency licences are on the allow-list, with their notices (ADR-0009)"
"${PYTHON:-$(command -v python3 || command -v python)}" tools/check_licenses.py

step "every example is a valid document"
cargo run -q -p tastir-cli --locked -- validate examples/*/*.json

step "research tools kept for after 0.1 still pass their unit tests: V0 (standard library only; ADR-0019)"
"${PYTHON:-$(command -v python3 || command -v python)}" -I -m unittest discover -s research/v0/tests -p 'test_*.py'

printf '\nCI: all steps passed\n'
