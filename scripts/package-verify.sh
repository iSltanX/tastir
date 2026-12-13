#!/usr/bin/env bash
# Install every package that scripts/package.sh built, cleanly and outside the repository, and
# hold it to the repository's own answers: bash scripts/package-verify.sh
#
#   the contents      checksums, licenses and notices, `private`, no path of this machine
#   @tastir/core       npm install <tgz>; the conformance suite in Node; the same answers in
#                     Chromium; the types under tsc; the README's example
#   the wheel         pip install <whl> in a new environment; the conformance suite; the tools
#                     answer as @tastir/core does; the README's example
#   the binary        unpacked from its archive; the conformance suite
#   @tastir/probe      npm install <tgz>; its fragment of every page of conformance/probe-pages
#                     equals the repository probe's (but for the time it took), and `tastir
#                     measure` and `tastir repair` through it too
#   measure, then check, from the packages alone
#                     an Arabic page and a Latin page: the installed probe writes the fragment,
#                     @tastir/core (Node), the wheel and the unpacked binary each make the scene
#                     and check it against a contract; every scene and every findings document
#                     equals the repository CLI's, and the binary finds the installed probe itself
# Every conformance run is compared byte for byte (`cmp`) with the record of the CLI built from
# the repository, as scripts/conformance.sh compares its surfaces.
#
# Needs: Node >= 24.16, Chromium headless shell build 1255 (as scripts/probe.sh), probe/node_modules
# (`npm --prefix probe ci`), and a Python >= 3.10 with oracle/requirements.txt for the runner
# ($PYTHON). The network is used for two downloads from the npm registry: playwright-core 1.65.2
# (the probe's dependency) and typescript 5.9.3 (to check the types).
# Runs on macOS, on Linux, and on Windows under Git Bash (all four targets of
# .github/workflows/packages.yml).
#   TASTIR_VERIFY_KEEP=1   keep the temporary directory, and print where it is
#   TASTIR_VERIFY_REPRO=1  also build everything again from a copy of the sources in the temporary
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
# Under Git Bash, paths are written C:/... so that native programs (node, python, tastir) read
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

T="$(portable "$(cd "$(mktemp -d "${TMPDIR:-/tmp}/tastir-verify.XXXXXX")" && pwd -P)")"
case "$T/" in "$ROOT"/*) fail "the temporary directory is inside the repository" ;; esac
if [ "${TASTIR_VERIFY_KEEP:-0}" = "1" ]; then echo "keeping $T"; else trap 'rm -rf "$T"' EXIT; fi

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
cargo build -q --release --locked -p tastir-cli
"$PY" conformance/run.py --require-all --impl "target/release/tastir conformance-impl" --record "$T/native.jsonl"

# ------------------------------------------------------------------------------------ the binary
step "the binary, unpacked from its archive"
CLI="$(echo "$T"/inside/cli/tastir-*/tastir"$EXE")"
[ "$("$CLI" --version)" = "tastir $VERSION" ] || fail "the binary says $("$CLI" --version), not tastir $VERSION"
"$PY" conformance/run.py --require-all --impl "'$CLI' conformance-impl" --record "$T/cli.jsonl"
same_as_native "$T/cli.jsonl" "the unpacked binary"
mkdir "$T/cli-example"
cp examples/research/clean.scene.json "$T/cli-example/scene.json"
cp examples/research/template.contract.json "$T/cli-example/contract.json"
set +e
(cd "$T/cli-example" && "$CLI" check scene.json contract.json > findings.json)
status=$?
set -e
[ "$status" -le 1 ] && grep -q '"tastir.findings/' "$T/cli-example/findings.json" || fail "the README's example failed (exit $status)"
echo "the README's example: exit $status, a findings document"

# ------------------------------------------------------------------------------------ @tastir/core
step "@tastir/core: npm install of the tarball"
mkdir "$T/core"
(cd "$T/core" && npm init -y > /dev/null && npm install --ignore-scripts --no-audit --no-fund "$DIST"/tastir-core-*.tgz)
cp tools/package/conformance_core.mjs tools/package/parity.mjs "$T/core/"

step "@tastir/core: the conformance suite in Node"
TASTIR_REQUESTS="$T/requests.jsonl" TASTIR_ANSWERS="$T/node-answers.jsonl" \
  "$PY" conformance/run.py --require-all --impl "node '$T/core/conformance_core.mjs'" --record "$T/core.jsonl"
same_as_native "$T/core.jsonl" "@tastir/core in Node $(node --version)"

step "@tastir/core: the types, under tsc $TYPESCRIPT"
cat > "$T/core/usage.ts" <<'TS'
import { createTastir, TastirError, type Tastir } from '@tastir/core';

const tastir: Tastir = await createTastir();
tastir.addFont('f.ttf', new Uint8Array());
const text: string = tastir.check('{}', {}, { format: 'sarif', maxBytes: 100 });
const report: { valid: boolean; issues: string[] } = tastir.validate({}, { asObject: true });
const planned: Record<string, unknown> = tastir.plan('{}', '{}', { asObject: true });
tastir.verify('{}', '{}', { targets: ['#a'], tolerance: 0.5 });
tastir.measureText('f.ttf', 'ا', { variations: { wght: 700 } });
const scene: string = tastir.measure('{}', { allowMissingFonts: true, maxBytes: 0 });
const noted: { scene: Record<string, unknown>; notes: string[] } = tastir.measure({}, { withNotes: true, asObject: true });
const either = tastir.measure({}, { withNotes: Math.random() > 0.5 });
// @ts-expect-error a format that does not exist
tastir.check('{}', '{}', { format: 'xml' });
export { text, report, planned, scene, noted, either, TastirError };
TS
(cd "$T/core" && npm pkg set type=module && npm install --ignore-scripts --no-audit --no-fund --no-save "$DIST"/tastir-core-*.tgz "typescript@$TYPESCRIPT" > /dev/null \
  && npx tsc --noEmit --strict --target es2022 --module nodenext --lib es2022,dom usage.ts)
echo "the types check"

step "@tastir/core: the README's example"
readme_block "$T/core/node_modules/@tastir/core/README.md" js > "$T/core/example.mjs"
cp conformance/fonts/Amiri-Regular.ttf "$T/core/font.ttf"
(cd "$T/core" && node example.mjs)

# ------------------------------------------------------------------------------------ the wheel
step "the wheel: pip install into a new virtual environment"
"$PY" -m venv "$T/venv"
VPY="$T/venv/$VENV_BIN/python"
"$VPY" -m pip install --quiet --no-index --no-deps "$DIST"/tastir-*.whl
"$VPY" -I -c 'import os, sys, tastir
norm = lambda p: os.path.normcase(os.path.realpath(p))
assert norm(tastir.__file__).startswith(norm(sys.argv[1]) + os.sep), tastir.__file__
assert tastir.__version__ == sys.argv[2], tastir.__version__
print("tastir", tastir.__version__, "from", tastir.__file__)' "$T/venv" "$VERSION"

step "the wheel: the conformance suite"
"$PY" conformance/run.py --require-all --impl "'$VPY' -I tools/conformance-py.py" --record "$T/python.jsonl"
same_as_native "$T/python.jsonl" "the installed wheel"

step "the wheel: the README's example"
mkdir "$T/py-example"
readme_block crates/tastir-py/README.md python > "$T/py-example/example.py"
cp conformance/fonts/Amiri-Regular.ttf "$T/py-example/font.ttf"
(cd "$T/py-example" && "$VPY" -I -X utf8 example.py)

step "@tastir/core and the wheel answer every tool alike, byte for byte (the full documents, not only the protocol)"
(cd "$T/core" && node parity.mjs "$ROOT" "$T/parity-js")
"$VPY" -I tools/package/parity.py "$ROOT" "$T/parity-py"
diff -r "$T/parity-js" "$T/parity-py"
echo "identical: $(ls "$T/parity-js" | wc -l | tr -d ' ') answers"

# ------------------------------------------------------------------------------------ @tastir/probe
step "@tastir/probe: npm install of the tarball (playwright-core comes from the registry)"
mkdir "$T/probe"
(cd "$T/probe" && npm init -y > /dev/null && PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1 npm install --ignore-scripts --no-audit --no-fund "$DIST"/tastir-probe-*.tgz)
PROBE_BIN="$T/probe/node_modules/.bin/tastir-probe"
[ -x "$PROBE_BIN" ] || fail "no executable tastir-probe"

step "@tastir/probe: its fragment of every probe page equals the repository probe's, byte for byte"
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
TASTIR_PROBE="$T/probe/node_modules/@tastir/probe/dist/cli.js" "$CLI" measure "$PAGE" --out "$T/scene-installed.json" 2> /dev/null
TASTIR_PROBE="$ROOT/probe/src/cli.ts" target/release/tastir measure "$PAGE" --out "$T/scene-repo.json" 2> /dev/null
cmp "$T/scene-installed.json" "$T/scene-repo.json"
echo "identical scenes, sha256 $(sha "$T/scene-installed.json")"

step "the unpacked binary repairs a page through the installed probe, as the repository does"
# Both run in the same directory, one after the other: the report records the page's full path.
repair() { # <where to keep the results> <binary> <probe script>
  mkdir "$T/repair"
  cp tools/package/repair-page.html "$T/repair/page.html"
  (cd "$T/repair" && TASTIR_PROBE="$3" "$2" repair page.html --center '#label' --in '#box' --axis block \
    --target box --tolerance 0.5 --out repaired.html --report report.json 2> repair.log) || { cat "$T/repair/repair.log" >&2; fail "tastir repair failed ($1)"; }
  mv "$T/repair" "$T/$1"
}
repair repair-installed "$CLI" "$T/probe/node_modules/@tastir/probe/dist/cli.js"
repair repair-repo "$ROOT/target/release/tastir" "$ROOT/probe/src/cli.ts"
cmp "$T/repair-installed/repaired.html" "$T/repair-repo/repaired.html"
cmp "$T/repair-installed/report.json" "$T/repair-repo/report.json"
echo "accepted by both, identical page and report, sha256 $(sha "$T/repair-installed/repaired.html")"

# ------------------------------------------------------------ measure, then check, from the packages
step "measure, then check, from the installed packages alone: an Arabic page and a Latin page"
# The installed @tastir/probe writes each page's fragment and saves its web fonts; @tastir/core in
# Node, the installed wheel and the unpacked binary each turn the fragment into a scene and check it
# against a contract. Each scene must be the repository CLI's, byte for byte, and so must each
# findings document (the command line records the paths it was given: the two `uri` of its
# findings are the only difference from the packages', which are given texts).
M="$T/measure-check"
mkdir -p "$M/fonts"
cp conformance/fonts/IBMPlexSansArabic-Regular.otf conformance/fonts/NotoSansArabic.ttf \
  conformance/fonts/IBMPlexSans-Regular.otf "$M/fonts/"
cat > "$M/ar.html" <<'HTML'
<!doctype html>
<html lang="ar" dir="rtl">
<meta charset="utf-8">
<title>أزرار عربية</title>
<style>
@font-face{font-family:plex_ar;src:url("fonts/IBMPlexSansArabic-Regular.otf")}
@font-face{font-family:noto_ar;src:url("fonts/NotoSansArabic.ttf")}
html,body{margin:0}
body{font-family:plex_ar;font-size:16px}
button{position:absolute;width:120px;height:40px;padding:0;border:0;background:#eee;font:inherit;font-family:plex_ar}
#b1{right:20px;top:20px}#b2{right:160px;top:20px}#b3{right:300px;top:20px;font-family:noto_ar;font-weight:700}
p{position:absolute;right:20px;top:90px;width:380px;margin:0;line-height:1.8}
</style>
<body>
<button id="b1"><span id="l1">حفظ</span></button>
<button id="b2"><span id="l2">إلغاء الأمر</span></button>
<button id="b3"><span id="l3">تأكيد</span></button>
<p id="body">بِسْمِ اللَّهِ الرَّحْمَٰنِ الرَّحِيمِ، نصّ يلتفّ على أكثر من سطر ليُقاس حبره كما رُسم.</p>
</body>
HTML
cat > "$M/la.html" <<'HTML'
<!doctype html>
<html lang="en" dir="ltr">
<meta charset="utf-8">
<title>Latin buttons</title>
<style>
@font-face{font-family:plex_la;src:url("fonts/IBMPlexSans-Regular.otf")}
html,body{margin:0}
body{font-family:plex_la;font-size:16px}
button{position:absolute;width:120px;height:40px;padding:0;border:0;background:#eee;font:inherit}
#b1{left:20px;top:20px}#b2{left:160px;top:20px}#b3{left:300px;top:20px;font-size:20px}
p{position:absolute;left:20px;top:90px;width:380px;margin:0;line-height:1.5}
</style>
<body>
<button id="b1"><span id="l1">Save</span></button>
<button id="b2"><span id="l2">Cancel</span></button>
<button id="b3"><span id="l3">Agree</span></button>
<p id="body">The quick brown fox jumps over the lazy dog, wrapping over more than one line to be measured.</p>
</body>
HTML
cat > "$M/contract.json" <<'JSON'
{
  "format": "tastir.contract/0.3",
  "id": "buttons",
  "description": "Button labels centred in their buttons, their ink inside them, drawn in the page's own fonts; the paragraph's ink inside the page.",
  "profile": {"id": "ui", "version": "0"},
  "roles": [
    {"id": "label", "select": {"elements": ["#l1", "#l2", "#l3"]}},
    {"id": "text", "select": {"elements": ["#l1", "#l2", "#l3", "#body"]}}
  ],
  "rules": [
    {"id": "label.inline", "applies_to": ["label"], "kind": {"type": "center", "axis": "inline", "target": "box"},
     "tolerance": {"value": 0.5, "unit": "css-px", "reason": "half a CSS pixel absorbs sub-pixel layout rounding"}},
    {"id": "label.block.ink", "applies_to": ["label"], "kind": {"type": "center", "axis": "block", "target": "ink"},
     "tolerance": {"value": 0.5, "unit": "css-px", "reason": "half a CSS pixel absorbs sub-pixel layout rounding"}},
    {"id": "text.ink.inside", "applies_to": ["text"], "kind": {"type": "no-overflow", "geometry": "ink"},
     "tolerance": {"value": 0.5, "unit": "css-px", "reason": "half a CSS pixel absorbs sub-pixel layout rounding"}},
    {"id": "text.font", "applies_to": ["text"], "kind": {"type": "font-identity", "families": ["IBM Plex Sans Arabic", "IBM Plex Sans"]}}
  ]
}
JSON
cat > "$T/core/measure_check.mjs" <<'JS'
// @tastir/core as a user would call it: every font the probe saved, then measure, then check.
import fs from 'node:fs';
import path from 'node:path';
import { createTastir } from '@tastir/core';

const [fragment, fontsDir, contract, sceneOut, findingsOut] = process.argv.slice(2);
const tastir = await createTastir();
for (const name of fs.readdirSync(fontsDir).sort()) tastir.addFont(name, fs.readFileSync(path.join(fontsDir, name)));
const scene = tastir.measure(fs.readFileSync(fragment, 'utf8'));
fs.writeFileSync(sceneOut, scene);
fs.writeFileSync(findingsOut, tastir.check(scene, fs.readFileSync(contract, 'utf8')));
JS
cat > "$M/measure_check.py" <<'PY'
# The wheel as a user would call it: the fonts the probe saved, by path; then measure, then check.
import glob, os, sys
import tastir
fragment, fonts, contract, scene_out, findings_out = sys.argv[1:]
scene = tastir.measure(open(fragment, encoding="utf-8").read(), sorted(glob.glob(os.path.join(fonts, "*"))))
open(scene_out, "w", encoding="utf-8", newline="").write(scene)
open(findings_out, "w", encoding="utf-8", newline="").write(tastir.check(scene, open(contract, encoding="utf-8").read()))
PY
without_uris() { # <findings> <out>: the findings without the paths the command line recorded
  "$PY" -I -c 'import json,sys; d=json.load(open(sys.argv[1],encoding="utf-8")); [d[k].pop("uri",None) for k in ("scene","contract")]; open(sys.argv[2],"w",encoding="utf-8",newline="").write(json.dumps(d,indent=2,ensure_ascii=False)+"\n")' "$1" "$2"
}
for page in ar la; do
  (cd "$M" && "$PROBE_BIN" "$page.html" --out "$page.fragment.json" --no-system-fonts 2> /dev/null)
  FRAG="$M/$page.fragment.json"
  FONTS="$M/$page.fragment.fonts"
  # The repository's CLI: the reference scene and findings.
  target/release/tastir measure --fragment "$FRAG" --out "$M/$page.repo.scene.json" 2> /dev/null
  (cd "$M" && set +e; "$ROOT/target/release/tastir" check "$page.repo.scene.json" contract.json > "$page.repo.findings.json"; [ $? -le 1 ])
  # The unpacked binary, from the fragment, then checking its own scene in the same directory.
  "$CLI" measure --fragment "$FRAG" --out "$M/$page.binary.scene.json" 2> /dev/null
  (cd "$M" && set +e; "$CLI" check "$page.binary.scene.json" contract.json > "$page.binary.findings.json"; [ $? -le 1 ])
  # @tastir/core in Node, and the wheel.
  (cd "$T/core" && node measure_check.mjs "$FRAG" "$FONTS" "$M/contract.json" "$M/$page.core.scene.json" "$M/$page.core.findings.json")
  "$VPY" -I "$M/measure_check.py" "$FRAG" "$FONTS" "$M/contract.json" "$M/$page.wheel.scene.json" "$M/$page.wheel.findings.json"
  for who in binary core wheel; do cmp "$M/$page.repo.scene.json" "$M/$page.$who.scene.json"; done
  cmp "$M/$page.core.findings.json" "$M/$page.wheel.findings.json"
  # The binary's findings name its scene file: give the repository's the same name to compare.
  sed "s/\"$page.repo.scene.json\"/\"$page.binary.scene.json\"/" "$M/$page.repo.findings.json" > "$M/$page.repo-as-binary.findings.json"
  cmp "$M/$page.repo-as-binary.findings.json" "$M/$page.binary.findings.json"
  without_uris "$M/$page.repo.findings.json" "$M/$page.repo.no-uri.json"
  without_uris "$M/$page.core.findings.json" "$M/$page.core.no-uri.json"
  cmp "$M/$page.repo.no-uri.json" "$M/$page.core.no-uri.json"
  summary="$("$PY" -I -c 'import json,sys; s=json.load(open(sys.argv[1],encoding="utf-8"))["summary"]; print("%d violation, %d pass, %d abstain" % (s["violation"], s["pass"], s["abstain"]))' "$M/$page.core.findings.json")"
  # The same pages, so the same verdict on every platform. The surfaces agreeing with each other does not show it: on
  # Linux they once agreed on abstaining, where the browser had rounded the place of every letter.
  case "$page" in ar) expected="4 violation, 10 pass, 0 abstain" ;; la) expected="2 violation, 12 pass, 0 abstain" ;; esac
  [ "$summary" = "$expected" ] || fail "$page: $summary; every platform must give $expected"
  echo "$page: one scene from the CLI, the binary, @tastir/core and the wheel, sha256 $(sha "$M/$page.repo.scene.json"); one verdict: $summary"
done

step "the unpacked binary finds the installed probe by itself: on PATH, in node_modules, or says how to install it"
# No TASTIR_PROBE: the binary must find @tastir/probe as installed, and measure the page as the
# fragment the probe wrote measures.
# A PATH entry is written the shell's way (/c/... under Git Bash), or its drive's colon splits it.
BIN_DIR="$T/probe/node_modules/.bin"
if command -v cygpath > /dev/null; then BIN_DIR="$(cygpath -u "$BIN_DIR")"; fi
# From $M, which has no node_modules above it: the probe can only come from PATH.
(cd "$M" && env -u TASTIR_PROBE PATH="$BIN_DIR:$PATH" "$CLI" measure ar.html --out ar.path.scene.json 2> /dev/null)
cmp "$M/ar.repo.scene.json" "$M/ar.path.scene.json"
(cd "$T/probe" && env -u TASTIR_PROBE "$CLI" measure "$M/la.html" --out "$M/la.node-modules.scene.json" 2> /dev/null)
cmp "$M/la.repo.scene.json" "$M/la.node-modules.scene.json"
# Node alone on PATH. A probe installed globally on this machine sits beside it: then a link to Node, by itself.
NODE_DIR="$(dirname "$(command -v node)")"
if [ -e "$NODE_DIR/tastir-probe" ]; then
  mkdir "$T/node-alone"; ln -s "$NODE_DIR/node" "$T/node-alone/node"; NODE_DIR="$T/node-alone"
fi
set +e
(cd "$M" && env -u TASTIR_PROBE PATH="$NODE_DIR" "$CLI" measure ar.html > /dev/null 2> "$M/not-found.log")
status=$?
set -e
[ "$status" -eq 2 ] && grep -q 'npm install @tastir/probe' "$M/not-found.log" || { cat "$M/not-found.log" >&2; fail "without a probe, the binary did not say how to install it (exit $status)"; }
echo "found on PATH and in node_modules, the same scenes; without it: exit 2, and how to install it"

step "@tastir/core in a browser: every conformance request in Chromium, as in Node"
cp tools/package/browser.mjs "$T/probe/"
node "$T/probe/browser.mjs" "$T/core/node_modules/@tastir/core" "$T/requests.jsonl" "$T/node-answers.jsonl" "$ROOT"

if [ "${TASTIR_VERIFY_REPRO:-0}" = "1" ]; then
  step "reproducible: the same sources built in another directory give the same bytes"
  mkdir "$T/repro"
  git ls-files -z --cached --others --exclude-standard | tar --null -T - -cf - | tar -xf - -C "$T/repro"
  PYENV_ABS="$(cd "${TASTIR_PY_ENV:-.venv-py}" && pwd)"
  (cd "$T/repro" && env -u CARGO_TARGET_DIR TASTIR_PY_ENV="$PYENV_ABS" bash scripts/package.sh > "$T/repro.log" 2>&1) \
    || { tail -30 "$T/repro.log" >&2; fail "the second build failed"; }
  diff "$DIST/SHA256SUMS" "$T/repro/target/package/dist/SHA256SUMS" || fail "the SHA-256 of an artifact differs.
The .tgz files are compressed by Node's zlib and the .tar.gz by Python's: were the artifacts in
target/package/dist built with this node ($(node --version)) and this $PY?"
  echo "reproducible: all four artifacts have the same SHA-256 built in another directory (node $(node --version))"
else
  printf '\n== reproducibility: NOT checked in this run (TASTIR_VERIFY_REPRO=1 checks it)\n'
fi

printf '\npackage-verify: all steps passed (version %s; nothing was published)\n' "$VERSION"
