# سطر الأوامر `tastir`

[English](../en/cli.md) · العربية · [فهرس الدليل](README.md)

**تُشغَّل الأمثلة من جذر المستودع** بعد [البناء من المصدر](README.md#التثبيت-من-المصدر)، وتكتب ملفاتها في `build/`، وGit لا يتتبّعه:

```bash
mkdir -p build
```

## الأوامر

| الأمر | ما يفعله | يحتاج متصفحًا؟ |
|---|---|---|
| [`validate`](#validate) | يتحقق من صحة مستند: بنيته بمخططه، ومعناه بقواعده | لا |
| [`check`](#check) | يفحص ملف مشهد بعقد | لا |
| [`plan`](#plan) | يخطّط عقدًا من مواصفات التصميم وملف المجال | لا |
| [`measure`](#measure) | يرسم صفحة ويكتب ملف مشهدها | نعم |
| [`repair`](#repair) | يعدّل نسخة من صفحة، ويعيد قياسها، ويحكم على التعديل | نعم |
| [`verify`](#verify) | يقارن ملفَّي مشهد للصفحة نفسها، قبل التعديل وبعده | لا |
| [`mcp`](mcp.md) | خادم MCP على الدخل والخرج القياسيين | لأداتَي `measure` و`repair` |
| `schema` | يكتب مخططات JSON (`--out`) أو يتحقق منها (`--check`) | لا |

وتشغيل `tastir` بلا معطيات يطبع المساعدة، وفيها قسم يسمّي ما هو تجريبي.

**رموز الخروج:**

| الرمز | المعنى |
|---|---|
| 0 | نجح. وفي `check` لا مخالفة، وفي `repair` و`verify` قُبل التعديل، وفي `plan` لا قيد متعذّر |
| 1 | وجد الأمر ما يُرفض: مخالفة، أو مستند غير صالح في `validate`، أو تعديل مرفوض، أو قيد متعذّر |
| 2 | خطأ في الاستعمال أو القراءة. ومنه أن يُعطى `check` مستندًا غير صالح |

ولا يتغيّر الرمز إن أغلق القارئ المخرج قبل نهايته، كما في `tastir check … | head`.

**و`measure` لا يحكم بشيء،** فلا يخرج بالرمز 1 أبدًا: يخرج بـ0 حين يكتب ملف مشهد صالحًا، وبـ**2** حين يتعذّر القياس نفسه (الصفحة أو قراءة المسبار غير موجودة، أو لم يعمل المتصفح أو المسبار، أو جاء ملف المشهد غير صالح).

## validate

يقرأ مستند تسطير ويتحقق من صحة صيغته.

```bash
tastir validate examples/research/drift.scene.json examples/research/template.contract.json
```

```text
ok examples/research/drift.scene.json (tastir.scene/0.2)
ok examples/research/template.contract.json (tastir.contract/0.3)
```

## check

يطبّق قواعد العقد على ملف المشهد، ولكل نتيجة حالة من ثلاث: `violation` (مخالفة)، أو `pass` (مطابقة)، أو `abstain` (امتناع عن الحكم لأن الدليل لا يكفي، مع سبب مسمّى).

المثال ملف مشهد زُرعت فيه ثلاثة انحرافات عمدًا:

```bash
tastir check examples/research/drift.scene.json examples/research/template.contract.json > build/findings.json
```

ويطبع على مخرج الأخطاء، ورمز خروجه 1:

```text
check: 3 violation, 17 pass, 0 abstain
```

وهذه إحدى المخالفات في `build/findings.json`، مختصرة:

```json
{
  "rule": "grid.panels",
  "rule_type": "align-edge",
  "elements": ["panel-1"],
  "geometry": "layout",
  "edge": "inline-start",
  "outcome": {
    "status": "violation",
    "measured": {"value": 212.0, "unit": "css-px"},
    "expected": {"kind": "one-of", "values": [48.0, 208.0, 368.0, 528.0], "unit": "css-px"},
    "delta": {"value": 4.0, "unit": "css-px"},
    "tolerance": {"value": 0.5, "unit": "css-px"}
  }
}
```

اللوحة `panel-1` تبدأ عند 212px، وأقرب خطوط الشبكة عند 208px. والمخالفتان الأخريان: `grid.masthead` على `title` بفرق 8px، و`type.sizes` على `label-2` بفرق 2px.

> **تجريبي:** هامش السماح 0.5px في قواعد ملفات المجالات المرفقة افتراض لم يُعايَر بعد، ويمكنك تغييره في العقد.

**الخيارات:**

| الخيار | أثره |
|---|---|
| `--format json\|sarif` | صيغة المخرج. والافتراضي `json`. [تفاصيل SARIF](outputs.md#sarif) |
| `--annotate out.svg` | يرسم صورة SVG مشروحة من هندسة المشهد |
| `--background page.png` | يضع لقطة الصفحة خلف الصورة المشروحة |
| `--tokens tokens.json` | يضيف إلى العقد رموز التصميم بصيغة DTCG 2025.10 قبل الفحص. ويمكن تكراره |
| `--max-bytes n\|agent` | [سقف لحجم المخرج](outputs.md#سقف-الحجم---max-bytes) |

## plan

يخطّط من مواصفات التصميم (`tastir.intent/0.1`) بملف المجال (`tastir.profile/0.1`): سلّم الأحجام، والشبكة، والإيقاع الرأسي، والمسافات، وارتفاع السطر، والمواءمة بين الكتابتين (ضبط حجم اللاتيني بالنسبة إلى العربي بمطابقة مقياس مسمّى من حبرهما) إن أعلنت المواصفات هدفها. ويكتب تقرير تخطيط فيه عقد، ولكل قيمة في العقد **اشتقاق**: مدخلاتها، وما قيس في الخط، والطريقة.

```bash
tastir plan demos/mp-intent-to-page/intent.json --profile examples/profiles/ui.profile.json \
  --out build/plan.json --contract build/contract.json
```

```text
plan: 20 planned, 0 unplanned; feasibility: 15 feasible, 0 infeasible, 0 abstain
```

- `--out` يكتب التقرير كله، و`--contract` يكتب العقد وحده جاهزًا لـ`check`.
- مسار الخط في حقل `file` من المواصفات يُقرأ نسبةً إلى مجلد ملف المواصفات.
- ارتفاع سطر المتن في هذا المثال 40px: حُسب من أعلى حبر وأعمقه في نصوص الاختبار ذات الحركات المتراكبة بخط Amiri، مع هامش 1px، ثم قُرِّب صعودًا إلى أقرب قيمة في الإيقاع.

### حين يتعذّر قيد

```bash
tastir plan examples/intent/ui-bilingual.intent.json --profile examples/profiles/ui.profile.json > build/plan-ui.json
```

```text
plan: 20 planned, 0 unplanned; feasibility: 13 feasible, 2 infeasible, 0 abstain
```

ورمز الخروج 1. والسبب في بنود إمكان التنفيذ (`feasibility`): الحجم المواءَم للنص اللاتيني ينزل في المتن إلى 9.33px وفي التسميات إلى 7.58px، والحد الأدنى المعلن 12px (`below-minimum`).

> **تجريبي:** المواءمة بين الكتابتين لا هدف افتراضيًّا لها، ومعاملها ليس توصية. وملاءمة ارتفاع السطر المخطَّط للعين لم تُختبر على قرّاء.

### حين تطول العيّنة

تُقاس عيّنة المحتوى في المواصفات حتى **4096 محرفًا** (code point). والعيّنة الأطول لا تُقاس ولا تُقتطع: ما كان سيُحسب منها يبقى غير مخطَّط بالسبب `sample-too-long`، وما يعتمد على قيمة غير مخطَّطة يبقى مثلها بالسبب `depends-on-unplanned`. وهذا ما يحدث لمواصفات العرض (`demos/mp-intent-to-page/intent.json`) إذا أُطيلت عيّنتها الأولى إلى 4999 محرفًا:

```text
plan: 12 planned, 8 unplanned; feasibility: 7 feasible, 0 infeasible, 8 abstain
```

```json
{
  "kind": "harmonization",
  "id": "harmonization",
  "reason": "sample-too-long",
  "missing": [{"intent": "/content/0/text"}],
  "detail": "the content sample /content/0/text holds 4999 code points, over the limit of 4096 a sample may hold to be measured; it was not measured (shorten it, or split it into samples)"
}
```

**ورمز الخروج هنا 0،** إذ لا قيد متعذّرًا. فإن اعتمدت على الأمر في سكربت، فافحص `summary.unplanned` و`summary.abstain` أيضًا.

## measure

يرسم الصفحة في Chromium عبر [المسبار](probe.md)، ثم تضيف النواة ما لا يعرفه المتصفح: حبر كل حرف محسوبًا من ملف الخط بعد تشكيل النص (shaping). والمخرج **ملف المشهد** (`tastir.scene/0.2`): ما رسمه المتصفح محفوظًا أرقامًا.

```bash
tastir measure demos/mp-intent-to-page/page.html --viewport 1280x1100 --dpr 2 \
  --screenshot "build/page@2x.png" --out build/scene.json
```

ثم افحصه بالعقد الذي خُطِّط قبل قليل:

```bash
tastir check build/scene.json build/contract.json \
  --annotate build/page.svg --background "build/page@2x.png" > build/page.findings.json
```

```text
check: 0 violation, 11 pass, 0 abstain
```

| الخيار | أثره |
|---|---|
| `--viewport WxH` · `--dpr n` | نافذة العرض ونسبة البكسل. والافتراضي 1280×800 و1 |
| `--screenshot f.png` | لقطة لنافذة العرض |
| `--system-fonts` | يبحث عن ملفات خطوط النظام ليحسب حبرها. وهو أبطأ |
| `--fragment f.json` | يبني ملف المشهد من قراءة مسبار محفوظة، بلا متصفح |
| `--max-bytes n\|agent` | سقف لحجم المخرج المطبوع. أما الملف في `--out` فكامل دائمًا |

وما لا يمكن حسابه يبقى في ملف المشهد «مجهولًا» مع سببه، ويطبعه الأمر ملاحظةً على مخرج الأخطاء.

**أين يجد المسبار:** يبحث عنه `measure` و`repair` بهذا الترتيب، ويشغّلان أول ما يجدانه بـ`node`:

1. المسار الذي في `TASTIR_PROBE`، إن وضعته.
2. الحزمة `@tastir/probe` في `node_modules` مجلد العمل أو مجلد فوقه (`npm install @tastir/probe`).
3. الأمر `tastir-probe` على `PATH` (`npm install --global @tastir/probe`).
4. `probe/src/cli.ts` تحت مجلد العمل، في نسخة من المستودع.

فلا يلزم `TASTIR_PROBE` إلا لمسبار في مكان آخر. وإن لم يجده الأمر قال كيف يُثبَّت.

## repair

يطبّق تعديلًا على **نسخة** من الصفحة، ويقيسها، ويقارن بيانات مشهدها قبل التعديل وبعده، ثم يقبل التعديل أو يرفضه. فلا إصلاح بلا إعادة قياس.

المثال زرّان عربيان في صف. انسخ الصفحة وخطها إلى `build/` أولًا:

```bash
mkdir -p build/repair/pages build/fonts
cp conformance/repair/pages/buttons-ar.html build/repair/pages/
cp conformance/fonts/IBMPlexSansArabic-Regular.otf build/fonts/
tastir measure build/repair/pages/buttons-ar.html --out build/before.scene.json
```

### تعديل يُرفض

تكبير تسمية الزر الأول يوسّعه، فيدفع الزر الثاني:

```bash
tastir repair build/repair/pages/buttons-ar.html \
  --element "#save > span" --property font-size --value 24px --report build/refused.json
```

```text
repair: REJECTED -> …/build/repair/pages/buttons-ar.repaired.html (not a repair: sibling-moved)
```

وتبقى النسخة المرفوضة على القرص لتعاينها، وفي التقرير `output.is_a_repair: false`. أما الصفحة الأصلية فلم تُمسّ.

### تعديل يُقبل

حبر كلمة «حفظ» ليس في منتصف زرّها رأسيًّا، مع أن المتصفح وسّط صندوقها. اطلب توسيط **الحبر**:

```bash
tastir repair build/repair/pages/buttons-ar.html \
  --center "#save > span" --in "#save" --axis block --target ink --tolerance 0.25 \
  --report build/accepted.json --after-scene build/after.scene.json
```

```text
repair: accepted -> …/build/repair/pages/buttons-ar.repaired.html
```

كان الحبر على بعد 0.92px من المنتصف، وصار بعد إعادة القياس على 0.014px. والتعديل `position: relative; top: 0.92px` على التسمية وحدها، ولم يتحرك غيرها.

> **تجريبي:** اختيار ما يُوسَّط به النص العربي (`ink` أو `box` أو `baseline`) قرارك أنت. ولا هدف افتراضيًّا قبل تجربة على القرّاء.

**طرق طلب التعديل:**

| الطريقة | الصيغة |
|---|---|
| تعديل صريح | `--element <id> --property <p> --value <v>` |
| توسيط | `--center <id> [--in <container>] --axis block\|inline --target ink\|box\|baseline --tolerance <px>` |
| ملف طلب | `--request request.json` (`tastir.repair-request/0.1`)، ومثاله `demos/m2-slides/badges.request.json` |

**والتعديل الصريح تصريح CSS واحد:** خاصية واحدة لعنصر واحد. فالقيمة التي تحمل `;` أو `{` أو `}`، أو قوسًا أو اقتباسًا لا يُغلق، تُرفض قبل أي قياس. ولتغيير خاصيتين اطلب تعديلين.

**التوسيط في صندوق العنصر نفسه** (`--in` يسمّي العنصر نفسه، أو `container` في ملف الطلب) يُرفض قبل أي قياس، لأن تحريك العنصر يحرّك صندوقه ونصه معًا، فيبقى الانحراف داخله كما هو. فاطلب بدلًا منه تعديلًا صريحًا يحرّك النص داخل الصندوق (`padding` مثلًا)، ويُفحص أثره على الهدف. ومثاله طلب الشارات `demos/m2-slides/badges.request.json`.

**أسباب الرفض** منها: `sibling-moved` (تحرّك عنصر آخر)، و`wrap-changed` (تغيّر التفاف النص)، و`new-clip` (صار شيء مقصوصًا)، و`unverifiable` (لا يُعرف أثر التعديل في نص مدوَّر أو عمودي غيّر مقاسه أو خطه)، و`objective-not-met` (بقي الهدف خارج هامش السماح)، و`no-effect` (لم يغيّر التعديل شيئًا).

**أين تُكتب النسخة:** بجانب الصفحة باسم `<الصفحة>.repaired.html`. وإن نقلتها بـ`--out` إلى مجلد آخر، صارت الروابط النسبية في الصفحة (الخطوط والصور) تُقرأ من المجلد الجديد، فقد لا تُحمَّل ويُرفض التعديل. وتنبّهك ملاحظات التقرير إلى ذلك.

**الكتابة فوق الصفحة** لا تحدث إلا بـ`--in-place`، وبعد قبول التعديل وحده، وتبقى النسخة الأصلية في `<الصفحة>.orig`.

## verify

يقارن ملفَّي مشهد للصفحة نفسها: ما تحرّك، وما تحسّن، وما أصابه أثر جانبي. وسمِّ بـ`--target` ما قصدت تحريكه، وإلا عُدَّت حركته أثرًا جانبيًّا.

```bash
tastir verify build/before.scene.json build/after.scene.json --target "#save > span" > build/verify.json
```

```text
verify: accepted: 1 element(s) changed, 0 side effect(s); objectives improved 0, worsened 0, unchanged 0, unknown 0
```

والأعداد الأخيرة أصفار لأن الأمر لم يُعطَ أهدافًا (`--objectives`).
