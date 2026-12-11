#!/usr/bin/env bash
# Run every example of examples/ from the built packages, installed outside the repository the way a
# user installs them, and require each one to print what is saved beside it:
#
#   bash scripts/package.sh            # build the packages first
#   bash scripts/examples.sh           # run, compare
#   bash scripts/examples.sh --update  # run, and rewrite the saved outputs
#
# Needs: Node >= 24.16 with npm, Python >= 3.10 ($PYTHON), and Chromium headless shell build 1255.
# The network is used once: npm fetches playwright-core, the probe's dependency.
#   TASTIR_EXAMPLES_KEEP=1  keep the temporary project, and print where it is
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$(pwd -P)"
DIST="$ROOT/target/package/dist"
PY="${PYTHON:-python3}"

fail() { echo "examples: $*" >&2; exit 1; }
step() { printf '\n== %s\n' "$*"; }

UPDATE=0
case "${1:-}" in
  "") ;;
  --update) UPDATE=1 ;;
  *) echo "usage: bash scripts/examples.sh [--update]" >&2; exit 2 ;;
esac

[ -f "$DIST/SHA256SUMS" ] || fail "nothing built: run bash scripts/package.sh first"

T="$(cd "$(mktemp -d "${TMPDIR:-/tmp}/tastir-examples.XXXXXX")" && pwd -P)"
if [ "${TASTIR_EXAMPLES_KEEP:-0}" = "1" ]; then echo "keeping $T"; else trap 'rm -rf "$T"' EXIT; fi

step "a project outside the repository, with the examples and the fonts their pages load"
mkdir -p "$T/project/conformance" "$T/cli"
cp -R examples "$T/project/examples"
cp -R conformance/fonts "$T/project/conformance/fonts"
find "$T/project/examples" -type d -name build -prune -exec rm -rf {} +

step "install the packages: @tastir/core and @tastir/probe, the wheel, the binary"
(cd "$T/project" && npm init -y > /dev/null && PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1 \
  npm install --ignore-scripts --no-audit --no-fund "$DIST"/tastir-core-*.tgz "$DIST"/tastir-probe-*.tgz > /dev/null)
"$PY" -m venv "$T/venv"
"$T/venv/bin/python" -m pip install --quiet --no-index --no-deps "$DIST"/tastir-*.whl
tar -xzf "$DIST"/tastir-*.tar.gz -C "$T/cli"
CLI_DIR="$(echo "$T"/cli/tastir-*)"
export PATH="$CLI_DIR:$T/venv/bin:$PATH"
# The binary must find the probe the way it does for a user: installed in the project.
unset TASTIR_PROBE
tastir --version

failed=0
run() { # <example> <saved output> <command...>
  local example="$1" saved="examples/$1/$2" got="$T/$1.$2"
  shift 2
  local dir="$T/project/examples/$example"
  # As a user finds it: each example makes what it writes into.
  rm -rf "$dir/build" "$dir"/*.repaired.html
  if ! (cd "$dir" && "$@") > "$got.raw" 2>&1; then
    cat "$got.raw" >&2
    echo "examples: $example: \`$*\` failed" >&2
    failed=1
    return
  fi
  # `tastir measure` names the temporary directory it read the page into: the one thing that
  # differs between two runs.
  sed -E 's#[^ ]*/tastir-measure-[0-9]+-[0-9]+/#<tmp>/#g' "$got.raw" > "$got"
  if [ "$UPDATE" = "1" ]; then
    cp "$got" "$ROOT/$saved"
    echo "written: $saved ($*)"
  elif diff -u "$ROOT/$saved" "$got"; then
    echo "as saved: $saved ($*)"
  else
    echo "examples: $example: \`$*\` no longer prints $saved" >&2
    failed=1
  fi
}

step "check an Arabic page: command line, Node, Python"
run check-arabic-page output.cli.txt bash check.sh
run check-arabic-page output.txt node check.mjs
run check-arabic-page output.txt python check.py

step "plan a contract for a bilingual page, then measure and check the page built from it"
run plan-bilingual-page output.txt bash plan.sh

step "an agent over MCP: measure, check, repair, check again"
run mcp-agent output.txt node agent.mjs

[ "$failed" = "0" ] || fail "an example failed or changed its output"
printf '\nexamples: every example ran from the packages and printed its saved output\n'
