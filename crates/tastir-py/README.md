# tastir (Python)

The Tastir core for Python ≥ 3.10: check a scene (the measured geometry of a page) against a declared contract, verify an edit, plan a typographic and geometric system from intent, and shape text with its analytic ink. Arabic is a first-class acceptance case. It is the engine of the `tastir` command line: given the same document texts, it answers byte for byte as the npm package `@tastir/core` does. (The command line also records the file paths it was given.)

## Install

Not published to PyPI yet. Install the wheel built by `scripts/package.sh`:

```bash
pip install ./tastir-0.1.0-cp310-abi3-macosx_11_0_arm64.whl
```

## Example

Run next to any font file named `font.ttf`:

```python
import tastir

# Shape an Arabic word: glyphs, advance and ink box, in font units.
word = tastir.measure_text("font.ttf", "مرحبا", as_object=True)
print(tastir.__version__, word["advance"], word["ink"])
```

The module also has `validate`, `check`, `verify`, `plan` and `truncate`; `help(tastir)` describes them. Measuring an HTML page needs the browser probe, `@tastir/probe` (Node, Chromium).

Documentation: the `docs/` directory of the Tastir repository.

## بالعربية

نواة تسطير (Tastir) لـPython: تفحص بيانات المشهد بعقد تصميم معلن، وتتثبّت من التعديل، وتخطّط نظامًا طباعيًّا وهندسيًّا من وصف التصميم المطلوب، وتشكّل النص وتحسب حبره. والعربية فيها معيار للقبول، وتخضع لمعايير الدقة نفسها التي تخضع لها اللاتينية. ولم تُنشر في PyPI بعد.

## License

MIT OR Apache-2.0. Notices of the code compiled into the extension are in `THIRD-PARTY-NOTICES.md`.
