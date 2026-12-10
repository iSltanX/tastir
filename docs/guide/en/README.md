# Tastir user guide

English · [العربية](../ar/README.md)

Tastir measures what a browser actually draws from an HTML page, checks it against a contract the designer declared, and plans a typographic and geometric system from an intent before the page is built. This guide shows how to use it from each surface.

> **Version 0.1 is not published yet.** Today you install from source. The package commands below are marked "after publication" and do not work yet.

## Pick a surface

| Surface | Use it for | Measures pages? | Page |
|---|---|---|---|
| `tastir` command line | Terminal, scripts, CI | Yes, through the probe | [cli.md](cli.md) |
| `tastir mcp` server | AI agents | Yes, through the probe | [mcp.md](mcp.md) |
| Python | Calling the core from Python | No. It checks a measured scene, and plans | [python.md](python.md) |
| npm `@tastir/core` (wasm32) | Node and the browser | No | [npm-core.md](npm-core.md) |
| `@tastir/probe` | Reading a page in Chromium | It reads the page; the core builds the scene | [probe.md](probe.md) |

SARIF output and the `--max-bytes` size budget are shared across surfaces: [outputs.md](outputs.md).

## The loop in four lines

1. **Plan:** `tastir plan` turns an intent (`intent.json`) into a contract in which every value has a derivation.
2. **Build** the page with the contract's values.
3. **Measure:** `tastir measure` renders the page in Chromium and writes the *scene*.
4. **Check:** `tastir check` judges the scene against the contract: violation, pass, or abstain.

For a violation the contract settles, `tastir repair` edits a **copy** of the page, measures it again, and accepts the edit or rejects it with a reason.

## Platforms

Tastir and its packages have been built and tested on **macOS (Apple silicon, arm64), Linux (x86_64 and aarch64) and Windows (x86_64)**, with Chromium 159.0.8154.6. The Linux binary and wheel need glibc 2.28 or later, and were tested on Ubuntu 24.04.

**Tried on macOS only:** measurement accuracy against the browser's rendering, the acceptance gates, and system font resolution. **The MCP tool timeout is untested on Windows.** The [capability matrix](../../capabilities.en.md#platforms) has the details.

The commands in this guide are written for macOS and Linux.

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

## Install from packages

Version 0.1.0 has four packages that **you build on your machine**. None is published to a registry.

```bash
python3.12 -m venv .venv-py
.venv-py/bin/pip install maturin==1.16.0
bash scripts/package.sh
```

The first two lines are for the Python wheel. The build also needs Node 24.16 or later with npm, and a network connection. The packages land in `target/package/dist/`, with their hashes in `SHA256SUMS`.

Then, from your own project, install what you need, putting the repository's path in place of `/path/to/tastir`. The Python and command line file names below are the macOS ones; yours are in `target/package/dist/`:

| Package | Install |
|---|---|
| The core for JavaScript | `npm install /path/to/tastir/target/package/dist/tastir-core-0.1.0.tgz` |
| The probe | `npm install /path/to/tastir/target/package/dist/tastir-probe-0.1.0.tgz` |
| Python | `pip install /path/to/tastir/target/package/dist/tastir-0.1.0-cp310-abi3-macosx_11_0_arm64.whl` |
| Command line | `tar -xzf /path/to/tastir/target/package/dist/tastir-0.1.0-aarch64-apple-darwin.tar.gz`, then put the unpacked directory on your `PATH` |

- **The binary is neither code-signed nor notarized by Apple.**
- **The Python wheel** declares 3.10 and later, and has been tested on 3.12 only.

### After publication

Once published, the commands will be `pip install tastir`, `npm install @tastir/core` and `npm install @tastir/probe`. **Do not run them today:** nothing is published and the names are not reserved, so whatever a registry serves under them is not Tastir.

## Reference

- [Data formats and schemas](../../formats/README.md) (in Arabic): scene, contract, findings, intent, plan report.
- [Capability matrix](../../capabilities.en.md): what is stable, what is experimental, what is not in 0.1.
- [Glossary](../../glossary.md) (Arabic terms with their English names).
