# tastir (Python)

The Tastir core for Python 3.10 or later: check a scene (the measured geometry of a page) against a declared contract, verify an edit, plan a typographic and geometric system from intent, turn a probe fragment into a scene, and shape text with its analytic ink. Arabic is an acceptance criterion, held to the same accuracy standards as Latin. It is the engine of the `tastir` command line: given the same document texts, it answers byte for byte as the npm package `@tastir/core` does. (The command line also records the file paths it was given.)

## Install

```bash
pip install tastir
```

Wheels are built for macOS (arm64), Linux (x86_64 and aarch64, glibc 2.28 or later) and Windows (x86_64). There is no source distribution, so it does not install elsewhere. Tested on Python 3.12.

## Example

Run next to any font file named `font.ttf`:

```python
import tastir

# Shape an Arabic word: glyphs, advance and ink box, in font units.
word = tastir.measure_text("font.ttf", "مرحبا", as_object=True)
print(tastir.__version__, word["advance"], word["ink"])
```

## Measure and check a page

Python reads no page itself. The probe (`npm install @tastir/probe`, which needs Node and Chromium) reads it and writes a fragment, with the web fonts it drew in a `.fonts/` directory beside it:

```bash
npx tastir-probe page.html --out fragment.json --no-system-fonts
```

Then give `measure` the fragment and its fonts, as paths or bytes, and check the scene:

```python
from pathlib import Path
import tastir

fonts = sorted(Path("fragment.fonts").iterdir())
scene = tastir.measure(Path("fragment.json").read_text(), fonts)
print(tastir.check(scene, Path("contract.json").read_text()))
```

Fonts are matched to the fragment's faces by the SHA-256 of their bytes. A font the fragment names and you did not give raises `ValueError` naming it; `allow_missing_fonts=True` measures anyway and leaves the ink of its text unknown.

The module also has `validate`, `verify`, `plan` and `truncate`; `help(tastir)` describes them.

Documentation: the [Python guide](https://github.com/iSltanX/tastir/blob/v0.1.0/docs/guide/en/python.md) in the Tastir repository.

## بالعربية

نواة تسطير (Tastir) لـPython: تفحص بيانات المشهد بعقد تصميم معلن، وتتثبّت من التعديل، وتخطّط نظامًا طباعيًّا وهندسيًّا من وصف التصميم المطلوب، وتحوّل قراءة المسبار إلى بيانات المشهد، وتشكّل النص وتحسب حبره. والعربية فيها معيار للقبول، وتخضع لمعايير الدقة نفسها التي تخضع لها اللاتينية. والدليل العربي في [المستودع](https://github.com/iSltanX/tastir/blob/v0.1.0/docs/guide/ar/python.md).

## License

MIT OR Apache-2.0. Notices of the code compiled into the extension are in `THIRD-PARTY-NOTICES.md`.
