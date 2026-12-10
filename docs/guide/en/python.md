# Tastir from Python

English · [العربية](../ar/python.md) · [Guide index](README.md)

The `tastir` module calls the same code as the command line and the MCP server. Pass documents as JSON text or as Python objects; you get back the document the command line would print, except that the command line also records the paths of the files it read (`uri`).

**It does not measure pages.** Measuring needs a browser, so run [`tastir measure`](cli.md#measure) and check the scene from Python.

## Install from source

From the repository root:

```bash
python3.12 -m venv .venv-py
.venv-py/bin/pip install maturin==1.16.0
VIRTUAL_ENV=$PWD/.venv-py PATH=$PWD/.venv-py/bin:$PATH \
  maturin develop --release --locked -m crates/tastir-py/Cargo.toml
```

The build uses the `abi3` stable ABI and declares Python 3.10 and later; it has been tested with 3.12 only, on all four platforms.

To install it into another environment, build the wheel and install that: [install from packages](README.md#install-from-packages). **It is not on PyPI yet.**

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

## Functions

| Function | Returns |
|---|---|
| `validate(document)`: a scene, a contract, findings, an intent, a profile or a plan report | `{format, valid, issues}` |
| `check(scene, contract, tokens=None, *, format="json", max_bytes=0)` | Findings, or SARIF with `format="sarif"` |
| `plan(intent, profile, *, base=None, max_bytes=0)` | The plan report. `base` is the directory the intent's fonts are read from |
| `verify(before, after, targets=None, objectives=None, tolerance=None, *, max_bytes=0)` | The verification report for two scenes |
| `measure_text(font, text, variations=None)` | Shaped glyphs, advance, ink box and control box, in font units. `font` is a file path |
| `truncate(document, max_bytes)` | The document cut to the budget |

- **All of them accept `as_object=True`** to return a Python object instead of JSON text.
- **`max_bytes=0`** (the default) means no limit. `tastir.AGENT_MAX_BYTES` is the declared agent budget: 32768.
- **An unusable document** raises `ValueError` with the reason. For example, `tastir.check("{}", contract)`:

  ```text
  ValueError: scene: not a Tastir document: no `format` string
  ```

- **`tastir.__version__`** is the core version.

> **Experimental**, as on every surface: cross-script harmonization in `plan`, whether the planned line heights look right, and the 0.5px tolerance in the bundled profiles. See the [capability matrix](../../capabilities.en.md).

`help(tastir)` documents each function.
