# Tastir from Python

English · [العربية](../ar/python.md) · [Guide index](README.md)

The `tastir` module calls the same code as the command line and the MCP server. Pass documents as JSON text or as Python objects; you get back the document the command line would print, except that the command line also records the paths of the files it read (`uri`).

**It runs no browser:** the [probe](probe.md) reads the page, then `measure` builds the scene from the fragment. See [measuring from a probe fragment](#measuring-from-a-probe-fragment).

## Install

```bash
pip install tastir
```

The wheel is built for four platforms: macOS (arm64), Linux (x86_64 and aarch64, with glibc 2.28 or later) and Windows (x86_64). There is no source distribution, so it does not install on an Intel Mac, on Windows on arm64, or on musl Linux.

## Install from source

From the repository root:

```bash
python3.12 -m venv .venv-py
.venv-py/bin/pip install maturin==1.16.0
VIRTUAL_ENV=$PWD/.venv-py PATH=$PWD/.venv-py/bin:$PATH \
  maturin develop --release --locked -m crates/tastir-py/Cargo.toml
```

The build uses the `abi3` stable ABI and declares Python 3.10 and later; it has been tested with 3.12 only, on all four platforms.

To install it into another environment, build the wheel and install that: [packages you build yourself](README.md#packages-you-build-yourself).

## Example

Save as `build/demo.py` (create the directory with `mkdir -p build`) and run it from the repository root with `.venv-py/bin/python build/demo.py`:

```python
from pathlib import Path

import tastir

scene = Path("examples/research/drift.scene.json").read_text(encoding="utf-8")
contract = Path("examples/research/template.contract.json").read_text(encoding="utf-8")

findings = tastir.check(scene, contract, as_object=True)
print(findings["summary"])
for f in findings["findings"]:
    if f["outcome"]["status"] == "violation":
        delta = f["outcome"]["delta"]
        print(f["rule"], f["elements"][0], delta["value"], delta["unit"])

short = tastir.check(scene, contract, max_bytes=3000, as_object=True)
print(short["format"], short["budget"]["omitted"][0]["omitted"], "omitted")

sarif = tastir.check(scene, contract, format="sarif", as_object=True)
print("SARIF", sarif["version"], len(sarif["runs"][0]["results"]), "results")

intent_path = Path("demos/mp-intent-to-page/intent.json")
profile = Path("examples/profiles/ui.profile.json").read_text(encoding="utf-8")
report = tastir.plan(intent_path.read_text(encoding="utf-8"), profile,
                    base=intent_path.parent, as_object=True)
print(report["summary"])
print(report["contract"]["tokens"]["line-height.body"]["$value"])

word = tastir.measure_text("conformance/fonts/IBMPlexSansArabic-Regular.otf", "حفظ", as_object=True)
print(word["advance"], word["ink"])
```

Output:

```text
{'violation': 3, 'pass': 17, 'abstain': 0}
grid.panels panel-1 4.0 css-px
grid.masthead title 8.0 css-px
type.sizes label-2 2.0 css-px
tastir.truncated/0.1 19 omitted
SARIF 2.1.0 20 results
{'planned': 20, 'unplanned': 0, 'feasible': 15, 'infeasible': 0, 'abstain': 0}
{'value': 40.0, 'unit': 'px'}
1863 [50.0, 0.0, 1843.0, 740.0]
```

## Measuring from a probe fragment

The module runs no browser, so a page is measured in two steps, then checked:

1. **The probe measures the page in Chromium.** It writes a probe fragment (`tastir.probe-fragment/0.1`) and saves the web font bytes in a directory beside it ([the probe](probe.md#the-package)):

   ```bash
   npx tastir-probe page.html --out fragment.json
   ```

2. **`measure` turns the fragment into a scene** with the bytes of the fonts that drew the page. It is the scene `tastir measure` writes from the same fragment and the same fonts.
3. **`check` checks it** against a contract.

```python
from pathlib import Path
import tastir

fragment = Path("fragment.json").read_text(encoding="utf-8")
# The probe saved the page's web fonts beside the fragment, as <sha256>.<ext>.
fonts = sorted(Path("fragment.fonts").iterdir())
scene = tastir.measure(fragment, fonts)
findings = tastir.check(scene, Path("contract.json").read_text(encoding="utf-8"), as_object=True)
print(findings["summary"])
```

- **Fonts are matched by fingerprint:** the fragment names each font by the SHA-256 of its bytes. Give every font in `fonts`, in any order, as its bytes (`bytes`) or the path of its file. The probe saved the web fonts in `fragment.fonts/`; a system font is at the path the fragment records for it (`file.path`).
- **A missing font is an error:** if you did not give a font the fragment names, `measure` raises a `ValueError` that names it: its id, its family and its fingerprint. With `allow_missing_fonts=True` it builds the scene anyway, and the ink of that font's text is unknown, with the reason `font-file-unavailable`.
- **`with_notes=True`** returns a pair `(scene, notes)`: the scene, and what could not be computed in it and why.

## Functions

| Function | Returns |
|---|---|
| `validate(document)`: a scene, a contract, findings, an intent, a profile or a plan report | `{format, valid, issues}` |
| `check(scene, contract, tokens=None, *, format="json", max_bytes=0)` | Findings, or SARIF with `format="sarif"` |
| `plan(intent, profile, *, base=None, max_bytes=0)` | The plan report. `base` is the directory the intent's fonts are read from |
| `verify(before, after, targets=None, objectives=None, tolerance=None, *, max_bytes=0)` | The verification report for two scenes |
| `measure(fragment, fonts=None, *, allow_missing_fonts=False, with_notes=False, max_bytes=0)` | The scene built from a probe fragment. `fonts` holds font bytes or file paths. |
| `measure_text(font, text, variations=None)` | Shaped glyphs, advance, ink box and control box, in font units. `font` is a file path |
| `truncate(document, max_bytes)` | The document cut to the budget |

- **All of them accept `as_object=True`** to return a Python object instead of JSON text.
- **Tokens a contract has no place for** (colours, for example) are left out by `check` without a word, because its answer is the findings alone. The command line and the MCP server say what was left out and why. A rule that names such a token is an error everywhere.
- **`truncate`** returns a document that fits whole but written anew: indented, with its keys in alphabetical order.
- **`max_bytes=0`** (the default) means no limit. `tastir.AGENT_MAX_BYTES` is the declared agent budget: 32768.
- **An unusable document** raises `ValueError` with the reason. For example, `tastir.check("{}", contract)`:

  ```text
  ValueError: scene: not a Tastir document: no `format` string
  ```

- **`tastir.__version__`** is the core version.

> **Experimental**, as on every surface: cross-script harmonization in `plan`, whether the planned line heights look right, and the 0.5px tolerance in the bundled profiles. See the [capability matrix](../../capabilities.en.md).

`help(tastir)` documents each function.
