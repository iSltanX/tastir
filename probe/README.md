# مسبار المتصفح (`lutea-probe`)

يقرأ صفحة HTML في Chromium ويُخرج **جزء مسبار** (`lutea.probe-fragment/0.1`): ما يعرفه المتصفح عن الصناديق والنص والخطوط، بلا حبر ولا ثنائية اتجاه ولا تشكيل. تلك للنواة (`lutea measure` يبني المشهد من هذا الجزء). الصيغة داخلية بين المسبار والنواة، ومخططها [`fragment.schema.json`](fragment.schema.json).

TypeScript يعمل على Node ≥ 24.16 مباشرة (Node نفسه يزيل الأنواع): لا خطوة بناء. الاعتمادية الوحيدة `playwright-core` بالنسخة `1.65.2` بالضبط (كبيئة البحث).

## التشغيل

```bash
npm --prefix probe install                    # مرة واحدة
node probe/src/cli.ts <page.html|url> --out fragment.json
```

| الخيار | المعنى |
|---|---|
| `--out <file>` | ملف الجزء (الافتراضي: المخرج القياسي) |
| `--fonts-dir <dir>` | تُحفظ هنا بايتات خطوط الويب باسم `<sha256>.<ext>`؛ الافتراضي مع `--out`: `<الاسم>.fonts/`. و`--no-fonts` يمنع الحفظ |
| `--viewport WxH` · `--dpr n` | نافذة العرض (الافتراضي 1280×800) ونسبة البكسل (1) |
| `--no-system-fonts` | لا يحلّ خطوط النظام إلى ملفات (على macOS يوفّر نحو عشر ثوانٍ) |
| `--chrome <path>` | متصفح آخر (الافتراضي: Chromium headless shell بناء 1255 الذي يتوقعه `playwright-core`) |
| `--settle <ms>` | انتظار بعد التحميل للصفحات التي تستقر متأخرة |

المتصفح المستعمل في هذه المرحلة: Chromium headless shell 159.0.8154.6 (`~/Library/Caches/ms-playwright/chromium_headless_shell-1255`). لا يُنزَّل شيء.

## صيغة الجزء

كل رقم **CSS px** في إطار يسمّيه العنصر. والإزاحات النصية **نقاط شيفرة** (ADR-0006): يحوّلها المسبار من UTF-16 ولا يقطع زوج بدائل أبدًا. والمجهول قيمة صريحة `{"unknown": <السبب>, "detail": <نص>}` والسبب من تعداد المشهد (`not-computed` و`font-file-unavailable` و`unsupported-by-adapter` و`not-applicable` و`adapter-perturbed`…)، لا صفر ولا غياب.

| الحقل | المحتوى |
|---|---|
| `format` | `lutea.probe-fragment/0.1` |
| `source` | `uri` ومعه `sha256` لبايتات المستند كما استلمها المتصفح |
| `adapter` | الاسم والنسخة و`engine` (`Chromium 159.0.8154.6`) و`platform` و`playwright_core` و`node` |
| `page` | `viewport.extent` (نافذة العرض) و`document_size` و`scroll` (يُعاد إلى الأصل قبل القياس فتتطابق إحداثيات الصفحة والنافذة) و`device_pixel_ratio` و`direction` (اتجاه عنصر الجذر المحسوب: يحدد `inline-start` للإطار الجذر) و`language` |
| `frames` | الأول `page`. وإطار لكل عنصر يدخل تحويلًا خطيًّا (تكبير، تدوير، قلب، ميلان): أصله ركن صندوق حدوده العلوي الأيسر ووحدته CSS px غير المكبّرة، و`transform` من هذا الإطار إلى أبيه `[a,b,c,d,e,f]` بصيغة المشهد |
| `fonts` | الأوجه، انظر أدناه |
| `elements` | بترتيب المستند، انظر أدناه |
| `diagnostics` | `warnings` و`marker` (هل عاد المستند كما كان بعد العلامات) وعدد العقد النصية بلا صندوق و`system_font_index` |

### العنصر

| الحقل | المحتوى |
|---|---|
| `id` | **ثابت**: محدد CSS فريد للعنصر نفسه (`#id` إن كان فريدًا في المستند، وإلا المسار بـ`:nth-of-type` ثم `:nth-child`). يُتحقق من أنه يطابقه وحده |
| `anchor` | `{kind: "css-selector", selector, unique}` (مرساة المصدر في المشهد) |
| `tag` · `kind` | الوسم؛ و`box` أو `text` (له نص مباشر) أو `image` (يرسمه المحرك: `svg` و`img` و`canvas` و`iframe` و`video`… ولا يُنزَل إلى أبنائه) |
| `parent` · `frame` | أقرب سلف له صندوق؛ والإطار الذي إحداثيات العنصر فيه |
| `paint_order` · `paint_order_text` | ترتيب الرسم (انظر أدناه) لصندوق العنصر ولنصّه |
| `stacking_context` | سبب بدء سياق تكديس (`root`، `z-index`، `opacity`، `transform`…) أو `null` |
| `direction` | اتجاه العنصر المحسوب |
| `geometry.layout` | صندوق الحدود في إطار العنصر `{rect, source:"adapter"}`؛ ولعنصر يبدأ إطارًا `[0,0,w,h]` بحجمه غير المكبَّر (كسري، من رباعية المتصفح لا من الصندوق المقرَّب) |
| `geometry.bounds_page` | حدود الصندوق بعد التحويل في إحداثيات الصفحة (ما يعيده `getBoundingClientRect`) |
| `geometry.fragments` | لعنصر ملتف (inline) على أكثر من سطر: مستطيلاته |
| `clip` · `clip_by` | تقاطع حدود حشو الأسلاف التي تقصّ (`overflow` غير `visible` أو `contain: paint`) في إطار العنصر، أو `null` إن لم يقصّه شيء |
| `paint` | `color` و`background` (`null` إن شفاف) و`opacity` و`effective_opacity` (حاصل ضرب الأسلاف) |
| `computed` | الأنماط المحسوبة حرفيًّا: الخط (`font-family` و`font-size` و`font-weight` و`font-style` و`font-stretch` و`font-variation-settings` و`font-feature-settings` وما يتبعها) والنص (`line-height` و`letter-spacing` و`word-spacing` و`text-align` و`text-transform` و`white-space` و`overflow-wrap` و`word-break`…) والاتجاه (`direction` و`unicode-bidi` و`writing-mode`) والصندوق والهوامش والحشو والحدود والطلاء |
| `language` | أقرب `lang` |
| `generated_content` | العناصر الزائفة التي لها محتوى مولَّد (`::before`…): **نصها ليس في الجزء** |

### النص (`text`)

`text.content` نصوص العقد النصية **المباشرة** للعنصر مدموجة (لا نص أبنائه). ولكل عقدة نصية `nodes[k]`:

| الحقل | المحتوى |
|---|---|
| `child_index` · `range` · `content` | موضعها بين أبناء العنصر؛ ومداها في `text.content` بنقاط الشيفرة؛ ونصها كما في DOM (المسافات غير مطوية: الخلايا بلا صندوق تُرى في `clusters`) |
| `lines` | الأسطر بترتيب الكتلة: `range` (يقسم العقدة بلا فجوة)، و`box` (اتحاد مستطيلات Range للسطر: صندوق **محتوى الخط**، أي صعود+هبوط الخط المستعمل، لا صندوق السطر في CSS)، و`fragments` (المستطيلات كما أعادها المتصفح، وللسطر ثنائي الاتجاه عدة قطع)، و`baseline` |
| `clusters` | عناقيد الحروف (Intl.Segmenter، الامتداد الكامل) بترتيب منطقي: `range` و`rect` (من `Range.getClientRects`) و`line`. **منها تحسب النواة أصل قلم كل مجرى**: الحافة `inline-start` لأول عنقود فيه. داخل رباط (ligature) يقسم المتصفح تقدّمه على نقاط الشيفرة |
| `font` · `faces` · `segments` | الوجه الذي رُسم به النص فعلًا (CDP `CSS.getPlatformFontsForNode`). `font` معرّف الوجه إن رُسمت العقدة بوجه واحد. وإلا يُسأل المتصفح عن كل عنقود (تُلفّ العناقيد مؤقتًا ثم يُستعاد المستند) فتأتي `segments` بمدى لكل وجه؛ وعنقود رسمه أكثر من وجه `unknown`. و`faces` عدد الغليفات لكل وجه كما أبلغ المتصفح |

**خط الأساس.** علامة صفرية الحجم (`<lutea-mark>`) تُدخَل **داخل العنصر نفسه** بجانب النص عند نهاية السطر، فيكون أسفلها خط أساس هذا النص (خط أساس العنصر لا الفقرة: العنصر المرفوع `vertical-align` له خطه). ثم تُزال، ويتحقق المسبار:

1. أن تخطيط كل عناصر الصفحة **مع العلامة** يطابق ما قبلها (مستطيلات `getBoundingClientRect` بتسامح 0.001px)، وأن أشرطة سطور العقدة النصية الرأسية لم تتغير، وأن مستطيل أول عنقود مرئي وآخره في كل سطر لم يتحرك (المسافة المعلّقة في نهاية السطر لا تدخل في المقارنة: يقيسها المتصفح بشكل آخر متى تبعت الكلمةَ عنصرٌ)؛
2. أن أسفل العلامة يقع داخل نطاق السطر (لم تسقط على سطر آخر)؛
3. أن `outerHTML` والتخطيط **بعد الإزالة** يطابقان ما قبل (`diagnostics.marker.restored`).

فإن فشل موضع جُرّب غيره (بعد الحرف الأخير المرئي، ثم بعد المسافات الأخيرة، ثم قبل أول حرف مرئي)، وإن فشلت كلها فخط الأساس `{"unknown": "adapter-perturbed", "detail": …}` بأسباب المحاولات. لا رقم يُقاس على تخطيط مضطرب.

دروس E4 وD2 مبنية في العلامة (ADR-0004):

- **E4** (`span{position:absolute}` في الصفحة جعل علامة `<span>` عنصرًا خارج التدفق): العلامة عنصر مخصّص باسم خاص، وكل خصائصها بـ`style` مباشر و`!important` (أعلى من أي قاعدة في الصفحة، ولو كانت `!important`).
- **D2** (علامة صارت عنصر flex فتمركزت فانزاح خط الأساس نحو 5px): إن كان أب النص حاوية `flex` أو `grid` أو `ruby` أو `table` أو صف جدول أو مجموعة صفوف (لا خلية جدول: نصها محتوى عادي) يُلفّ النص مؤقتًا **مع العلامة** في صندوق واحد (`all: unset; display: block`) يحاكي الصندوق المجهول الذي كان المتصفح سيصنعه، وتوضع العلامة داخله.

### الأوجه (`fonts`)

وجه لكل (اسم PostScript، هل هو خط ويب، الوزن المطلوب، النمط، إعدادات التغيّر):

| الحقل | المحتوى |
|---|---|
| `requested` | `font-family` المحسوب كما كُتب |
| `family` · `postscript_name` · `custom` | ما أبلغ به المتصفح عن الوجه الذي رُسم به |
| `file` | `{kind:"web", uri, origin:"network"\|"data-url"}` أو `{kind:"system", path, collection, face_index?}` أو `{kind:"unresolved"}` |
| `sha256` · `byte_length` · `format` · `units_per_em` | بصمة بايتات الملف (كما استلمها المتصفح لخط الويب؛ وللنظام الملف على القرص) وعددها والصيغة (`sfnt` و`woff` و`woff2` و`collection`) و`head.unitsPerEm`؛ أو مجهول بسببه |
| `bytes_path` | اسم ملف البايتات في `--fonts-dir` (لخطوط الويب) |
| `font_face` | واصفات `@font-face` للقاعدة التي فيها هذا الملف |
| `file_weight_class` · `variable` · `synthesis` | وزن الملف (OS/2) وهل هو خط متغير، وهل سيُجسِّم المتصفح الغامق أو المائل (`font-synthesis: auto`) |

الخطوط تُطابَق بين ما أبلغ به المتصفح وبين الملفات **باسم PostScript** مقروءًا من جدول `name` في الملف نفسه (SFNT وWOFF وWOFF2، ولمجموعات الخطوط `.ttc` الوجه المسمّى). وملف ويب يتطابق عليه ملفان مختلفان، أو لا يتطابق، يبقى `unresolved` بسببه. وخطوط النظام تُحلّ بفهرس النظام (macOS: `system_profiler`؛ Linux: `fc-list` ولم يُجرَّب هنا؛ غيرهما: مجهول بسببه).

## ما يفعله المسبار بالصفحة

يستعمل المسبار JavaScript الصفحة كما هي، ويدخل العلامات والأغلفة المؤقتة ويزيلها (عقدًا نصية تُشطر ثم تُعاد بـ`appendData`). فصفحة فيها `MutationObserver` يراقب ذلك، أو CSS يتأثر بعدد الأبناء، تُكشف بفحص التخطيط (خط الأساس مجهول) أو بتحذير في `diagnostics`، ولا تُخفى.

## الحدود المعروفة (غير محلولة، ولا تُقدَّر بصمت)

- النص داخل إطار مدوَّر أو مائل، أو `writing-mode` غير أفقي: `lines` و`clusters` مجهولة (`unsupported-by-adapter`). أما التكبير والقلب والإزاحة فمدعومة تامة.
- تحويل ثلاثي الأبعاد أو منظور: هندسة العنصر مجهولة، وتبقى `bounds_page`.
- ظلال DOM (`attachShadow`) وما في `iframe`: لا يُنزَل إليها.
- `::before` و`::after` نصًّا مولَّدًا: يُبلَّغ عنه في `generated_content` ولا نص له.
- `clip-path` و`clip` و`overflow-clip-margin` لا تدخل في `clip`.
- ترتيب الرسم: خوارزمية CSS 2.1 الملحق E على شجرة DOM، بلا اختبار إصابة. تبسيط: عنصر موضعي `z-index: auto` يُعامل سياق تكديس كاملًا (والمواصفة تجعل أبناءه الموضعيين في سياق أبيه)، وكذلك العائمات وكتل inline والعناصر في flex/grid؛ ولا يُنمذَج `order` ولا الطبقة العليا (dialog وpopover).
- تحريك CSS أو JS: يُقرأ الوضع لحظة القياس (`diagnostics.warnings` يبلّغ عن وجود حركة).
- النص المرئي بعد `text-transform` أو `white-space` مطوية: `content` هو بيانات DOM؛ والصندوق المرئي في `clusters` (عنقود بلا مستطيل = مسافة مطوية).
- الأخطاء الخاصة بنظام التشغيل: خطوط النظام وترحيل `.ttc` جُرّبا على macOS فقط.

## الاختبارات

```bash
node --test probe/test/*.test.ts                       # وحدات بلا متصفح (الأوفست، الأسطر، المصفوفات، ترتيب الرسم، الخطوط، المخطط)
node --test conformance/probe-pages/run.test.ts         # مجموعة الصفحات العدائية (تحتاج المتصفح)
node probe/tools/compare-saved.ts                       # مطابقة صناديق البحث المحفوظة (تحتاج الأرشيف البحثي)
bash scripts/probe.sh                                   # الثلاثة معًا
```

انظر [`conformance/probe-pages/README.md`](../conformance/probe-pages/README.md) لما تحرسه كل صفحة، و`probe/tools/compare-saved.ts` لمطابقة D2 وE4 وصفحات البحث.
