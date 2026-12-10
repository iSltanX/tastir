# أدوات الجمع لمسار R2

أدوات لجمع مدوّنة تمديد X1 وX2 في جولة لاحقة بعد موافقة سلطان. في هذه الجولة بُنيت واختُبرت على صفحات محلية فقط.

## ما لا تفعله

- **لا التقاط حي.** `capture.py` يرفض أي مدخل `http://` أو `https://` (رمز الخروج 2) قبل تشغيل أي متصفح، إلا مع `--allow-live`، وهذا الخيار لم يُجرَّب على أي عنوان حي.
- **لا وسوم مختلقة.** الاختبارات تصنع وسوم محاكاة في الذاكرة أو في مجلدات مؤقتة وتعلّمها `"simulated": true`. و`agreement.py` يرفضها بلا `--allow-simulated`.
- لا تثبيت حزم ولا تنزيل ولا طلب شبكة. الأدوات المستعملة: Python (المكتبة القياسية)، وNode، وثنائي `tastir`، والمسبار `probe/src/cli.ts`.

## التشغيل

```bash
# 1) الالتقاط (يتطلب node في PATH، ويقبل tastir بـ --tastir أو TASTIR_BIN، والافتراضي target/release/tastir من جذر المستودع)
python capture.py --out <corpus-dir> [--tastir PATH] [--probe PATH] [--viewport 1280x900] [--dpr 1]
                  [--settle MS] [--no-system-fonts] [--note TEXT] [--allow-live] <input>...
python capture.py --verify <corpus-dir>

# 2) مهام الوسم (محايدة: لا شيء من طرق R2)
python make_tasks.py <capture-dir | scene.json>... --out <tasks-dir> [--tol 0.5] [--near 3]

# 3) أداة الوسم: افتح label/index.html من file:// ثم حمّل ملف المهمة واللقطة، وصدّر JSON

# 4) الاتفاق بين مقيّمَين
python agreement.py <labels-A.json|dir> <labels-B.json|dir> --tasks <tasks-dir> --out agreement.json [--allow-simulated]
```

رموز خروج `capture.py`: 0 نجاح، 1 فشل التقاط أو تحقق، 2 استعمال خاطئ. و`agreement.py` يخرج 1 عند رفض مدخل.

## المدوّنة (ما يفعله capture.py)

لكل مدخل، في مجلد مؤقت: المسبار (`fragment.json` و`fonts/` و`viewport.png`)، ثم `tastir measure` (`scene.json`)، ثم `tastir validate`. فإن نجحت كلها يُخزَّن المجلد `<corpus>/<slug>--<id>/`:

- `slug`: اسم الملف المحلي (أو المضيف والمسار) بمحارف `[a-z0-9-]` وطول ≤ 60.
- `id`: أول 16 محرفًا من sha256 لسلسلة أسطر `"<name> <sha256>\n"` مرتبة بالاسم، لكل ملف محتوى (`fragment.json` و`scene.json` و`viewport.png` وملفات `fonts/…` بمسارها النسبي). فالمحتوى نفسه المعرّف نفسه.
- الملفات بالبايتات كما أخرجتها الأدوات. و`capture.json` وحده تكتبه الأداة (`sort_keys` و`ensure_ascii=False` و`indent=1` وسطر أخير).
- `index.jsonl` (إلحاق فقط): سطر لكل محاولة بحالة `new` أو `unchanged` (المجلد موجود ومحتواه يتحقق: لا يُعاد كتابته) أو `failed` مع السبب. الفشل في مدخل لا يوقف بقية المدخلات.
- `--verify` يعيد حساب بصمات كل الملفات والمعرّف واسم المجلد، ويبلّغ بكل خلل (ملف ناقص أو زائد أو متغيّر) ويخرج 1.

### الحتمية والحقل المستبعد من البصمة

شُغّل المسبار مرتين على الصفحة نفسها وقورنت البايتات: `scene.json` و`viewport.png` وملفات الخطوط متطابقة، و`fragment.json` يختلف في حقل واحد: **`diagnostics.elapsed_ms`** (زمن التشغيل بالميلي ثانية). لذلك:

- `fragment.json` يُخزَّن بايتاته الأصلية كما هي (بقيمة `elapsed_ms` لتلك المرة).
- في **حساب المعرّف والتحقق** تُحسب بصمة `fragment.json` على **نسخة مُطبَّعة**: JSON بعد حذف `diagnostics.elapsed_ms` وبتسلسل قانوني (`sort_keys`، فواصل مضغوطة). هذا الاستبعاد مكتوب في الثابت `FRAGMENT_VOLATILE` في `capture.py` وفي حقل `fingerprint.normalised` من `capture.json`.
- لذلك `sha256` المسجّل لـ`fragment.json` في `files` هو بصمة البايتات الأصلية (للتحقق من سلامة الملف)، أما المعرّف فمبني على البصمة المُطبَّعة.

ما يدخل في المعرّف ويتغير بتغيّر البيئة (وليس عدم حتمية): مسار الصفحة المطلق في `source.uri`، ونسخة Node و`platform` في `adapter`، وخيارات `--viewport` و`--dpr` و`--no-system-fonts` (تغيّر المحتوى). فالمعرّف يخصّ (الصفحة، الموضع على القرص، البيئة، الخيارات). عند الجمع الفعلي ينبغي تثبيت البيئة.

## الصيغ

**`tastir.r2.capture/0.1`** (`capture.json`): `capture_id` و`input` (كما أُعطي) و`final_uri` و`live` و`document_sha256` و`captured_at` (UTC ISO 8601 بالثواني وZ) و`tools` (`adapter` كما في الجزء، و`tastir`، و`capture_py`، و`repo_commit` من `git rev-parse HEAD`) و`options` (`viewport` و`dpr` و`settle_ms` و`system_fonts`) و`fingerprint` و`files` (لكل ملف `sha256` و`bytes`) و`note`.

**`tastir.r2.label-task/0.1`**: `capture_id` و`scene_sha256` و`screenshot` (`path` نسبي إلى مجلد المهام، و`sha256`) و`viewport` (`width` و`height` و`device_pixel_ratio`) و`page_direction` و`parameters` (`tol` و`near`) و`elements` (`id` و`selector` و`kind` و`tag` و`rect` و`start_edge` و`direction` و`text` ≤ 40 محرفًا و`font_size`) و`groups` (`group_id` و`edge` الوسيط و`members` و`near`) و`font_sizes` (`size` و`count`) و`skipped` و`task_sha256`.

- العناصر: عناصر المشهد من النوع `text` أو `image` في إطار الجذر، بصندوق تخطيط غير صفري داخل نافذة الصفحة. ما كان في إطار آخر (مُحوَّل) يُحصى في `skipped.other_frame` ولا يدخل.
- حافة البداية: `x0` للعنصر LTR و`x1` للعنصر RTL، من اتجاهه المحسوب في المشهد.
- المجموعات: ربط مفرد لحواف البداية بفجوة ≤ `tol` (0.5)، وتبقى ذات العضوين فأكثر؛ `near` العناصر خارج المجموعة التي تبعد عن الوسيط بأكثر من `tol` وحتى `near` (3).
- الحجم: `computed["font-size"]` إن وُجد وإلا `font_size` أول `run`.
- **`task_sha256`** بصمة المحتوى بلا هذا الحقل وبلا `screenshot.path` (مسار يختلف بين الأجهزة، وتبقى بصمة اللقطة `screenshot.sha256`).
- لمشهد مفرد بلا مجلد التقاط يكون المعرّف `scene-<16 hex>`؛ وإن وُجد `viewport.png` بجانبه استُعمل.

**`tastir.r2.labels/0.1`** (تصدّره أداة الوسم): `labeler_id` و`task_sha256` و`capture_id` و`tool_version` و`started_at` و`finished_at` و`simulated` (في وسوم الاختبار فقط) و`decisions`:
`groups` (لكل `group_id`: `verdict` بين `intended` و`coincidental` و`unsure`، و`note`، و`drifted`)، `missed_lines` (`elements` و`note`)، `scale` (`declared` yes/no/unsure، و`kind` بين `geometric` و`linear` و`explicit` و`none`، و`ratio_or_step` و`base` و`sizes_in` و`evidence`)، `spacing_unit` (`value` و`evidence`)، `grid` (`columns` و`gutter` و`evidence`)، `elapsed_seconds`.

## أداة الوسم

`label/index.html` مع `label.css` و`label.js` (الواجهة) و`label-core.js` (المنطق الخالص بلا DOM: بناء التصدير والتحقق من الاكتمال، يُختبر بـ`node --test`). بلا مكتبات ولا CDN، وفيها `Content-Security-Policy` تمنع أي اتصال خارجي. التصدير ملف يُنزَّل محليًّا بـBlob، ولا يُسمح به إلا لمهمة مكتملة (حكم لكل مجموعة، وجواب السلّم، وأدلة ما أُدخل). الحفظ التلقائي في `localStorage` داخل `try/catch`. لا تعرض الأداة أي مخرج لطرق R2.

## الاتفاق (`agreement.py`)

يقرن الوسوم بـ`task_sha256`، ويرفض وسومًا لمهمة غير موجودة أو بنسخة مهمة مختلفة (نفس `capture_id` وبصمة أخرى). ويخرج `agreement.json` و`disagreements.json` (بجانبه). لكل مجموعة مرشّحة (مقصودة مقابل غيرها): κ كوهين وα كريبندورف الاسمية ونسبة الاتفاق ومصفوفة الالتباس، بمعالجتين لـ«غير متأكد» (`unsure_as_negative` و`unsure_excluded`) وبثلاث فئات (`three_way`). وللسلّم: κ على وجود سلّم معلن، واتفاق النوع، واتفاق النسبة أو الخطوة (فرق نسبي < 0.02)، ومتوسط جاكارد للأحجام الداخلة؛ ولوحدة المسافة والشبكة نسبة الاتفاق. κ غير معرّفة (`null`) حين يكون الاتفاق المتوقع 1.

## الاختبارات

```bash
research/r2/collect/run_tests.sh          # من جذر المستودع؛ الأمر نفسه: unittest ثم node --test
```
يحتاج `node` في PATH وثنائي `tastir` مبنيًّا (`TASTIR_BIN` أو `target/release/tastir` في الشجرة أو في أحد آبائها). ما يحتاج المتصفح (الالتقاط ودخان أداة الوسم) يستعمل `--no-system-fonts` ويستغرق بضع ثوانٍ؛ والمجموع نحو 8 ثوانٍ على هذا الجهاز (unittest: 26 اختبارًا في نحو 7 ثوانٍ، وnode --test: 11 اختبارًا في أقل من ثانية).

## الحدود المعروفة

- عناصر خارج إطار الصفحة (محوّلة) لا تدخل في المهام.
- `viewport` مقيّد بصيغة `WxH` ولقطة واحدة لنافذة العرض لا لكل الصفحة.
- المعرّف يتغير بتغير نسخة Node أو مسار الملف (انظر أعلاه).
- أداة الوسم جُرّبت بمتصفح Chromium المحلي فقط ومن `file://`.
- لم يُختبر `--allow-live` ولا أي صفحة حيّة.
