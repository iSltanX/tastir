#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p build

tastir measure page.html --out build/scene.json

status=0
tastir check build/scene.json contract.json > build/findings.json || status=$?
[ "$status" -le 1 ]
