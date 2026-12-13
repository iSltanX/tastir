# Capability matrix: what is stable, what is experimental, what is not in 0.2

English · [العربية](capabilities.md)

> The matrix describes what version 0.2.0 contains, following [ADR-0019](adr/0019-product-readiness-apart-from-extended-validation.md).

| Status | Meaning |
|---|---|
| **Stable** | Established by computation and measurement: the conformance suite and its independent oracle, an automated gate, or a test |
| **Experimental** | Rests on a perceptual judgement or a metric not yet calibrated with people. The research track calibrates it |
| **Not in 0.2** | Not built, or waiting on research before it is built |

**No default where nothing has been settled:** what no experiment has decided stays a choice the user declares, with no recommendation.

## Platforms

Packages are built for four targets: **macOS (arm64), Linux (x86_64 and aarch64) and Windows (x86_64)**. On 2026-12-10, on commit `c7d571d`, these passed on GitHub Actions:

| Run | What ran | Where |
|---|---|---|
| `48575177989` | `scripts/ci.sh`: formatting, clippy, tests, the wasm32 build, schemas, licences | macOS 15 (arm64), Ubuntu 24.04 (x86_64), Windows Server 2025 (x86_64) |
| `48575177989` | The conformance suite (`scripts/conformance.sh`) and the probe's unit tests | Ubuntu 24.04 (x86_64) |
| `48575176484` | The four packages built and installed outside the repository (`scripts/package-verify.sh`): the conformance suite (953 cases, all 623 Arabic ones passing) through the binary, `@tastir/core` and the Python wheel, and `measure` and `repair` through the installed probe | All four targets. The conformance answers are byte-identical across them |

The conformance suite has grown since: on commit `695d690`, on 2026-12-11, it passed on macOS (arm64) with **1006 cases of nine kinds**, 664 of them Arabic, and byte-identical answers from the native core, wasm32, MCP and Python. On the launch commit `8c6b71a`, on 2026-12-11, GitHub Actions passed CI on macOS, Linux and Windows, and built, installed and verified the packages on all four targets, measuring and repairing with the installed probe, its sandbox on.

**In 0.2.0:** on commit `b3123b1`, on 2026-12-13, the packages were built, installed and verified on all four targets (run `49071641387`), and passed **1043 cases of nine kinds**, 684 of them Arabic. The two measured pages got the same verdict on every platform, and `scripts/ink-gate.sh` passed on all four: in 40 texts, all the ink given is within 0.55px of Chromium's raster.

**Not tested outside macOS:**

- **The local gates do not run on Actions, except `scripts/ink-gate.sh`:** measurement accuracy on the test buttons (M1), the comparison of 301 pages with the browser's rendering ([ADR-0025](adr/0025-ink-only-where-the-browser-put-it.md), in Arabic), the M2, MP, PP.2 and PP.3 gates, the repair acceptance, the adversarial probe pages and `scripts/surface-verify.sh`. Their figures below all come from **macOS (arm64) with Chromium 159.0.8154.6**.
- **The MCP tool timeout on Windows** is untested.
- **System font resolution** has only been tried on macOS.
- **Byte-for-byte reproducible builds** have been checked on macOS only.

On every platform, the Python wheel has been tested with 3.12 only.

## How to read the evidence

| Reference | What it is | How to repeat it |
|---|---|---|
| Conformance: `<kind>` (count) | Cases in [`conformance/cases/`](../conformance/README.md), passed by the Python oracle and the core. The native core, wasm32, MCP and Python give byte-identical answers. 1043 cases in total; all 684 Arabic ones pass, on macOS on 2026-12-13 | `bash scripts/conformance.sh`. Needs a Python with `oracle/requirements.txt` (named in `PYTHON`), Node, and a maturin environment in `.venv-py`, without which the Python comparison is skipped |
| Gate | An acceptance script in `scripts/` | Needs the browser; some also need the local research archive |
| Test | A test file or function in `crates/` | `cargo test --workspace` |
| V0, V1, VP, R1, R2, R3 | Gates and experiments of the research track, all of which need human participants | [Roadmap](roadmap.md#المسار-البحثي-الموسّع-بعد-الإصدار-01) (in Arabic) |

On 2026-12-10 the M1, M2, MP, PP.2 and PP.3 gates, the repair acceptance and the probe tests passed on commit `2b3f871`, and the conformance suite passed on it and again on `590ce91`, after the packages landed. On 2026-12-11 all of them passed again on `87e6850`, along with `scripts/surface-verify.sh`, with the same figures as in the tables below. The last run of `scripts/package-verify.sh` on all four targets is run `48575176484` above. On the launch commit `8c6b71a`, on 2026-12-11, GitHub Actions passed CI on macOS, Linux and Windows, and built, installed and verified the packages on all four targets, measuring and repairing with the installed probe, its sandbox on.

## Measurement and the scene

| Capability | Status | Evidence | Limits |
|---|---|---|---|
| Scene from HTML (the probe in Chromium, then `tastir measure`) | **Stable** | `scripts/m1-gate.sh`: ink edge error against Chromium's raster over 576 edges of the test buttons has a 0.08px median and a 0.55px 95th percentile. `scripts/probe.sh`: 74/74 adversarial probe tests. `scripts/ink-gate.sh`: 40 texts set by CSS in as many ways, 30 of them with Arabic; all the ink given is within 0.55px of Chromium's raster, and what is not modelled is unknown. Conformance: `fragment-scene` (58), building the scene from a probe fragment | Does not read `iframe`, shadow DOM or generated content; lines of rotated or vertical text are unknown. The ink of a text is unknown where the font does not agree with the browser's placement: `letter-spacing` on Latin text, `text-transform`, font features, a synthesised bold or italic, joining across an element ([ADR-0025](adr/0025-ink-only-where-the-browser-put-it.md), in Arabic). Ink is the outlines of the letters alone, without underline, shadow or stroke, and includes what is clipped or hidden. Chromium runs with its sandbox, so measuring fails where there is none until `TASTIR_PROBE_NO_SANDBOX=1` turns it off explicitly ([`probe/README.md`](../probe/README.md)) |
| Web fonts, including those loaded through `<base>` | **Stable** | Probe pages `base-fonts` and `base-late`, in `scripts/probe.sh` | A font the browser did not load is warned about, and its file is not measured |
| Analytic ink after shaping, mark separation, script ink statistics | **Stable** | Conformance: `measure-text` (379), `glyph-bounds` (79), `mark-split` (55), `script-ink` (23), `ink-prediction` (144, against Chromium's raster within 0.75px) | — |
| Geometry and predicates (logical edges, alignment, centring, moments) | **Stable** | Conformance: `outline-moments` (49). Property tests for mirroring, translation and scaling in `crates/tastir-core/src/logical.rs`, `geom/` and `measure/` | — |

## Checking

| Capability | Status | Evidence | Limits |
|---|---|---|---|
| Checking against a declared contract: six rules, three outcomes | **Stable** | Conformance: `check` (166, of which 96 contain Arabic and 84 Latin; every LTR case has an RTL mirror). `scripts/m2-gate.sh` | What is stable is the verdict mechanism. For its precision on real templates, see the next row |
| Precision of the rules on real templates (false alarms, misses) | **Experimental** | Not measured. The V0 validity gate settles it ([roadmap](roadmap.md#v0--بوابة-الصلاحية)) | — |
| The 0.5px tolerance in the bundled profiles' rules | **Experimental** | An uncalibrated assumption (ا-2), for V0 to settle | Change it in your contract |
| Centring on a named target: `box`, `ink` or `baseline` | **Stable** | Conformance: the `ck-center-*` cases, on Arabic and Latin buttons whose ink was measured on Chromium's raster | — |
| Which target centres Arabic text | **Experimental** | **No default** until the R1 reader experiment | You declare it |
| Importing DTCG 2025.10 tokens (`--tokens`) | **Stable** | Tests in `crates/tastir-core/src/dtcg.rs` | Not in the conformance suite |
| Annotated SVG (`--annotate`) | **Stable** | Produced in `scripts/m2-gate.sh` and `scripts/mp-gate.sh` | No test compares the drawing with a reference image |
| Whether the check loop helps agents | **Experimental** | Not measured. The V1 value gate settles it | — |

## Verification and repair

| Capability | Status | Evidence | Limits |
|---|---|---|---|
| Verification by re-measurement, with side effect detection (`verify`) | **Stable** | Tests in `crates/tastir-core/src/verify.rs`. `scripts/m2-repair.sh`: 11 cases (7 rejections, 4 acceptances), all judged as expected | An edit that resizes or restyles a rotated or vertical text is rejected (`unverifiable`), since its lines are unknown. Paint order is not checked: an element that comes to lie over another without moving is not seen |
| Repair on explicit request (`repair`) | **Stable** | [ADR-0007](adr/0007-no-repair-without-remeasurement.md). `scripts/m2-repair.sh`: after repairing to the `ink` target with a 0.75px tolerance, button labels fall within it on the new raster, 96/96 Arabic and 48/48 Latin | Local CSS edits in HTML only |
| Automatic repair without a request | **Not in 0.2** | [ADR-0019](adr/0019-product-readiness-apart-from-extended-validation.md): waits for a rule that passes the precision gate (V0) | — |
| `propose`: inferring a draft contract from a page | **Not in 0.2** | ADR-0019: depends on the R2 research track | — |

## Planning

| Capability | Status | Evidence | Limits |
|---|---|---|---|
| Intent, profile, a derivation for every value, feasibility findings | **Stable** | [ADR-0016](adr/0016-intent-profile-derivation.md). Conformance: `plan` (90, of which 74 contain Arabic and 58 Latin). `scripts/mp-gate.sh` | — |
| Sample length limit (4096 code points), abstaining with `sample-too-long` | **Stable** | `crates/tastir-surface/tests/plan_limits.rs` and 12 `pl-sample-*` conformance cases. [ADR-0020](adr/0020-sample-limit-and-tool-timeout.md) | The limit is per sample, not on the number of samples |
| Type scale with pixel-aware rounding, and the `opsz` axis | **Stable** | [ADR-0017](adr/0017-typographic-planning.md) §1, `plan` conformance | — |
| Line height free of ink collisions | **Stable** within what was measured | `scripts/pp2-gate.sh`: no pair of lines collides at the planned height on the test corpus at 16px, for the characters the font covers | One pair in a subset build of Roboto Flex collides at every height: its characters are not in the font, so the browser draws them with a system font. Characters the font has no glyph for are left out, and the plan reports how much of the advance the font covers in a `coverage` fact; below half, the line height is not planned |
| Whether the planned line heights look right | **Experimental** | Not tested with readers. VP settles it | For Arabic they come to about 2.0–2.25 of the font size in the test fonts |
| Cross-script harmonization | **Experimental** | [ADR-0017](adr/0017-typographic-planning.md) §3 and §8, and [ADR-0024](adr/0024-ink-area-v2.md) for the `ink-area` measure. R3 settles it | **No default target.** On Amiri the three targets give factors far apart: 0.38, 0.82 and 1.64. `ink-height` and `ink-area` are measured on the test corpus together with the content samples, or on the samples alone with `corpus: samples`. Characters the font has no glyph for are left out of the measure, and the plan reports how much of the advance the font covers; below half, the harmonization is not planned |
| Line length and line count estimates | **Stable**, with a stated error | `scripts/pp2-gate.sh`: 348 of 348 within one line, 345 exact | The stated error is one line |
| Integer grid solving; rhythm and spacing from a base unit | **Stable** | [ADR-0018](adr/0018-geometric-planning.md). `scripts/pp3-gate.sh`: 16 pages with no violation, and all 21 planted defects caught | — |
| Fractional grids (print layouts in millimetres) | **Not in 0.2** | ADR-0018 | — |

## Surfaces and outputs

| Surface | Status | Evidence | Limits |
|---|---|---|---|
| `tastir` command line ([guide](guide/en/cli.md)) | **Stable** | Conformance (native core) on all four platforms; the M2 and MP gates on macOS | On Linux the binary needs glibc 2.28 or later; tested on Ubuntu 24.04 |
| `tastir mcp` server ([guide](guide/en/mcp.md)) | **Stable** | Byte-identical conformance. `scripts/surface-verify.sh`: both official MCP clients (`@modelcontextprotocol/sdk` 1.32.2, `@modelcontextprotocol/client` 2.5.0), all six tools, all three protocol versions | — |
| MCP tool timeout (`--timeout`) | **Stable** | Tests `a_call_over_the_limit_…`, `a_subprocess_over_the_limit_is_killed` and `abandoned_workers_are_bounded` in `crates/tastir-cli/src/mcp.rs`. [ADR-0020](adr/0020-sample-limit-and-tool-timeout.md) | On Windows only the direct child is killed; untested |
| Python binding ([guide](guide/en/python.md)) | **Stable** | Byte-identical conformance | Runs no browser: it builds the scene from a probe fragment (`measure`). Tested on Python 3.12 only, though it declares 3.10 and later |
| The core on wasm32, and its package `@tastir/core` ([guide](guide/en/npm-core.md)) | **Stable** | Byte-identical conformance. `scripts/package-verify.sh`: the installed package passes all 953 cases identically to the command line in Node 24.16 and 26.14, and answers in Chromium 159 exactly as in Node. On macOS at `87e6850`, the installed package passed all 1003 cases in Node 26.14. On the launch commit `8c6b71a`, on 2026-12-11, GitHub Actions passed CI on macOS, Linux and Windows, and built, installed and verified the packages on all four targets, measuring and repairing with the installed probe, its sandbox on. | Runs no browser: it builds the scene from a probe fragment (`measure`) |
| SARIF 2.1.0 ([guide](guide/en/outputs.md#sarif)) | **Stable** | `scripts/surface-verify.sh`: whole and truncated output pass the OASIS 2.1.0 schema and Microsoft SARIF Multitool 5.10.0 | Two advisory warnings: `SARIF2005`, `SARIF2017` |
| Output budget `--max-bytes` ([guide](guide/en/outputs.md#output-budget---max-bytes)) | **Stable** | Tests in `crates/tastir-surface/src/budget.rs` | The contract in a plan report is never cut, so the output can exceed the limit, and says so |
| Packages: `@tastir/core`, `@tastir/probe`, the Python wheel, the command line binary, and the crates on crates.io ([install](guide/en/README.md#install-from-packages)) | **Stable** | `scripts/package.sh` builds them; `scripts/package-verify.sh` installs them outside the repository and compares: the wheel and the binary pass all 953 cases, and the installed probe's fragments match the repository probe's on its 17 pages (but for elapsed time); `tastir measure` and `repair` work with it. Passed on all four targets (run `48575176484`). On macOS at `87e6850`, the installed binary and wheel passed all 1003 cases. On the launch commit `8c6b71a`, on 2026-12-11, GitHub Actions passed CI on macOS, Linux and Windows, and built, installed and verified the packages on all four targets, measuring and repairing with the installed probe, its sandbox on. | The binary is neither code-signed nor notarized. On Linux: glibc 2.28 or later, tested on Ubuntu 24.04. `scripts/package.sh --only crates` rebuilds each of the four crates of crates.io from its packaged files; `package-verify.sh` does not install them |

## Not in 0.2

| Capability | When | Reference |
|---|---|---|
| SVG adapter, PDF adapter, cross-page consistency | A later release, as usage calls for it | [Roadmap, M3](roadmap.md#m3--التوسّع-بعد-الإصدار-01-بحسب-الاستعمال-adr-0019) |
| Profiles for identity, signage, packaging and data visualization (three ship: UI, slides, editorial) | A later release | Roadmap, M3 |
| A browser playground and a GitHub Action | A later release | Roadmap, M3 |
| `propose` and automatic repair | After the research track | ADR-0019 |

## Research track (after 0.1)

The methods, tools and pre-registrations for V0, R1 and R2, all drafts, are kept in `research/v0/`, `research/r1/` and `research/r2/`. **No human data has been collected yet.**
