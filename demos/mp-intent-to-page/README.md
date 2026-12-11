# من مواصفات التصميم إلى الصفحة

[العربية](#العربية) · [English](#english)

## العربية

**يُظهر الطريق كله:** مواصفات صفحة ثنائية الكتابة ← عقد مخطَّط، ولكل قيمة فيه بيان اشتقاقها ← صفحة يبنيها وكيل من العقد ← قياس وفحص بلا مخالفة. ثم الصفحة نفسها بارتفاع سطر افتراضي، ليظهر لماذا يلزم الارتفاع المخطَّط.

### إعادة التجربة

من جذر المستودع:

```bash
bash scripts/mp-gate.sh
```

يحتاج:
- اعتمادية المسبار (`npm --prefix probe ci`)، وChromium headless shell بناء 1255.
- Python فيه Pillow، يُسمّى في المتغير `PYTHON` (وافتراضيًّا `research/.venv/bin/python`).

والمخرجات في `out/` بجانب هذا الملف، ومعها نسختا ارتفاع السطر الافتراضي `page.default-*.html`. وكلها خارج التتبع.

### النتيجة

| الصفحة | العرض | مطابقة | مخالفة | امتناع عن الحكم |
|---|---|---|---|---|
| صفحة الوكيل | 1280px | 11 | **0** | 0 |
| صفحة الوكيل | 390px | 11 | **0** | 0 |
| عيب مزروع: الفقرة الإنجليزية `#note` بحجم 18px (درجة من السلّم، لا حجمها المواءَم، أي المضبوط بالنسبة إلى العربي بمطابقة مقياس مسمّى من حبرهما) | 1280px | 10 | 1: `text.size` على `#note` | 0 |
| عيب مزروع: سطر العنوان الإنجليزي بحجم 35px (حجم العنوان العربي) | 1280px | 10 | 1: `text.size` على `#title` | 0 |
| ارتفاع سطر المتن `1.2` (21.6px) | 390px | 8 | 3: `body.line-height` على فقرات المتن الثلاث | 0 |
| ارتفاع سطر المتن `normal` | 390px | 8 | 3: `body.line-height` على فقرات المتن الثلاث | 0 |

ومع `normal` يقيس الفحص 31px في `#lead`، و31px في `#verse`، و20px في `#note`، والعقد يطلب 40. وتختلف القيم لأن `normal` يتبع مقاييس الخط: الفقرتان الأوليان بخط Amiri، والثالثة بخط Noto Serif.

**الصورة** في `out/compare-lead.png` و`out/compare-verse.png`: بالارتفاع المخطَّط تبقى الحركات منفصلة، وبـ`1.2` تتداخل حركات السطر الأول مع شدّات الثاني. وفي نصوص اختبار التخطيط بخط Amiri عند 16px، يتصادم 14 زوج أسطر من 56 بـ`1.2`، وزوج واحد بـ`normal`، ولا زوج بالارتفاع المخطَّط (`scripts/pp2-gate.sh`).

### ما خطّطه `plan`

| القيمة | المخطَّط | من أين |
|---|---|---|
| حجم المتن والعنوان والتسمية | 18 و35 و18px | درجات السلّم المعلن (أساس 18 ونسبة 1.25) |
| ارتفاع سطر المتن | **40px** | أعلى حبر وأعمقه في نصوص الاختبار ذات الحركات المتراكبة بخط Amiri، مع هامش 1px، مقرَّبًا صعودًا إلى الإيقاع |
| ارتفاع سطر العنوان | 76px | الطريقة نفسها |
| الشبكة العريضة | 12 عمودًا × **70px** | حُلّت بأعداد صحيحة: 1200 − 48 − 48 − 11 × 24 = 840 = 12 × 70 |
| الإيقاع والمسافات | 4px ومضاعفاتها | من الوحدة الأساسية المعلنة |
| معامل المواءمة | 0.8215 | بالهدف المعلن `ink-area` ([ADR-0024](../../docs/adr/0024-ink-area-v2.md)) |
| حجم اللاتيني | المتن والتسمية 14.787px، والعنوان 28.752px | حجم الدور × المعامل، بلا تقريب |

وكان المعامل 0.8403 حين كان الحبر المتراكب يُعدّ مرتين، وهو 0.8215 منذ صار يُعدّ مرة واحدة ([ADR-0024](../../docs/adr/0024-ink-area-v2.md)). فعُدّل في الصفحة إلى قيمته الجديدة. والحساب يستعمل المعامل بكامل دقته، والأحجام في الجدول مقرّبة إلى ثلاث منازل عشرية.

> **تجريبي:** المواءمة اختيار معلن لا توصية، فالأهداف الثلاثة تعطي على Amiri معاملات متباعدة: 0.38 و0.82 و1.64. وملاءمة الارتفاع 40px للعين لم تُختبر على قرّاء.

**والتخطيط يقول حين يتعذّر.** في المسودة الأولى للمواصفات كان هامشا الشبكة الضيقة 20px، فأعلن `plan` تعذّرها: 390 − 40 − 3 × 16 = 302، و302 ÷ 4 ليس عددًا صحيحًا. فصار الهامشان 21px، وصار العمود 75px.

### الملفات

| الملف | ما هو | من كتبه |
|---|---|---|
| `intent.json` | مواصفات التصميم: صفحة قراءة، العربية فيها أولًا، بخطَّي Amiri وNoto Serif، ونصها عربي مشكول. تعلن السلّم، والشبكتين (وتترك عرض العمود في العريضة للتخطيط)، والوحدة الأساسية، وهامش الحبر، وهدف المواءمة | مؤلف العرض |
| `plan.json` و`contract.json` | ناتج `tastir plan` بملف مجال الواجهات: 20 قيمة مخطَّطة، و15 بندًا من بنود إمكان التنفيذ كلها ممكنة. والسكربت يعيد توليدهما ويطابقهما بايتًا ببايت | `tastir plan` |
| `page.html` | الصفحة | وكيل فرعي لم يُعطَ إلا المواصفات والعقد والخطين. ولم يُعدَّل فيها بعده إلا اسم المشروع في نصّين (ADR-0021)، ومعامل المواءمة (ADR-0024) |

### ما كشفه العرض، وأين صار

1. **الحجم المواءَم للاتيني لم يكن في العقد.** أُصلح: العقد يحمل الآن `font.harmonized-size.<role>`، وقاعدة `text.size` تحكم به على النص اللاتيني، ومنه ما في عنصر داخلي ([ADR-0017 §8](../../docs/adr/0017-typographic-planning.md)).
2. **`line-height: normal` كان يُقاس بلا اتساق** (0 في `#lead` لأن عنصرًا داخليًّا يقطع سطره). أُصلح، والقيم أعلاه بعد الإصلاح.
3. **خطوط الويب عبر `<base>`:** المسبار يقرؤها ببصماتها. والحالة التي ظهرت هنا سببها وسم `<base>` يأتي بعد ورقة الأنماط، فلا يحمّل Chromium خطوطها، وصار المسبار ينبّه إلى ذلك.
4. **اللاتيني يرث ارتفاع سطر الدور العربي** (40px على حجم 14.787px)، فيبدو متباعدًا. **لم يُحسم:** رمز التصميم واحد للدور، لا لكل كتابة.

---

## English

**It shows the whole path:** the intent for a bilingual page → a planned contract with a derivation for every value → a page an agent builds from that contract → measured and checked with no violation. Then the same page with a default line height, to show why the planned one is needed.

### Reproduce

From the repository root:

```bash
bash scripts/mp-gate.sh
```

You need:
- The probe's dependency (`npm --prefix probe ci`) and Chromium headless shell build 1255.
- A Python with Pillow, named in `PYTHON` (default `research/.venv/bin/python`).

Outputs go to `out/` next to this file, plus two copies with default line heights, `page.default-*.html`. None are tracked.

### Result

| Page | Width | Passes | Violations | Abstentions |
|---|---|---|---|---|
| The agent's page | 1280px | 11 | **0** | 0 |
| The agent's page | 390px | 11 | **0** | 0 |
| Planted defect: the English paragraph `#note` at 18px (a step of the scale, not its harmonized size) | 1280px | 10 | 1: `text.size` on `#note` | 0 |
| Planted defect: the English title line at 35px (the Arabic title's size) | 1280px | 10 | 1: `text.size` on `#title` | 0 |
| Body line height `1.2` (21.6px) | 390px | 8 | 3: `body.line-height` on the three body paragraphs | 0 |
| Body line height `normal` | 390px | 8 | 3: `body.line-height` on the three body paragraphs | 0 |

With `normal`, the check measures 31px on `#lead`, 31px on `#verse` and 20px on `#note`, where the contract asks for 40. The values differ because `normal` follows font metrics: the first two paragraphs are set in Amiri, the third in Noto Serif.

**The picture** is in `out/compare-lead.png` and `out/compare-verse.png`: at the planned height the Arabic vowel marks stay apart; at `1.2` the marks of one line run into those of the next. On the planning test corpus set in Amiri at 16px, 14 of 56 line pairs collide at `1.2`, one at `normal`, and none at the planned height (`scripts/pp2-gate.sh`).

### What `plan` planned

| Value | Planned | From |
|---|---|---|
| Body, title and label size | 18, 35 and 18px | Steps of the declared scale (base 18, ratio 1.25) |
| Body line height | **40px** | The highest and lowest ink in Amiri's stacked-mark corpus, plus 1px clearance, rounded up to the rhythm |
| Title line height | 76px | Same method |
| Wide grid | 12 columns × **70px** | Solved in whole numbers: 1200 − 48 − 48 − 11 × 24 = 840 = 12 × 70 |
| Rhythm and spacing | 4px and its multiples | From the declared base unit |
| Harmonization factor | 0.8215 | For the declared target, `ink-area` ([ADR-0024](../../docs/adr/0024-ink-area-v2.md)) |
| Latin size | 14.787px for body and labels, 28.752px for titles | Role size × factor, not rounded |

The factor was 0.8403 while overlapping ink was counted twice. Since [ADR-0024](../../docs/adr/0024-ink-area-v2.md) counts it once, the factor is 0.8215, and the page was updated to match. Calculations use the factor at full precision; the sizes in the table are rounded to three decimal places.

> **Experimental:** the harmonization target is a declared choice, not a recommendation: on Amiri the three targets give factors far apart (0.38, 0.82, 1.64). Whether 40px looks right has not been tested with readers.

**Planning also says when something cannot be done.** In the first draft of the intent, the narrow grid had 20px margins, and `plan` declared it infeasible: 390 − 40 − 3 × 16 = 302, and 302 ÷ 4 is not a whole number. With 21px margins the column became 75px.

### Files

| File | What it is | Written by |
|---|---|---|
| `intent.json` | The intent: an Arabic-first reading page in Amiri and Noto Serif, with fully vowelled Arabic text. It declares the scale, two grids (leaving the wide column width open), the base unit, the ink clearance and the harmonization target | The demo's author |
| `plan.json`, `contract.json` | `tastir plan` output with the UI profile: 20 planned values, 15 feasibility items, all feasible. The script regenerates them and compares them byte for byte | `tastir plan` |
| `page.html` | The page | A subagent given only the intent, the contract and the two fonts. Not edited since, except for the project's name in two texts (ADR-0021) and the harmonization factor (ADR-0024) |

One question the demo raised is still open: Latin text inherits the Arabic role's line height (40px on a 14.787px size) and looks loose, because there is one line-height token per role, not per script.
