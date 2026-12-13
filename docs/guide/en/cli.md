# The `tastir` command line

English · [العربية](../ar/cli.md) · [Guide index](README.md)

**Run the examples from the repository root** after [building from source](README.md#install-from-source). They write into `build/`, which Git ignores:

```bash
mkdir -p build
```

## Commands

| Command | What it does | Needs a browser? |
|---|---|---|
| [`validate`](#validate) | Validates a document: its structure against its schema, its meaning against its rules | No |
| [`check`](#check) | Checks a scene against a contract | No |
| [`plan`](#plan) | Plans a contract from an intent and a profile | No |
| [`measure`](#measure) | Renders a page and writes its scene | Yes |
| [`repair`](#repair) | Edits a copy of a page, measures it again, and judges the edit | Yes |
| [`verify`](#verify) | Compares two scenes of one document, before and after an edit | No |
| [`mcp`](mcp.md) | MCP server on standard input and output | For the `measure` and `repair` tools |
| `schema` | Writes the JSON Schemas (`--out`) or verifies them (`--check`) | No |

Running `tastir` with no arguments prints the help, including a section that names what is experimental.

**Exit codes:**

| Code | Meaning |
|---|---|
| 0 | Success. `check` found no violation, `repair` or `verify` accepted the edit, `plan` found no infeasible constraint |
| 1 | Something was rejected: a violation, an invalid document in `validate`, a rejected edit, or an infeasible constraint |
| 2 | Usage or input error, including an invalid document given to `check` |

The code stays the same when the reader closes the output early, as in `tastir check … | head`.

**And `measure` judges nothing,** so it never exits 1: it exits 0 with a valid scene, and **2** when measuring itself fails (the page or the fragment is missing, the browser or the probe did not run, or the scene it built is not valid).

## validate

Reads a Tastir document and validates it.

```bash
tastir validate examples/research/drift.scene.json examples/research/template.contract.json
```

```text
ok examples/research/drift.scene.json (tastir.scene/0.2)
ok examples/research/template.contract.json (tastir.contract/0.3)
```

## check

Evaluates a contract on a scene. Every finding is a `violation`, a `pass`, or an `abstain` with a named reason (the evidence is not enough for a verdict).

This example scene has three deviations planted on purpose:

```bash
tastir check examples/research/drift.scene.json examples/research/template.contract.json > build/findings.json
```

On standard error, with exit code 1:

```text
check: 3 violation, 17 pass, 0 abstain
```

One of the violations in `build/findings.json`, abridged:

```json
{
  "rule": "grid.panels",
  "rule_type": "align-edge",
  "elements": ["panel-1"],
  "geometry": "layout",
  "edge": "inline-start",
  "outcome": {
    "status": "violation",
    "measured": {"value": 212.0, "unit": "css-px"},
    "expected": {"kind": "one-of", "values": [48.0, 208.0, 368.0, 528.0], "unit": "css-px"},
    "delta": {"value": 4.0, "unit": "css-px"},
    "tolerance": {"value": 0.5, "unit": "css-px"}
  }
}
```

`panel-1` starts at 212px; the nearest grid line is at 208px. The other two violations are `grid.masthead` on `title` (off by 8px) and `type.sizes` on `label-2` (off by 2px).

> **Experimental:** the 0.5px tolerance in the rules of the bundled profiles is an assumption that has not been calibrated yet. You can change it in your contract.

**Options:**

| Option | Effect |
|---|---|
| `--format json\|sarif` | Output format, `json` by default. [About SARIF](outputs.md#sarif) |
| `--annotate out.svg` | Draws an annotated SVG from the scene's geometry |
| `--background page.png` | Puts the page screenshot behind the annotations |
| `--tokens tokens.json` | Imports DTCG 2025.10 tokens into the contract first. Repeatable |
| `--max-bytes n\|agent` | [Output budget for what is printed](outputs.md#output-budget---max-bytes) |

## plan

Plans from an intent (`tastir.intent/0.1`) under a domain profile (`tastir.profile/0.1`): type scale, grid, rhythm, spacing, line height, and cross-script harmonization if the intent declares a target for it. The output is a plan report holding a contract, and every value in that contract has a **derivation**: its inputs, what was measured in the font, and the named method.

```bash
tastir plan demos/mp-intent-to-page/intent.json --profile examples/profiles/ui.profile.json \
  --out build/plan.json --contract build/contract.json
```

```text
plan: 20 planned, 0 unplanned; feasibility: 15 feasible, 0 infeasible, 0 abstain
```

- `--out` writes the whole report; `--contract` writes the contract alone, ready for `check`.
- Fonts the intent names with `file` are read relative to the intent file's directory.
- The body line height in this example is 40px: the highest and lowest ink of Amiri's stacked-mark corpus, plus 1px clearance, rounded up to the rhythm.

### When a constraint is infeasible

```bash
tastir plan examples/intent/ui-bilingual.intent.json --profile examples/profiles/ui.profile.json > build/plan-ui.json
```

```text
plan: 20 planned, 0 unplanned; feasibility: 13 feasible, 2 infeasible, 0 abstain
```

Exit code 1. The reason is in `feasibility`: at its harmonized size the Latin text drops to 9.33px in body copy and 7.58px in labels, under the declared 12px minimum (`below-minimum`).

> **Experimental:** cross-script harmonization has no default target, and its factor is not a recommendation. Whether the planned line heights look right has not been tested with readers.

### When a sample is too long

A content sample in the intent is measured up to **4096 code points**. A longer one is neither measured nor truncated: what would have been computed from it stays unplanned with `sample-too-long`, and what depends on an unplanned value stays unplanned with `depends-on-unplanned`. This is what happens to the demo intent (`demos/mp-intent-to-page/intent.json`) when its first sample is lengthened to 4999 code points:

```text
plan: 12 planned, 8 unplanned; feasibility: 7 feasible, 0 infeasible, 8 abstain
```

```json
{
  "kind": "harmonization",
  "id": "harmonization",
  "reason": "sample-too-long",
  "missing": [{"intent": "/content/0/text"}],
  "detail": "the content sample /content/0/text holds 4999 code points, over the limit of 4096 a sample may hold to be measured; it was not measured (shorten it, or split it into samples)"
}
```

**The exit code here is 0**, because nothing is infeasible. In a script, check `summary.unplanned` and `summary.abstain` as well.

## measure

Renders the page in Chromium through the [probe](probe.md), then the core adds what the browser does not know: the ink of every glyph, computed from the font file after shaping. The output is the **scene** (`tastir.scene/0.2`): what the browser drew, kept as numbers.

```bash
tastir measure demos/mp-intent-to-page/page.html --viewport 1280x1100 --dpr 2 \
  --screenshot "build/page@2x.png" --out build/scene.json
```

Then check it against the contract planned above:

```bash
tastir check build/scene.json build/contract.json \
  --annotate build/page.svg --background "build/page@2x.png" > build/page.findings.json
```

```text
check: 0 violation, 11 pass, 0 abstain
```

| Option | Effect |
|---|---|
| `--viewport WxH` · `--dpr n` | Viewport and device pixel ratio. Defaults: 1280×800 and 1 |
| `--screenshot f.png` | Screenshot of the viewport |
| `--system-fonts` | Resolves system fonts to files so their ink can be computed. Slower |
| `--fragment f.json` | Builds the scene from a probe fragment, without a browser |
| `--max-bytes n\|agent` | Output budget for what is printed. The `--out` file is always whole |

Anything that cannot be computed stays in the scene as an explicit *unknown* with its reason, and the command prints it as a note on standard error.

**Where it finds the probe:** `measure` and `repair` look for it in this order, and run the first one they find with `node`:

1. The path in `TASTIR_PROBE`, if you set it.
2. The `@tastir/probe` package in the `node_modules` of the working directory or of a directory above it (`npm install @tastir/probe`).
3. The `tastir-probe` command on `PATH` (`npm install --global @tastir/probe`).
4. `probe/src/cli.ts` under the working directory, in a checkout of the repository.

So you need `TASTIR_PROBE` only for a probe somewhere else. If the command finds none, it says how to install it.

## repair

Applies an edit to a **copy** of the page, measures the copy, compares the two scenes, and accepts the edit or rejects it. No repair counts without a new measurement.

The example is two Arabic buttons in a row. Copy the page and its font into `build/` first:

```bash
mkdir -p build/repair/pages build/fonts
cp conformance/repair/pages/buttons-ar.html build/repair/pages/
cp conformance/fonts/IBMPlexSansArabic-Regular.otf build/fonts/
tastir measure build/repair/pages/buttons-ar.html --out build/before.scene.json
```

### A rejected edit

Enlarging the first label widens its button, which pushes the second one:

```bash
tastir repair build/repair/pages/buttons-ar.html \
  --element "#save > span" --property font-size --value 24px --report build/refused.json
```

```text
repair: REJECTED -> …/build/repair/pages/buttons-ar.repaired.html (not a repair: sibling-moved)
```

The rejected copy stays on disk for inspection and the report says `output.is_a_repair: false`. The original page was not touched.

### An accepted edit

The ink of the Arabic word "حفظ" (Save) is not vertically centred in its button, even though the browser centred its box. Ask for the **ink** to be centred:

```bash
tastir repair build/repair/pages/buttons-ar.html \
  --center "#save > span" --in "#save" --axis block --target ink --tolerance 0.25 \
  --report build/accepted.json --after-scene build/after.scene.json
```

```text
repair: accepted -> …/build/repair/pages/buttons-ar.repaired.html
```

The ink was 0.92px off centre; after re-measurement it is 0.014px off. The edit is `position: relative; top: 0.92px` on the label alone, and nothing else moved.

> **Experimental:** which target centres Arabic text (`ink`, `box` or `baseline`) is your call. There is no default until it has been tested with readers.

**Ways to ask for an edit:**

| Way | Syntax |
|---|---|
| Explicit edit | `--element <id> --property <p> --value <v>` |
| Centring | `--center <id> [--in <container>] --axis block\|inline --target ink\|box\|baseline --tolerance <px>` |
| Request file | `--request request.json` (`tastir.repair-request/0.1`), for example `demos/m2-slides/badges.request.json` |

**An explicit edit is one CSS declaration:** one property of one element. A value that holds `;`, `{` or `}`, or a bracket or quote that does not close, is refused before anything is measured. To change two properties, ask for two edits.

**Centring an element in its own box** (`--in` naming the element itself, or its `container` in a request file) is refused before anything is measured. Moving the element moves its box with its text, so the deviation inside the box does not change. Give an explicit edit that moves the text inside the box instead (`padding`, say), which is checked against the objective, as the badge request `demos/m2-slides/badges.request.json` does.

**Rejection reasons** include `sibling-moved` (another element moved), `wrap-changed` (text now breaks differently), `new-clip` (something is now clipped), `unverifiable` (the edit resized or restyled a rotated or vertical text, and its effect there cannot be read), `objective-not-met` (the objective is still outside its tolerance) and `no-effect` (the edit changed nothing).

**Where the copy goes:** beside the page, as `<page>.repaired.html`. If you send it to another directory with `--out`, relative URLs in the page (fonts, images) resolve from the new directory, may fail to load, and get the edit rejected. The report's notes say so.

**The page itself is overwritten** only with `--in-place`, only after the edit is accepted, and the original is kept as `<page>.orig`.

## verify

Compares two scenes of one document: what moved, what got better, what changed as a side effect. Name what you meant to move with `--target`; otherwise its movement counts as a side effect.

```bash
tastir verify build/before.scene.json build/after.scene.json --target "#save > span" > build/verify.json
```

```text
verify: accepted: 1 element(s) changed, 0 side effect(s); objectives improved 0, worsened 0, unchanged 0, unknown 0
```

The objective counts are zero because we passed none (`--objectives`).
