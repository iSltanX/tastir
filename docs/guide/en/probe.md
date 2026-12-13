# The probe: `@tastir/probe`

English · [العربية](../ar/probe.md) · [Guide index](README.md)

It opens an HTML page in Chromium and writes down what the browser knows about it: boxes, text lines, baselines, computed styles, and the font file that drew each piece of text. The output is a *probe fragment* (`tastir.probe-fragment/0.1`).

**It computes no ink and does no shaping.** The core does that when it builds a scene from the fragment.

**You rarely run it yourself:** [`tastir measure`](cli.md#measure) runs it and builds the scene in one command.

## It needs a browser

Node 24.16 or later, and Chromium headless shell build 1255, the one its only dependency (`playwright-core` 1.65.2) expects. `--chrome` names another browser, but only the build above has been tested.

## From source

Once, from the repository root:

```bash
npm --prefix probe ci
mkdir -p build
```

Then:

```bash
node probe/src/cli.ts demos/mp-intent-to-page/page.html --viewport 1280x1100 --dpr 2 --out build/fragment.json
```

```text
probe: 11 elements, 2 web font file(s) -> build/fragment.json
```

The core builds the scene from the fragment, without a browser:

```bash
tastir measure --fragment build/fragment.json --out build/scene.json
```

Web font bytes are saved in `build/fragment.fonts/`, and the core reads them from there.

`measure` in [`@tastir/core`](npm-core.md#measuring-from-a-probe-fragment) and in [Python](python.md#measuring-from-a-probe-fragment) builds the scene from the fragment too.

## Options

| Option | Meaning |
|---|---|
| `--out <file>` | Fragment file. Standard output by default |
| `--viewport WxH` · `--dpr n` | Viewport and device pixel ratio. Defaults: 1280×800 and 1 |
| `--fonts-dir <dir>` · `--no-fonts` | Where to save web fonts, or do not save them |
| `--no-system-fonts` | Do not resolve system fonts to files. Faster |
| `--screenshot <png>` | Screenshot taken before the probe touches the page |
| `--settle <ms>` | Wait after load |
| `--chrome <path>` | Another browser |

## What to know

- **It does not guess:** what it cannot read is written as an explicit *unknown* with its reason, not as zero.
- **A web font that failed to load** produces a warning per face, which `tastir measure` prints. One example: a `<base>` that comes after the stylesheet, so Chromium never loads its fonts; the probe then measures the fallback font that was actually drawn.
- **It does not read** `iframe` content, shadow DOM, `::before` and `::after` text, or the text of form fields (`input`, `textarea` and `select`). Lines of rotated or vertical text are unknown.
- **Text ink is given only where the font and the browser agree.** The core compares the place of every letter with the browser's, within half a pixel. What CSS changes and Tastir does not model leaves the ink unknown, and a note says why: `letter-spacing` on Latin text, `text-transform`, `font-feature-settings`, and a bold or an italic the font file does not have, which the browser synthesises. `justify`, `word-spacing` and `zoom` are measured.
- **On Linux** the probe turns font hinting off in Chromium, so letters land where they do on macOS and Windows. A visitor's browser on Linux may place them a few pixels away, if its system rounds letter advances to whole pixels.
- **System font resolution** has only been tried on macOS.
- **Chromium runs with its sandbox.** Where the environment cannot give it one (a Docker container without privileges, or Ubuntu 23.10 and later), measuring fails and says so. `TASTIR_PROBE_NO_SANDBOX=1` turns the sandbox off, for a page you trust or where something else isolates the browser, and every run then says it is off. `tastir measure`, `tastir repair` and the MCP server pass the variable on to the probe.

Details, including the fragment format, are in [`probe/README.md`](../../../probe/README.md) (in Arabic).

## The package

In your project:

```bash
npm install @tastir/probe
```

To build it from the repository instead, run this at the repository root:

```bash
bash scripts/package.sh --only probe
```

Then in your project, with the repository's path in place of `/path/to/tastir`:

```bash
npm install /path/to/tastir/target/package/dist/tastir-probe-0.2.0.tgz
```

The package neither contains a browser nor downloads one on install, so download it yourself:

```bash
npx playwright-core@1.65.2 install chromium-headless-shell
```

```bash
npx tastir-probe page.html --out fragment.json
```

The command line finds this package by itself, and measures and repairs pages with it, when you run it from your project directory or one below it ([where it looks](cli.md#measure)). To run it from anywhere else, name the package's script, from your project directory:

```bash
export TASTIR_PROBE="$PWD/node_modules/@tastir/probe/dist/cli.js"
```
