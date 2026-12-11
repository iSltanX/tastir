#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p build

# Plan a contract from the intent. page.html was built with the values it prints.
tastir plan intent.json --profile ../profiles/ui.profile.json --out build/plan.json --contract build/contract.json

node -e '
const { tokens } = require("./build/contract.json");
for (const [name, { $value }] of Object.entries(tokens)) {
  const text = Array.isArray($value) ? $value.join(", ") : `${+$value.value.toFixed(3)}${$value.unit}`;
  console.log(name.padEnd(30), text);
}'

tastir measure page.html --viewport 390x800 --out build/scene.json
tastir check build/scene.json build/contract.json > build/findings.json
