#!/usr/bin/env bash
# Build the packages, publishing nothing: bash scripts/package.sh [--target <triple>] [--only "<names>"]
#
#   core    npm  @tastir/core   the wasm32 core with its JavaScript face and types
#   probe   npm  @tastir/probe  the browser probe, as JavaScript
#   wheel   PyPI-shaped wheel `tastir` (abi3, Python >= 3.10) for the target
#   cli     the `tastir` binary for the target, with the licenses, as a .tar.gz
#   crates  the four crates of crates.io (core, conformance, surface, cli), each built again from
#           its own packaged files. Not part of a default run: `--only crates`.
#
# Everything is written under target/package/ (dist/ holds the four artifacts and SHA256SUMS;
# crates/ holds the .crate files and theirs).
# A run with `--only` keeps the other artifacts already in dist/.
# `--target` is a Rust target triple for the wheel and the binary (default: this machine); the
# npm packages do not depend on it. Building for another platform needs its linker; each platform
# has only been built on itself. .github/workflows/packages.yml builds and tests macOS arm64, Linux
# x86_64 and aarch64, and Windows x86_64 (where this script runs under Git Bash).
#
# Needs: the Rust toolchain of rust-toolchain.toml, Node >= 24.16 with npm, Python 3, and for the
# wheel a virtual environment with maturin ($TASTIR_PY_ENV, default .venv-py):
#   python3.12 -m venv .venv-py && .venv-py/bin/pip install maturin==1.16.0
# (on Windows the environment's programs are in .venv-py/Scripts).
#   TASTIR_WHEEL_COMPAT=manylinux_2_28  the platform tag a Linux wheel must satisfy
#                                      (scripts/package-manylinux.sh sets it)
# Builds are locked (cargo --locked, maturin --locked, npm ci), and the same commit gives the same
# bytes in whatever directory it is built with the same tools (TASTIR_VERIFY_REPRO=1 of
# package-verify.sh checks it). Another Node compresses the npm tarballs differently.
#
# Publishing stays closed until the launch (ADR-0022): `publish = false` in Cargo, `"private": true`
# in every package.json. Nothing here uploads; .github/workflows/publish.yml does, by hand, and
# refuses while those are closed. (The crates are packaged from a copy in which cargo's guard is
# opened: cargo does not package crates that depend on each other while it is closed.)
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$(pwd -P)"
PY="${PYTHON:-python3}"
PYENV="${TASTIR_PY_ENV:-.venv-py}"
HOST="$(rustc -vV | tr -d '\r' | sed -n 's/^host: //p')"
# Where a virtual environment keeps its programs, and what they are called.
VENV_BIN=bin
HOST_EXE=""
case "$HOST" in *windows*) VENV_BIN=Scripts; HOST_EXE=".exe" ;; esac
TARGET="$HOST"
ONLY="core probe wheel cli"

usage() { echo 'usage: bash scripts/package.sh [--target <triple>] [--only "core probe wheel cli crates"]' >&2; exit 2; }
while [ $# -gt 0 ]; do
  case "$1" in
    --target) [ $# -ge 2 ] || usage; TARGET="$2"; shift 2 ;;
    --only) [ $# -ge 2 ] || usage; ONLY="$2"; shift 2 ;;
    *) usage ;;
  esac
done
[ -n "${ONLY// /}" ] || usage
for name in $ONLY; do
  case "$name" in core | probe | wheel | cli | crates) ;; *) usage ;; esac
done
want() { case " $ONLY " in *" $1 "*) return 0 ;; *) return 1 ;; esac; }

step() { printf '\n== %s\n' "$*"; }

step "one version everywhere, and the licenses of every dependency are allowed"
VERSION="$("$PY" -I tools/check_versions.py --print | tr -d '\r')"
echo "version $VERSION"
"$PY" -I tools/check_licenses.py

if want wheel && [ ! -x "$PYENV/$VENV_BIN/maturin$HOST_EXE" ]; then
  echo "no maturin at $PYENV/$VENV_BIN/maturin$HOST_EXE (see the header of this script)" >&2
  exit 1
fi

OUT="$ROOT/target/package"
DIST="$OUT/dist"
STAGE="$OUT/stage"
# A full build starts from nothing; `--only` replaces what it rebuilds and keeps the rest.
if want core && want probe && want wheel && want cli; then rm -rf "$DIST"; fi
if want core; then rm -f "$DIST"/tastir-core-*.tgz; fi
if want probe; then rm -f "$DIST"/tastir-probe-*.tgz; fi
if want wheel; then rm -f "$DIST"/tastir-*.whl; fi
if want cli; then rm -f "$DIST"/tastir-*.tar.gz; fi
rm -rf "$STAGE"
mkdir -p "$DIST" "$STAGE"

# A build directory of its own: the flags below would otherwise rebuild the developer's target/.
export CARGO_TARGET_DIR="$OUT/cargo"
# No path of this machine goes into an artifact (panic messages record source paths).
CARGO_HOME_DIR="${CARGO_HOME:-$HOME/.cargo}"
# rustc sees Windows paths, so under Git Bash the prefixes must be written that way, and Git Bash
# must not rewrite the "/cargo" and "/tastir" of this variable into paths of its own.
native() { if command -v cygpath > /dev/null; then cygpath -w "$1"; else printf '%s' "$1"; fi; }
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$(native "$CARGO_HOME_DIR")=/cargo"$'\x1f'"--remap-path-prefix=$(native "$ROOT")=/tastir"
export MSYS2_ENV_CONV_EXCL=CARGO_ENCODED_RUSTFLAGS

licenses() { cp LICENSE-MIT LICENSE-APACHE "$1/"; }

if want core; then
  step "npm @tastir/core: the wasm32 core, its JavaScript face and types"
  cargo build -q --release --locked -p tastir-wasm --target wasm32-unknown-unknown
  D="$STAGE/core"
  mkdir -p "$D"
  cp packages/core/package.json packages/core/index.js packages/core/index.d.ts packages/core/README.md "$D/"
  cp "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/tastir_wasm.wasm" "$D/tastir.wasm"
  licenses "$D"
  "$PY" -I tools/package/notices.py --manifest Cargo.toml --package tastir-wasm \
    --target wasm32-unknown-unknown --out "$D/THIRD-PARTY-NOTICES.md"
  (cd "$D" && npm pack --ignore-scripts --pack-destination "$DIST")
fi

if want probe; then
  step "npm @tastir/probe: the browser probe, types stripped"
  D="$STAGE/probe"
  mkdir -p "$D"
  cp probe/package.json probe/package-lock.json probe/fragment.schema.json "$D/"
  cp packages/probe/README.md "$D/"
  licenses "$D"
  printf '%s\n' '# Third-party notices' '' \
    'This package bundles no third-party code. Its one dependency, `playwright-core`, is installed' \
    'by npm as its own package, under the Apache License 2.0, with its own notices.' \
    > "$D/THIRD-PARTY-NOTICES.md"
  # The lock file matches package.json, or this fails. (Neither the lock nor node_modules is packed.)
  (cd "$D" && npm ci --ignore-scripts --no-audit --no-fund)
  node tools/package/build_probe.mjs "$D/dist"
  (cd "$D" && npm pack --ignore-scripts --pack-destination "$DIST")
fi

if want wheel; then
  step "the Python wheel tastir (abi3, Python >= 3.10) for $TARGET"
  # A staged copy of the sources: under one workspace root, so that the wheel does not depend on
  # where it is built (tools/package/stage_wheel.py says why), and with the license files beside
  # pyproject.toml, where maturin takes them, so that the repository holds one copy of each.
  SRC="$STAGE/py"
  "$PY" -I tools/package/stage_wheel.py "$SRC"
  P="$SRC/crates/tastir-py"
  licenses "$P"
  "$PY" -I tools/package/notices.py --manifest crates/tastir-py/Cargo.toml --package tastir-py \
    --target "$TARGET" --out "$P/THIRD-PARTY-NOTICES.md"
  "$PY" -I - "$P/pyproject.toml" <<'PY'
import sys
path = sys.argv[1]
text = open(path, encoding="utf-8").read()
line = 'license = "MIT OR Apache-2.0"\n'
assert text.count(line) == 1, "pyproject.toml: the license line moved"
files = 'license-files = ["LICENSE-MIT", "LICENSE-APACHE", "THIRD-PARTY-NOTICES.md"]\n'
open(path, "w", encoding="utf-8").write(text.replace(line, line + files))
PY
  PYENV_ABS="$(cd "$PYENV" && pwd)"
  # The extension is not stripped after linking (crates/tastir-py/Cargo.toml says why), so on Apple
  # targets the linker is told to leave out the debug map, which names the builder's directories.
  FLAGS="$CARGO_ENCODED_RUSTFLAGS"
  case "$TARGET" in *apple*) FLAGS="$FLAGS"$'\x1f'"-Clink-arg=-Wl,-S" ;; esac
  COMPAT=()
  [ -z "${TASTIR_WHEEL_COMPAT:-}" ] || COMPAT=(--compatibility "$TASTIR_WHEEL_COMPAT")
  # (The odd expansion of COMPAT: an empty array is an error under `set -u` in the bash of macOS.)
  CARGO_ENCODED_RUSTFLAGS="$FLAGS" "$PYENV_ABS/$VENV_BIN/maturin$HOST_EXE" build --release --locked --target "$TARGET" \
    ${COMPAT[@]+"${COMPAT[@]}"} --out "$DIST" --interpreter "$PYENV_ABS/$VENV_BIN/python$HOST_EXE" -m "$P/Cargo.toml"
fi

if want cli; then
  step "the tastir binary for $TARGET"
  cargo build -q --release --locked -p tastir-cli --target "$TARGET"
  NAME="tastir-$VERSION-$TARGET"
  D="$STAGE/$NAME"
  mkdir -p "$D"
  EXE=""
  case "$TARGET" in *windows*) EXE=".exe" ;; esac
  cp "$CARGO_TARGET_DIR/$TARGET/release/tastir$EXE" "$D/"
  cp packages/cli/README.md "$D/"
  licenses "$D"
  "$PY" -I tools/package/notices.py --manifest Cargo.toml --package tastir-cli \
    --target "$TARGET" --out "$D/THIRD-PARTY-NOTICES.md"
  "$PY" -I tools/package/archive.py "$D" "$DIST/$NAME.tar.gz"
fi

# The SHA256SUMS of one directory, printed with the sizes.
checksums() {
  "$PY" -I - "$1" <<'PY'
import hashlib, pathlib, sys
dist = pathlib.Path(sys.argv[1])
files = sorted(f for f in dist.iterdir() if f.is_file() and f.name != "SHA256SUMS")
lines = [f"{hashlib.sha256(f.read_bytes()).hexdigest()}  {f.name}\n" for f in files]
(dist / "SHA256SUMS").write_bytes("".join(lines).encode())  # LF on Windows too
for f, line in zip(files, lines):
    print(f"{line.rstrip()}  ({f.stat().st_size} bytes)")
PY
}

if want crates; then
  step "the crates of crates.io, packaged and built from their own files"
  SRC="$STAGE/crates"
  "$PY" -I tools/package/stage_crates.py "$SRC" --open
  SELECT=()
  for crate in $("$PY" -I tools/package/stage_crates.py --list | tr -d '\r'); do SELECT+=(-p "$crate"); done
  rm -rf "$OUT/crates" "$CARGO_TARGET_DIR/package"
  mkdir -p "$OUT/crates"
  # Dependencies first: cargo verifies each crate against the packaged ones before it.
  (cd "$SRC" && cargo package --locked "${SELECT[@]}")
  cp "$CARGO_TARGET_DIR"/package/*.crate "$OUT/crates/"
  step "SHA-256 of every crate"
  checksums "$OUT/crates"
fi

if want core || want probe || want wheel || want cli; then
  step "SHA-256 of every artifact"
  checksums "$DIST"
fi

printf '\npackage: built into target/package/ (nothing was published)\n'
