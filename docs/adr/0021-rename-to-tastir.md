# ADR-0021: تغيير الاسم إلى تسطير (Tastir) قبل الإصدار 0.1

**الحالة:** معتمد (2026-12-10، قرار سلطان). من مرحلة M4، قبل أي نشر.

## السياق

فحصت P4.1 الأسماء والعلامات قبل النشر، فظهر مانعان للاسم الأول Lutea:

1. **نطاق `@lutea` في npm محجوز:** المنظمة قائمة بلا حزم عامة. فلا تُنشر `@lutea/core` ولا `@lutea/probe`.
2. **LUTEA علامة مسجّلة سارية تشمل البرمجيات:** في الاتحاد الأوروبي وبريطانيا والولايات المتحدة، في الأصناف 9 و10 و42 و44. ونص الصنف 9 في الاتحاد وبريطانيا «computer software» بلا تقييد، وفي الصنف 42 «design and development of computer hardware and software».

وهذا يُسقط الافتراض ا-4 في [الوثيقة التأسيسية](../charter.md) («الاسم صالح قانونيًّا») للاسم الأول.

**واختار سلطان `tastir`.** «تسطير» هو رسم أسطر الصفحة قبل الكتابة، وهو ما يفعله التخطيط قبل التصميم. والاسم خالٍ في crates.io وPyPI وnpm، ونطاق `@tastir` متاح، ولم توجد علامة تطابقه ولا تحتويه. ولم يُنشر شيء بالاسم الأول، ولا مستخدم خارجي.

## القرار

**يتغير الاسم في كل ما هو حيّ: الشيفرة، والصيغ، والحزم، والوثائق.** والجدول الآتي هو التحويل كله:

| القديم | الجديد |
|---|---|
| اسم المنتج Lutea | **Tastir**. وفي النثر العربي «تسطير»، ومعه Tastir في أول ذكر بكل وثيقة |
| الصناديق `lutea-core` و`lutea-cli` و`lutea-surface` و`lutea-wasm` و`lutea-conformance` و`lutea-py`، ومجلداتها `crates/lutea-*` | `tastir-core` و`tastir-cli` و`tastir-surface` و`tastir-wasm` و`tastir-conformance` و`tastir-py`، في `crates/tastir-*` |
| مسارات Rust `lutea_core::…` وأخواتها | `tastir_core::…` وأخواتها |
| الثنائي `lutea` | `tastir` |
| وحدة Python `lutea` (والعجلة) | `tastir` |
| حزمتا npm `@lutea/core` و`@lutea/probe`، ومدخل المسبار التنفيذي `lutea-probe`، و`createLutea` و`LuteaError` و`LuteaDocument` في `@lutea/core` | `@tastir/core` و`@tastir/probe`، و`tastir-probe`، و`createTastir` و`TastirError` و`TastirDocument` |
| ملف wasm `lutea_wasm.wasm`، وفي الحزمة `lutea.wasm` | `tastir_wasm.wasm`، و`tastir.wasm` |
| متغيرات البيئة `LUTEA_*` (منها `LUTEA_RESEARCH_ROOT` و`LUTEA_PY_REQUIRED` و`LUTEA_VERIFY_REPRO` و`LUTEA_BIN` و`LUTEA_PROBE`) | `TASTIR_*` بالأسماء نفسها بعد البادئة |
| معرّفات الصيغ: `lutea.scene/0.2`، و`lutea.contract/0.3` و`0.4`، و`lutea.findings/0.2`، و`lutea.intent/0.1`، و`lutea.profile/0.1`، و`lutea.plan/0.1`، و`lutea.truncated/0.1`، و`lutea.probe-fragment/0.1` و`0.2`، و`lutea.repair-request/0.1`، و`lutea.repair-report/0.1`، و`lutea.verify/0.1` | `tastir.*` بالإصدارات نفسها |
| مفتاح امتداد الرموز `$extensions["org.lutea"]`، ونوعه في المخطط `LuteaTokenExtension` | `org.tastir`، و`TastirTokenExtension` |
| ملفات المخططات `schemas/lutea.*.schema.json` و`$id` فيها | `schemas/tastir.*.schema.json`، مولَّدة من الأنواع من جديد |
| `adapter.name` في المشاهد | `@tastir/probe` |
| اسم المحرك في النتائج وSARIF (`tool.driver.name`)، و`properties.lutea` في SARIF | `tastir`، و`properties.tastir` |
| خادم MCP: `serverInfo` (`lutea`، `Lutea`)، وسمة `data-lutea-repair` في الإصلاح، والعنصر `lutea-seg` وسمته `data-lutea-seg` اللذان يحقنهما المسبار في الصفحة وقت القياس | `tastir` و`Tastir`، و`data-tastir-repair`، و`tastir-seg` و`data-tastir-seg` |
| النطاق المحجوز `lutea.invalid` في `$id` لمخطط جزء المسبار (`probe/fragment.schema.json`) ومخطط حالة المطابقة (`conformance/case.schema.json`) | `tastir.invalid` |
| خيار الثنائي `--lutea` في أدوات البحث والبوابات (`research/v0/tastir_v0/cli.py`، و`research/r2/collect/capture.py`، و`tools/pp2_gate.py`، و`tools/pp3_gate.py`) | `--tastir` |
| مفتاح `"lutea"` الذي يسجّل نسخة الثنائي في مستندات البحث (مثيرات R1 وبيانات تطبيقها، ومصدر V0، والتقاط R2) | `"tastir"`. وقيمته في مثيرات R1 المحفوظة بقيت `lutea 0.0.0`، لأنها نسخة الثنائي الذي ولّدها يومها، فصار السطر `"tastir": "lutea 0.0.0"`. والتوليد القادم يكتب النسخة الجديدة |
| صاحب حق النشر في `LICENSE-MIT`: «The Lutea Authors» | «The Tastir Authors» |
| مرجع Python `oracle/lutea_oracle` | `oracle/tastir_oracle` |
| مهارة الوكيل `integrations/agent-skill/lutea/` | `integrations/agent-skill/tastir/` |
| شيفرة البحث المتتبَّعة: `research/v0/lutea_v0` و`research/r2/lutea_r2`، وصيغها `lutea-v0.*` و`lutea.r1.*` و`lutea.r2.*` | `tastir_v0` و`tastir_r2`، و`tastir-v0.*` و`tastir.r1.*` و`tastir.r2.*` |
| معرّفا المصدرين في الملفات التعريفية `lutea-a2` و`lutea-d2` | `tastir-a2` و`tastir-d2` |
| أسماء الحزم الأربع | `tastir-0.1.0-<الهدف>.tar.gz`، و`tastir-0.1.0-cp310-abi3-<المنصة>.whl`، و`tastir-core-0.1.0.tgz`، و`tastir-probe-0.1.0.tgz` |
| المستودع البعيد `iSltanX/lutea` | `iSltanX/tastir` (تعيد المنسِّقة تسميته بعد الدمج) |

### الصيغ: المعرّف وحده يتغير

**بنية كل صيغة كما هي،** وإصدارها كما هو. فالذي تغيّر هو الوسم في `format`، و`$id` في المخطط، ومفتاح الامتداد `org.tastir` واسم نوعه في `$defs`. وهذا خلاف ما يقتضيه [ADR-0004](0004-scene-format-and-conformance-suite.md) لكل تغيير في الصيغ (رفع `MINOR` وإبقاء القارئ القديم)، **وسببه أن الصيغ لم تُنشر:** لا مستند خارج المستودع يحمل الوسم القديم، فلا قارئ له ولا ترحيل. والقارئ الصارم يرفض الوسم القديم كما يرفض أي وسم مجهول.

ونُقلت مستندات المستودع كلها إلى الوسوم الجديدة، وأُعيد توليد المخططات السبعة. **وكل مخطط جديد يساوي القديم بعد تطبيق التحويل، مقارنةً بقيم JSON.** وأربعة منها (المشهد والنتائج والنية والملف التعريفي) متطابقة معه بايتًا ببايت كذلك. أما الثلاثة الباقية (العقد 0.3 و0.4، وتقرير التخطيط) فتختلف في ترتيب `$defs` وحده: المفاتيح مرتبة أبجديًّا، فانتقل `TastirTokenExtension` إلى موضعه الجديد.

### ما لا يتغير

- **الأرشيف البحثي** `research/archive/` و`research/decisive/`: للقراءة فقط وخارج التتبع، وبيانه `research/MANIFEST.sha256` يسمّي ملفاته بأسمائها التاريخية.
- **ADR-0001 إلى ADR-0020:** سجلات تاريخية تبقى نصوصها، ويكفي هذا السجل والفهرس.
- **بيئة إعادة إنتاج الأرشيف** `research/env/` (`package.json` و`requirements-research.txt` و`setup.sh`): يشملها بيان الأرشيف، ومسبارات الأرشيف المتصفحية (E4 وX2 وD2) تقرأ المتغير `LUTEA_PLAYWRIGHT_CORE` باسمه التاريخي. فتبقى الملفات الثلاثة والمتغير كما هي (تحقق المنسِّقة بعد الدمج: كانت التسمية قد غيّرتها فأفشلت `shasum -c research/MANIFEST.sha256`). أما الشيفرة الجديدة خارج الأرشيف (اختبار `research/r1/app/test/e2e.test.cjs`) فتقرأ `TASTIR_PLAYWRIGHT_CORE`.
- **رسائل الالتزام السابقة، ومجلد المشروع المحلي** `/Volumes/iSltanXx/Projects/Lutea`، والمسارات التاريخية التي نُقل منها الأرشيف.
- **سجلات البحث المؤرَّخة:** تشغيل V0 التجريبي (`research/v0/pilot/`)، والتحليل التطويري لـR2 (`research/r2/results/`)، وفحص `robots.txt` في 2026-12-10. هي ما كُتب يومها. **ولذلك لا يُعاد التشغيل التجريبي ببيانه كما هو:** `research/v0/pilot/corpus.json` بالوسم القديم `lutea-v0.corpus/0.1`، والأداة تقرأ `tastir-v0.corpus/0.1` وحده. فمن أعاده ينسخ البيان ويغيّر وسمه.
- **النصوص المقيسة الداخلية:** جمل المدوّنة وحالات المطابقة التي تحمل الاسم الأول (منها «Lutea measures ink» وحالات `x028`)، وكلمة `Lutea` في حالة عزوم المخطط `om-plex_la-word-lutea`، وجمل اختبارات Rust (منها جملتا اختبار الاتجاه). **هذه بيانات تُقاس داخلية،** و«lutea» فيها كلمة لاتينية لا تضرّ، وتغييرها يغيّر أجوبة المطابقة وبصمتها بلا فائدة لمستعمل.
- **أما العيّنات التي يراها المستعمل فتغيّرت** (قرار المنسِّقة على هذا السجل): نص صفحة العرض `demos/mp-intent-to-page/page.html`، وعيّنات نيته، وعيّنات `examples/intent/ui-bilingual*.intent.json`. والاسم فيها Tastir، وبقي لاتينيًّا داخل الجملة العربية، لأن الصفحة تضعه في `<span lang="en">`: تشغيلة لاتينية داخل دور عربي، وهي جزء مما يُختبر.
- **والخط الجزئي المضمَّن في صفحة المسبار `webfonts.html` لم يعد مستثنى:** كان اسمه `LuteaDataSubset`، وبقي فيه الاسم 3 `IBMPlexSans`، و«Plex» اسم محجوز في رخصة OFL لا تحمله نسخة معدَّلة. فأُعيد بناؤه بالوصفة نفسها باسم محايد `ProbeDataSubset` («Probe Data Subset»). والوصفة وأسماؤه في `conformance/probe-pages/fonts/README.md`، وصفحات المسبار ليست في سجل أجوبة المطابقة.

## الدليل

- **المطابقة:** 953 حالة، ونتيجة كل حالة ok كما كانت، والأسطح الأربعة (الأصلي وwasm32 وMCP وPython) متطابقة.
  - **بالتسمية وحدها:** أجوبة التنفيذ الأصلي هي الأجوبة القديمة بعد تطبيق التحويل نفسه، بايتًا ببايت.
  - **وبعيّنات المستعمل:** تغيّرت حالتان وحدهما، هما `pl-ui-bilingual-ltr` و`pl-ui-bilingual-rtl`، لأن المولّد يقرأ نيتهما من `examples/intent/ui-bilingual.intent.json`. فتغيّر نص المدخل وجوابهما، والجدوى فيهما كما هي.
- **البصمة:**
  - **بقيت `d71e7770fe01e3f7fbff867162338113c6307ee9292acd122a3910d25689734c` بعد التسمية وحدها،** لأن سجل الأجوبة الذي تُحسب منه لا يحمل وسمًا ولا اسمًا: أجوبة القياس أرقام، وإسقاط `plan` في الحزمة لا يحمل الوسوم.
  - **وصارت `7aad6eac288ab3795756b4fd29cadd393aca050fb43f350ce7f44c8aa80ed2e7` بعد عيّنات المستعمل،** بتغيّر الحالتين أعلاه وحدهما.
- **ما حرّكته عيّنات المستعمل في التخطيط:** المواءمة بالهدف `ink-area` تقيس حبر العيّنات. فصار معامل المواءمة في العرض 0.8402753993807687 بدل 0.8402227374748447، وحجم اللاتيني المواءَم 15.124957 بدل 15.124009 للمتن والتسمية، و29.409639 بدل 29.407796 للعنوان، وتغيّرت تقديرات طول السطر. والجدوى كما هي: 15 ممكنًا في العرض، و13 ممكنًا و2 متعذّران في مثال الواجهات. وبوابة العرض `mp-gate` كما كانت: صفر مخالفة وصفر امتناع عند الإطارين، والشاهدان مرصودان. **والصفحة تطبّق المعامل القديم** (0.8402227…)، فترسم اللاتيني بـ15.124px، أي أقل من 0.001px عن المخطَّط وداخل التسامح. ولم يُغيَّر فيها غير الاسم.
- **ما تغيّر غير المعرّف: بصمات مستندات تغيّرت بايتاتها بوسمها،** وكلها أُعيد حسابها بأداتها:
  - بصمتا النية والملف التعريفي في التقارير المحفوظة (`examples/planned/` و`demos/mp-intent-to-page/`)، بـ`tastir plan`.
  - بصمتا المشهد والعقد في `examples/research/drift.findings.json`، بـ`tastir check`.
  - بصمة مثيرات R1 (`stimuli_sha256`) في `research/r1/app/r1-data.js` (بـ`r1.appdata`)، وفي `simulation/results/simulation.json` وتجهيز `tests/fixtures/app-simulated-session.json`.
  - بصمتا العقدين في تجهيزي V0 (`research/v0/tests/fixtures/cards-{ar,la}.findings.json`).

  ولم يتغير في هذه الملفات غير الوسوم والأسماء وهذه البصمات.

## العواقب

- كل وثيقة حيّة وكل أمر في التوثيق بالاسم الجديد. ومن بنى من شجرة قديمة يعيد البناء، ويغيّر متغيرات البيئة `LUTEA_*` إلى `TASTIR_*`.
- يبقى في المستودع الاسم الأول حيث لا يجوز تغييره (أعلاه)، وفي هذا السجل، وفي سطر القرار في الخارطة وسجل التغييرات.
- تعيد المنسِّقة تسمية المستودع البعيد إلى `iSltanX/tastir`، ثم تشغّل GitHub Actions من جديد قبل بوابة النشر.

## شرط المراجعة

إن رُفض اسم من الأسماء الجديدة عند النشر (حجز إداري، أو شبه باسم قائم)، يُعرض على سلطان قبل أي اسم بديل، ويُسجَّل البديل بسجل جديد.
