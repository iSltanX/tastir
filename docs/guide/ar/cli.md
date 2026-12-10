# سطر الأوامر `tastir`

[English](../en/cli.md) · العربية · [فهرس الدليل](README.md)

**الأمثلة تُشغَّل من جذر المستودع** بعد [البناء من المصدر](README.md#التثبيت-من-المصدر)، وتكتب ملفاتها في `build/`، وهو خارج تتبّع Git:

```bash
mkdir -p build
```

## الأوامر

| الأمر | ما يفعله | يحتاج متصفحًا؟ |
|---|---|---|
| [`validate`](#validate) | يتحقق من مستند بمخططه ودلالته | لا |
| [`check`](#check) | يفحص مشهدًا بعقد | لا |
| [`plan`](#plan) | يخطّط عقدًا من نية وملف تعريفي | لا |
| [`measure`](#measure) | يرسم صفحة ويكتب مشهدها | نعم |
| [`repair`](#repair) | يعدّل نسخة من صفحة، ويعيد قياسها، ويحكم على التعديل | نعم |
| [`verify`](#verify) | يقارن مشهدين لمستند واحد | لا |
| [`mcp`](mcp.md) | خادم MCP على الدخل والخرج القياسيين | لأداتَي `measure` و`repair` |
| `schema` | يكتب مخططات JSON (`--out`) أو يتحقق منها (`--check`) | لا |

وتشغيل `tastir` بلا معطيات يطبع المساعدة، وفيها قسم يسمّي ما هو تجريبي.

**رموز الخروج:**

| الرمز | المعنى |
|---|---|
| 0 | نجح. وفي `check` لا مخالفة، وفي `repair` و`verify` قُبل التعديل، وفي `plan` لا قيد متعذّر |
| 1 | وجد الأمر ما يُرفض: مخالفة، أو مستند غير صالح في `validate`، أو تعديل مرفوض، أو قيد متعذّر |
| 2 | خطأ في الاستعمال أو القراءة. ومنه أن يُعطى `check` مستندًا غير صالح |

**و`measure` لا يحكم بشيء،** فلا يخرج بالرمز 1 أبدًا: يخرج بـ0 بمشهد صالح، وبـ**2** حين يتعذّر القياس نفسه (الصفحة أو الجزء غير موجود، أو المتصفح أو المسبار لم يعمل، أو المشهد الناتج غير صالح).

## validate

يقرأ مستند تسطير (Tastir) ويتحقق من صيغته.

```bash
tastir validate examples/research/drift.scene.json examples/research/template.contract.json
```

```text
ok examples/research/drift.scene.json (tastir.scene/0.2)
ok examples/research/template.contract.json (tastir.contract/0.3)
```

## check

يقيّم العقد على المشهد، ولكل نتيجة حالة من ثلاث: `violation` (مخالفة)، أو `pass` (مطابقة)، أو `abstain` (امتناع بسبب مسمّى، لأن الدليل لا يكفي للحكم).

المثال مشهد فيه ثلاثة انحرافات زُرعت عمدًا:

```bash
tastir check examples/research/drift.scene.json examples/research/template.contract.json > build/findings.json
```

على مخرج الأخطاء، ورمز الخروج 1:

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

> **تجريبي:** التسامح 0.5px في قواعد الملفات التعريفية المرفقة افتراض لم يُعايَر بعد. وتغيّره في العقد.

**الخيارات:**

| الخيار | أثره |
|---|---|
| `--format json\|sarif` | صيغة المخرج. الافتراضي `json`. [تفاصيل SARIF](outputs.md#sarif) |
| `--annotate out.svg` | يرسم صورة SVG مشروحة من هندسة المشهد |
| `--background page.png` | يضع لقطة الصفحة خلف الصورة المشروحة |
| `--tokens tokens.json` | يستورد رموز DTCG 2025.10 إلى العقد قبل الفحص. يتكرر |
| `--max-bytes n\|agent` | [حد لحجم المطبوع](outputs.md#ميزانية-الحجم---max-bytes) |

## plan

يخطّط من النية (`tastir.intent/0.1`) تحت ملف تعريفي للمجال (`tastir.profile/0.1`): السلّم، والشبكة، والإيقاع، والمسافة، وارتفاع السطر، والمواءمة بين الكتابات إن أعلنت النية هدفها. والمخرج تقرير تخطيط فيه عقد، ولكل قيمة في العقد **اشتقاق**: مدخلاتها، وما قيس في الخط، والطريقة.

```bash
tastir plan demos/mp-intent-to-page/intent.json --profile examples/profiles/ui.profile.json \
  --out build/plan.json --contract build/contract.json
```

```text
plan: 20 planned, 0 unplanned; feasibility: 15 feasible, 0 infeasible, 0 abstain
```

- `--out` يكتب التقرير كله، و`--contract` يكتب العقد وحده جاهزًا لـ`check`.
- الخطوط التي تسمّيها النية بـ`file` تُقرأ نسبةً إلى ملف النية.
- ارتفاع السطر لمتن هذا المثال 40px، من أعلى حبر وأعمقه في مدوّنة الحركات المتراكبة لخط Amiri وهامش 1px، مقرَّبًا صعودًا إلى الإيقاع.

### حين يتعذّر قيد

```bash
tastir plan examples/intent/ui-bilingual.intent.json --profile examples/profiles/ui.profile.json > build/plan-ui.json
```

```text
plan: 20 planned, 0 unplanned; feasibility: 13 feasible, 2 infeasible, 0 abstain
```

رمز الخروج 1. والسبب في `feasibility`: اللاتيني بحجمه المواءَم ينزل في المتن إلى 9.33px، وفي التسميات إلى 7.58px، والحد الأدنى المعلن 12px (`below-minimum`).

> **تجريبي:** المواءمة بين الكتابات لا هدف افتراضيًّا لها، ومعاملها ليس توصية. وكفاية ارتفاع السطر المخطَّط جماليًّا لم تُختبر على قرّاء.

### حين تطول العيّنة

عيّنة المحتوى في النية تُقاس حتى **4096 نقطة رمزية**. وما زاد لا يُقاس ولا يُقتطع: ما كان سيقيسه يمتنع بسبب `sample-too-long`، وما يعتمد على قيمة ممتنعة يمتنع بسبب `depends-on-unplanned`. وهذا ما يحدث لنية العرض (`demos/mp-intent-to-page/intent.json`) إذا أُطيلت عيّنتها الأولى إلى 4999 نقطة رمزية:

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

**ورمز الخروج هنا 0،** لأنه لا قيد متعذّرًا. فإن اعتمدت على الأمر في سكربت، فافحص `summary.unplanned` و`summary.abstain` أيضًا.

## measure

يرسم الصفحة في Chromium عبر [المسبار](probe.md)، ثم تضيف النواة ما لا يعرفه المتصفح: حبر كل حرف من ملف الخط بعد التشكيل. والمخرج **المشهد** (`tastir.scene/0.2`).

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
| `--viewport WxH` · `--dpr n` | نافذة العرض ونسبة البكسل. الافتراضي 1280×800 و1 |
| `--screenshot f.png` | لقطة لنافذة العرض |
| `--system-fonts` | يحلّ خطوط النظام إلى ملفاتها، فيُحسب حبرها. أبطأ |
| `--fragment f.json` | يبني المشهد من جزء كتبه المسبار، بلا متصفح |
| `--max-bytes n\|agent` | حد لحجم المطبوع. والملف في `--out` كامل دائمًا |

وما لا يمكن حسابه يبقى في المشهد «مجهولًا» بسببه، ويطبعه الأمر ملاحظةً على مخرج الأخطاء.

**من خارج المستودع:** يبحث الأمر عن المسبار في `probe/src/cli.ts` من مجلد العمل. فدلّه عليه:

```bash
export TASTIR_PROBE=/path/to/tastir/probe/src/cli.ts
```

## repair

يطبّق تعديلًا على **نسخة** من الصفحة، ويقيسها، ويقارن المشهدين، ثم يقبل التعديل أو يرفضه. ولا إصلاح بلا إعادة قياس.

المثال زرّان عربيان في صف. ننسخ الصفحة وخطها إلى `build/` أولًا:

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

النسخة المرفوضة تبقى على القرص للمعاينة، والتقرير يقول `output.is_a_repair: false`. والصفحة الأصلية لم تُمسّ.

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

> **تجريبي:** أي هدف يوسّط النص العربي (`ink` أو `box` أو `baseline`) خيارك أنت. ولا هدف افتراضيًّا حتى تُجرى تجربة على القرّاء.

**طرق طلب التعديل:**

| الطريقة | الصيغة |
|---|---|
| تعديل صريح | `--element <id> --property <p> --value <v>` |
| توسيط | `--center <id> [--in <container>] --axis block\|inline --target ink\|box\|baseline --tolerance <px>` |
| ملف طلب | `--request request.json` (`tastir.repair-request/0.1`)، ومثاله `demos/m2-slides/badges.request.json` |

**التوسيط في صندوق العنصر نفسه** (`--in` يسمّي العنصر نفسه، أو `container` في ملف الطلب) يُرفض قبل أي قياس. فتحريك العنصر يحرّك صندوقه مع نصه، فلا يتغير الانحراف داخله. وبدلًا منه أعطِ تعديلًا صريحًا يحرّك النص داخل الصندوق (`padding` مثلًا)، فيُفحص على الهدف. ومثاله طلب الشارات `demos/m2-slides/badges.request.json`.

**أسباب الرفض** منها: `sibling-moved` (تحرّك عنصر آخر)، و`wrap-changed` (تغيّر التفاف النص)، و`new-clip` (صار شيء مقصوصًا)، و`objective-not-met` (الهدف خارج التسامح)، و`no-effect`.

**أين تُكتب النسخة:** بجانب الصفحة باسم `<الصفحة>.repaired.html`. وإن غيّرت المكان بـ`--out` إلى مجلد آخر، انحلّت الروابط النسبية في الصفحة (الخطوط والصور) من المجلد الجديد، فقد لا تُحمَّل فيُرفض التعديل. وتقول ملاحظات التقرير ذلك.

**الكتابة فوق الصفحة** لا تحدث إلا بـ`--in-place`، وبعد قبول التعديل وحده، وتبقى النسخة الأصلية في `<الصفحة>.orig`.

## verify

يقارن مشهدين لمستند واحد: ما تحرّك، وما تحسّن، وما أصابه أثر جانبي. سمِّ بـ`--target` ما قصدت تحريكه، وإلا عُدَّت حركته أثرًا جانبيًّا.

```bash
tastir verify build/before.scene.json build/after.scene.json --target "#save > span" > build/verify.json
```

```text
verify: accepted: 1 element(s) changed, 0 side effect(s); objectives improved 0, worsened 0, unchanged 0, unknown 0
```

الأعداد الأخيرة أصفار لأننا لم نعطه أهدافًا (`--objectives`).
