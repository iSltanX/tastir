#!/usr/bin/env bash
# Checks Tastir's public surfaces against official third-party tools, runnable locally: bash scripts/surface-verify.sh
#   1. `tastir mcp` driven by the official MCP SDK clients (tools/surface-verify/mcp-client.mjs): the handshake and
#      the negotiated protocol version, tools/list, and a tools/call of every tool on documents of this repository
#   2. the SARIF 2.1.0 of `tastir check --format sarif`, whole and cut by --max-bytes (and the one `tastir mcp` returns),
#      validated by the OASIS JSON Schema and by Microsoft's SARIF Multitool (tools/surface-verify/sarif-validate.mjs)
# Development tooling only: nothing here is a dependency of the product (see tools/surface-verify/README.md).
# Needs Node >= 24.16, npm and network access the first time (npm ci from the lockfile; the OASIS schema, checked
# against its pinned SHA-256), and for `measure` and `repair` the probe's dependency (npm --prefix probe ci) and
# Chromium headless shell build 1255.
#   TASTIR_SURFACE_VERIFY_SKIP_BROWSER=1  leaves out `measure` and `repair` (no browser): they are reported SKIPPED, not passed
# Writes nothing tracked in the repository: temporary files go to a mktemp directory, removed on exit, and the
# OASIS schema is cached under tools/surface-verify/node_modules/.cache/, which git ignores.
set -euo pipefail
cd "$(dirname "$0")/.."
# This checkout's probe, not one installed on this machine, which `tastir` would find first.
export TASTIR_PROBE="${TASTIR_PROBE:-$PWD/probe/src/cli.ts}"

step() { printf '\n== %s\n' "$*"; }

command -v node >/dev/null || { echo "surface-verify: node not found" >&2; exit 1; }
node -e 'const [a,b]=process.versions.node.split(".").map(Number); process.exit(a>24||(a===24&&b>=16)?0:1)' \
  || { echo "surface-verify: Node >= 24.16 needed, found $(node -v)" >&2; exit 1; }

SKIP_BROWSER="${TASTIR_SURFACE_VERIFY_SKIP_BROWSER:-0}"
T=tools/surface-verify

step "installing the development tools (npm ci from $T/package-lock.json)"
if [ ! -d "$T/node_modules/@modelcontextprotocol/sdk" ] || [ ! -d "$T/node_modules/@microsoft/sarif-multitool" ]; then
  npm --prefix "$T" ci --ignore-scripts --no-audit --no-fund
else
  echo "already installed"
fi
# The platform packages of the SARIF Multitool ship their native binary without the execute bit, and set it in
# a postinstall script (`chmod u+x Sarif.Multitool`, in @microsoft/sarif-multitool-darwin 5.10.0 and its Linux
# twin). `npm ci --ignore-scripts` runs no install script, by design (no package code runs at install), so the
# same chmod is done here, explicitly, on the platform package npm installed (the Windows one is an .exe).
for bin in "$T"/node_modules/@microsoft/sarif-multitool-{darwin,linux}/Sarif.Multitool; do
  if [ -f "$bin" ]; then chmod u+x "$bin"; fi
done

if [ "$SKIP_BROWSER" != "1" ] && [ ! -d probe/node_modules/playwright-core ]; then
  step "installing the probe's dependency (npm ci in probe/)"
  npm --prefix probe ci
fi

step "building tastir (cargo build --release -p tastir-cli)"
cargo build --release --locked -p tastir-cli

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

mcp_status=0
sarif_status=0

step "tastir mcp with the official MCP clients"
SKIP_BROWSER="$SKIP_BROWSER" node "$T/mcp-client.mjs" "$work" || mcp_status=$?

step "SARIF 2.1.0: OASIS schema and SARIF Multitool"
node "$T/sarif-validate.mjs" "$work" || sarif_status=$?

printf '\n'
if [ "$mcp_status" -eq 0 ] && [ "$sarif_status" -eq 0 ]; then
  if [ "$SKIP_BROWSER" = "1" ]; then
    echo "surface-verify: PASSED, with measure and repair SKIPPED (TASTIR_SURFACE_VERIFY_SKIP_BROWSER=1: they were not run)"
  else
    echo "surface-verify: PASSED (tastir mcp with the official clients, SARIF 2.1.0 with the OASIS schema and the SARIF Multitool)"
  fi
else
  echo "surface-verify: FAILED (mcp clients: exit $mcp_status, SARIF validators: exit $sarif_status)" >&2
  exit 1
fi
