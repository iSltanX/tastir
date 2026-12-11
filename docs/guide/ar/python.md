# تسطير (Tastir) من Python

[English](../en/python.md) · العربية · [فهرس الدليل](README.md)

الوحدة `tastir` تستدعي الشيفرة نفسها التي يستدعيها سطر الأوامر وخادم MCP. تعطيها المستندات نصوص JSON أو كائنات Python، فتعيد المستند الذي يطبعه سطر الأوامر، إلا أن سطر الأوامر يسجّل معه مسارات الملفات التي قرأها (`uri`).

**ولا تقيس الصفحات:** القياس يحتاج متصفحًا، فقِس بـ[`tastir measure`](cli.md#measure) ثم افحص بيانات المشهد من Python.

## التثبيت من المصدر

من جذر المستودع:

```bash
python3.12 -m venv .venv-py
.venv-py/bin/pip install maturin==1.16.0
VIRTUAL_ENV=$PWD/.venv-py PATH=$PWD/.venv-py/bin:$PATH \
  maturin develop --release --locked -m crates/tastir-py/Cargo.toml
```

البناء بواجهة `abi3` يعلن Python 3.10 فأحدث، والتجربة على 3.12 وحده، على المنصات الأربع.

ولتثبيتها في بيئة أخرى، ابنِ العجلة ثم ثبّتها: [التثبيت من الحزم](README.md#التثبيت-من-الحزم). **ولم تُنشر في PyPI بعد.**

## مثال

احفظه باسم `build/demo.py` (أنشئ المجلد بـ`mkdir -p build`)، وشغّله من جذر المستودع بـ`.venv-py/bin/python build/demo.py`:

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

المخرج:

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

## الدوال

| الدالة | تعيد |
|---|---|
| `validate(document)`: بيانات مشهد، أو عقد، أو نتائج، أو مواصفات تصميم، أو ملف مجال، أو تقرير تخطيط | `{format, valid, issues}` |
| `check(scene, contract, tokens=None, *, format="json", max_bytes=0)` | النتائج، أو SARIF بـ`format="sarif"` |
| `plan(intent, profile, *, base=None, max_bytes=0)` | تقرير التخطيط. و`base` المجلد الذي تُقرأ منه خطوط المواصفات |
| `verify(before, after, targets=None, objectives=None, tolerance=None, *, max_bytes=0)` | تقرير التثبّت من التعديل بمقارنة بيانات مشهدين |
| `measure_text(font, text, variations=None)` | الحروف المشكَّلة، والتقدّم، وصندوقي الحبر والتحكم، بوحدات الخط. و`font` مسار ملف |
| `truncate(document, max_bytes)` | المستند مقصَّرًا إلى السقف |

- **كلها تقبل `as_object=True`** فتعيد كائن Python بدل نص JSON.
- **`max_bytes=0`** (الافتراضي) بلا سقف. و`tastir.AGENT_MAX_BYTES` هو السقف المعلن للوكلاء: 32768.
- **المستند غير الصالح** يرفع `ValueError` برسالة تذكر السبب. مثلًا `tastir.check("{}", contract)`:

  ```text
  ValueError: scene: not a Tastir document: no `format` string
  ```

- **`tastir.__version__`** نسخة النواة.

> **تجريبي:** كما في الطرق الأخرى: المواءمة بين الكتابتين في `plan` (ضبط حجم اللاتيني بالنسبة إلى العربي بمطابقة مقياس مسمّى من حبرهما)، وملاءمة ارتفاع السطر المخطَّط للعين، وهامش السماح 0.5px في ملفات المجالات المرفقة. [المصفوفة](../../capabilities.md).

ووصف كل دالة في `help(tastir)`.
