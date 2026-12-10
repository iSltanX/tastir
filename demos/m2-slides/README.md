# قبل وبعد: شرائح يولّدها وكيل

[العربية](#العربية) · [English](#english)

## العربية

عرض من أربع شرائح ثنائية اللغة، عربية وإنجليزية، كتبه وكيل لا يعرف تسطير (Tastir). **ويُظهر ثلاثة أشياء:** ما لا تراه العين في اللقطة، وإصلاحًا يُرفض لأنه يحرّك غيره، وإصلاحًا يُقبل وتثبته إعادة القياس.

### إعادة التجربة

من جذر المستودع:

```bash
bash scripts/m2-gate.sh
```

يحتاج:
- اعتمادية المسبار (`npm --prefix probe ci`)، وChromium headless shell بناء 1255.
- Python فيه numpy وPillow، يُسمّى في المتغير `PYTHON` (وافتراضيًّا `research/.venv/bin/python`).

والمخرجات في `out/` بجانب هذا الملف، وهي خارج التتبع: اللقطات، والصورة المشروحة `deck.annotated.svg`، والنتائج، وتقريرا الإصلاح.

### النتيجة

| | مخالفة | مطابقة | امتناع عن الحكم |
|---|---|---|---|
| **قبل** | 5 | 114 | 1 |
| **بعد إصلاح الشارات** | 2 | 117 | 1 |

والامتناع عن الحكم سببه استثناء مكتوب في العقد: شارة «الأكثر طلبًا» مثبّتة على حافة البطاقة عمدًا. والمخالفتان الباقيتان هما العنوانان، لأن إصلاحهما قرار تصميم.

### ما انكشف

1. **عنوانان خارج السلّم الذي أعلنه الوكيل نفسه.** عنوانا الشريحتين 2 و3 بحجم 56px، وليس في السلّم 56: أقرب قيمه 64. ولا تُظهر اللقطة ذلك، فالعنوان لا يبدو صغيرًا.
2. **حبر الشارات العربية تحت المنتصف.** يوسّط المتصفح صندوق محتوى الخط في الشارة، فينزل الحبر **2.0 إلى 2.64px** بالحساب، و**2.2 إلى 2.7px** على صورة Chromium.
3. **كسرة «وِرد يومي»** تنزل 0.82px تحت صندوق العنوان، وتبقى داخل البطاقة، فلا قص.

### الإصلاح

| الطلب | الحكم | لماذا |
|---|---|---|
| عنوان الشريحة 2 إلى 64px | **مرفوض** (`sibling-moved`) | يدفع ما تحته 11.2px، ومنه البطاقات الثلاث. والتعديل الذي يحرّك غيره قرارٌ للمصمم ([ADR-0007](../../docs/adr/0007-no-repair-without-remeasurement.md)) |
| `padding-bottom` للشارات الثلاث (5.28 و4 و4px) | **مقبول**، بلا أثر جانبي | صندوق الشارة باقٍ بحجمه وموضعه. والحبر بعد إعادة القياس على بعد 0.001px من المنتصف على الأكثر بالحساب، و0.28px على صورة Chromium الجديدة |

### الملفات

| الملف | ما هو | من كتبه |
|---|---|---|
| `deck.html` | العرض (1280×720 لكل شريحة) لتطبيق قراءة متخيَّل | وكيل (Sonnet) لا يعرف تسطير، بطلب تصميم عادي: سلّم خطوط، وشبكة 12 عمودًا، وهامش 64px. ولم يُعدَّل بعده |
| `deck.contract.json` | النظام الذي أعلنه الوكيل في وصف عمله، مكتوبًا عقدًا (السلّم 16–112، والشبكة، ومسافات 8px)، ومعه الاستثناء | مؤلف العرض |
| `badges.request.json` | طلب الإصلاح المقبول (`tastir.repair-request/0.1`) | مؤلف العرض |

### ما أصلحه العرض في تسطير

هذه أول صفحة لم تُكتب لاختبار تسطير، فكشفت عطلين في المسبار أُصلحا، ولهما حالة تحرسهما في `conformance/probe-pages/pages/split-text.html`:

- **خط متغير بحالة مسمّاة:** يسمّي Chromium الوجه باسم الحالة (`NotoSansArabic-Bold`) لا باسم الملف، فبقي حبر العناوين مجهولًا. وصار المسبار يقرأ أسماء الحالات من جدول `fvar`.
- **عقدتا نص في عنصر واحد** تُرسم كلٌّ منهما بأكثر من وجه، فكان المسبار يتعطّل. وصارت العقد تُثبَّت قبل أي تعديل.

### تنبيهات أداة التصميم

العرض مادة اختبار تُقاس كما كتبها الوكيل، فلا يُعاد تصميمها. ولذلك لا يُصلح فيها تنبيه فاحص التصميم (impeccable) على لوحتها الكريمية. وإعداد الفاحص `.impeccable/` خارج التتبع، فهذه قاعدته في المشروع، لكل ملف على حدة:

| القاعدة | النطاق | الأمر |
|---|---|---|
| `cream-palette` | `demos/m2-slides/deck.badges.html` و`demos/m2-slides/deck.titles.html` (نسختا الإصلاح المولَّدتان) | `impeccable hooks ignore-value cream-palette "*" --file <الملف> --reason "generated repair copy of the M2 gate test input; its palette is the evidence under test"` |

---

## English

A four-slide bilingual deck (Arabic and English), written by an agent that had never heard of Tastir. **It shows three things:** what a screenshot cannot show you, a repair that is rejected because it moves other things, and a repair that is accepted and proven by measuring again.

### Reproduce

From the repository root:

```bash
bash scripts/m2-gate.sh
```

You need:
- The probe's dependency (`npm --prefix probe ci`) and Chromium headless shell build 1255.
- A Python with numpy and Pillow, named in `PYTHON` (default `research/.venv/bin/python`).

Outputs go to `out/` next to this file (not tracked): screenshots, the annotated image `deck.annotated.svg`, findings and the two repair reports.

### Result

| | Violations | Passes | Abstentions |
|---|---|---|---|
| **Before** | 5 | 114 | 1 |
| **After the badge repair** | 2 | 117 | 1 |

The abstention is an exception written into the contract: the "most popular" badge is deliberately pinned across the card's edge. The two remaining violations are the titles, because fixing them is a design decision.

### What came out

1. **Two titles off the scale the agent itself declared.** The titles on slides 2 and 3 are 56px, and the scale has no 56: the nearest value is 64. A screenshot does not tell you; the title does not look small.
2. **The Arabic badge ink sits low.** The browser centres the font's content box in the badge, so the ink ends up **2.0 to 2.64px** below the middle by computation, and **2.2 to 2.7px** on Chromium's raster.
3. **The kasra in «وِرد يومي»** drops 0.82px below the heading's box but stays inside the card, so nothing is clipped.

### Repair

| Request | Verdict | Why |
|---|---|---|
| Slide 2 title to 64px | **Rejected** (`sibling-moved`) | It pushes everything below it, the three cards included, down by 11.2px. An edit that moves other things is the designer's call ([ADR-0007](../../docs/adr/0007-no-repair-without-remeasurement.md)) |
| `padding-bottom` on the three badges (5.28, 4 and 4px) | **Accepted**, no side effects | Each badge keeps its size and position. After re-measurement the ink is within 0.001px of centre by computation, and within 0.28px on the new Chromium raster |

### Files

| File | What it is | Written by |
|---|---|---|
| `deck.html` | The deck (1280×720 per slide) for an imaginary reading app | An agent (Sonnet) that did not know Tastir, given an ordinary design brief: a type scale, a 12-column grid, a 64px margin. Not edited since |
| `deck.contract.json` | The system the agent described, written as a contract (scale 16–112, grid, 8px spacing), plus the exception | The demo's author |
| `badges.request.json` | The accepted repair request (`tastir.repair-request/0.1`) | The demo's author |

This was the first page not written to test Tastir, and it exposed two probe bugs (a variable font reporting a named instance, and two text nodes in one element). Both are fixed and covered by `conformance/probe-pages/pages/split-text.html`.
