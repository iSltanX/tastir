#!/usr/bin/env bash
# Build the Linux wheel and binary inside a manylinux_2_28 container, so that both run on any
# Linux with glibc 2.28 or later (a binary built on the runner itself would ask for its glibc).
# Used by .github/workflows/packages.yml, from the repository root:
#
#   docker run --rm -v "$PWD:$PWD" -w "$PWD" -e OWNER="$(id -u):$(id -g)" \
#     quay.io/pypa/manylinux_2_28_<arch>@sha256:<digest> bash scripts/package-manylinux.sh
#
# The npm packages are built outside the container (`bash scripts/package.sh --only "core probe"`).
# It downloads, from their official sources and at pinned versions: rustup-init (checked against
# its SHA-256), the toolchain of rust-toolchain.toml, and maturin from PyPI. Publishes nothing.
set -euo pipefail
cd "$(dirname "$0")/.."

RUSTUP_VERSION=1.29.3
MATURIN_VERSION=1.16.0
PY=/opt/python/cp312-cp312/bin/python

[ -x "$PY" ] || { echo "package-manylinux: run me inside a manylinux container (no $PY)" >&2; exit 2; }
ARCH="$(uname -m)"
case "$ARCH" in
  x86_64) RUSTUP_SHA256=b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55 ;;
  aarch64) RUSTUP_SHA256=9f608c142e0e38a78957d0661ba1dfaf0b6fb37184cfaa4b9a0aa57af6184282 ;;
  *) echo "package-manylinux: unsupported architecture $ARCH" >&2; exit 2 ;;
esac

# The container runs as root: give what it wrote back to the caller, also when a step fails.
give_back() { if [ -n "${OWNER:-}" ] && [ -d target ]; then chown -R "$OWNER" target; fi; }
trap give_back EXIT

TMP="$(mktemp -d)"
curl --proto '=https' --tlsv1.2 -sSfL -o "$TMP/rustup-init" \
  "https://static.rust-lang.org/rustup/archive/$RUSTUP_VERSION/$ARCH-unknown-linux-gnu/rustup-init"
echo "$RUSTUP_SHA256  $TMP/rustup-init" | sha256sum -c -
chmod +x "$TMP/rustup-init"
"$TMP/rustup-init" -y --no-modify-path --profile minimal --default-toolchain none
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
rustup toolchain install # the one rust-toolchain.toml names, with its targets

"$PY" -m venv "$TMP/maturin"
"$TMP/maturin/bin/pip" install --quiet "maturin==$MATURIN_VERSION"

PYTHON="$PY" TASTIR_PY_ENV="$TMP/maturin" TASTIR_WHEEL_COMPAT=manylinux_2_28 \
  bash scripts/package.sh --only "wheel cli"
