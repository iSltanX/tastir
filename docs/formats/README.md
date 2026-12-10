# صيغ تسطير (Tastir) v0

> الحالة: **v0.1 معتمدة** · 2026-12-09 (اعتمدها سلطان عند نقطة توقف M0). **والمشهد 0.2 والعقد 0.3** · 2026-12-10 بقرار [ADR-0012](../adr/0012-format-0.2-before-the-check-loop.md) و[ADR-0015](../adr/0015-contract-0.3-center-in-own-box.md)، **والنتائج 0.2** بقرار [ADR-0013](../adr/0013-findings-0.2-diagnostics-and-abstain-reasons.md). ولا تتغير إلا بقرار معماري موثّق ([ADR-0004](../adr/0004-scene-format-and-conformance-suite.md)).
> **وما أضافه التخطيط معتمد في 2026-12-10** (ADR-0016 و0017 و0018): **ففي PP.1** ([ADR-0016](../adr/0016-intent-profile-derivation.md)): صيغ التخطيط الثلاث (النية، والملف التعريفي، وتقرير التخطيط)، والعقد 0.4 إضافةً خالصة تُبقي قراءة 0.3 كما هي. **وفي PP.2** ([ADR-0017](../adr/0017-typographic-planning.md)): سببا الجدوى `above-maximum` و`not-distinct` والبند الضمني `scale.type` في تقرير التخطيط، إضافةً خالصة. **وفي إصلاح ثغرة بوابة MP** ([ADR-0017 §8](../adr/0017-typographic-planning.md)): رمز الحجم المواءَم `font.harmonized-size.<role>`، وحقلا `harmonized` و`descendants` في قاعدة `size-in-tokens` بالعقد 0.4 وحده، إضافةً خالصة. **وبصمة النية** (أقرّ سلطان إضافتها في 2026-12-10، ضمن [ADR-0016 §3](../adr/0016-intent-profile-derivation.md)): حقل `sha256` الاختياري في مرجع `intent` بالعقد 0.4، إضافةً خالصة.

صيغ JSON، ومخططاتها مولَّدة من أنواع Rust في `crates/tastir-core`، فلا مصدرين للحقيقة:

| الصيغة | الوسم | المخطط | النوع في Rust |
|---|---|---|---|
| المشهد | `tastir.scene/0.2` | [`schemas/tastir.scene.v0.2.schema.json`](../../schemas/tastir.scene.v0.2.schema.json) | `scene::Scene` |
| العقد | `tastir.contract/0.4`، ويُقرأ `0.3` كما هو | [`schemas/tastir.contract.v0.4.schema.json`](../../schemas/tastir.contract.v0.4.schema.json)، و[`…v0.3…`](../../schemas/tastir.contract.v0.3.schema.json) | `contract::Contract` |
| النتائج | `tastir.findings/0.2` | [`schemas/tastir.findings.v0.2.schema.json`](../../schemas/tastir.findings.v0.2.schema.json) | `findings::Findings` |
| النية | `tastir.intent/0.1` | [`schemas/tastir.intent.v0.1.schema.json`](../../schemas/tastir.intent.v0.1.schema.json) | `intent::Intent` |
| الملف التعريفي | `tastir.profile/0.1` | [`schemas/tastir.profile.v0.1.schema.json`](../../schemas/tastir.profile.v0.1.schema.json) | `profile::Profile` |
| تقرير التخطيط | `tastir.plan/0.1` | [`schemas/tastir.plan.v0.1.schema.json`](../../schemas/tastir.plan.v0.1.schema.json) | `plan::PlanReport` |

ومخطط العقد 0.3 يُولَّد من النوع نفسه بإسقاط ما أضافه 0.4 (`intent` ببصمته، و`from`، و`harmonized` و`descendants` في قاعدة الحجم)، وبقي متطابقًا بايتًا ببايت مع الملف المعتمد. **ومنذ تغيير الاسم** ([ADR-0021](../adr/0021-rename-to-tastir.md)) صار يساوي الملف المعتمد بعد التحويل، مقارنةً بقيم JSON، ولا يختلف عنه إلا في ترتيب `$defs`.

```bash
cargo run -p tastir-cli -- validate examples/research/drift.scene.json
```

```bash
cargo run -p tastir-cli -- schema --out schemas
```

الأمر الأول يتحقق من مستند بمخططه وبالتحقق الدلالي معًا. والثاني يعيد توليد المخططات بعد أي تغيير في الأنواع. والتكامل المستمر يرفض مخططًا لا يطابق الأنواع.

## القواعد التي تحكم الصيغ

1. **كل رقم في إطار ووحدة.** المشهد يعلن إطاراته (`frames`)، ولكل إطار وحدته (`css-px` أو `pt` أو `mm` أو `device-px` أو `font-unit`) واتجاه محوره الرأسي ومصفوفة تحويله. وكل عنصر يسمّي إطاره. وكميات الحروف المشكَّلة بوحدات تصميم الخط، معلنةً في `shaping.unit`.
2. **المجهول قيمة صريحة:** `{"unknown": "<السبب>"}` بأسباب محددة (`not-computed`، `font-file-unavailable`، `glyph-outline-missing`، `unsupported-by-adapter`، `not-applicable`، و`adapter-perturbed` منذ 0.2: قياس المحوّل أفسد المستند فلم تُقرأ القيمة). و`null` في موضع القيمة يرفضه المخطط، والحقل الإلزامي لا يغيب: من لم يحسب قيمة يكتب سبب جهله بها، لا صفرًا.
3. **الهندسات مسمّاة ولكل منها مصدرها:** `layout` و`ink` و`control` و`visible`، ومصدر كل منها `adapter` أو `core-analytic` أو `raster` أو `estimated` ([ADR-0005](../adr/0005-analytic-ink-and-named-geometries.md)).
4. **الإزاحات النصية بوحدة معلنة إلزامًا** في كل مدى (`unit`)، وهي في المشهد نقاط الشيفرة (`codepoint`)، والعناقيد كذلك. والمحوّلات تحوّل من UTF-16 أو UTF-8 عند الحدود بـ`text::convert_offset`، والإزاحة الواقعة داخل حرف خطأ لا تقريب ([ADR-0006](../adr/0006-logical-coordinates-and-text-offsets.md)).
5. **الإحداثيات فيزيائية في المشهد، ومنطقية في العقد والنتائج** (`inline-start` و`inline-end` و`block-start` و`block-end`). والذي يحدد `inline-start` هو اتجاه **الكتلة الحاوية** لا اتجاه النص داخل العنصر: سطر عربي في صفحة LTR يبدأ من يسار الصفحة. والدوال في `logical`، ومعها اختبارات خاصّية للمرآة والإزاحة والتكبير.
6. **لكل قيمة في العقد مصدرها:** `declared` (الافتراضي إن لم يُذكر)، أو `planned` (ومعه اسم اشتقاقه في `derivations`)، أو `proposed` (لا يُفحص حتى يُعتمد) ([ADR-0002](../adr/0002-declared-contract-is-the-source-of-truth.md) و[ADR-0010](../adr/0010-planning-before-design.md)). والرموز بصيغة DTCG 2025.10، ومصدرها في `$extensions["org.tastir"]`. **ومنذ العقد 0.4** يقول الاشتقاق أين أُعلن كل مدخل (`from`: في النية أو الملف التعريفي بمؤشر JSON، أو قيمة اشتقاق آخر)، ويسمّي العقد نيته (`intent`) ([ADR-0016](../adr/0016-intent-profile-derivation.md)). **وبصمة النية** `intent.sha256` (اختيارية): SHA-256 للبايتات نفسها التي قُرئت منها النية حين خُطِّط العقد، بـ64 رقمًا ست عشريًّا صغيرًا، فتربط مؤشرات `from: {intent: …}` بنسخة واحدة من النية. وتغيب حين لم يكن عند المخطِّط بايتات أصلية (نية سُلِّمت كائنًا محلَّلًا)، ولا تُحسب أبدًا من إعادة تسلسل.
7. **أوليات النظام في العقد** منذ v0: السلالم (`explicit` أو `modular` مع التقريب)، والشبكات (بهوامش منطقية)، والإيقاع الرأسي، وسلالم المسافة، والمواءمة بين الكتابات بهدف مسمّى ولا افتراضي له قبل R3.
8. **ست قواعد في v0** (تُنفَّذ في P2.1): `align-edge` و`size-in-tokens` و`spacing` و`center` و`no-overflow` و`font-identity`. وكل قاعدة مقيسة تعلن تسامحها بوحدته وسببه، والاستثناء يعلن سببه. ولقاعدة `center` منذ 0.2 إزاحة معلنة اختيارية `offset` عن خط منتصف الحاوية نحو نهاية المحور، والمقارن بالتسامح `المقيس − الإزاحة`. ومنذ العقد 0.3 حاوية `container`: `parent` (الافتراضي) أو `self`، أي حبر العضو أو خط أساسه في صندوقه هو، وهو نمط الزر أو الشارة ذات النص المباشر ([ADR-0015](../adr/0015-contract-0.3-center-in-own-box.md)).
9. **ثلاث حالات للنتيجة:** `violation` أو `pass` أو `abstain`، والامتناع بسبب محدد (منها `excepted-by-contract` و`not-adopted`، و`not-applicable` و`unit-not-convertible` منذ 0.2). وما يقوله الفحص عن العقد نفسه (محدد لا يُحلّ، قاعدة بلا أعضاء) في `diagnostics` منذ 0.2، لا في النتائج.

## التحقق الدلالي

ما لا يقوله المخطط تفحصه `validate`، ولكل مشكلة رمز ثابت:

| الرمز | المعنى |
|---|---|
| `duplicate-id`، `dangling-ref` | معرّف مكرر، أو إشارة إلى ما لا يوجد |
| `rect-ill-formed` | مستطيل غير مرتب أو غير منتهٍ |
| `offset-unit-not-codepoint`، `range-out-of-bounds`، `cluster-outside-run` | إزاحات نصية بغير الوحدة القانونية، أو خارج النص، أو داخل حرف |
| `token-type-mismatch` | قيمة رمز لا توافق `$type` |
| `planned-without-derivation` | قيمة مخطَّطة بلا اشتقاق |
| `tolerance-missing`، `tolerance-ill-formed` | قاعدة مقيسة بلا تسامح، أو تسامح بلا سبب |
| `grid-does-not-add-up` | الهوامش والأعمدة والفواصل لا تساوي عرض الحاوية |
| `offset-ill-formed` | إزاحة توسيط غير منتهية أو بوحدة ليست طولًا (0.2) |
| `center-self-box` | `container: self` مع الهدف `box`: الصندوق في نفسه موسّط دائمًا (العقد 0.3) |
| `summary-mismatch` | خلاصة النتائج (أو تقرير التخطيط) لا تعدّها |
| `field-not-in-version` | `intent` أو `from`، أو `harmonized` أو `descendants` في قاعدة حجم، في عقد 0.3 (العقد 0.4) |
| `font-size-only` | `harmonized` أو `descendants` في قاعدة `size-in-tokens` لخاصية غير `font-size`: الحقلان يحكمان على مجاري النص، والمجرى يحمل حجمًا لا ارتفاع سطر (العقد 0.4، والملف التعريفي) |
| `pointer-ill-formed`، `derivation-cycle` | مصدر مدخل ليس مؤشر JSON، أو اشتقاق يعتمد على نفسه (العقد 0.4) |
| `bad-sha256` | بصمة ليست 64 رقمًا ست عشريًّا صغيرًا: بصمة خط في المشهد أو في النية، وبصمة النية `intent.sha256` في العقد 0.4 |
| `id-ill-formed`، `reserved-id` | معرّف في النية أو الملف ليس كلمات صغيرة بشرطات، أو مدخل مساحة يأخذ اسم أولية مخطَّطة (`type` و`space` و`rhythm` و`harmonization`) |
| `size-missing`، `size-ambiguous`، `unit-not-length`، `unit-missing` | مدخل مساحة بلا مقاس أو بمقاسين، ووحدة ليست طولًا، وأطوال شبكة بلا وحدة |
| `script-ill-formed`، `script-without-font`، `languages-empty` | كتابة ليست رمز ISO 15924، أو بلا خط، أو بلا لغات |
| `convention-without-source` | قاعدة أو مقاس أو اختيار افتراضي أو قيد في ملف تعريفي لا يستشهد بمصدر |
| `profile-grid-entry` | ملف تعريفي يسمّي مدخل مساحة أو شبكة، وهو لا يعرف المداخل |
| `value-not-derived`، `input-without-source`، `plan-format` | في عقد مخطَّط: قيمة ليست `planned` باشتقاق، أو مدخل بلا مصدر، أو عقد بغير 0.4 |
| `reason-mismatch`، `method-missing` | حكم جدوى سببه لا يوافق حالته، أو قيمة معلّقة لا تسمّي طريقتها |
| `preset-unit-mismatch` | مقاس مسبق بوحدة غير وحدة المساحة (عند التخطيط) |

## الفحص (`tastir check`، P2.1)

```bash
tastir check examples/research/drift.scene.json examples/research/template.contract.json \
  [--format json|sarif] [--annotate out.svg] [--background page.png] [--tokens tokens.json]...
```

يقيّم العقد على المشهد إلى نتائج بالحالات الثلاث (`tastir-core::check`، دوال خالصة تُبنى إلى wasm32)، ويكتب صيغة النتائج (الافتراضي) أو SARIF 2.1.0 في المخرج القياسي، وصورة مشروحة SVG من هندسة المشهد إن طُلبت، فوق لقطة PNG يمرّرها المستدعي. و`--tokens` يستورد ملف رموز DTCG 2025.10 إلى رموز العقد قبل الفحص (`tastir-core::dtcg`). والملاحظات (محدد لا يُحلّ، وقيمة لا تُستعمل) وخلاصة في سطر إلى مخرج الأخطاء. الخروج: 0 بلا مخالفة، و1 بمخالفة، و2 لخطأ في الاستعمال أو القراءة أو مستند غير صالح (يُرفض المستند غير الصالح ولا يُفحص).

**دلالات مشتركة:**

- **لا نتيجة بلا قاعدة:** نتيجة لكل عنصر تغطيه القاعدة (ولكل زوج متتالٍ في `spacing`). وعناصر النتيجة: **الموضوع أولًا** ثم ما قيس به (الأب في `center` و`no-overflow`، والسابق في `spacing`).
- **الأعضاء:** اتحاد أعضاء أدوار القاعدة بترتيبها بلا تكرار: `select.elements` ثم ما يطابقه `select.css` بترتيب المستند. والمحدد CSS يُحلّ **على مرساة العنصر في المشهد** (`anchor.selector`) بمجموعة فرعية معلنة (خطوات `#id` و`tag` و`*` و`tag:nth-of-type(n)` و`tag:nth-child(n)` بالمركّب `>`، وطول السلسلة مساوٍ لطول المرساة)، وما خرج عنها يُعلن ولا يُخمَّن. والمعرّف الغائب عن المشهد ← `abstain` (`no-match`).
- **الاستثناء** ← `abstain` (`excepted-by-contract`) وسببه في `detail`، والمستثنى ليس قرينًا لغيره. **والقيمة المقترحة لا تُفحص:** قاعدة أو شبكة `proposed` ← `abstain` (`not-adopted`)، والمقيس الذي لا يطابق إلا قيمة مقترحة ← `abstain`؛ أما الذي لا يطابق قيمة معتمدة ولا مقترحة فمخالفة، لأن اعتماد المقترح لا يغيّرها.
- **المجهول يبقى مجهولًا:** هندسة مجهولة ← `abstain` (`font-file-unavailable` إن كان ذلك سببها، و`geometry-unknown` وإلا)، لا صفر.
- **الحكم:** `violation` إن كان `|المقيس − المتوقع| > التسامح`، و`pass` وإلا، بوحدة الإطار الجذر (تُحوَّل وحدات العقد؛ و`rem` والنسبة بلا أساس لا تُحوَّلان، فتُعلنان).
- **المتوقع أقرب القيم المسموحة. وكسر التعادل** (قيمة في منتصف قيمتين، كـ18 بين 16 و20): القيمة التي يستعملها أكثر أعضاء القاعدة الآخرين، ثم الأصغر، ويُذكر التعادل في الدليل. والحكم لا يتغير بكسر التعادل، فالذي يتغير مرجع `delta` وحده.
- `allowed.scales` يسمّي سلالم الأحجام (`system.scales`) وسلالم المسافة (`system.spacing`، قيمها `base · m`) معًا.

**القواعد الست:** المحاذاة (`align-edge`) من بداية حاوية الشبكة، وهي أقرب سلف عرضه عرض الشبكة ثم امتداد الإطار الجذر، أو إلى الإحداثي الذي يشترك فيه أكثر الأعضاء (`shared`)؛ وعضوية الحجم (`size-in-tokens`) لكل حجم مختلف في مجاري العنصر، ومنذ العقد 0.4: مجاري الكتابة الثانية لمواءمة في العقد تُحكَم بالقيم `harmonized` وغيرها بـ`allowed`، ومع `descendants` تُحسب مجاري العناصر التي تحت العضو في المشهد معه؛ والتباعد (`spacing`) بين المتتاليين على المحور؛ والتوسيط (`center`) في صندوق الأب بالهدف المسمّى والإزاحة المعلنة؛ والتجاوز والقص (`no-overflow`) خارج صندوق الأب وخارج قصّ العنصر؛ وهوية الخط (`font-identity`) نسبةً من نص العنصر بنقاط الشيفرة في وجه مسموح، والمتوقع 1. والتفصيل في توثيق `crates/tastir-core/src/check/mod.rs`.

**التقارير** (`tastir-core::report`): SARIF يجعل المخالفة `kind: fail` بمستوى شدة القاعدة، والمطابقة `pass`، والامتناع `notApplicable` إن كان العقد هو الذي نحّى القاعدة (استثناء أو اقتراح) و`open` وإلا، وموقع النتيجة مرساة العنصر (`logicalLocations`) في مستند المصدر (`artifactLocation`)، والنتيجة كاملة في `properties.tastir`. والصورة المشروحة تحمل صناديق العناصر، والخط المتوقع (متقطع) والمقيس، والجزء البارز، وتسمية بالقاعدة والفرق.

## الإصدارات

`MAJOR.MINOR` في الوسم. والقراءة صارمة: الحقل المجهول يُرفض، لأن خطأ إملائيًّا في عقد (`tolerence`) يجب ألا يمرّ صامتًا. فكل تغيير يرفع `MINOR` على الأقل، ويتحدّث معه القارئ والمرجع في المستودع نفسه. وتغيير يكسر المستندات القائمة يرفع `MAJOR` بقرار معماري.

### سجل الإصدارات

| الإصدار | التاريخ | ما تغيّر |
|---|---|---|
| 0.1 (الثلاث) | 2026-12-09 | الإصدار الأول، اعتُمد عند نقطة توقف M0 |
| المشهد 0.2 والعقد 0.2 | 2026-12-10 | إزاحة `center` المعلنة، وسبب `adapter-perturbed`، وتوثيق `clip` و`TextLine.layout` و`TextRun.origin` و`ShapedGlyph.ink` ([ADR-0012](../adr/0012-format-0.2-before-the-check-loop.md)). إضافة خالصة: كل مستند 0.1 صالح بعد تغيير وسمه، ونُقلت مستندات المستودع كلها |
| النتائج 0.2 | 2026-12-10 | `diagnostics`، وسببا الامتناع `not-applicable` و`unit-not-convertible` ([ADR-0013](../adr/0013-findings-0.2-diagnostics-and-abstain-reasons.md)) |
| العقد 0.3 | 2026-12-10 | `container: self` في قاعدة `center`، وتحقق `center-self-box` ([ADR-0015](../adr/0015-contract-0.3-center-in-own-box.md)) |
| العقد 0.4، والنية 0.1، والملف التعريفي 0.1، وتقرير التخطيط 0.1 | 2026-12-10 | `intent` ومصادر مدخلات الاشتقاق `from` في العقد، إضافةً خالصة، ويُقرأ 0.3 كما هو؛ وصيغ التخطيط الثلاث ([ADR-0016](../adr/0016-intent-profile-derivation.md)) |
| تقرير التخطيط 0.1 (تتمّة PP.2) | 2026-12-10 | سببا الجدوى `above-maximum` و`not-distinct`، قبل اعتماد الصيغة، إضافةً خالصة: كل تقرير سابق يُقرأ كما هو ([ADR-0017](../adr/0017-typographic-planning.md)) |
| العقد 0.4، والملف التعريفي 0.1، وتقرير التخطيط 0.1 (إصلاح ثغرة بوابة MP) | 2026-12-10 | حقلا `harmonized` و`descendants` الاختياريان في قاعدة `size-in-tokens`، في 0.4 وحده؛ ورمز `font.harmonized-size.<role>` بطريقة `harmonization.secondary-size/1`، وبنود `min-font-size.harmonized/1`. إضافة خالصة: مخطط 0.3 لم يتغير بايتًا، وكل عقد أو تقرير سابق يُقرأ كما هو ([ADR-0017 §8](../adr/0017-typographic-planning.md)) |
| تقرير التخطيط 0.1 (تتمّة PP.3) | 2026-12-10 | لا تغيير في أي مخطط: طرق `grid.integer-solve/1` و`rhythm.from-base-unit/1` و`spacing.from-base-unit/1`، والبند الضمني `spacing.space`، ولم يعد `plan` يخرج `method-pending` ([ADR-0018](../adr/0018-geometric-planning.md)) |
| العقد 0.4، وتقرير التخطيط 0.1 (بصمة النية) | 2026-12-10 (أقرّه سلطان) | حقل `sha256` الاختياري في مرجع `intent`: بصمة بايتات النية التي خُطِّط منها العقد، ويرفض `validate` بصمة مشوّهة بـ`bad-sha256`. إضافة خالصة: مخطط 0.3 لم يتغير بايتًا، وكل عقد أو تقرير سابق يُقرأ كما هو، وأُعيد توليد `examples/planned/*` و`demos/mp-intent-to-page/{plan,contract}.json` فزاد كلٌّ منها هذا الحقل وحده. وإسقاط `plan` في حزمة المطابقة لا يحمل `contract.intent`، فلم تتغير أجوبتها ([ADR-0016 §3](../adr/0016-intent-profile-derivation.md)) |
| تقرير التخطيط 0.1، والمغلّف المقطوع 0.1 (MR، PR.1) | 2026-12-10 | سبب الامتناع `sample-too-long` في الجدوى وفي `unplanned`، لعيّنة فوق 4096 نقطة رمزية. وقوائم تقرير التخطيط في الميزانية، و`--max-bytes` في `tastir plan`. إضافة خالصة: كل تقرير سابق يُقرأ كما هو، ولم يتغير أي تقرير محفوظ ولا جواب في حزمة المطابقة إلا ما أُضيف لها ([ADR-0020](../adr/0020-sample-limit-and-tool-timeout.md)) |
| الصيغ كلها (تغيير الاسم، M4) | 2026-12-10 (قرار سلطان) | الوسوم `tastir.*` بدل وسوم الاسم الأول بالإصدارات نفسها، و`$id` في المخططات، ومفتاح الامتداد `org.tastir`. البنية لم تتغير، ولا قارئ للوسوم القديمة لأن شيئًا لم يُنشر ([ADR-0021](../adr/0021-rename-to-tastir.md)) |

**دلالات تُقرأ مع الأنواع** (موثّقة فيها وفي المخطط المولَّد): `Element.clip` في إطار العنصر؛ و`TextLine.layout` مستطيل السطر كما يبلّغه المحوّل (في HTML صندوق محتوى الخط، لا صندوق السطر في CSS)؛ و`TextRun.origin` الطرف الأيسر البصري للمجرى أيًّا كان اتجاهه؛ و`ShapedGlyph.ink` بوحدات الخط نسبةً إلى أصل الحرف قبل الإزاحات. ولا وحدة مربعة: المساحات تشخيص في واجهة Rust لا في النتائج.

## العيّنات

| الملف | المحتوى | مصدره |
|---|---|---|
| `examples/research/{clean,drift,alternate}.scene.json` | صناديق التخطيط لعيّنات البحث الثلاث كما قاسها Chromium 159. والحبر والخط الفعلي «مجهولان» صراحة لأن مسبار البحث لم يحسبهما | `results/browser.json` في الحزمة الأساسية |
| `examples/research/template.contract.json` | عقد القالب: شبكة أربعة أعمدة، وسلّم 1.25 على 16px، وثلاث قواعد | `fixtures/truth.json` |
| `examples/research/drift.findings.json` | **ناتج `tastir check` الحقيقي** على مشهد الانحراف وعقد القالب: عشرون نتيجة، منها المخالفات الثلاث المحقونة (`grid.panels/panel-1` بفرق 4px، و`grid.masthead/title` بفرق 8px، و`type.sizes/label-2` بفرق 2px) بالعقد لا بالاستنتاج. واختبار `crates/tastir-core/tests/check_examples.rs` يعيد حسابه ويفشل إن اختلف | `tastir check examples/research/drift.scene.json examples/research/template.contract.json` |
| `examples/mirror/save-{ltr,rtl}.scene.json` | زر عربي «حفظ» بتشكيل وحبر حقيقيين من D1، ومرآته RTL. واختبار يثبت تساوي المواضع المنطقية | `results/native.json` في D1 |
| `examples/buttons/labels.contract.json` | عقد تسميات الأزرار: توسيط بالصندوق على المحور المضمّن، وبالحبر على محور الكتلة، وبخط الأساس بإزاحة معلنة (0.2). **مكتوب يدويًّا** عيّنةً للصيغة | صفحة أزرار D2 |
| `examples/planned/bilingual.contract.json` | عقد 0.3 بقيم مخطَّطة واشتقاقاتها من حدود الحروف الحقيقية. **محسوب يدويًّا** عيّنةً للصيغة، وتحسب PP.2 مثله بطرقها | `glyph_bounds` في D1 |
| `examples/profiles/{ui,slides,editorial}.profile.json` | الملفات التعريفية الثلاثة: الواجهات، والعروض، والتحريري. بيانات خالصة، ولكل عرف مصدره | مصادرها مسمّاة فيها |
| `examples/intent/*.intent.json` | نية ثنائية الكتابة (عربية ولاتينية) لكل مجال، ومرآة LTR لكل نية (`*.ltr.intent.json`) تخطّط العقد نفسه، ونية متعذّرة (`slides-infeasible`) | مكتوبة يدويًّا |
| `examples/planned/*.plan.json`، `ui-bilingual.contract.json` | **ناتج `tastir plan` الحقيقي** على النوايا الأربع، والعقد 0.4 وحده لنية الواجهات. ويعيد اختبار `crates/tastir-surface/tests/plan_examples.rs` توليدها ويفشل إن اختلفت | `tastir plan` |

وتُعاد عيّنات البحث بالأمر `python3 -I tools/research_samples.py`، وهو يحتاج الأرشيف البحثي المحلي، إلا `drift.findings.json` فيُعاد بالأمر `tastir check` المذكور في جدوله، وتقارير التخطيط بالأمر `tastir plan`.

## التخطيط (`tastir plan`، PP.1 إلى PP.3)

```bash
tastir plan examples/intent/ui-bilingual.intent.json --profile examples/profiles/ui.profile.json \
  [--out plan.json] [--contract contract.json]
```

يخطّط عقدًا من نية تحت ملف تعريفي (`tastir-core::plan`، دوال خالصة تُبنى إلى wasm32، عبر `tastir-surface::plan`)، ويكتب تقرير التخطيط في المخرج القياسي أو `--out`، والعقد وحده في `--contract` جاهزًا لـ`tastir check`. والخطوط التي تسمّيها النية بـ`file` تُقرأ نسبةً إلى ملف النية، وبصمتها المعلنة يجب أن تطابق. الخروج: 0 بلا قيد متعذّر، و1 بقيد متعذّر، و2 لخطأ في الاستعمال أو القراءة أو مستند غير صالح.

والسطحان الآخران يعيدان التقرير نفسه: أداة `plan` في `tastir mcp`، ودالة `tastir.plan(intent, profile, base=None)` في ربط Python. والنية المعطاة كائنًا عبر MCP تقرأ خطوطها نسبةً إلى مجلد عمل الخادم، ولا تخرج منه (مسار نسبي بلا `..`).

**بصمة النية في العقد** (`intent.sha256`): يملؤها `tastir plan` من بايتات ملف النية، وأداة `plan` في MCP من بايتات `intent_path`، و`tastir.plan` في Python من النص حين تُعطى النية نصًّا (`str`). وتغيب حين تصل النية كائنًا محلَّلًا بلا بايتات أصلية: كائن `intent` في أداة MCP، وقاموس (`dict`) في Python، وحالات `plan` في حزمة المطابقة. فما يُعاد تسلسله لا يُنسب إليه بايتات لم يكتبها أحد. وتأخذ `tastir_core::plan::plan` البصمة من مستدعيها (`intent_sha256: Option<&str>`) ولا تحسبها. أما `intent.sha256` في التقرير نفسه (مرجع المستند) فيبقى كما كان: بصمة النص الذي قرأه السطح.

**الدلالة** (التفصيل في [ADR-0016](../adr/0016-intent-profile-derivation.md) وتوثيق `crates/tastir-core/src/plan/mod.rs`):

- **المجموعة كاملة من أول مستوى يعلنها:** النية ثم الملف التعريفي، وللشبكة: شبكة المدخل، ثم شبكة النية الافتراضية، ثم شبكة الملف. ولا قيم افتراضية في الشيفرة.
- **ما يُعلن يمرّ، وما يُحسب يُحسب من الخطوط والمعلن:** القيمة المعلنة كاملة تمرّ بطريقة `declared.passthrough/1`، وقواعد الملف تُربط بأدوار النية المربوطة بعناصر بطريقة `profile.rule-binding/1`. وتحسب PP.2 ([ADR-0017](../adr/0017-typographic-planning.md)) من الخطوط التي تسمّيها النية بـ`file`:
  - **`type-scale.role-size/1`:** حجم الدور عند درجته، كما يحسب `check` السلّم ويقرّبه. والدرجة التي يساويها التقريب بجارتها لا تُخطَّط، ويقول البند الضمني `scale.type` السبب (`not-distinct`). وحقيقة `opsz.<font>` للخط المتغير.
  - **`line-height.ink-collision-free/1`:** أعلى حبر وأعمقه على مدوّنات `corpus-ink/v1` لكتابات الدور وعيّناته، بالهامش المعلن `choices.line_height.clearance` (ولا هامش افتراضيًّا)، مقرَّبًا صعودًا إلى خطوات الإيقاع. وحقائقه `ink_ascent.<font>` و`ink_descent.<font>` و`units_per_em.<font>` بوحدات الخط.
  - **`harmonization.ink-match/1`:** معامل يساوي المقياس المعلن في الكتابتين: `x-height-to-arabic-body` أو `ink-height` أو `ink-area`. ولا هدف افتراضيًّا.
  - **`harmonization.secondary-size/1`** ([ADR-0017 §8](../adr/0017-typographic-planning.md)): لكل دور له حجم، حين تُخطَّط مواءمة، حجمُ الكتابة الثانية رمزًا `font.harmonized-size.<role>`: حجم الدور × المعامل، **بلا تقريب**، ومدخلاه حجم الدور والمعامل بمصدرهما. ومواءمة معلنة لم تُخطَّط تجعله `depends-on-unplanned`.
  - **`line-length.estimate/1` و`line-count.estimate/1`:** التقدّم لكل محرف (`chars/v1`)، والملء الجشع عند فرص الكسر (`line-break/subset-1`)، بخطأ معلن سطرًا واحدًا.
  
  والخط الذي لم يُقرأ لا يُخمَّن: ما يقيسه يُعلن غير مخطَّط بمؤشر ملفه (`/fonts/<i>/file`).

  **حد طول العيّنة (MR، PR.1):** عيّنة المحتوى (`content[].text`) تُقاس حتى **4096 نقطة رمزية** (Unicode scalar values، الثابت `tastir_core::plan::MAX_SAMPLE_CHARS`)، أي نحو 600 كلمة. والعيّنة مثال على نص الدور، لا النص نفسه. وما زاد على الحد لا يُقاس، ولا يُقتطع منه شيء:
  - **كل طريقة كانت ستقيسه تمتنع بسبب `sample-too-long`،** وتسمّي العيّنة (`/content/<k>/text`) وطولها والحد. وهي ارتفاع السطر الآمن للدور، والمواءمة بهدفَي `ink-height` و`ink-area`، وتقديرا طول السطر وعدد الأسطر.
  - **في `unplanned`:** القيمة التي لم تُخطَّط (`line-height.<role>` أو `harmonization`) سببها `sample-too-long`، والعيّنة في `missing`.
  - **في الجدوى:** بند القيد امتناع بالسبب نفسه.
  
  والسبب أن تقدير الأسطر ينمو مع مربع طول العيّنة: تسمية من أربعة آلاف كلمة تحت `max-lines` أخذت 7.6 ثانية في بناء الإصدار وعشرات الثواني في بناء التنقيح. فالحد يجعل الجواب امتناعًا مسمّى في أقل من ثانية، لا انتظارًا. ونصّ القرار في [ADR-0020](../adr/0020-sample-limit-and-tool-timeout.md).
- **والهندسة** تحسبها PP.3 ([ADR-0018](../adr/0018-geometric-planning.md)):
  - **`grid.integer-solve/1`:** شبكة تركت جزءًا واحدًا (الأعمدة، أو عرض العمود، أو الفاصل، أو أحد الهامشين) يُحل بأعداد صحيحة من معادلة `الهامشان + الأعمدة × العرض + (الأعمدة − 1) × الفاصل = الحاوية`. وبلا حل صحيح لا تُخطَّط، ويقول البند `grid.<entry>` السبب: `not-an-integer` أو `below-minimum` أو `does-not-add-up` أو `above-maximum`. وجزءان متروكان فأكثر `input-missing` بمؤشراتهما.
  - **`rhythm.from-base-unit/1`:** بلا مجموعة `rhythm` ومع `base_unit`: الخطوة هي الوحدة، والأصل 0. ثم تُقرَّب ارتفاعات الأسطر إليها.
  - **`spacing.from-base-unit/1`:** بلا مجموعة `spacing` ومع `base_unit`: كل مضاعف صحيح للوحدة يتسع في أوسع حاوية. ووحدة أعرض من كل حاوية، أو أصغر من أن يُكتب سلّمها (فوق 4096 مضاعفًا)، لا سلّم لها، ويقول البند `spacing.space` السبب.
  
  ومجموعة معلنة ناقصة لا تكمّلها الوحدة الأساسية.
- **أسماء ما يُخرجه ثابتة:** السلّم `type`، والمسافة `space`، والإيقاع `rhythm`، والمواءمة `harmonization`، وشبكة لكل مدخل مساحة باسمه، والرموز `font.size.<role>` و`font.harmonized-size.<role>` و`line-height.<role>` و`font.family.<font>`. وقاعدة حجم في الملف تسمّي الرموز المواءَمة في `harmonized` تُربط بلا هذا الحقل حين لا يخطّط العقد مواءمة، ويقول اشتقاقها ذلك.
- **الجدوى بثلاث حالات** لكل قيد على كل دور أو مدخل: `feasible`، أو `infeasible` بسببه، أو `abstain` بسببه. وتُحسم القيود على القيم المخطَّطة (المعلنة أو المحسوبة):
  - **الحد الأدنى للحجم، ومضاعف الإيقاع، والشبكة الصحيحة، ومجموع الشبكة.** والحد الأدنى يُحكم به أيضًا على الحجم المواءَم للدور، في بند ثانٍ للدور نفسه بطريقة `min-font-size.harmonized/1`، فينزل عنه `below-minimum`.
  - **`no-ink-collision`:** الارتفاع والحد الأدنى الآمن، و`below-minimum` لارتفاع معلن دونه.
  - **`line-length`:** أضيق قياس متاح والقياس الذي يحمل `min_chars`، أو الأوسع الذي يُبقي `max_chars`.
  - **`max-lines`:** أسطر أسوأ عيّنة وحدّها بوحدة `ratio`، و`above-maximum` فوقه.
  
  **و`integer-grid`** على الشبكة المخطَّطة، معلنةً أو محلولة، و`not-an-integer` حين لم يجد الحلّال حلًّا صحيحًا.

## ميزانية الحجم والمغلّف المقطوع (P2.3)

الأوامر `measure` و`check` و`plan` و`verify` و`repair` تقبل `--max-bytes n|agent` (وأدوات MCP والدوال في Python تقبل `max_bytes`): حدًّا لحجم ما يُطبع أو يُرجَع، بالبايت. والصفر أو غياب الخيار يعني المستند كاملًا، وهو الافتراضي في سطر الأوامر وPython؛ و`agent` هو الافتراضي المعلن للوكلاء (32768 بايتًا، نحو ثمانية آلاف رمز) وهو الافتراضي في MCP. والملفات التي يكتبها المستدعي بنفسه (`--out` و`--contract` و`--report` و`--before-scene`…) كاملة دائمًا. والتنفيذ في `tastir-surface::budget`، ومنه تأخذ الأسطح الثلاثة الجواب نفسه.

**القاعدة:** ما وسعه الحد يُعاد **بايتًا ببايت** كما كان. وما لم يسعه يُعاد مغلّفًا `tastir.truncated/0.1`، **ولا يُحذف شيء صامتًا**:

| الحقل | المحتوى |
|---|---|
| `format` | `tastir.truncated/0.1` (أول المفاتيح) |
| `budget.max_bytes`، `budget.full_bytes` | الحد المطلوب، وحجم المستند الكامل |
| `budget.complete` | `false` دائمًا في المغلّف |
| `budget.order` | ترتيب ما يبقى أولًا |
| `budget.omitted[]` | لكل قائمة فقدت عناصر: `path` (مؤشر JSON) و`total` و`kept` و`omitted`، و`omitted_by_class` (عدد المحذوف من كل صنف إن كان للعناصر صنف) |
| `budget.hint` | كيف يُطلب المستند كاملًا (`--max-bytes 0`، و`max_bytes: 0`) |
| `budget.below_minimum` | `true` فقط إن لم يسع الحدَّ هيكلُ المستند نفسه: فلا يُبقى من القوائم شيء، ويُعلن أن الحد لم يتحقق |
| `document` | المستند الأصلي وقد قُصّرت قوائمه المسمّاة أدناه، وما سواها كما هو: الوسم والخلاصة (`summary`) والحكم (`verdict`) والمراجع والمحرّك |

**القوائم التي تُقصّر وترتيبها** (العنصر كامل أو محذوف، لا يُقتطع من داخله شيء، والباقي يحفظ ترتيب قائمته): النتائج `/findings` (المخالفات ثم الامتناعات ثم المطابقات) و`/diagnostics`؛ والتحقق `/objectives` و`/side_effects` ثم `/changes`؛ وتقرير الإصلاح الأمر نفسه تحت `/verification` ثم `/trials` و`/notes`؛ والمشهد `/elements` بترتيبه؛ وتقرير التخطيط `/feasibility` (المتعذّر ثم الامتناعات) و`/unplanned` ثم بنود الجدوى الممكنة، والعقد كامل دائمًا لأن عقدًا ناقص الاشتقاقات ليس صالحًا (منذ MR، PR.1: كانت أداة `plan` في MCP تعيد التقرير كاملًا فوق ميزانيتها الافتراضية)؛ وSARIF `/runs/0/results` (الإخفاقات ثم المفتوح ثم غير المنطبق ثم المطابقات). وصيغة بلا قوائم مسمّاة (العقد) لا تُقصّر. والناتج أطول بادئة من العناصر المرتّبة تسعها الميزانية، وهو حتمي: المدخل والحد نفسهما يعطيان البايتات نفسها. ومفاتيح `budget` و`document` مرتّبة أبجديًّا.

## صيغتا الإصلاح الداخليتان (P2.2)

ليستا من الصيغ الثلاث المعتمدة ولا مخطط مولَّد لهما بعد: صيغتان داخليتان لحلقة الإصلاح (ADR-0007)، والقراءة صارمة كالصيغ (الحقل المجهول يُرفض). النوعان في `tastir_core::repair` و`tastir_core::verify`.

**طلب التعديل** (`tastir.repair-request/0.1`، النوع `RepairRequest`):

| الحقل | المحتوى |
|---|---|
| `via` | `style` (الافتراضي: تصريح في سمة `style` للعنصر نفسه، يحلّ محلّ تصريح الخاصية نفسها ويبقى غيره حرفيًّا) أو `rule` (قاعدة بمحدد العنصر في `<style data-tastir-repair>` آخر الرأس، بـ`!important`) |
| `edits[]` | `element` (معرّف العنصر في المشهد، ومرساته `css-selector` من المشهد قبل التعديل) و`property` (خاصية CSS) و`value` (القيمة حرفيًّا) |
| `objectives[]` | `center` (`subject` و`container` و`axis` و`target` و`offset` اختياري و`tolerance`) أو `align-edge` (`subject` و`reference` و`edge` و`geometry` و`tolerance`). يُقاس كل هدف قبل التعديل وبعده بمحمولات `measure`. والهدف الذي لا يمسّ موضوعَه تعديلٌ صريح يُحسب له التعديل: إسقاط مباشر لانحرافه على إزاحة الموضوع (`position: relative` مع `top` لمحور الكتلة أو `left` للمضمّن)، ثم الحساسية بالرسم التجريبي إن لم يكفِ |

**تقرير التحقق** (`tastir.verify/0.1`، النوع `Verification`): تسامح الحركة بوحدته وسببه، والأهداف قبل وبعد (`improved` أو `worsened` أو `unchanged` أو `unknown`)، وكل عنصر تغيّر بكل هندسة مسمّاة تحرّكت (`part`: `element` بهندسته، أو `line-layout` أو `line-baseline` بسطره) وإزاحة حوافه المنطقية ووحدتها، والآثار الجانبية (`sibling-moved` و`wrap-changed` و`new-clip` و`unverifiable` و`style-changed` و`appeared` و`disappeared`)، والحكم بأسبابه. وتقرير الإصلاح (`tastir.repair-report/0.1`) يضمّه مع التعديلات والمحاولات وما نفذ منها.
