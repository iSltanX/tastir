# R1 — هدف التوسيط العربي

أي هدف توسيط يراه القرّاء العرب منتصفًا في زر: **حبر** التسمية (`ink`)، أم **نطاق الأسنان وخط الأساس** (`band`)، أم **الصندوق** الذي يوسّطه المتصفح (`box`)؟ تحسم ف-3 (`docs/charter.md` §12) وشرط مراجعة ADR-0005.

> **الحالة (2026-12-10): كل ما يسبق الجمع جاهز، ولم يُجمع شيء.** التسجيل المسبق مسودة تنتظر اعتماد سلطان، والتطبيق يرفض كل جلسة بشرية حتى يُفتح الجمع في `app/collection.js`. **وكل رقم هنا عن «مشاركين» محاكاة بمراقبين اصطناعيين**، لا بيانات.

## المحتوى

| المسار | ما فيه |
|---|---|
| [`PREREGISTRATION.md`](PREREGISTRATION.md) | التسجيل المسبق: الفرضيات، والمثيرات، وQUEST+، والقياس، والتحليل، وقاعدة القرار وهوامشها، والاستبعاد، وحجم العينة، وسياسة الانحراف |
| [`RECRUITMENT-ETHICS.md`](RECRUITMENT-ETHICS.md) | من يُقبل، والوقت، وإجراء الجلسة، والأخلاقيات، وأين تُحفظ البيانات وما يُستثنى من التتبع، وما يحتاج قرار سلطان |
| `r1/stimuli.py` | **مولّد المثيرات:** صفحة أزرار D2 حقيقية تقيسها `lutea measure`، ومنها الأهداف لكل تسمية وخط، ومخطط كل تسمية مسارًا يطابق حبر النواة |
| `stimuli/` | مخرجاته الحتمية: `measure-page.html`، و`stimuli.json` (48 خلية والشريط، والثماني المختارة للتجربة)، و`preview.html` (كل زر بمواضع الأهداف الثلاثة) |
| `r1/normal.py`، `r1/questplus.py`، `r1/golden.py` | QUEST+ المرجعي، ودالة التوزيع الطبيعي المشتركة مع التطبيق، والمتجهات الذهبية (`golden/`) |
| `r1/protocol.py`، `r1/appdata.py` | أرقام البروتوكول في مكان واحد، وحزمة بيانات التطبيق `app/r1-data.js` |
| `app/` | **تطبيق التجربة:** صفحة عربية بلا شبكة تعمل من `file://` في Chromium. المواصفة [`app/SPEC.md`](app/SPEC.md)، والتشغيل [`app/README.md`](app/README.md) |
| `r1/simulate.py`، `simulation/` | **المحاكاة:** تقارب QUEST+ وقوة قاعدة القرار، موسومة محاكاة |
| `r1/analysis.py` | **التحليل المسجّل مسبقًا**، مختبر على المحاكاة وحدها |
| `tests/` | اختبارات Python، وملف جلسة محاكاة صدّره التطبيق (`tests/fixtures/`)، والمشغّل `run.sh` |
| `data/` | مكان البيانات الخام لاحقًا (خارج التتبع)، انظر [`data/README.md`](data/README.md) |

## إعادة الإنتاج

البيئة: `research/.venv` (numpy وscipy وfontTools: `bash research/env/setup.sh`)، وNode 24، وللمولّد واختبار التطبيق الطرفي: `cargo build --release --locked -p lutea-cli`، و`npm --prefix probe ci`، وChromium headless shell بناء 1255.

```bash
bash research/r1/tests/run.sh
```

```bash
bash research/r1/tests/run.sh --browser
```

الأول يتحقق من المتجهات الذهبية وحزمة التطبيق ويشغّل اختبارات Python وJavaScript (ومنها جلسة محاكاة كاملة في Chromium). والثاني يعيد توليد المثيرات من `lutea measure` ويقارنها بايتًا ببايت.

وكل مرحلة وحدها، من `research/r1/`:

```bash
../.venv/bin/python -I r1/stimuli.py
```

```bash
../.venv/bin/python -m r1.appdata
```

```bash
../.venv/bin/python -m r1.golden
```

```bash
../.venv/bin/python -m r1.simulate --reps 100 --out simulation/results
```

المحاكاة نحو ساعة على نواة واحدة. والتحليل بعد الجمع في [`data/README.md`](data/README.md).

## كيف يُستعمل Lutea هنا (بلا تعديل في النواة)

- `lutea measure` على `stimuli/measure-page.html`: صندوق كل زر، وخط أساسه في Chromium (هدف `box`)، وحبر تسميته التحليلي (`ink`)، ونطاق أسنان خطه (`arabic_body`، هدف `band`)، وحروفه المشكَّلة.
- `lutea conformance-impl` بنوع `outline-moments`: مركز مساحة كل تسمية (`mass`، استكشافي).
- fontTools يحوّل أرقام الحروف إلى مخططات فقط، والمولّد يتحقق أن حدود المخطط تساوي حبر النواة ضمن 10⁻⁶px.
