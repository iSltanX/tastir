#!/usr/bin/env bash
# Rebuild every research environment of Tastir from public registries.
# Run from anywhere:  bash research/env/setup.sh [--with-node] [--with-tools]
#   (default)     Python 3.12 venv at research/.venv with the exact versions in requirements-research.txt
#   --with-node   npm install of playwright-core 1.65.2 + pngjs 7.0.0 into research/env/node_modules,
#                 and Chromium headless shell build 1255 (Playwright cache)
#   --with-tools  re-fetch the archived third-party tools listed in artifacts.lock.json into
#                 research/archive/visual-geometry/tools/ and verify each sha256 (network download)
set -euo pipefail
ENV_DIR="$(cd "$(dirname "$0")" && pwd)"
RESEARCH="$(dirname "$ENV_DIR")"
PY="${PYTHON:-python3.12}"

"$PY" -m venv "$RESEARCH/.venv"
"$RESEARCH/.venv/bin/pip" install -q -r "$ENV_DIR/requirements-research.txt"
"$RESEARCH/.venv/bin/python" -c "import fontTools, uharfbuzz, numpy, scipy, PIL; print('python env ok:', fontTools.version, uharfbuzz.__version__, numpy.__version__, scipy.__version__, PIL.__version__)"

for arg in "$@"; do
  case "$arg" in
    --with-node)
      (cd "$ENV_DIR" && npm install --no-audit --no-fund --ignore-scripts)
      npx --yes --package=playwright@1.65.2 playwright install chromium --only-shell
      echo "node env ok: export TASTIR_PLAYWRIGHT_CORE=$ENV_DIR/node_modules/playwright-core NODE_PATH=$ENV_DIR/node_modules"
      ;;
    --with-tools)
      TOOLS="$RESEARCH/archive/visual-geometry/tools"
      mkdir -p "$TOOLS/python-wheels"
      "$RESEARCH/.venv/bin/python" - "$ENV_DIR/artifacts.lock.json" "$TOOLS" <<'PYEOF'
import hashlib, json, subprocess, sys, urllib.request
from pathlib import Path
lock, tools = json.load(open(sys.argv[1])), Path(sys.argv[2])
def check(p, sha):
    got = hashlib.sha256(p.read_bytes()).hexdigest()
    if got != sha: raise SystemExit(f"sha256 mismatch for {p.name}: {got}")
    print("verified", p.name)
for w in lock["pypi_wheels"]:
    name, ver = w["file"].split("-")[:2]
    meta = json.load(urllib.request.urlopen(f"https://pypi.org/pypi/{name}/{ver}/json"))
    url = next(u["url"] for u in meta["urls"] if u["filename"] == w["file"])
    dst = tools / "python-wheels" / w["file"]; urllib.request.urlretrieve(url, dst); check(dst, w["sha256"])
for n in lock["npm"]:
    out = subprocess.check_output(["npm", "pack", f'{n["package"]}@{n["version"]}', "--pack-destination", str(tools)], text=True).split()[-1]
    dst = tools / n["original_file"]; (tools / out).rename(dst); check(dst, n["sha256"])
for g in lock["github_releases"]:
    dst = tools / g["original_file"]; urllib.request.urlretrieve(g["url"], dst); check(dst, g["sha256"])
PYEOF
      ;;
  esac
done
