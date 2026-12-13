# Tastir user guide

English · [العربية](../ar/README.md)

Tastir measures what a browser actually draws from an HTML page, checks it against a contract the designer declared, and plans a typographic and geometric system from an intent before the page is built. This guide shows how to use it from each surface.

## Pick a surface

| Surface | Use it for | Measures pages? | Page |
|---|---|---|---|
| `tastir` command line | Terminal, scripts, CI | Yes, through the probe | [cli.md](cli.md) |
| `tastir mcp` server | AI agents | Yes, through the probe | [mcp.md](mcp.md) |
| Python | Calling the core from Python | It builds the scene from a probe fragment; it runs no browser | [python.md](python.md) |
| npm `@tastir/core` (wasm32) | Node and the browser | It builds the scene from a probe fragment; it runs no browser | [npm-core.md](npm-core.md) |
| `@tastir/probe` | Reading a page in Chromium | It reads the page; the core builds the scene from what it read | [probe.md](probe.md) |

SARIF output and the `--max-bytes` output budget are shared across surfaces: [outputs.md](outputs.md).

## The loop in four lines

1. **Plan:** `tastir plan` turns an intent (`intent.json`) into a contract in which every value has a derivation.
2. **Build** the page with the contract's values.
3. **Measure:** `tastir measure` renders the page in Chromium and writes the *scene*.
4. **Check:** `tastir check` judges the scene against the contract: violation, pass, or abstain.

For a violation whose correct value the contract settles, `tastir repair` edits a **copy** of the page, measures it again, and accepts the edit or rejects it with a reason.

## Platforms

Tastir and its packages have been built and tested on **macOS (Apple silicon, arm64), Linux (x86_64 and aarch64) and Windows (x86_64)**, with Chromium 159.0.8154.6. The Linux binary and wheel need glibc 2.28 or later, and were tested on Ubuntu 24.04.

**Accuracy against the browser's rendering** was checked on all four platforms for 40 texts, within 0.55px. **Tried on macOS only:** the wider accuracy measurements, the other acceptance gates, and system font resolution. **The MCP tool timeout is untested on Windows.** The [capability matrix](../../capabilities.en.md#platforms) has the details.

The commands in this guide are written for macOS and Linux.

## Install from packages

Version 0.2.0 is on crates.io, npm and PyPI, and its binaries are on the GitHub [release page](https://github.com/iSltanX/tastir/releases/tag/v0.2.0). Install what you need:

| For | Install | Requires |
|---|---|---|
| Command line and MCP server | `cargo install tastir-cli --locked`, or [the binary from the release page](#the-binary-from-the-release-page) | Rust 1.96 or later, for cargo |
| The core for JavaScript | `npm install @tastir/core` | Node 24.16 or later |
| Python | `pip install tastir` | Python 3.10 or later |
| The probe, to measure and repair pages | `npm install @tastir/probe`, then [the browser](#the-probe-and-its-browser) | Node 24.16 or later |

- **The Python wheel** is built for four platforms: macOS (arm64), Linux (x86_64 and aarch64) and Windows (x86_64). There is no source distribution, so it does not install on an Intel Mac, on Windows on arm64, or on musl Linux. It declares 3.10 and later, and has been tested on 3.12 only.
- **The binary is neither code-signed nor notarized by Apple.**

### The binary from the release page

For macOS (arm64):

```bash
curl -LO https://github.com/iSltanX/tastir/releases/download/v0.2.0/tastir-0.2.0-aarch64-apple-darwin.tar.gz
```

```bash
curl -LO https://github.com/iSltanX/tastir/releases/download/v0.2.0/SHA256SUMS
```

```bash
shasum -a 256 -c SHA256SUMS --ignore-missing
```

```bash
tar -xzf tastir-0.2.0-aarch64-apple-darwin.tar.gz
```

Then put the unpacked `tastir-0.2.0-aarch64-apple-darwin` directory, which holds `tastir`, on your `PATH`. For another platform, change the target in the file name to `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` or `x86_64-pc-windows-msvc`. On Linux, check the hash with `sha256sum -c SHA256SUMS --ignore-missing`.

### The probe and its browser

In your project directory:

```bash
npm install @tastir/probe
```

```bash
npx playwright-core install chromium-headless-shell
```

On a fresh Linux machine, install the system libraries it needs along with it:

```bash
npx playwright-core install --with-deps chromium-headless-shell
```

`tastir measure` then finds the probe by itself when you run it from the project directory or one below it. See [where it looks](cli.md#measure).

## Install from source

**Requirements:**

| For | You need |
|---|---|
| Command line and MCP server (validate, check, plan) | Rust at the version pinned in `rust-toolchain.toml` (1.96.1); `rustup` selects it for you |
| Measuring and repairing pages | Also Node 24.16 or later, and Chromium headless shell build 1255 |
| Python | Also Python 3.10 or later (tested with 3.12) and maturin 1.16.0 |

**Command line and MCP server**, from the repository root:

```bash
cargo build --release --locked -p tastir-cli
```

The binary is `target/release/tastir`. The examples in this guide assume it is on your `PATH`:

```bash
export PATH="$PWD/target/release:$PATH"
```

**The probe** (for measuring and repairing pages):

```bash
npm --prefix probe ci
```

```bash
node probe/node_modules/playwright-core/cli.js install chromium-headless-shell
```

The second command downloads the browser the probe expects. Skip it if you already have that build.

**Python:** see [python.md](python.md).

### Packages you build yourself

You can also **build the four packages of 0.2.0 on your machine** from source:

```bash
python3.12 -m venv .venv-py
.venv-py/bin/pip install maturin==1.16.0
bash scripts/package.sh
```

The first two lines are for the Python wheel. The build also needs Node 24.16 or later with npm, and a network connection. The packages land in `target/package/dist/`, with their hashes in `SHA256SUMS`.

Then, from your own project, install what you need, putting the repository's path in place of `/path/to/tastir`. The Python and command line file names below are the macOS ones; yours are in `target/package/dist/`:

| Package | Install |
|---|---|
| The core for JavaScript | `npm install /path/to/tastir/target/package/dist/tastir-core-0.2.0.tgz` |
| The probe | `npm install /path/to/tastir/target/package/dist/tastir-probe-0.2.0.tgz` |
| Python | `pip install /path/to/tastir/target/package/dist/tastir-0.2.0-cp310-abi3-macosx_11_0_arm64.whl` |
| Command line | `tar -xzf /path/to/tastir/target/package/dist/tastir-0.2.0-aarch64-apple-darwin.tar.gz`, then put the unpacked directory on your `PATH` |

## Reference

- [Data formats and schemas](../../formats/README.md) (in Arabic): scene, contract, findings, intent, plan report.
- [Capability matrix](../../capabilities.en.md): what is stable, what is experimental, what is not in 0.2.
- [Glossary](../../glossary.md) (Arabic terms with their English names).
