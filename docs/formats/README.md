# صيغ Lutea v0

> الحالة: **v0.1 معتمدة** · 2026-12-09 (اعتمدها سلطان عند نقطة توقف M0). **والمشهد والعقد 0.2** · 2026-12-10 بقرار [ADR-0012](../adr/0012-format-0.2-before-the-check-loop.md)، والنتائج باقية 0.1. ولا تتغير إلا بقرار معماري موثّق ([ADR-0004](../adr/0004-scene-format-and-conformance-suite.md)).

ثلاث صيغ JSON، ومخططاتها مولَّدة من أنواع Rust في `crates/lutea-core`، فلا مصدرين للحقيقة:

| الصيغة | الوسم | المخطط | النوع في Rust |
|---|---|---|---|
| المشهد | `lutea.scene/0.2` | [`schemas/lutea.scene.v0.2.schema.json`](../../schemas/lutea.scene.v0.2.schema.json) | `scene::Scene` |
| العقد | `lutea.contract/0.2` | [`schemas/lutea.contract.v0.2.schema.json`](../../schemas/lutea.contract.v0.2.schema.json) | `contract::Contract` |
| النتائج | `lutea.findings/0.1` | [`schemas/lutea.findings.v0.1.schema.json`](../../schemas/lutea.findings.v0.1.schema.json) | `findings::Findings` |

```bash
cargo run -p lutea-cli -- validate examples/research/drift.scene.json
```

```bash
cargo run -p lutea-cli -- schema --out schemas
```

الأمر الأول يتحقق من مستند بمخططه وبالتحقق الدلالي معًا. والثاني يعيد توليد المخططات بعد أي تغيير في الأنواع. والتكامل المستمر يرفض مخططًا لا يطابق الأنواع.

## القواعد التي تحكم الصيغ الثلاث

1. **كل رقم في إطار ووحدة.** المشهد يعلن إطاراته (`frames`)، ولكل إطار وحدته (`css-px` أو `pt` أو `mm` أو `device-px` أو `font-unit`) واتجاه محوره الرأسي ومصفوفة تحويله. وكل عنصر يسمّي إطاره. وكميات الحروف المشكَّلة بوحدات تصميم الخط، معلنةً في `shaping.unit`.
2. **المجهول قيمة صريحة:** `{"unknown": "<السبب>"}` بأسباب محددة (`not-computed`، `font-file-unavailable`، `glyph-outline-missing`، `unsupported-by-adapter`، `not-applicable`، و`adapter-perturbed` منذ 0.2: قياس المحوّل أفسد المستند فلم تُقرأ القيمة). و`null` في موضع القيمة يرفضه المخطط، والحقل الإلزامي لا يغيب: من لم يحسب قيمة يكتب سبب جهله بها، لا صفرًا.
3. **الهندسات مسمّاة ولكل منها مصدرها:** `layout` و`ink` و`control` و`visible`، ومصدر كل منها `adapter` أو `core-analytic` أو `raster` أو `estimated` ([ADR-0005](../adr/0005-analytic-ink-and-named-geometries.md)).
4. **الإزاحات النصية بوحدة معلنة إلزامًا** في كل مدى (`unit`)، وهي في المشهد نقاط الشيفرة (`codepoint`)، والعناقيد كذلك. والمحوّلات تحوّل من UTF-16 أو UTF-8 عند الحدود بـ`text::convert_offset`، والإزاحة الواقعة داخل حرف خطأ لا تقريب ([ADR-0006](../adr/0006-logical-coordinates-and-text-offsets.md)).
5. **الإحداثيات فيزيائية في المشهد، ومنطقية في العقد والنتائج** (`inline-start` و`inline-end` و`block-start` و`block-end`). والذي يحدد `inline-start` هو اتجاه **الكتلة الحاوية** لا اتجاه النص داخل العنصر: سطر عربي في صفحة LTR يبدأ من يسار الصفحة. والدوال في `logical`، ومعها اختبارات خاصّية للمرآة والإزاحة والتكبير.
6. **لكل قيمة في العقد مصدرها:** `declared` (الافتراضي إن لم يُذكر)، أو `planned` (ومعه اسم اشتقاقه في `derivations`)، أو `proposed` (لا يُفحص حتى يُعتمد) ([ADR-0002](../adr/0002-declared-contract-is-the-source-of-truth.md) و[ADR-0010](../adr/0010-planning-before-design.md)). والرموز بصيغة DTCG 2025.10، ومصدرها في `$extensions["org.lutea"]`.
7. **أوليات النظام في العقد** منذ v0: السلالم (`explicit` أو `modular` مع التقريب)، والشبكات (بهوامش منطقية)، والإيقاع الرأسي، وسلالم المسافة، والمواءمة بين الكتابات بهدف مسمّى ولا افتراضي له قبل R3.
8. **ست قواعد في v0** (تُنفَّذ في P2.1): `align-edge` و`size-in-tokens` و`spacing` و`center` و`no-overflow` و`font-identity`. وكل قاعدة مقيسة تعلن تسامحها بوحدته وسببه، والاستثناء يعلن سببه. ولقاعدة `center` منذ 0.2 إزاحة معلنة اختيارية `offset` عن خط منتصف الحاوية نحو نهاية المحور، والمقارن بالتسامح `المقيس − الإزاحة`.
9. **ثلاث حالات للنتيجة:** `violation` أو `pass` أو `abstain`، والامتناع بسبب محدد (منها `excepted-by-contract` و`not-adopted`).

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
| `summary-mismatch` | خلاصة النتائج لا تعدّها |

## الإصدارات

`MAJOR.MINOR` في الوسم. والقراءة صارمة: الحقل المجهول يُرفض، لأن خطأ إملائيًّا في عقد (`tolerence`) يجب ألا يمرّ صامتًا. فكل تغيير يرفع `MINOR` على الأقل، ويتحدّث معه القارئ والمرجع في المستودع نفسه. وتغيير يكسر المستندات القائمة يرفع `MAJOR` بقرار معماري.

### سجل الإصدارات

| الإصدار | التاريخ | ما تغيّر |
|---|---|---|
| 0.1 (الثلاث) | 2026-12-09 | الإصدار الأول، اعتُمد عند نقطة توقف M0 |
| المشهد 0.2 والعقد 0.2 | 2026-12-10 | إزاحة `center` المعلنة، وسبب `adapter-perturbed`، وتوثيق `clip` و`TextLine.layout` و`TextRun.origin` و`ShapedGlyph.ink` ([ADR-0012](../adr/0012-format-0.2-before-the-check-loop.md)). إضافة خالصة: كل مستند 0.1 صالح بعد تغيير وسمه، ونُقلت مستندات المستودع كلها |

**دلالات تُقرأ مع الأنواع** (موثّقة فيها وفي المخطط المولَّد): `Element.clip` في إطار العنصر؛ و`TextLine.layout` مستطيل السطر كما يبلّغه المحوّل (في HTML صندوق محتوى الخط، لا صندوق السطر في CSS)؛ و`TextRun.origin` الطرف الأيسر البصري للمجرى أيًّا كان اتجاهه؛ و`ShapedGlyph.ink` بوحدات الخط نسبةً إلى أصل الحرف قبل الإزاحات. ولا وحدة مربعة: المساحات تشخيص في واجهة Rust لا في النتائج.

## العيّنات

| الملف | المحتوى | مصدره |
|---|---|---|
| `examples/research/{clean,drift,alternate}.scene.json` | صناديق التخطيط لعيّنات البحث الثلاث كما قاسها Chromium 159. والحبر والخط الفعلي «مجهولان» صراحة لأن مسبار البحث لم يحسبهما | `results/browser.json` في الحزمة الأساسية |
| `examples/research/template.contract.json` | عقد القالب: شبكة أربعة أعمدة، وسلّم 1.25 على 16px، وثلاث قواعد | `fixtures/truth.json` |
| `examples/research/drift.findings.json` | العيوب الثلاثة المحقونة. **توضيح للصيغة كُتب يدويًّا من الحقيقة الأرضية**، لا ناتج `check` | `fixtures/truth.json` |
| `examples/mirror/save-{ltr,rtl}.scene.json` | زر عربي «حفظ» بتشكيل وحبر حقيقيين من D1، ومرآته RTL. واختبار يثبت تساوي المواضع المنطقية | `results/native.json` في D1 |
| `examples/buttons/labels.contract.json` | عقد تسميات الأزرار: توسيط بالصندوق على المحور المضمّن، وبالحبر على محور الكتلة، وبخط الأساس بإزاحة معلنة (0.2). **مكتوب يدويًّا** عيّنةً للصيغة | صفحة أزرار D2 |
| `examples/planned/bilingual.contract.json` | عقد بقيم مخطَّطة واشتقاقاتها من حدود الحروف الحقيقية. **محسوب يدويًّا**، والفعل `plan` يأتي في PP.2 | `glyph_bounds` في D1 |

وتُعاد كلها بالأمر `python3 -I tools/research_samples.py`، وهو يحتاج الأرشيف البحثي المحلي.

## صيغتا الإصلاح الداخليتان (P2.2)

ليستا من الصيغ الثلاث المعتمدة ولا مخطط مولَّد لهما بعد: صيغتان داخليتان لحلقة الإصلاح (ADR-0007)، والقراءة صارمة كالصيغ (الحقل المجهول يُرفض). النوعان في `lutea_core::repair` و`lutea_core::verify`.

**طلب التعديل** (`lutea.repair-request/0.1`، النوع `RepairRequest`):

| الحقل | المحتوى |
|---|---|
| `via` | `style` (الافتراضي: تصريح في سمة `style` للعنصر نفسه، يحلّ محلّ تصريح الخاصية نفسها ويبقى غيره حرفيًّا) أو `rule` (قاعدة بمحدد العنصر في `<style data-lutea-repair>` آخر الرأس، بـ`!important`) |
| `edits[]` | `element` (معرّف العنصر في المشهد، ومرساته `css-selector` من المشهد قبل التعديل) و`property` (خاصية CSS) و`value` (القيمة حرفيًّا) |
| `objectives[]` | `center` (`subject` و`container` و`axis` و`target` و`offset` اختياري و`tolerance`) أو `align-edge` (`subject` و`reference` و`edge` و`geometry` و`tolerance`). يُقاس كل هدف قبل التعديل وبعده بمحمولات `measure`. والهدف الذي لا يمسّ موضوعَه تعديلٌ صريح يُحسب له التعديل: إسقاط مباشر لانحرافه على إزاحة الموضوع (`position: relative` مع `top` لمحور الكتلة أو `left` للمضمّن)، ثم الحساسية بالرسم التجريبي إن لم يكفِ |

**تقرير التحقق** (`lutea.verify/0.1`، النوع `Verification`): تسامح الحركة بوحدته وسببه، والأهداف قبل وبعد (`improved` أو `worsened` أو `unchanged` أو `unknown`)، وكل عنصر تغيّر بكل هندسة مسمّاة تحرّكت (`part`: `element` بهندسته، أو `line-layout` أو `line-baseline` بسطره) وإزاحة حوافه المنطقية ووحدتها، والآثار الجانبية (`sibling-moved` و`wrap-changed` و`new-clip` و`unverifiable` و`style-changed` و`appeared` و`disappeared`)، والحكم بأسبابه. وتقرير الإصلاح (`lutea.repair-report/0.1`) يضمّه مع التعديلات والمحاولات وما نفذ منها.
