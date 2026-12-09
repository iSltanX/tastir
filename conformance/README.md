# حزمة المطابقة v0 (Lutea conformance suite)

حالات (مدخل ← مخرج متوقع) يجتازها **أي** تنفيذ لـLutea، ومشغّل واحد يكلّم التنفيذ بميثاق لا يعرف لغته ([ADR-0004](../docs/adr/0004-scene-format-and-conformance-suite.md)). ولها ثلاثة تنفيذات: المرجع `oracle/` (Python، مستقل عن شيفرة Rust)، والنواة Rust أصليةً (`lutea conformance-impl`)، والنواة نفسها مبنيةً إلى wasm32 تحت Node (`tools/conformance-wasm.mjs`). وإجابات الأصلي وwasm32 تُقارَن بايتًا ببايت على الحزمة كلها.

## المحتوى

| المسار | ما فيه |
|---|---|
| `cases/<kind>/<case-id>.json` | الحالات، ملف لكل حالة (746 حالة في ستة أنواع) |
| `documents/` | مستندات Scene وContract صالحة تستعملها حالات `check`، وكلها يتحقق منها `lutea validate` |
| `fonts/` | ثمانية خطوط (SIL OFL 1.1)، منها خطان متغيران، ونصوص ترخيصها وبصماتها ومصادرها: انظر `fonts/README.md` |
| `corpus/typeset.json` | مدخل المولّد لأنواع P1.1: نصوص عربية وفارسية وأردية ولاتينية، ومدوّنات الحبر (مكتوب يدويًّا، ومطابق لثوابت `typeset::metrics` باختبار) |
| `case.schema.json` | مخطط JSON Schema مكتوب يدويًّا لملف الحالة |
| `run.py` | المشغّل (المكتبة القياسية وحدها) |
| `impls/broken.py` | تنفيذ خاطئ عمدًا، يثبت أن المشغّل يرفض ما يجب رفضه |
| `generate.py` | مولّد الحالات من الأرشيف البحثي (للقراءة فقط)، يقارن كل متوقَّع نصي بتنفيذ Rust |
| `../tools/conformance-wasm.mjs` | مشغّل Node لوحدة wasm32: يقرأ الخطوط ويمرّر بايتاتها، ويتكلم الميثاق نفسه |

## صيغة الحالة

```json
{
  "id": "mt-t000-f0",
  "kind": "measure-text",
  "scripts": ["Arab"],
  "source": "research/decisive/d1-kernel-parity/corpus.json#t000-f0",
  "input": {"font": "conformance/fonts/IBMPlexSansArabic-Regular.otf", "text": "حفظ"},
  "expected": {
    "glyphs": [[727, 2, 787, 0, 0, 0], [794, 1, 442, 0, 0, 0], [622, 0, 634, 0, 0, 0]],
    "advance": 1863, "ink": [50, 0, 1843, 740], "control": [50, 0, 1843, 740]
  },
  "tolerance": {"ink": {"value": 1e-06, "unit": "font-unit", "reason": "..."}, "control": {"...": "..."}},
  "annotations": {"cross_checked_against": "..."}
}
```

(الملفات الفعلية مكتوبة بـ`indent=2`، وهنا اختُصرت للقراءة. والعناقيد في المثال 2 و1 و0 لأن الترتيب بصري: أول حرف منطقي آخر الصفوف.)

- `id` يطابق اسم الملف، وفريد في الحزمة كلها. وبادئته من النوع: `mt-` و`ip-` و`ck-`.
- `scripts`: كتابات النص بأكواد ISO 15924. تُصنَّف الحروف بكتلة Unicode: الكتل العربية (ومنها الأرقام الهندية والأشكال التقديمية) `Arab`، والحروف اللاتينية والأرقام ASCII `Latn`، وعلامات الترقيم لا تُحسب. وحالة `check` الموسومة `["Arab","Latn"]` تَعُدّ تحت الكتابتين.
- `input`: ما يُرسل إلى التنفيذ. وفي الأنواع النصية حقل اختياري `variations`: موضع الخط المتغير **بقيم المستخدم** (قيم `fvar`، كما في `font-variation-settings`)، مثل `{"wght": 700}`. التنفيذ يطبّعه مع `avar` إلى إحداثيات 2.14 كما تشترط مواصفة OpenType، ويرسم المخططات عندها. ومحور لا يملكه الخط خطأ. وأي كائن بالشكل `{"$ref": "<مسار نسبي إلى جذر المستودع>"}` يستبدله المشغّل بمحتوى ذلك المستند قبل الإرسال. ومسارات الخطوط نسبية إلى جذر المستودع، والتنفيذ يُشغَّل وعمله الحالي الجذر.
- `expected`: الناتج المتوقع. وكل حقل بلا مدخل في `tolerance` يُقارَن **تطابقًا تامًّا**.
- `tolerance`: لكل حقل `{value, unit, reason}`، والسبب إلزامي. المقارنة `|expected - actual| <= value` لكل رقم في الحقل.
- `source`: الملف البحثي (والمفتاح) الذي جاءت منه الحالة. و`annotations`: بيانات حرة (للمرايا `mirror_of`، وللتحدّيات `truth_issue` و`override` و`lang` و`family` لبوابة V0).

## الأنواع الستة

### `measure-text` (379 حالة = 204 من مدوّنة D1 + 175 من المدوّنة الموسّعة)

الـ204: 68 نصًّا × 3 خطوط كما في D1. والـ175 (P1.1): 19 نصًّا عربيًّا وفارسيًّا وأرديًّا (`x000`–`x018`) على خمس نسخ خطوط عربية (Plex العربي، وNoto العربي بالموضع الافتراضي وبـ`wght` 700 وبـ`wght` 900 مع `wdth` 62.5، وAmiri)، و10 نصوص لاتينية (`x019`–`x028`) على ثماني نسخ (Plex اللاتيني، وNoto Sans، وNoto Serif، وSource Sans Pro، وRoboto Flex بالافتراضي وبـ`wght` 700 وبـ`opsz` 144 مع `wght` 1000، وAmiri). ومنها نص فيه حرف خارج المستوى الأساسي (U+1F600) لتثبيت العناقيد بنقاط الشيفرة. والحبر يختلف عن صندوق التحكم في 27 حالة من الـ379 (كانت حالة واحدة من 204).

المدخل `{font, text}`. المخرج: `glyphs` (`[glyph_id, cluster, x_advance, y_advance, x_offset, y_offset]` بترتيب بصري، والعنقود **نقاط شيفرة** لا بايتات UTF-8)، و`advance` المجموع، و`ink` حدود المخطط الدقيقة `[x0,y0,x1,y1]`، و`control` حدود نقاط التحكم، كلها بوحدات تصميم الخط (y لأعلى) وأصل القلم على خط الأساس. `null` للنص بلا مخطط.

التسامح: `ink` و`control` بـ1e-6 وحدة خط في الموضع الافتراضي. السبب: أقصى فرق بين Rust وHarfBuzz+fontTools في D1 هو 4.5e-13، والمولّد قاس 1.8e-12 على هذه الحالات. وفي موضع غير افتراضي لخط متغير 1e-3 وحدة خط: النواة (skrifa بنمط رسم HarfBuzz، بلا تقريب FreeType للإزاحات إلى وحدات صحيحة) تجمع إزاحات `gvar` بـf32، وfontTools بـf64، والمولّد قاس 3.4e-4 على أقصى تقدير (وصفرًا عند أطراف المحاور). والمصفوفة `glyphs` و`advance` تامّة في الحالين.

### `ink-prediction` (144 حالة = أزرار D2)

المدخل `{font, text, font_size, units_per_em, origin}`: حجم الخط بـCSS px، و`origin` نقطة بداية القلم على خط الأساس (CSS px، y لأسفل) وهي الطرف الأيسر البصري للسطر. المخرج `{ink: [x0,y0,x1,y1]}` بـCSS px: الحبر المتنبَّأ به تحليليًّا (تشكيل HarfBuzz ثم حدود المخطط، ثم `origin + قيمة × font_size / units_per_em`).

المتوقع **ليس مخرج المرجع**: هو حواف الحبر **المقيسة على صورة Chromium** (`page@4x.png`، عتبة سطوع 128، DPR 4) كما يقيسها `analyze.py` في D2. فالحالة تختبر التنبؤ في مقابل الرسم الحقيقي. التسامح 0.75 CSS px لكل حافة. السبب: أقصى خطأ حافة في D2 هو 0.62px و95% منها دون 0.55px (macOS وChromium 159).

### `glyph-bounds` (79 حالة: 27 حرفًا من Plex العربي و52 من Noto العربي)

المدخل `{font, glyph_id}`، والمخرج `{ink, control}` لحرف واحد عند أصله، بوحدات الخط. الحالات هي الحروف التي **يخرج صندوق تحكمها عن حبرها بأكثر من نصف وحدة** على حافة ما، من `glyph_bounds` في D1 (حتى 9.9 وحدة في Plex و8.8 في Noto). فمن يخلط `control` بـ`ink` يسقط فيها كلها، والتنفيذ الخاطئ عمدًا يثبت ذلك (79/79). المتوقع من المرجع، ومقارَن بمخرج D1 ومخرج Rust. التسامح 1e-6.

### `mark-split` (55 حالة: 40 عربية و15 لاتينية)

المدخل `{font, text, variations?}`، والمخرج `{base_ink, marks_ink}`: حبر الحروف التي لا يصنّفها جدول GDEF حركات، وحبر ما يصنّفه حركات (الفئة 3)، بوحدات الخط وبعد التشكيل (النص مخزن واحد كما في `measure-text`). `null` لما لا حبر له. النصوص: مدوّنة الحركات المتراكبة العربية (عشرة نصوص) على أربع نسخ خطوط، وثلاثة نصوص لاتينية (منها حركات مركّبة بلا شكل مسبق) على خمسة خطوط.

### `script-ink` (23 حالة: 15 عربية و8 لاتينية)

المدخل `{font, variations?, texts}`، والمخرج إحصاءات حبر الكتابة على المدوّنة ومقاييس الخط المقيسة، بوحدات الخط وبطرق مسمّاة (`crates/lutea-core/src/typeset/metrics.rs`):

| الحقل | الطريقة |
|---|---|
| `ink_ascent`، `ink_descent` | `corpus-ink/v1`: أعلى `y1` وأدنى `y0` لحبر كل حرف مشكَّل في كل نص، بالحركات المتراكبة |
| `arabic_body` | `arabic-body/v1`: نطاق `[y0, y1]` لحبر السين الوسطى (حروف العنقود 1 من تشكيل U+0640 U+0633 U+0640)، أو `null` |
| `x_height` | `x-height/v1`: أعلى حبر حرف `x` من `cmap` بلا تشكيل، أو `null` |
| `cap_height` | `cap-height/v1`: أعلى حبر حرف `H`، أو `null` |

المدوّنات أربع (`ink_corpora` في `corpus/typeset.json`): الحركات المتراكبة العربية (شدة مع حركة، وتنوين، وحركات فوق الألف واللام والكاف والطاء، وهمزة وفوقها مدّ) والفارسية والأردية على خمس نسخ عربية، واللاتينية على ثماني نسخ. والمرجع يشكّل كل نص مخزنًا واحدًا، والنواة تقطّعه أولًا ثم تشكّل كل مجرى؛ ويتساويان لأن نصوص المدوّنات أحادية الكتابة.

### `check` (66 حالة = 33 LTR + 33 مرآة RTL)

المدخل `{scene, contract}`. واتجاه **الحاوية** يُقرأ من الإطار الجذر في المشهد (`frames[root].direction`، وهو إلزامي فيه)، لا من اتجاه نص العنصر. و`annotations.direction` في ملف الحالة لحساب أزواج المرايا وحدها. المخرج `{findings: [{rule, element, status}]}` والحالة `violation` أو `pass` أو `abstain`. حالات الحالة فقط، بلا قيم قيست ولا توصيات.

القواعد المنفَّذة في v0 من الحزمة (وما عداها يُحذف من المخرج، والمشغّل لا يقارن إلا أنواع القواعد المذكورة في `expected.rule_types`):

- أعضاء الدور: `select.elements` فقط. اختيار بـCSS يجعل التنفيذ يردّ `unsupported`.
- `align-edge` على شبكة (`target: grid`, `lines: column-start`, `geometry: layout`, `edge: inline-start`): القيمة المقيسة موضع حافة بداية السطر المنطقي نسبةً إلى `extent` الإطار الجذر (LTR: `x0 - extent.x0`، RTL: `extent.x1 - x1`). المسموح `margin_inline_start + k·(column_width + gutter)` لـ`k` من 0 إلى `columns-1`. المخالفة إن كان أصغر `|مقيس - مسموح| > tolerance.value`. **اتجاه الحاوية هو الذي يحدد الحافة المنطقية لا اتجاه نص العنصر.**
- `size-in-tokens` للخاصية `font-size`: المقيس `font_size` لأول مجرى نصي للعنصر. المسموح اتحاد قيم الرموز (px) وقيم كل سلّم مذكور (modular: `base·ratio^k` لـ`k` من `min_step` إلى `max_step` ثم التقريب إن أُعلن؛ explicit: القيم).
- هندسة ناقصة أو `{"unknown": ...}` ← `abstain`. وعنصر مغطّى باستثناء في `exceptions` لتلك القاعدة ← `abstain`.

**العيّنات الثلاث** (`ck-research-{clean,drift,alternate}-{ltr,rtl}`): مشاهد `examples/research` مع عقد القالب (نسخ حرفية في `documents/`). المتوقع: `clean` و`alternate` بلا مخالفة، و`drift` ثلاث مخالفات بالضبط: `grid.panels/panel-1` و`grid.masthead/title` و`type.sizes/label-2`. والمتوقع مأخوذ من الحقيقة الأرضية `fixtures/truth.json` لا من المرجع.

**الحالات الثلاثون** (`ck-challenge-<lang>-<family>-<delta>-{ltr,rtl}`): من `fixtures/challenge.json` ومشاهدها المقيسة `results/challenges.json`. مشاهدها صناديق `.mark` فقط (القواعد واللوحات الأربع وخط التذييل) بلا نص، فعقدها `challenge.contract.json` مختصر بالدور `panel` وقاعدة `grid.panels` وشبكة القالب (تسامح 0.5px). المتوقع يتبع **دلالة العقد** لا وسم النية:

| العائلة | المتوقع للوحة `panel-1` |
|---|---|
| `normal` (إزاحة `delta`) | `pass` إن `delta = 0`، و`violation` وإلا (الإزاحات 1 و2 و4 و8 أكبر من 0.5) |
| `legal-exception` | `override = delta`. إن كان `override > 0` فالمصمّم **أعلن** الإزاحة مقصودة: عقد `challenge-exception.contract.json` فيه `exceptions` لـ`grid.panels/panel-1` بسبب مكتوب، والمتوقع `abstain`. وإن كان `override = 0` فلا استثناء، والمتوقع `pass` |
| `unannotated-exception` | الإزاحة نفسها بلا إعلان (`override = 0`) فلا استثناء في العقد، والمتوقع كـ`normal` (`violation` للإزاحة). ووسم البحث `truth_issue: false` لأنها مقصودة في الحقيقة، فتبقى تحت `annotations` لبوابة V0: هنا يخطئ أي مدقِّق لا يعرف النية |

**تفسير `override`:** في `experiments/challenges.py` تُحسب `override = delta` لعائلة `legal-exception` فقط (وصفر لغيرها)، و`truth_issue = (family == 'normal' and delta != 0)`. فقرأتُها: «قيمة الإزاحة التي أعلن المصمّم أنها مقصودة». ولم أحتج قيمتها العددية في العقد: الاستثناء في الصيغة يغطي العنصر كله لا مقدارًا. وقيمتها محفوظة في `annotations.override`. وإن أُريد لاحقًا استثناء مقيَّد بمقدار فهو تغيير في الصيغة، لم أُجرِه.

**المرايا:** لكل حالة LTR حالة RTL (`-rtl`) بـ`annotations.mirror_of` يشير إلى أصلها. المشهد المعكوس: كل مستطيل `x0' = ext.x0 + ext.x1 - x1` و`x1' = ext.x0 + ext.x1 - x0` على `extent` الإطار الجذر، و`direction` كل عنصر كما هو، والعقد نفسه، **والمتوقع مطابق حرفيًّا**. والمشغّل يتحقق من هذا الاقتران ويفشل إن انكسر. ملاحظة صادقة: شبكة القالب متناظرة ولوحاتها بعرض العمود، فمرايا التحدّيات الثلاثين لا تميّز تنفيذًا يتجاهل اتجاه الحاوية؛ الذي يميّزه مرايا العيّنات الثلاث (عناصر الصدارة بعروض مختلفة). جرّبتُ ذلك: تنفيذ أعمى للاتجاه يفشل في الثلاث بالضبط.

## الميثاق (JSON Lines)

عملية واحدة للتنفيذ في التشغيل كله. يقرأ سطرًا JSON من stdin ويكتب سطرًا في stdout:

```
-> {"kind": "capabilities"}
<- {"kinds": ["measure-text", "ink-prediction", "glyph-bounds", "mark-split", "script-ink", "check"]}
-> {"id": "mt-t000-f0", "kind": "measure-text", "input": {...}}
<- {"id": "mt-t000-f0", "output": {...}}
<- {"id": "...", "unsupported": "<السبب>"}     (حالة لا يدعمها التنفيذ: ليست فشلًا)
<- {"id": "...", "error": "<الرسالة>"}         (انهيار: يُعدّ فشلًا)
```

الأنواع التي لا يعلنها `capabilities` تُعدّ «skipped» ولا تُرسل. والتنفيذ الذي يموت أو يتأخر أكثر من `--timeout` (120 ثانية افتراضيًّا) فشل لتلك الحالة، وتُعدّ بقية الحالات «skipped».

## التشغيل

```bash
# المرجع Python (من جذر المستودع). -I يعزل البيئة؛ المجلد oracle هو نقطة الدخول:
python3 conformance/run.py --impl "python3 -I oracle"
# أو كوحدة:  --impl "PYTHONPATH=oracle python3 -m lutea_oracle"
python3 conformance/run.py --impl "python3 -I oracle" --kind check
python3 conformance/run.py --impl "python3 -I oracle" --case 'ck-challenge-ar-*'
python3 conformance/run.py --impl "python3 -I conformance/impls/broken.py"   # يجب أن يفشل (الخروج 1)
# النواة Rust أصليةً، ثم مبنيةً إلى wasm32 تحت Node، وكل منهما يسجّل إجاباته حرفيًّا (--record):
cargo build --release -p lutea-cli
cargo build --release -p lutea-wasm --target wasm32-unknown-unknown
python3 conformance/run.py --impl "target/release/lutea conformance-impl" --record /tmp/native.jsonl
python3 conformance/run.py --impl "node tools/conformance-wasm.mjs target/wasm32-unknown-unknown/release/lutea_wasm.wasm" --record /tmp/wasm.jsonl
cmp /tmp/native.jsonl /tmp/wasm.jsonl                                         # بايتًا ببايت
bash scripts/conformance.sh                                                   # الحزمة كلها (PYTHON=... لتحديد المفسّر)
```

كلمات `NAME=value` في بداية `--impl` متغيرات بيئة للتنفيذ. المرجع يحتاج `pip install -r oracle/requirements.txt` (`uharfbuzz==0.57.0` و`fonttools==4.69.1`). والمشغّل نفسه لا يحتاج شيئًا.

**الخروج:** 1 عند أي فشل أو `error` أو ملف حالة معيب أو اقتران مرآة مكسور أو خرق قاعدة العدد العربي؛ و0 وإلا. وغير المدعوم والمتخطّى يُعرضان ولا يُفشلان.

## قاعدة العدد العربي (Arabic Bench)

الحالة «عربية» إن ضمّت `scripts` الكتابة `Arab`، و«لاتينية» إن ضمّت `Latn` (والمختلطة تُحسب في الاثنتين). والقاعدة: في **كل نوع** عدد العربية ≥ عدد اللاتينية، ولكل حالة LTR من `check` مرآة RTL بالمتوقع نفسه. والمشغّل يطبع `Arabic cases passed X/Y` (المنفَّذة في هذا التشغيل) وعدد كل نوع، ويفشل إن خُرقت القاعدة على الحزمة كلها (لا على ما اخترتَه بـ`--kind`). والأعداد الحالية: measure-text 215 مقابل 164، ink-prediction 96 مقابل 48، glyph-bounds 79 مقابل 0، mark-split 40 مقابل 15، script-ink 15 مقابل 8، check 36 مقابل 36.

## كيف وُلّدت الحالات

`research/.venv/bin/python conformance/generate.py` (يقرأ الأرشيف البحثي للقراءة فقط ويكتب `cases/` و`documents/` و`fonts/`؛ حتمي: لا مسارات مطلقة ولا أزمنة). و`--check` يولّد في مجلد مؤقت ويقارن بلا إعادة كتابة. والأرشيف يُقرأ من `research/` أو من المجلد الذي يسمّيه `LUTEA_RESEARCH_ROOT` (شجرة عمل git بلا أرشيف). وكل متوقَّع نصي من المرجع **يُقارَن إلزاميًّا بتنفيذ Rust** (`lutea conformance-impl`، يبنيه المولّد، أو الأمر في `LUTEA_RUST_IMPL`): يفشل المولّد إن اختلفت الحروف أو التقدّم، أو زاد فرق رقم على تسامح حالته، ويطبع أسوأ فرق لكل نوع وتسامح.

| النوع | المصدر | المتوقع من |
|---|---|---|
| measure-text (D1) | `research/decisive/d1-kernel-parity/corpus.json` | المرجع، **مع مقارنة إلزامية** بمخرج Rust في `results/native.json` (العناقيد من بايتات UTF-8 إلى نقاط شيفرة؛ يفشل المولّد إن اختلف `glyphs` أو `advance` أو فرق الحبر/التحكم > 1e-6)، وبتنفيذ Rust الحالي |
| measure-text (الموسّعة)، mark-split، script-ink | `corpus/typeset.json` | المرجع، مع مقارنة إلزامية بتنفيذ Rust الحالي |
| glyph-bounds | `glyph_bounds` في `results/native.json` (D1) | المرجع، مع مقارنة إلزامية بمخرج D1 وبتنفيذ Rust الحالي |
| ink-prediction | `research/decisive/d2-arabic-ink-in-browser/results/{probe.json,page@4x.png}` | حواف الحبر المقيسة على صورة Chromium |
| check (عيّنات) | `examples/research/*` و`research/archive/visual-geometry/fixtures/truth.json` | الحقيقة الأرضية للانجراف المحقون |
| check (تحدّيات) | `fixtures/challenge.json` و`results/challenges.json` | دلالة العقد من وسوم البحث |

الحزمة مرتبطة بالأرشيف في التوليد فقط؛ تشغيل المشغّل لا يحتاجه.

## ما لم تحسمه الصيغة (مقترحات لم أنفّذها)

1. **اتجاه الحاوية** (حُسم): أضافه المنسّق إلى الصيغة حقلًا `direction` في `Frame`، إلزاميًّا في الإطار الجذر، وصار المرجع يقرؤه من المشهد بدل مدخل الحالة.
2. **حقل `uri` في مشاهد التحدّيات** يصف الملف الأصلي والتعديل الذي طُبّق في المتصفح نصًّا حرًّا، لأن `Scene.source` لا يحمل غير `uri` و`sha256` (وهذا لا يطابق بصمة ملف معدَّل في الذاكرة، فحُذفت).
