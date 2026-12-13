# تسطير (Tastir) من Python

[English](../en/python.md) · العربية · [فهرس الدليل](README.md)

الوحدة `tastir` تستدعي الشيفرة نفسها التي يستدعيها سطر الأوامر وخادم MCP. تعطيها المستندات نصوص JSON أو كائنات Python، فتعيد المستند الذي يطبعه سطر الأوامر، إلا أن سطر الأوامر يسجّل معه مسارات الملفات التي قرأها (`uri`).

**ولا تشغّل متصفحًا:** يقرأ [المسبار](probe.md) الصفحة، ثم تبني `measure` بيانات المشهد من قراءته: [القياس من قراءة المسبار](#القياس-من-قراءة-المسبار).

## التثبيت

```bash
pip install tastir
```

العجلة لأربع منصات: macOS (arm64)، وLinux (x86_64 وaarch64، بـglibc 2.28 فأحدث)، وWindows (x86_64). ولا حزمة مصدر لها (sdist)، فلا تُثبَّت على Mac بمعالج Intel، ولا على Windows بمعالج arm64، ولا على Linux بـmusl.

## التثبيت من المصدر

من جذر المستودع:

```bash
python3.12 -m venv .venv-py
.venv-py/bin/pip install maturin==1.16.0
VIRTUAL_ENV=$PWD/.venv-py PATH=$PWD/.venv-py/bin:$PATH \
  maturin develop --release --locked -m crates/tastir-py/Cargo.toml
```

البناء بواجهة `abi3` يعلن Python 3.10 فأحدث، والتجربة على 3.12 وحده، على المنصات الأربع.

ولتثبيتها في بيئة أخرى، ابنِ العجلة ثم ثبّتها: [حزم تبنيها بنفسك](README.md#حزم-تبنيها-بنفسك).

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

## القياس من قراءة المسبار

الوحدة لا تشغّل متصفحًا، فتُقاس الصفحة في خطوتين، ثم تُفحص:

1. **يقيس المسبار الصفحة في Chromium**، ويكتب قراءته (`tastir.probe-fragment/0.1`)، ويحفظ بايتات خطوط الويب في مجلد بجانبها ([المسبار](probe.md#الحزمة)):

   ```bash
   npx tastir-probe page.html --out fragment.json
   ```

2. **تحوّل `measure` قراءة المسبار إلى بيانات المشهد** ببايتات الخطوط التي رسمت الصفحة. وهي بيانات المشهد التي يكتبها `tastir measure` من القراءة نفسها والخطوط نفسها.
3. **تفحصها `check`** بالعقد.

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

- **الخطوط تُعرف ببصماتها:** تسمّي القراءة كل خط ببصمة SHA-256 لبايتاته. فأعطِ `fonts` كل خط، بأي ترتيب: بايتاته (`bytes`)، أو مسار ملفه. وخطوط الويب حفظها المسبار في `fragment.fonts/`، وخط النظام في المسار الذي تسجّله له القراءة (`file.path`).
- **الخط الغائب خطأ:** إن لم تعطِ `fonts` خطًّا تسمّيه القراءة، رفعت `measure` الخطأ `ValueError` وسمّته: معرّفه، وعائلته، وبصمته. وبـ`allow_missing_fonts=True` تبني بيانات المشهد مع ذلك، ويبقى حبر النص المرسوم به مجهولًا بالسبب `font-file-unavailable`.
- **وبـ`with_notes=True`** تعيد زوجًا `(scene, notes)`: بيانات المشهد، وما لم يُحسب فيها وسببه.

## الدوال

| الدالة | تعيد |
|---|---|
| `validate(document)`: بيانات مشهد، أو عقد، أو نتائج، أو مواصفات تصميم، أو ملف مجال، أو تقرير تخطيط | `{format, valid, issues}` |
| `check(scene, contract, tokens=None, *, format="json", max_bytes=0)` | النتائج، أو SARIF بـ`format="sarif"` |
| `plan(intent, profile, *, base=None, max_bytes=0)` | تقرير التخطيط. و`base` المجلد الذي تُقرأ منه خطوط المواصفات |
| `verify(before, after, targets=None, objectives=None, tolerance=None, *, max_bytes=0)` | تقرير التثبّت من التعديل بمقارنة بيانات مشهدين |
| `measure(fragment, fonts=None, *, allow_missing_fonts=False, with_notes=False, max_bytes=0)` | بيانات المشهد من قراءة المسبار. و`fonts` بايتات الخطوط أو مسارات ملفاتها. |
| `measure_text(font, text, variations=None)` | الحروف المشكَّلة، والتقدّم، وصندوقي الحبر والتحكم، بوحدات الخط. و`font` مسار ملف |
| `truncate(document, max_bytes)` | المستند مقصَّرًا إلى السقف |

- **كلها تقبل `as_object=True`** فتعيد كائن Python بدل نص JSON.
- **رموز التصميم التي لا مكان لها في العقد** (كالألوان) تتركها `check` ولا تذكرها، لأن جوابها النتائج وحدها. وسطر الأوامر وخادم MCP يذكران ما تُرك وسببه. والقاعدة التي تسمّي رمزًا متروكًا خطأ في كل الأحوال.
- **`truncate`** تعيد المستند الذي يسعه السقف كاملًا، مكتوبًا من جديد: بأسطر ومسافات، ومفاتيحه مرتّبة أبجديًّا.
- **`max_bytes=0`** (الافتراضي) بلا سقف. و`tastir.AGENT_MAX_BYTES` هو السقف المعلن للوكلاء: 32768.
- **المستند غير الصالح** يرفع `ValueError` برسالة تذكر السبب. مثلًا `tastir.check("{}", contract)`:

  ```text
  ValueError: scene: not a Tastir document: no `format` string
  ```

- **`tastir.__version__`** نسخة النواة.

> **تجريبي:** كما في الطرق الأخرى: المواءمة بين الكتابتين في `plan` (ضبط حجم اللاتيني بالنسبة إلى العربي بمطابقة مقياس مسمّى من حبرهما)، وملاءمة ارتفاع السطر المخطَّط للعين، وهامش السماح 0.5px في ملفات المجالات المرفقة. [المصفوفة](../../capabilities.md).

ووصف كل دالة في `help(tastir)`.
