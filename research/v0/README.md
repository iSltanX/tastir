# بوابة الصلاحية V0: التجهيز

> **حالة المسار (2026-12-10، [ADR-0019](../../docs/adr/0019-product-readiness-apart-from-extended-validation.md)):** هذا المسار محفوظ لما بعد الإصدار 0.1. وتسجيله المسبق مسودة لم تُجمَّد، ولا تجنيد ولا جمع قبل ذلك.
>
> **قبل التجميد تُطبَّق تعديلات المراجعة المستقلة (2026-12-10):**
> - **الاسترجاع:** يُسمّى «استرجاع القياس»، ويُضاف «استرجاع طرفي» بمواضع من تعريفات التغطية. ولا يُحسب الزرع إلا إن رآه المقيّمان عيبًا.
> - **العقود:** كاتبان بقرعة داخل كل كتابة، والنتائج بحسب الكاتب، وعقد للعائلة.
> - **الإنذارات:** سقف لكل قالب بأوزان (100 للطبقة، و8 للقالب)، وأثر التصميم بالعائلة.
> - **قبل التجميد:** تقدير العائد إلزامي، وموجتان بإيقاف للفشل المحسوم وحده.
> - **العربية:** الشرط الحاكم عدد فعّال عربي ≥ 35 لكل قاعدة من ≥ 3 عائلات، بدل نسبة النصف.
> - **`plan`:** ذراع بالقرعة لقياس الزمن، لا مصدرًا للعقد، ويُحدَّث §4.7.
> - **معيار الدقة:** مستويان: البوابة بتقدير نقطي ≥ 0.90 بعدد فعّال ≥ 35، والإذن بالإصلاح الآلي بحد Wilson ≥ 0.90. **ويحسمه سلطان عند التجميد.**
> - **الأشخاص:** مصممان مستقلان ومقيّمان، كلهم يقرؤون العربية، ونحو 55 ساعة. ولا منسّق ثالث، ولا تعريب.

> **الحالة:** الأدوات والبروتوكول جاهزة. و[التسجيل المسبق](PREREGISTRATION.md) **مسودة تنتظر اعتماد سلطان**. ولم تُجمع أي بيانات بشرية: لا قوالب نُزّلت، ولا عقود تقييم كُتبت، ولا وسوم.
> السؤال ([الخارطة](../../docs/roadmap.md) §V0): هل يعبّر العقد المعلن عن النيّة على قوالب حقيقية؟

## الملفات

| المسار | ما هو |
|---|---|
| [`PREREGISTRATION.md`](PREREGISTRATION.md) | التسجيل المسبق: الفرضيات، والمادة، والحجب، والزرع، والوسم، والمقاييس، والعتبات، والقوة، والانحراف، والتجميد |
| [`CONTRACT-AUTHORING.md`](CONTRACT-AUTHORING.md) | دليل كتابة العقد لأصحاب القوالب أو المصمم المستقل، وبروتوكول قياس الزمن |
| [`annotators/`](annotators/) | تعليمات المقيّمين (`INSTRUCTIONS.md`)، والعارض (`viewer.html`)، وصيغة الوسوم (`labels.schema.json`) |
| [`authoring/`](authoring/) | قالب ملف البيانات الوصفية للعقد |
| [`corpus/`](corpus/) | القائمة المرشّحة (`CANDIDATES.md`)، وقالب البيان (`corpus.template.json`) |
| [`tastir_v0/`](tastir_v0/) | الشيفرة: Python بالمكتبة القياسية وحدها |
| [`v0.py`](v0.py) | سطر الأوامر |
| [`tests/`](tests/) | اختبارات الوحدة (بلا متصفح)، واختبار تكامل اختياري، وصفحتا اختبار متمرايتان وتجهيزاتهما |
| [`pilot/`](pilot/) | التشغيل التجريبي: **اختبار أنبوب، لا نتيجة** |
| [`results/`](results/) | مكان النتائج بعد التشغيل المجمَّد (فارغ) |

### الشيفرة

| الوحدة | العمل |
|---|---|
| `pipeline.py` | تشغيل المسبار، ثم `tastir measure --fragment`، ثم `tastir check` |
| `plant.py` | المواضع، والمشغّلات، والصفحة المعدّلة، والتحقق، والاكتشاف |
| `evaluate.py` | التشغيل بلا وسوم: الأصول، والزرع، والجداول |
| `kit.py` | الحزم المعمّاة، والمفتاح المختوم، وحزمة التوفيق |
| `labels.py` | قراءة الوسوم والتحقق منها |
| `stats.py` | Wilson، وأثر التصميم، وκ، وbootstrap بالعناقيد، والقوة |
| `analyze.py` | المقاييس والحكم لكل قاعدة |
| `synthetic.py` | بيانات اصطناعية موسومة |
| `power.py` | جداول القوة |
| `timelog.py` | سجل الزمن |
| `common.py` | الاختيار الحتمي، والكتابة، والمصدر |

## المتطلبات

- **Python ≥ 3.12**، بالمكتبة القياسية وحدها، ويُشغَّل بـ`python3 -I`.
- **أداة `tastir`:**

```bash
cargo build --locked -p tastir-cli
```

- **للقياس:** اعتمادية المسبار (`npm --prefix probe ci`)، وNode ≥ 24.16، وChromium headless shell بناء 1255 (159.0.8154.6)، كما في [`probe/README.md`](../../probe/README.md).

## الاختبارات

اختبارات الوحدة (بلا متصفح، أقل من دقيقة):

```bash
python3 -I -m unittest discover -s research/v0/tests -p 'test_*.py'
```

اختبار التكامل في المتصفح (دقيقة إلى ثلاث بحسب حِمل الجهاز):

```bash
TASTIR_V0_BROWSER=1 python3 -I -m unittest discover -s research/v0/tests -p 'test_integration.py'
```

إعادة توليد تجهيزات الاختبار من صفحتي الاختبار (يحتاج المتصفح):

```bash
python3 -I research/v0/tests/make_fixtures.py
```

## مسار العمل من الاعتماد إلى النتائج

كل خطوة بعد الأولى تنتظر ما قبلها، والخطوات البشرية (★) لا يقوم بها وكيل.

1. ★ **سلطان يعتمد** `PREREGISTRATION.md` (وقرارات §13 فيه)، ويوافق على التنزيلات في `corpus/CANDIDATES.md` §5.
2. **تنزيل المادة** المعتمدة، وكتابة البيان (`tastir-v0.corpus/0.1`) بالرخص والبصمات، ثم قرعة العائلات (§3 من التسجيل) ببذرة تُكتب في `FREEZE.json`.
3. **التشغيل على التطوير**، لكشف أعطال الأدوات، وتقدير الإنذارات لكل قالب (§9.3):

```bash
python3 -I research/v0/v0.py run --corpus corpus.json --out research/v0/runs/dev --split dev
```

4. ★ **العقود:** أصحاب القوالب أو المصمم المستقل يكتبون عقود التقييم بالدليل، دون `check`، مع سجل الزمن.
5. **التجميد:** التزام `FREEZE.json` (بصمات الشيفرة والبيان والعقود والبذور).
6. **التشغيل المجمَّد الوحيد على التقييم**، ثم نقطة فحص الحجم (`summary.json` → `alarms`) قبل أي وسم:

```bash
python3 -I research/v0/v0.py run --corpus corpus.json --out research/v0/results/raw/run --split eval
```

7. **الحزم:**

```bash
python3 -I research/v0/v0.py kit --run research/v0/results/raw/run --out research/v0/results/raw/kit
```

8. ★ **الوسم:** المقيّمان، كلٌّ بمجلده `rater-A/` أو `rater-B/` (يفتح `index.html`). ثم التحقق من كل ملف:

```bash
python3 -I research/v0/v0.py labels-check --packet research/v0/results/raw/kit/rater-A labels-A.json
```

9. ★ **التوفيق:** حزمة الخلافات، يجيبان عنها معًا:

```bash
python3 -I research/v0/v0.py kit-consensus --kit research/v0/results/raw/kit --labels labels-A.json labels-B.json --out research/v0/results/raw/consensus
```

10. **التحليل:**

```bash
python3 -I research/v0/v0.py analyze --run research/v0/results/raw/run --key research/v0/results/raw/kit/sealed/key.json --labels labels-A.json labels-B.json --consensus labels-consensus.json --contract-meta research/v0/results/contract-meta --out research/v0/results/results.json --markdown research/v0/results/results.md
```

11. ⏸ **نقطة التوقف:** التقرير لسلطان: «مضيّ، أو إعادة تصميم العقد».

## أوامر أخرى

| الأمر | ما يفعله |
|---|---|
| `v0.py plant --html … --scene … --fragment … --findings … --contract … --out DIR [--measure]` | أداة الزرع وحدها على صفحة واحدة، وتكتب الصفحات المعدّلة و`plants.json`. و`--measure` يقيس كل نسخة ويتحقق منها ويفحصها |
| `v0.py synthetic --out DIR` | **بيانات اصطناعية** موسومة لاختبار التحليل، ومعها `truth.json` بمعاملاتها |
| `v0.py power --markdown` | جداول القوة في §9 من التسجيل المسبق |
| `v0.py timelog start\|pause\|resume\|stop\|note\|show` | سجل زمن كتابة العقد |

## البيان

<a id="البيان"></a>`tastir-v0.corpus/0.1`، ومثاله في [`corpus/corpus.template.json`](corpus/corpus.template.json):

| الحقل | المحتوى |
|---|---|
| `id` | معرّف القالب |
| `family` | معرّف العائلة |
| `script` | `arabic` أو `bidi` أو `latin` |
| `split` | `dev` أو `eval`، **من القرعة لا باليد** |
| `entry` و`contract` و`contract_meta` | مسارات نسبية إلى ملف البيان |
| `viewport` | `[1280, الارتفاع]` |
| `source` | الرابط، والرخصة ورابطها وتاريخ قراءتها، والبصمة |

## الصيغ الداخلية

كلها موسومة بإصدار، وتُقرأ بصرامة:

| الصيغة | ما هي |
|---|---|
| `tastir-v0.corpus/0.1` | البيان |
| `tastir-v0.run/0.1` | التشغيل ومصدره |
| `tastir-v0.plants/0.1` | الحقيقة الأرضية للزروع وتحققها واكتشافها |
| `tastir-v0.natural/0.1` | الإنذارات والمطابقات الطبيعية |
| `tastir-v0.summary/0.1` | الجداول بلا وسوم |
| `tastir-v0.packet/0.1` | حزمة المقيّم |
| `tastir-v0.key/0.1` | المفتاح المختوم |
| `tastir-v0.labels/0.1` | الوسوم |
| `tastir-v0.results/0.1` | النتائج |
| `tastir-v0.contract-meta/0.1` | البيانات الوصفية للعقد |
| `tastir-v0.timelog/0.1` | سجل الزمن |

وليست من صيغ تسطير (Tastir) المعتمدة الثلاث، ولا تمسّها.

## الحدود المعروفة

- **التغطية** (§7.6) أدلّتها هندسية تقريبية (حافة مشتركة، وتوسيط في الأب)، فهي وصفية لا معيار.
- **الزرع** لا يغطي `size-in-tokens` بخاصية `line-height`، فقاعدتها بلا مواضع زرع. ولا يغطي عناصر `position: absolute` أو `fixed` أو `sticky` في الإزاحة والدفع.
- **الحافة المشتركة** (`align-edge` بهدف `shared`) لا تُزرع بأقل من ثلاثة أعضاء مقيسين، والزرع الذي يقع على قيمة مسموحة يُرفض موضعه (§5.2 من التسجيل المسبق).
- **مشغّل `no-overflow`** يزيح العنصر عبر أقرب حافة، فهو انزياح مع خروج، لا نصٌّ يطول. ويُذكر في النتائج.
- **التنفيذ على macOS وحده** حتى الآن (المسبار وخطوط النظام).
