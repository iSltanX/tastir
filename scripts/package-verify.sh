#!/usr/bin/env bash
# Install every package that scripts/package.sh built, cleanly and outside the repository, and
# hold it to the repository's own answers: bash scripts/package-verify.sh
#
#   the contents      checksums, licenses and notices, `private`, no path of this machine
#   @lutea/core       npm install <tgz>; the conformance suite in Node; the same answers in
#                     Chromium; the types under tsc; the README's example
#   the wheel         pip install <whl> in a new environment; the conformance suite; the tools
#                     answer as @lutea/core does; the README's example
#   the binary        unpacked from its archive; the conformance suite
#   @lutea/probe      npm install <tgz>; its fragment of every page of conformance/probe-pages
#                     equals the repository probe's (but for the time it took), and `lutea
#                     measure` and `lutea repair` through it too
# Every conformance run is compared byte for byte (`cmp`) with the record of the CLI built from
# the repository, as scripts/conformance.sh compares its surfaces.
#
# Needs: Node >= 24.16, Chromium headless shell build 1255 (as scripts/probe.sh), probe/node_modules
# (`npm --prefix probe ci`), and a Python >= 3.10 with oracle/requirements.txt for the runner
# ($PYTHON). The network is used for two downloads from the npm registry: playwright-core 1.65.2
# (the probe's dependency) and typescript 5.9.3 (to check the types).
# Runs on macOS, on Linux, and on Windows under Git Bash; only macOS arm64 has been run so far.
#   LUTEA_VERIFY_KEEP=1   keep the temporary directory, and print where it is
#   LUTEA_VERIFY_REPRO=1  also build everything again from a copy of the sources in the temporary
#                         directory and require the same SHA-256 of every artifact (a full build:
#                         about two minutes more; needs what scripts/package.sh needs)
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$(pwd -P)"
PY="${PYTHON:-python3}"
# Where a virtual environment keeps its programs, and what the binary is called.
VENV_BIN=bin
EXE=""
case "${OSTYPE:-}" in msys* | cygwin*) VENV_BIN=Scripts; EXE=".exe" ;; esac
# Under Git Bash, paths are written C:/... so that native programs (node, python, lutea) read
# them too, also inside a quoted command line. Elsewhere a path stays as it is.
portable() { if command -v cygpath > /dev/null; then cygpath -m "$1"; else printf '%s' "$1"; fi; }
ROOT="$(portable "$ROOT")"
# The reference binary is the one this run builds, wherever the caller's cargo usually writes.
export CARGO_TARGET_DIR="$ROOT/target"
DIST="$ROOT/target/package/dist"
TYPESCRIPT=5.9.3

step() { printf '\n== %s\n' "$*"; }
fail() { echo "package-verify: $*" >&2; exit 1; }

[ -f "$DIST/SHA256SUMS" ] || fail "nothing built: run bash scripts/package.sh first"
[ -d probe/node_modules/playwright-core ] || fail "probe/node_modules is missing: npm --prefix probe ci"
"$PY" -c 'import sys; sys.exit(sys.version_info < (3, 10))' || fail "PYTHON must be 3.10 or later"
VERSION="$("$PY" -I tools/check_versions.py --print | tr -d '\r')"

T="$(portable "$(cd "$(mktemp -d "${TMPDIR:-/tmp}/lutea-verify.XXXXXX")" && pwd -P)")"
case "$T/" in "$ROOT"/*) fail "the temporary directory is inside the repository" ;; esac
if [ "${LUTEA_VERIFY_KEEP:-0}" = "1" ]; then echo "keeping $T"; else trap 'rm -rf "$T"' EXIT; fi

sha() { "$PY" -c 'import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],"rb").read()).hexdigest())' "$1"; }
same_as_native() { # <record> <what>
  cmp "$T/native.jsonl" "$1"
  echo "identical to the repository CLI: $2, $(wc -l < "$1" | tr -d ' ') response lines, sha256 $(sha "$1")"
}
readme_block() { # <README> <language>: the first fenced block of that language
  "$PY" -I -c 'import re,sys; m=re.search(r"^```"+sys.argv[2]+r"\n(.*?)^```", open(sys.argv[1],encoding="utf-8").read(), re.M|re.S); sys.stdout.buffer.write(m.group(1).encode("utf-8")) if m else sys.exit("no "+sys.argv[2]+" block in "+sys.argv[1])' "$1" "$2"
}

step "the artifacts: checksums, licenses and notices, private, no local path"
LOCAL_PATHS=("$HOME" "$ROOT")
# On Windows an artifact could name them with either slash.
if command -v cygpath > /dev/null; then
  LOCAL_PATHS=("$(cygpath -m "$HOME")" "$(cygpath -w "$HOME")" "$ROOT" "$(cygpath -w "$ROOT")")
fi
"$PY" -I tools/package/inspect.py "$DIST" "$T/inside" "${LOCAL_PATHS[@]}"

step "the reference record: the CLI built from the repository"
cargo build -q --release --locked -p lutea-cli
"$PY" conformance/run.py --impl "target/release/lutea conformance-impl" --record "$T/native.jsonl"

# ------------------------------------------------------------------------------------ the binary
step "the binary, unpacked from its archive"
CLI="$(echo "$T"/inside/cli/lutea-*/lutea"$EXE")"
[ "$("$CLI" --version)" = "lutea $VERSION" ] || fail "the binary says $("$CLI" --version), not lutea $VERSION"
"$PY" conformance/run.py --impl "'$CLI' conformance-impl" --record "$T/cli.jsonl"
same_as_native "$T/cli.jsonl" "the unpacked binary"
mkdir "$T/cli-example"
cp examples/research/clean.scene.json "$T/cli-example/scene.json"
cp examples/research/template.contract.json "$T/cli-example/contract.json"
set +e
(cd "$T/cli-example" && "$CLI" check scene.json contract.json > findings.json)
status=$?
set -e
[ "$status" -le 1 ] && grep -q '"lutea.findings/' "$T/cli-example/findings.json" || fail "the README's example failed (exit $status)"
echo "the README's example: exit $status, a findings document"

# ------------------------------------------------------------------------------------ @lutea/core
step "@lutea/core: npm install of the tarball"
mkdir "$T/core"
(cd "$T/core" && npm init -y > /dev/null && npm install --ignore-scripts --no-audit --no-fund "$DIST"/lutea-core-*.tgz)
cp tools/package/conformance_core.mjs tools/package/parity.mjs "$T/core/"

step "@lutea/core: the conformance suite in Node"
LUTEA_REQUESTS="$T/requests.jsonl" LUTEA_ANSWERS="$T/node-answers.jsonl" \
  "$PY" conformance/run.py --impl "node '$T/core/conformance_core.mjs'" --record "$T/core.jsonl"
same_as_native "$T/core.jsonl" "@lutea/core in Node $(node --version)"

step "@lutea/core: the types, under tsc $TYPESCRIPT"
cat > "$T/core/usage.ts" <<'TS'
import { createLutea, LuteaError, type Lutea } from '@lutea/core';

const lutea: Lutea = await createLutea();
lutea.addFont('f.ttf', new Uint8Array());
const text: string = lutea.check('{}', {}, { format: 'sarif', maxBytes: 100 });
const report: { valid: boolean; issues: string[] } = lutea.validate({}, { asObject: true });
const planned: Record<string, unknown> = lutea.plan('{}', '{}', { asObject: true });
lutea.verify('{}', '{}', { targets: ['#a'], tolerance: 0.5 });
lutea.measureText('f.ttf', 'ا', { variations: { wght: 700 } });
// @ts-expect-error a format that does not exist
lutea.check('{}', '{}', { format: 'xml' });
export { text, report, planned, LuteaError };
TS
(cd "$T/core" && npm pkg set type=module && npm install --ignore-scripts --no-audit --no-fund --no-save "$DIST"/lutea-core-*.tgz "typescript@$TYPESCRIPT" > /dev/null \
  && npx tsc --noEmit --strict --target es2022 --module nodenext --lib es2022,dom usage.ts)
echo "the types check"

step "@lutea/core: the README's example"
readme_block "$T/core/node_modules/@lutea/core/README.md" js > "$T/core/example.mjs"
cp conformance/fonts/Amiri-Regular.ttf "$T/core/font.ttf"
(cd "$T/core" && node example.mjs)

# ------------------------------------------------------------------------------------ the wheel
step "the wheel: pip install into a new virtual environment"
"$PY" -m venv "$T/venv"
VPY="$T/venv/$VENV_BIN/python"
"$VPY" -m pip install --quiet --no-index --no-deps "$DIST"/lutea-*.whl
"$VPY" -I -c 'import os, sys, lutea
norm = lambda p: os.path.normcase(os.path.realpath(p))
assert norm(lutea.__file__).startswith(norm(sys.argv[1]) + os.sep), lutea.__file__
assert lutea.__version__ == sys.argv[2], lutea.__version__
print("lutea", lutea.__version__, "from", lutea.__file__)' "$T/venv" "$VERSION"

step "the wheel: the conformance suite"
"$PY" conformance/run.py --impl "'$VPY' -I tools/conformance-py.py" --record "$T/python.jsonl"
same_as_native "$T/python.jsonl" "the installed wheel"

step "the wheel: the README's example"
mkdir "$T/py-example"
readme_block crates/lutea-py/README.md python > "$T/py-example/example.py"
cp conformance/fonts/Amiri-Regular.ttf "$T/py-example/font.ttf"
(cd "$T/py-example" && "$VPY" -I -X utf8 example.py)

step "@lutea/core and the wheel answer every tool alike, byte for byte (the full documents, not only the protocol)"
(cd "$T/core" && node parity.mjs "$ROOT" "$T/parity-js")
"$VPY" -I tools/package/parity.py "$ROOT" "$T/parity-py"
diff -r "$T/parity-js" "$T/parity-py"
echo "identical: $(ls "$T/parity-js" | wc -l | tr -d ' ') answers"

# ------------------------------------------------------------------------------------ @lutea/probe
step "@lutea/probe: npm install of the tarball (playwright-core comes from the registry)"
mkdir "$T/probe"
(cd "$T/probe" && npm init -y > /dev/null && PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1 npm install --ignore-scripts --no-audit --no-fund "$DIST"/lutea-probe-*.tgz)
PROBE_BIN="$T/probe/node_modules/.bin/lutea-probe"
[ -x "$PROBE_BIN" ] || fail "no executable lutea-probe"

step "@lutea/probe: its fragment of every probe page equals the repository probe's, byte for byte"
mkdir "$T/frag-installed" "$T/frag-repo"
pages=0
for page in conformance/probe-pages/pages/*.html; do
  name="$(basename "$page" .html)"
  "$PROBE_BIN" "$ROOT/$page" --out "$T/frag-installed/$name.json" --no-system-fonts 2> /dev/null
  node probe/src/cli.ts "$ROOT/$page" --out "$T/frag-repo/$name.json" --no-system-fonts 2> /dev/null
  pages=$((pages + 1))
done
# `diagnostics.elapsed_ms` is how long the run took: the one value that may differ.
"$PY" -I - "$T"/frag-installed/*.json "$T"/frag-repo/*.json <<'PY'
import re, sys
for path in sys.argv[1:]:
    data, n = re.subn(rb'"elapsed_ms": [0-9]+', b'"elapsed_ms": 0', open(path, "rb").read())
    assert n == 1, (path, n)
    open(path, "wb").write(data)
PY
diff -r "$T/frag-installed" "$T/frag-repo"
echo "identical: $pages pages (fragments but for elapsed_ms, and the web font files they saved)"
mkdir "$T/probe-example"
cp conformance/probe-pages/pages/rtl-page.html "$T/probe-example/page.html"
(cd "$T/probe" && "$PROBE_BIN" "$T/probe-example/page.html" --out "$T/probe-example/fragment.json" --no-system-fonts)

step "the unpacked binary measures a page through the installed probe, as the repository does"
PAGE="$ROOT/conformance/probe-pages/pages/arabic-wrap.html"
LUTEA_PROBE="$T/probe/node_modules/@lutea/probe/dist/cli.js" "$CLI" measure "$PAGE" --out "$T/scene-installed.json" 2> /dev/null
LUTEA_PROBE="$ROOT/probe/src/cli.ts" target/release/lutea measure "$PAGE" --out "$T/scene-repo.json" 2> /dev/null
cmp "$T/scene-installed.json" "$T/scene-repo.json"
echo "identical scenes, sha256 $(sha "$T/scene-installed.json")"

step "the unpacked binary repairs a page through the installed probe, as the repository does"
# Both run in the same directory, one after the other: the report records the page's full path.
repair() { # <where to keep the results> <binary> <probe script>
  mkdir "$T/repair"
  cp tools/package/repair-page.html "$T/repair/page.html"
  (cd "$T/repair" && LUTEA_PROBE="$3" "$2" repair page.html --center '#label' --in '#box' --axis block \
    --target box --tolerance 0.5 --out repaired.html --report report.json 2> repair.log) || { cat "$T/repair/repair.log" >&2; fail "lutea repair failed ($1)"; }
  mv "$T/repair" "$T/$1"
}
repair repair-installed "$CLI" "$T/probe/node_modules/@lutea/probe/dist/cli.js"
repair repair-repo "$ROOT/target/release/lutea" "$ROOT/probe/src/cli.ts"
cmp "$T/repair-installed/repaired.html" "$T/repair-repo/repaired.html"
cmp "$T/repair-installed/report.json" "$T/repair-repo/report.json"
echo "accepted by both, identical page and report, sha256 $(sha "$T/repair-installed/repaired.html")"

step "@lutea/core in a browser: every conformance request in Chromium, as in Node"
cp tools/package/browser.mjs "$T/probe/"
node "$T/probe/browser.mjs" "$T/core/node_modules/@lutea/core" "$T/requests.jsonl" "$T/node-answers.jsonl" "$ROOT"

if [ "${LUTEA_VERIFY_REPRO:-0}" = "1" ]; then
  step "reproducible: the same sources built in another directory give the same bytes"
  mkdir "$T/repro"
  git ls-files -z --cached --others --exclude-standard | tar --null -T - -cf - | tar -xf - -C "$T/repro"
  PYENV_ABS="$(cd "${LUTEA_PY_ENV:-.venv-py}" && pwd)"
  (cd "$T/repro" && env -u CARGO_TARGET_DIR LUTEA_PY_ENV="$PYENV_ABS" bash scripts/package.sh > "$T/repro.log" 2>&1) \
    || { tail -30 "$T/repro.log" >&2; fail "the second build failed"; }
  diff "$DIST/SHA256SUMS" "$T/repro/target/package/dist/SHA256SUMS" || fail "the SHA-256 of an artifact differs.
The .tgz files are compressed by Node's zlib and the .tar.gz by Python's: were the artifacts in
target/package/dist built with this node ($(node --version)) and this $PY?"
  echo "reproducible: all four artifacts have the same SHA-256 built in another directory (node $(node --version))"
else
  printf '\n== reproducibility: NOT checked in this run (LUTEA_VERIFY_REPRO=1 checks it)\n'
fi

printf '\npackage-verify: all steps passed (version %s; nothing was published)\n' "$VERSION"
