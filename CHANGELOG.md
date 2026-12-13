# Changelog · سجل التغييرات

[العربية](#العربية) · [English](#english)

## العربية

### 0.2.0: سلامة القياس (2026-12-13)

إصلاحات بعد فحص الإصدار 0.1.0 كله. أهمها أن `tastir measure` كان يعطي حبرًا خاطئًا لنصوص يغيّر CSS مواضع حروفها، ولا ينبّه إلى ذلك. فأعد قياس صفحاتك إن بنيت حكمًا على حبر نصوصها.

**عند الترقية من 0.1.0**

- **ارفع النواة والمسبار معًا.** مع مسبار 0.1.0 تمتنع نواة 0.2.0 عن حبر نصوص تقيسها مع مسبارها، كالنص تحت `zoom`. ونواة 0.1.0 تبقى على أخطائها مع أي مسبار.
- **نصوص كان لحبرها رقم صار حبرها مجهولًا،** فتمتنع القواعد التي تقيسه عن الحكم. وأكثر ذلك في اللاتينية ذات `letter-spacing` أو `uppercase`، وفي الغامق الذي لا ملف خط له.
- **يُرفض ما كان يُقبل:** ما جاوز حدّي السلّم والشبكة، والكائن المكتوب مصفوفةً، والإطارات التي تعود آباؤها إليها. ويرفض `repair` شرطة مائلة عكسية خارج سلسلة، و`url(…)` غير مقتبس فيه فراغ أو قوس أو علامة اقتباس.
- **تقرير `verify`** يصف العنصر المدوَّر بأركانه الأربعة، وخط أساسه بطرفيه، وكانا مجهولين. وفي Rust زاد بهما تعداد `tastir_core::verify::Shape` صيغتين.
- **أرقام الصيغ كما هي.** وزادت المخططات الحدود الدنيا والعليا للأعداد المقبولة.

**القياس** ([ADR-0025](docs/adr/0025-ink-only-where-the-browser-put-it.md))

- **حبر الفقرة العربية الملتفة** كان منزاحًا بعرض مسافة في كل سطر عدا الأخير (نحو 7px عند حجم 32px)، فتخرج `no-overflow` بمخالفة لا أصل لها. وصار ضمن دقة القياس المعلنة.
- **الحبر يُعلن حيث يوافق الخطُّ المتصفحَ وحده:** تقارن النواة موضع كل حرف بما رسمه المتصفح ضمن 0.5px. وما يغيّره CSS ولا يحاكيه تسطير (`letter-spacing` في اللاتينية، و`text-transform`، و`font-size-adjust`، وميزات الخط، والغامق أو المائل الذي يجسّمه المتصفح، وعلامة الحذف) صار حبره مجهولًا بسببه، وكان رقمًا خاطئًا.
- **تُقاس الآن** نصوص كان حبرها خاطئًا: `justify`، و`word-spacing`، و`zoom`، والأعمدة، و`unicode-bidi: plaintext`، والأرقام بعد كلمة عربية في سطر بخطين، ووزن خط متغير خارج مدى قاعدته.
- سطر جديد داخل مصدر الفقرة لم يعد يُفشل قياس الصفحة.
- **على Linux** يضع المسبار الحروف حيث يضعها على macOS وWindows. كان Chromium هناك يقرّب عرض كل حرف إلى بكسل كامل، فتنزاح الأسطر بضعة بكسلات، ويبتعد الرسم عن الحبر المعلن.
- العنصر داخل عنصر مدوَّر يُقرأ بمقاسه هو، وكان يُقرأ أوسع منه.
- تُقرأ نصوص `display: contents`، والصفحات التي تمرّر نفسها عند التحميل. والقصّ على محور واحد (`overflow-x: clip`) لا يقصّ المحور الآخر.

**الفحص**

- **`spacing` وعضو مجهول القياس:** كان يُحذف، فيُحكم على جاريه كأنهما متتاليان، وتخرج مخالفة كاذبة. وصار يبقى في موضعه، ويمتنع الحكم على الزوجين اللذين هو فيهما.
- **الفرق المساوي لهامش السماح يقع ضمنه.** كان 16.1 مقابل 16 بهامش 0.1 مخالفة، و15.9 مطابقة، بسبب التمثيل الثنائي للأعداد.
- المحددات في العقد تقبل المعرّف المكتوب بتهريب CSS كما يكتبه المسبار: `#\32 024` للعنصر الذي معرّفه `2024`.
- أحجام النص تحت `zoom` يُحكم عليها كما رُسمت.

**التثبّت من التعديل والإصلاح**

- **`verify` و`repair` يريان حركة العنصر المدوَّر.** كانا يقبلان تعديلًا حرّكه.
- التعديل الذي يغيّر مقاس نص مدوَّر أو عمودي أو خطه يُرفض بـ`unverifiable`، لأن أسطره مجهولة والتفافه لا يُرى. وكان يُقبل.
- التعديل المكتوب بكلمة مفتاحية يعيدها المتصفح بصيغة أخرى (`color: red` و`font-weight: bold`) لم يعد يُرفض بـ`edit-not-applied`.

**رموز التصميم والعقد**

- ملف DTCG ترث فيه مجموعةٌ مجموعةً تحتويها (`$extends`) صار خطأً مسمّى. وكان يُسقط سطر الأوامر وخادم MCP وعملية Python.
- للسلّم الموحّد 4096 درجة عن أساسه، وللشبكة 4096 عمودًا، ويرفض `validate` ما زاد بالرمز `over-limit`. وكان مستند صغير يُبقي `check` يحسب بلا نهاية، ويشغل خادم MCP عن كل طلب بعده.
- الكائن المكتوب مصفوفةً يُرفض كما يقول المخطط. وكان المستطيل `[x, y, width, height]` يُقرأ بمعنى آخر ويُحكم به. ويرفض `validate` أيضًا إطارات تعود آباؤها إليها (`frame-cycle`).
- يُقرأ الاسم المستعار لاسم مستعار بنوع قيمته، و`$ref` المكتوب بترميز مئوي.

**الأوامر والحزم**

- `repair` يرفض قيمة CSS تحمل أكثر من تصريح. وكانت قيمة كهذه تغيّر عنصرًا آخر ويُقبل التعديل.
- خادم MCP يجيب السطر التالف والطلب غير الصالح بخطأ ويستمر، وكان بايت واحد تالف ينهيه. و`max_bytes` يشمل الملاحظات بجانب المستند.
- إغلاق المخرج قبل نهايته (`| head`) لا يُسقط الأمر، ورمز الخروج يبقى كما هو.
- الأرقام في المخرج المقصَّر هي أرقام المستند الكامل حتى آخر خانة.
- `@tastir/core` يرفض `NaN` و`Infinity` داخل المستند، وكانا يصيران `null`.

**للمساهمين**

- `scripts/ink-gate.sh`: اختبار قبول يقارن حبر النصوص برسم Chromium. ويعمل على المنصات الأربع مع بناء الحزم، ومعه فحص أن الصفحة نفسها تأخذ الحكم نفسه عليها كلها.
- مشغّل المطابقة يكشف الحقل الزائد والقاعدة الغريبة، وخيار `--require-all` يُفشل كل حالة لم يُجَب عنها. وصارت الحالات 1043، منها 684 عربية.
- اختبارات القبول تستعمل مسبار المستودع، ولو كان على الجهاز مسبار آخر مثبَّت. وكانت تأخذ المثبَّت أولًا.
- `tools/check_versions.py` يفحص أيضًا أرقام الإصدار في روابط التثبيت وأوامره في الأدلة، وعنوان ملاحظات الإصدار.

### 0.1.0 (2026-12-11)

أول إصدار من تسطير (Tastir). يخطّط النظام الطباعي والهندسي لصفحة قبل تصميمها، ثم يقيس ما رسمه المتصفح من صفحة HTML ويفحصه بعقد تصميم يعلنه المصمم.

**الاسم:** كان المشروع يُسمّى Lutea في أثناء التطوير، وصار تسطير (Tastir) قبل النشر بقرار سلطان في 2026-12-10، لأن LUTEA علامة تجارية مسجّلة سارية تشمل البرمجيات، ونطاقها في npm محجوز ([ADR-0021](docs/adr/0021-rename-to-tastir.md)). ولم يُنشر شيء بالاسم الأول، فلا ترحيل: الحزم والأوامر ومتغيرات البيئة (`TASTIR_*`) ووسوم الصيغ (`tastir.*`) كلها بالاسم الجديد وحده.

كل قدرة هنا **مستقرة** (يثبتها الحساب والقياس) أو **تجريبية** (تقوم على حكم لم يُعايَر على بشر). ودليل كل واحدة وحدودها في [مصفوفة القدرات](docs/capabilities.md).

#### المستقر

**القياس**

- `tastir measure` يرسم الصفحة في Chromium ويكتب ملف المشهد: صناديق عناصرها، وأسطر نصها، وحدود حبرها. وعلى 576 حافة من أزرار الاختبار، كان خطأ حواف الحبر عن رسم Chromium 0.08px في الوسيط، و0.55px في المئين الـ95.
- حبر النص يُحسب من ملف الخط بعد تشكيل النص، وتُفصل الحركات عن الحروف.
- `<br>` الملاصق للنص يُنهي سياق التشكيل كما يُنهيه المتصفح، فلا يصل الحرف العربي قبله بالحرف بعده. وتقول قراءة المسبار أيّ عقد النص يشكّلها المتصفح نصًّا واحدًا (`joins_previous`)، كعقدتين لا يفصل بينهما إلا تعليق.
- يعمل Chromium في المسبار بعزله (sandbox) افتراضيًّا، فيحدّ ما تبلغه صفحة عدائية. وحيث لا تعطيه البيئة عزلًا (حاوية Docker بلا امتيازات، أو Ubuntu 23.10 وما بعدها) يفشل القياس ويقول ذلك، ولا يعيد المحاولة بلا عزل. ويطفئه `TASTIR_PROBE_NO_SANDBOX=1` صراحةً، للصفحات التي تثق بها، ويُقال في كل تشغيل إنه مطفأ.

**الفحص والإصلاح**

- `tastir check` يفحص ملف المشهد بست قواعد: محاذاة حافة البداية، وأن يكون حجم الخط من القيم المعلنة في العقد، والتباعد، والتوسيط، والتجاوز والقص، وهوية الخط. ولكل نتيجة حالة من ثلاث: مخالفة، أو مطابقة، أو امتناع عن الحكم مع سببه.
- التوسيط يُقاس بهدف تسمّيه أنت: الصندوق، أو الحبر، أو خط الأساس.
- استيراد رموز التصميم بصيغة DTCG 2025.10، وصورة SVG مشروحة.
- `tastir verify` يقارن ملفَّي المشهد قبل التعديل وبعده، ويكشف آثاره الجانبية.
- `tastir repair` يعدّل نسخة من الصفحة بطلبك، ويعيد قياسها، ويرفض التعديل الذي يحرّك عنصرًا آخر أو يغيّر التفاف النص.

**التخطيط**

- `tastir plan` يحوّل متطلبات تصميمك إلى عقد، ويذكر لكل قيمة فيه من أين جاءت، وأيّ قيودك متعذّر قبل أن تبني.
- سلّم أحجام مقرَّب إلى البكسل مع محور `opsz`، وشبكة بأعداد صحيحة، وإيقاع رأسي، ووحدة مسافة.
- ارتفاع سطر لا يتصادم عنده حبر سطرين متتاليين. قيس ذلك في نصوص الاختبار عند 16px، للحروف التي يغطيها الخط.
- تقدير عدد أسطر الفقرة بخطأ سطر واحد: جاءت 348 فقرة من 348 ضمنه، منها 345 مطابقة تمامًا.
- ثلاثة ملفات مجالات مرفقة: الواجهات، والعروض، والنشر التحريري.
- عيّنة النص الأطول من 4096 محرفًا لا تُقدَّر، ويُذكر السبب (`sample-too-long`).
- مقياس `ink-area` للمواءمة يعدّ الحبر المتراكب مرة واحدة: اتحاد الحروف، لا مجموع محيطاتها ([ADR-0024](docs/adr/0024-ink-area-v2.md)). والخط الذي يرسم أقل من نصف النصوص المقيسة لا يُخطَّط بقياسه، وتذكر الخطة السبب.

**طرق الاستعمال والمخرجات**

| الطريقة | ما هي |
|---|---|
| `tastir` | سطر الأوامر |
| `tastir mcp` | خادم MCP بست أدوات، ومهلة لكل استدعاء (120 ثانية، وتغيّرها بـ`--timeout`) |
| Python `tastir` | يفحص، ويتثبّت من التعديل، ويخطّط، ويحوّل قراءة المسبار إلى بيانات المشهد |
| `@tastir/core` | النواة على wasm32 لـNode والمتصفح، وتقدّم ما يقدّمه ربط Python |
| `@tastir/probe` | المسبار الذي يقرأ الصفحة في Chromium |

- مخرج `check` بصيغة JSON أو SARIF 2.1.0.
- `--max-bytes` يضع سقفًا لحجم المخرج، ويذكر ما حُذف منه. أما العقد داخل تقرير التخطيط فلا يُقصَّر، فقد يتجاوز المخرج السقف، ويذكر ذلك.
- قراءة المسبار تتحوّل إلى بيانات المشهد في النواة نفسها، فيقيس `@tastir/core` وربط Python من الحزم: يعطيهما المضيف بايتات الخطوط، ويطابقها كل وجه ببصمته (SHA-256). والخط الغائب خطأ يسمّيه، إلا أن تأذن بغيابه فيصير حبر نصه مجهولًا ([ADR-0023](docs/adr/0023-measure-from-the-packages.md)).
- `tastir measure` يجد المسبار المثبَّت وحده: في `node_modules` مجلد العمل أو ما فوقه، أو `tastir-probe` على `PATH`. و`TASTIR_PROBE` لمسار آخر.
- النواة الأصلية وwasm32 وخادم MCP وPython تعطي أجوبة متطابقة بايتًا ببايت في اختبارات المطابقة: 1006 حالات في تسعة أنواع، منها 664 عربية اجتازت كلها.

**التوزيع**

| القناة | ما نُشر فيها |
|---|---|
| crates.io | `tastir-cli`، و`tastir-core`، و`tastir-surface`، و`tastir-conformance` |
| npm | `@tastir/core`، و`@tastir/probe` |
| PyPI | `tastir`: عجلات لـmacOS (arm64)، وLinux (x86_64 وaarch64)، وWindows (x86_64)، بلا نسخة مصدرية |
| صفحة الإصدار في GitHub | الملف التنفيذي للمنصات الأربع، والعجلات، وحزمتا npm، وبصماتها في `SHA256SUMS` |

#### التجريبي

الآلية تعمل، أما صحة الحكم أو القيمة الافتراضية فلم تُختبر على بشر:

- دقة القواعد على قوالب حقيقية (الإنذار الكاذب، وما يفوتها): لم تُقَس.
- هامش السماح 0.5px في ملفات المجالات المرفقة: افتراض، وتغيّره في العقد.
- هدف توسيط النص العربي: لا هدف افتراضيًّا، فتسمّيه أنت.
- المواءمة بين العربية واللاتينية (ضبط حجم اللاتيني بالنسبة إلى العربي بمطابقة مقياس مسمّى من حبرهما): لا هدف افتراضيًّا. ويُقاس هدفا `ink-height` و`ink-area` على نصوص الاختبار وعيّنات المحتوى، أو على العيّنات وحدها بـ`corpus: samples`. وما لا يرسمه الخط من المحارف لا يُقاس، وتذكره الخطة.
- ملاءمة ارتفاع السطر المخطَّط للعين: لم تُختبر على قرّاء. وهو للعربية في خطوط الاختبار نحو 2.0–2.25 من حجم الخط.
- نفع حلقة الفحص لوكلاء الذكاء الاصطناعي: لم يُقَس.

#### حدود معروفة

- **المنصات:** بُني الإصدار وجُرِّب على macOS (معالج Apple، arm64)، وLinux (x86_64 وaarch64)، وWindows (x86_64)، بـChromium 159.0.8154.6. واجتازت حزم كل منصة اختبارات المطابقة كلها، بأجوبة متطابقة بايتًا ببايت بين المنصات.
- **Linux:** يحتاج الملف التنفيذي وعجلة Python إلى glibc 2.28 فأحدث، وجُرِّبا على Ubuntu 24.04.
- **على macOS وحده:** قياس دقة الحبر مقارنةً برسم المتصفح (الأرقام أعلاه)، واختبارات القبول، والتحقق من MCP وSARIF بالأدوات الرسمية، وربط خطوط النظام بملفاتها.
- **لم تُختبر:** مهلة أدوات MCP على Windows.
- **الملفات التنفيذية** غير موقّعة، ولم توثّقها Apple.
- **Python:** تعلن الحزمة 3.10 فأحدث، وجُرِّبت على 3.12 وحده.
- **Node:** حزمتا npm تحتاجان 24.16 أو أحدث.
- **المسبار** لا يقرأ `iframe` ولا Shadow DOM ولا النص المولَّد من CSS، ولا يعرف أسطر النص المدوَّر أو العمودي.
- **التشكيل عبر عنصر** (`ف<b>ي</b>`)، أو عبر مسافة مطوية لا صندوق لها، لا يُحاكى: نص العنصر الداخلي ليس في قراءة العنصر الذي يحتويه.
- **قياس الصفحات وإصلاحها** من سطر الأوامر وخادم MCP وحدهما، ويحتاجان فوق الملف التنفيذي Node 24.16 أو أحدث والمسبار `@tastir/probe` وChromium. أما Python و`@tastir/core` فيحوّلان قراءة المسبار إلى بيانات المشهد، ولا يشغّلان متصفحًا.
- **الإصلاح** تعديل CSS موضعي في HTML وحده.
- **SARIF:** يجتاز مخطط OASIS وأداة Microsoft، مع تحذيرين إرشاديين (`SARIF2005` و`SARIF2017`).

#### ليس في هذا الإصدار

- الإصلاح الآلي بلا طلب.
- استنتاج عقد من صفحة قائمة.
- قراءة SVG وPDF، والاتساق عبر الصفحات.
- الشبكات الكسرية للمطبوعات.

---

## English

### 0.2.0: Measurement Integrity (2026-12-13)

Fixes from a review of all of 0.1.0. The main one: `tastir measure` gave wrong ink for texts whose letters CSS places elsewhere than the font alone would, and did not say so. Measure your pages again if you rely on the ink of their texts.

**Upgrading from 0.1.0**

- **Upgrade the core and the probe together.** With the 0.1.0 probe, the 0.2.0 core abstains on the ink of texts it measures with its own probe, such as text under `zoom`. The 0.1.0 core keeps its errors whichever probe it runs.
- **Some ink that was a number is now unknown,** so the rules that measure it abstain. Latin text with `letter-spacing` or `uppercase` is the most common case, and bold text with no bold font file.
- **Some documents are now refused:** scales and grids past their limits, objects written as arrays, and frames whose parents lead back to them. `repair` refuses a backslash outside a string, and an unquoted `url(…)` that holds a space, a parenthesis or a quote.
- **The `verify` report** gives a rotated element by its four corners, and its baseline by its two ends; both used to be unknown. In Rust, `tastir_core::verify::Shape` has two more variants for them.
- **The format versions are unchanged.** The schemas now state the lowest and highest numbers that are accepted.

**Measuring** ([ADR-0025](docs/adr/0025-ink-only-where-the-browser-put-it.md), in Arabic)

- **The ink of a wrapped Arabic paragraph** was off by the width of a space on every line but the last (about 7px at 32px), so `no-overflow` reported a violation that was not there. It is now within the stated accuracy.
- **Ink is given only where the font and the browser agree:** the core compares the place of every letter with the browser's, within 0.5px. What CSS changes and Tastir does not model (`letter-spacing` on Latin text, `text-transform`, `font-size-adjust`, font features, a bold or an italic the browser synthesises, an ellipsis) now has unknown ink, with the reason. It used to be a wrong number.
- **Now measured,** where the ink was wrong: `justify`, `word-spacing`, `zoom`, columns, `unicode-bidi: plaintext`, numbers after an Arabic word on a line of two fonts, and a variable font asked for a weight outside the range its rule declares.
- A line feed in the source of a paragraph no longer fails the whole page.
- **On Linux** the probe places letters where it does on macOS and Windows. Chromium used to round the advance of every letter to a whole pixel there, which moved lines by a few pixels and the drawing away from the ink given.
- An element inside a rotated one is read at its own size. It used to be read larger.
- Text in `display: contents` elements is read, and so are pages that scroll themselves on load. Clipping on one axis (`overflow-x: clip`) no longer clips the other.

**Checking**

- **`spacing` with a member whose geometry is unknown:** the member was dropped and its neighbours judged as consecutive, which gave a false violation. It now keeps its place, and the two pairs it is in abstain.
- **A deviation equal to the tolerance is within it.** 16.1 against 16 with a tolerance of 0.1 was a violation, and 15.9 a pass, because of how binary numbers represent decimals.
- Contract selectors accept ids with CSS escapes, as the probe writes them: `#\32 024` for the element whose id is `2024`.
- Text sizes under `zoom` are judged as drawn.

**Verifying and repairing**

- **`verify` and `repair` see a rotated element move.** They used to accept an edit that moved one.
- An edit that resizes or restyles a rotated or vertical text is rejected as `unverifiable`: its lines are unknown, so a change in how it wraps cannot be seen. It used to be accepted.
- An edit written as a keyword that the browser computes to another form (`color: red`, `font-weight: bold`) is no longer rejected as `edit-not-applied`.

**Design tokens and contracts**

- A DTCG file in which a group extends one that contains it (`$extends`) is now a named error. It used to crash the command line, the MCP server and the Python process.
- A modular scale reaches at most 4096 steps from its base, and a grid has at most 4096 columns; `validate` refuses more with `over-limit`. A small document could keep `check` computing without end, and the MCP server too busy for any request after it.
- An object written as an array is refused, as the schema says. A rectangle written `[x, y, width, height]` used to be misread and judged. `validate` also refuses frames whose parents lead back to them (`frame-cycle`).
- An alias of an alias has the type of its value, and a percent-encoded `$ref` is read.

**Commands and packages**

- `repair` refuses a CSS value that holds more than one declaration. Such a value could change another element and still be accepted.
- The MCP server answers a malformed line or an invalid request with an error and goes on; one bad byte used to end it. `max_bytes` covers the notes beside the document.
- Closing the output early (`| head`) no longer makes a command panic, and its exit code stands.
- The numbers in a truncated output are those of the whole document to the last digit.
- `@tastir/core` refuses `NaN` and `Infinity` inside a document. They used to become `null`.

**For contributors**

- `scripts/ink-gate.sh`: a gate that compares the ink of texts with Chromium's raster. It runs on all four platforms when the packages are built, with a check that the same page gets the same verdict on each.
- The conformance runner catches extra fields and unknown rules, and `--require-all` fails on every unanswered case. The suite now has 1043 cases, 684 of them Arabic.
- The gates use the checkout's probe even where another one is installed on the machine. They used to take the installed one first.
- `tools/check_versions.py` also checks the version in the install links and commands of the guides, and the title of the release notes.

### 0.1.0 (2026-12-11)

The first release of Tastir. It plans a page's typographic and geometric system before the page is designed, then measures what the browser drew from the HTML and checks it against a contract the designer declared.

**The name:** the project was called Lutea during development and became Tastir before publication, by Sultan's decision on 2026-12-10: LUTEA is a registered trademark in force that covers software, and its npm scope is taken ([ADR-0021](docs/adr/0021-rename-to-tastir.md)). Nothing was published under the old name, so there is nothing to migrate: the packages, commands, environment variables (`TASTIR_*`) and format tags (`tastir.*`) carry the new name only.

Every capability below is either **stable** (established by computation and measurement) or **experimental** (it rests on a judgement not yet calibrated with people). The [capability matrix](docs/capabilities.en.md) gives the evidence and the limits of each.

#### Stable

**Measuring**

- `tastir measure` renders a page in Chromium and writes a *scene*: element boxes, text lines and ink bounds. Over 576 edges of the test buttons, ink edges differ from Chromium's raster by 0.08px at the median and 0.55px at the 95th percentile.
- Text ink is computed from the font file after shaping, with marks separated from base letters.
- A `<br>` with no space around it ends the shaping context, as it does in the browser, so an Arabic letter before it does not join the letter after it. The probe fragment says which text nodes the browser shapes as one text (`joins_previous`), such as two nodes with only a comment between them.
- The probe runs Chromium with its sandbox on, which limits what a hostile page can reach. Where the environment cannot give it one (a Docker container without privileges, or Ubuntu 23.10 and later), measuring fails and says so, and never retries without the sandbox. `TASTIR_PROBE_NO_SANDBOX=1` turns it off explicitly, for pages you trust, and every run then says it is off.

**Checking and repairing**

- `tastir check` applies six rules to a scene: start-edge alignment, font sizes belonging to the contract's tokens, spacing, centring, overflow and clipping, and font identity. Every finding is a violation, a pass, or an abstention with its reason.
- Centring is measured against a target you name: box, ink or baseline.
- DTCG 2025.10 token import, and an annotated SVG.
- `tastir verify` compares two scenes and reports the side effects of an edit.
- `tastir repair` edits a copy of the page when you ask, measures it again, and rejects an edit that moves another element or changes how text wraps.

**Planning**

- `tastir plan` turns your intent into a contract, says where each value came from, and tells you which constraints cannot be met before you build.
- A pixel-aware type scale with the `opsz` axis, an integer grid, a vertical rhythm and a spacing unit.
- A line height at which the ink of consecutive lines does not collide, as measured on the test corpus at 16px for the characters the font covers.
- Line count estimates with a stated error of one line: 348 of 348 test paragraphs fall within it, 345 exactly.
- Three bundled profiles: UI, slides and editorial.
- A text sample longer than 4096 code points is not estimated, and the output says why (`sample-too-long`).
- The `ink-area` harmonization measure counts overlapping ink once: the union of the glyphs, not the sum of their contours ([ADR-0024](docs/adr/0024-ink-area-v2.md)). A font that draws less than half of the measured texts is not planned from, and the plan says why.

**Surfaces and outputs**

| Surface | What it is |
|---|---|
| `tastir` | The command line |
| `tastir mcp` | An MCP server with six tools and a per-call time limit (120 s, change it with `--timeout`) |
| Python `tastir` | Checks, verifies, plans, and turns a probe fragment into a scene |
| `@tastir/core` | The core as wasm32, for Node and the browser; it does what the Python binding does |
| `@tastir/probe` | The probe that reads a page in Chromium |

- `check` writes JSON or SARIF 2.1.0.
- `--max-bytes` sets a size budget for the output and says what was left out. The contract inside a plan report is never cut, so that output can exceed the budget, and says so.
- The core turns a probe fragment into a scene, so `@tastir/core` and the Python binding measure from the packages: the host gives the font bytes, and each face takes the font whose SHA-256 matches its own. A missing font is an error that names it, unless you allow it, in which case the ink of its text is unknown ([ADR-0023](docs/adr/0023-measure-from-the-packages.md)).
- `tastir measure` finds an installed probe by itself: in the `node_modules` of the working directory or above, or `tastir-probe` on `PATH`. `TASTIR_PROBE` is for any other location.
- The native core, wasm32, the MCP server and Python give byte-identical answers on the conformance suite: 1006 cases in nine kinds, including 664 Arabic ones, all passing.

**Distribution**

| Channel | What is published there |
|---|---|
| crates.io | `tastir-cli`, `tastir-core`, `tastir-surface` and `tastir-conformance` |
| npm | `@tastir/core` and `@tastir/probe` |
| PyPI | `tastir`: wheels for macOS (arm64), Linux (x86_64 and aarch64) and Windows (x86_64), with no source distribution |
| GitHub release page | The binary for the four platforms, the wheels, the two npm packages, and their checksums in `SHA256SUMS` |

#### Experimental

The mechanism works; whether the judgement or the default is right has not been tested with people:

- How precise the rules are on real templates (false alarms and misses): not measured.
- The 0.5px tolerance in the bundled profiles: an assumption, which you can change in the contract.
- The centring target for Arabic text: no default, so you name it.
- Harmonizing Arabic with Latin: no default target. The `ink-height` and `ink-area` targets measure the test corpus with the content samples, or the samples alone with `corpus: samples`. Characters the font has no glyph for are left out, and the plan says so.
- Whether the planned line heights look right: not tested with readers. For Arabic they come to about 2.0–2.25 times the font size in the test fonts.
- Whether the check loop helps AI agents: not measured.

#### Known limitations

- **Platforms:** built and tested on macOS (Apple silicon, arm64), Linux (x86_64 and aarch64) and Windows (x86_64), with Chromium 159.0.8154.6. Each platform's packages pass the whole conformance suite, with byte-identical answers across platforms.
- **Linux:** the binary and the Python wheel need glibc 2.28 or later, and were tested on Ubuntu 24.04.
- **On macOS only:** the ink accuracy measured against the browser's rendering (the figures above), the acceptance gates, the MCP and SARIF checks with the official tools, and system font resolution.
- **Untested:** the MCP tool timeout on Windows.
- **The binaries** are neither code-signed nor notarized.
- **Python:** the package declares 3.10 and later, and has been tested on 3.12 only.
- **Node:** both npm packages need 24.16 or later.
- **The probe** does not read `iframe`, shadow DOM or CSS generated content, and does not know the lines of rotated or vertical text.
- **Shaping across an element** (`ف<b>ي</b>`), or across collapsed white space with no box, is not modelled: an inner element's text is not in the fragment of the element that contains it.
- **Measuring and repairing pages** is available from the command line and the MCP server only, and needs, besides the binary, Node 24.16 or later, the probe (`@tastir/probe`) and Chromium. Python and `@tastir/core` turn a probe fragment into a scene, and run no browser.
- **Repair** makes local CSS edits in HTML only.
- **SARIF:** passes the OASIS schema and Microsoft's validator, with two advisory warnings (`SARIF2005`, `SARIF2017`).

#### Not in this release

- Automatic repair without a request.
- Inferring a contract from an existing page.
- Reading SVG or PDF, and consistency across pages.
- Fractional grids for print.
