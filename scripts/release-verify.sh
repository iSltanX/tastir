#!/usr/bin/env bash
# Install a release's files as a user would, outside the repository, and run a small example with
# each: bash scripts/release-verify.sh <source>
#
#   <dir>            a directory with the release files and their SHA256SUMS
#   --tag v0.1.0     download the release of that tag (a draft too, for who can write to the
#                    repository) with `gh release download`
#   --run <run-id>   download the files a run of the release workflow collected (`gh run download`)
#
# What it does, on the platform it runs on:
#   the checksums    every file named by SHA256SUMS
#   the binary       unpacks this platform's archive; `tastir --version`, `tastir check`
#   the wheel        `pip install` into a new environment, from the directory alone; check
#   @tastir/core      `npm install` of the tarball; check
#   and the three give the same findings
#   @tastir/probe     `npm install` of the tarball, Chromium through playwright-core, and the
#                    binary measures a page through it, then validates the scene
#
# This is a short check of the downloaded files, not the acceptance of the packages: that is
# scripts/package-verify.sh (the whole conformance suite), which the release workflow already ran.
#
# Needs: Python >= 3.10 ($PYTHON), Node >= 24.16 with npm, and for the probe the network (the npm
# registry for playwright-core, and Playwright's download of Chromium; on a new Linux machine also
# `npx playwright-core install-deps chromium-headless-shell`).
#   TASTIR_RELEASE_NO_BROWSER=1  skip the probe (and say so)
#   TASTIR_RELEASE_KEEP=1        keep the temporary directory, and print where it is
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$(pwd -P)"
PY="${PYTHON:-python3}"
portable() { if command -v cygpath > /dev/null; then cygpath -m "$1"; else printf '%s' "$1"; fi; }
ROOT="$(portable "$ROOT")"

usage() { echo 'usage: bash scripts/release-verify.sh <dir> | --tag <vX.Y.Z> | --run <run-id>' >&2; exit 2; }
step() { printf '\n== %s\n' "$*"; }
fail() { echo "release-verify: $*" >&2; exit 1; }

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) TARGET=aarch64-apple-darwin ;;
  Linux-x86_64) TARGET=x86_64-unknown-linux-gnu ;;
  Linux-aarch64 | Linux-arm64) TARGET=aarch64-unknown-linux-gnu ;;
  MINGW*-x86_64 | MSYS*-x86_64) TARGET=x86_64-pc-windows-msvc ;;
  *) fail "no package is built for $(uname -s) $(uname -m)" ;;
esac
VENV_BIN=bin
EXE=""
case "$TARGET" in *windows*) VENV_BIN=Scripts; EXE=".exe" ;; esac
"$PY" -c 'import sys; sys.exit(sys.version_info < (3, 10))' || fail "PYTHON must be 3.10 or later"

[ $# -ge 1 ] || usage
SOURCE="$1"
case "$SOURCE" in
  --tag | --run) [ $# -eq 2 ] || usage ;;
  -*) usage ;;
  *) [ $# -eq 1 ] || usage; [ -d "$SOURCE" ] || fail "no directory $SOURCE" ;;
esac
# A relative directory is the caller's, not the repository's.
case "$SOURCE" in --* | /* | ?:*) ;; *) SOURCE="$OLDPWD/$SOURCE" ;; esac

T="$(portable "$(cd "$(mktemp -d "${TMPDIR:-/tmp}/tastir-release.XXXXXX")" && pwd -P)")"
case "$T/" in "$ROOT"/*) fail "the temporary directory is inside the repository" ;; esac
if [ "${TASTIR_RELEASE_KEEP:-0}" = "1" ]; then echo "keeping $T"; else trap 'rm -rf "$T"' EXIT; fi

mkdir "$T/release"
case "$SOURCE" in
  --tag) step "download the release of $2"; gh release download "$2" --dir "$T/release" ;;
  --run) step "download the release files of run $2"; gh run download "$2" --name release-assets --dir "$T/release" ;;
  *) cp "$SOURCE"/* "$T/release/" ;;
esac
R="$T/release"

step "the checksums"
VERSION="$("$PY" -I - "$R" <<'PY' | tr -d '\r'
import hashlib, pathlib, re, sys
release = pathlib.Path(sys.argv[1])
lines = (release / "SHA256SUMS").read_text(encoding="utf-8").splitlines()
sums = dict(reversed(line.split("  ", 1)) for line in lines)
present = {f.name for f in release.iterdir() if f.name != "SHA256SUMS"}
if present != set(sums):
    sys.exit(f"SHA256SUMS names {sorted(sums)}, the release holds {sorted(present)}")
for name, digest in sums.items():
    if hashlib.sha256((release / name).read_bytes()).hexdigest() != digest:
        sys.exit(f"{name}: SHA-256 differs from SHA256SUMS")
    print(f"ok  {name}", file=sys.stderr)
versions = {m.group(1) for n in sums if (m := re.fullmatch(r"tastir-core-(.+)\.tgz", n))}
if len(versions) != 1:
    sys.exit("expected one tastir-core-<version>.tgz")
print(versions.pop())
PY
)"
echo "release $VERSION, checked on $TARGET"

# One scene with faults and its contract, from the repository's examples: the user brings their own.
cp "$ROOT/examples/research/drift.scene.json" "$T/scene.json"
cp "$ROOT/examples/research/template.contract.json" "$T/contract.json"

step "the binary: unpack, --version, check"
ARCHIVE="$R/tastir-$VERSION-$TARGET.tar.gz"
[ -f "$ARCHIVE" ] || fail "the release has no archive for $TARGET"
mkdir "$T/cli"
tar -xzf "$ARCHIVE" -C "$T/cli"
CLI="$T/cli/tastir-$VERSION-$TARGET/tastir$EXE"
[ "$("$CLI" --version)" = "tastir $VERSION" ] || fail "the binary says $("$CLI" --version), not tastir $VERSION"
"$CLI" --version
set +e
(cd "$T" && "$CLI" check scene.json contract.json > findings-cli.json)
status=$?
set -e
[ "$status" -eq 1 ] || fail "tastir check exited $status on a scene with violations (1 expected)"

step "the wheel: pip install tastir==$VERSION into a new environment, then check"
"$PY" -m venv "$T/venv"
VPY="$T/venv/$VENV_BIN/python"
"$VPY" -m pip install --quiet --no-index --find-links "$R" "tastir==$VERSION"
(cd "$T" && "$VPY" -I -X utf8 -c 'import sys, tastir
assert tastir.__version__ == sys.argv[1], tastir.__version__
read = lambda p: open(p, encoding="utf-8").read()
open("findings-py.json", "w", encoding="utf-8").write(tastir.check(read("scene.json"), read("contract.json")))
print("tastir", tastir.__version__)' "$VERSION")

step "@tastir/core: npm install, then check"
mkdir "$T/js"
(cd "$T/js" && npm init -y > /dev/null && npm install --ignore-scripts --no-audit --no-fund "$R/tastir-core-$VERSION.tgz")
cat > "$T/js/example.mjs" <<'JS'
import { readFileSync, writeFileSync } from 'node:fs';
import { createTastir } from '@tastir/core';

const tastir = await createTastir();
const read = (name) => readFileSync(`../${name}`, 'utf8');
writeFileSync('../findings-js.json', tastir.check(read('scene.json'), read('contract.json')));
console.log('@tastir/core', tastir.version);
JS
(cd "$T/js" && node example.mjs)

step "the binary, Python and JavaScript find the same things"
"$PY" -I - "$T" <<'PY'
import collections, json, pathlib, sys
t = pathlib.Path(sys.argv[1])
found = {n: json.loads((t / f"findings-{n}.json").read_text(encoding="utf-8"))["findings"] for n in ("cli", "py", "js")}
if not found["cli"]:
    sys.exit("no finding at all")
for name in ("py", "js"):
    if found[name] != found["cli"]:
        sys.exit(f"{name} differs from the binary")
counts = collections.Counter(f["outcome"]["status"] for f in found["cli"])
print(f"identical: {len(found['cli'])} findings", dict(counts))
PY

if [ "${TASTIR_RELEASE_NO_BROWSER:-0}" = "1" ]; then
  step "@tastir/probe: NOT checked (TASTIR_RELEASE_NO_BROWSER=1)"
else
  step "@tastir/probe: npm install, Chromium, and the binary measures a page through it"
  mkdir "$T/probe"
  (cd "$T/probe" && npm init -y > /dev/null \
    && PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1 npm install --ignore-scripts --no-audit --no-fund "$R/tastir-probe-$VERSION.tgz" \
    && npx --no-install playwright-core install chromium-headless-shell)
  cat > "$T/page.html" <<'HTML'
<!doctype html>
<html lang="ar" dir="rtl">
<meta charset="utf-8">
<title>تسطير</title>
<style>body{margin:0;font:20px/30px sans-serif}button{margin:24px;height:44px;padding:0 20px}</style>
<button id="save">حفظ</button>
</html>
HTML
  TASTIR_PROBE="$T/probe/node_modules/@tastir/probe/dist/cli.js" "$CLI" measure "$T/page.html" --out "$T/measured.json"
  "$CLI" validate "$T/measured.json"
fi

printf '\nrelease-verify: all steps passed (version %s on %s)\n' "$VERSION" "$TARGET"
