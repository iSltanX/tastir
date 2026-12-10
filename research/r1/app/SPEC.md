# مواصفة تطبيق تجربة R1

المرجع لمن يكتب التطبيق ولمن يحلّل مخرجه. التطبيق صفحة محلية تعمل من `file://` في Chromium بلا شبكة، بالعربية، وتنفّذ بروتوكول [`../PREREGISTRATION.md`](../PREREGISTRATION.md). وما يخالف هذه المواصفة خطأ في التطبيق، لا في المواصفة.

## 1. الملفات

| الملف | كاتبه | المحتوى |
|---|---|---|
| `r1-data.js` | مولَّد (`python -m r1.appdata`)، **لا يُعدَّل** | `window.R1_DATA`: الخلايا، وخلايا التدريب، والبروتوكول، وشبكة QUEST+، وبصمة `stimuli.json` |
| `texts.js` | مكتوب مع التسجيل المسبق، **لا يُعدَّل** | `window.R1_TEXTS`: كل نص عربي يراه المشارك، بمعاملات `{...}` |
| `collection.js` | سلطان وحده، **لا يُعدَّل** | `window.R1_COLLECTION`: `approved` و`contact` و`preregistration` |
| `questplus.js` | التطبيق | QUEST+ منقولًا من `../r1/questplus.py` (§4)، بصيغة تعمل في المتصفح سكربتًا عاديًّا وفي Node بـ`require` |
| `session.js` | التطبيق | المنطق الخالص بلا DOM: المولّد العشوائي، وقائمة المحاولات، وحالة الجلسة، وبناء ملف التصدير، والتحقق من الجهاز |
| `app.js` | التطبيق | الشاشات والرسم والمفاتيح والحفظ المؤقت والتصدير |
| `index.html`، `style.css` | التطبيق | تحميل السكربتات بالترتيب: `collection.js`، `texts.js`، `r1-data.js`، `questplus.js`، `session.js`، `app.js` |
| `test/*.test.cjs` | التطبيق | `node --test research/r1/app/test/*.test.cjs` (Node 24 يأخذ النمط لا اسم المجلد) |
| `README.md` | التطبيق | التشغيل، والاختبارات، وصيغة التصدير موجزة، بالعربية |

**قيود:** سكربتات عادية لا وحدات (`type="module"` يرفضه Chromium من `file://`)، ولا `fetch` ولا `XMLHttpRequest` ولا `WebSocket` ولا `sendBeacon` ولا أي عنوان `http`، ولا خطوط ولا مكتبات خارجية. والخط خط النظام: `system-ui, -apple-system, "Segoe UI", "Geeza Pro", "Noto Sans Arabic", sans-serif`.

## 2. الأوضاع

- **جلسة بشرية:** تُرفض ما لم يكن `R1_COLLECTION.approved === true` و`contact` نصًّا غير فارغ؛ فتظهر شاشة `R1_TEXTS.closed` وحدها، ولا يُحفظ شيء.
- **المحاكاة** (`?simulation=1`): تعمل دائمًا، ويظهر شريط `simulationBanner` في كل الشاشات عدا شاشة المثير، ويُكتب `"simulation": true` في التصدير. وتقبل معاملات للاختبار وحدها: `seed` (عدد صحيح)، و`trials` (محاولات QUEST+ لكل خلية)، و`iti` (بالملّي ثانية)، و`blocks`. وتتجاوز فحص الجهاز وطلب ملء الشاشة. وفيها وحدها يحمل عنصر المثير السمات `data-cell` و`data-e`، و`data-ready="1"` بعد رسمه، ليقرأها الاختبار الآلي. وتُسجَّل المعاملات المستعملة في `session.overrides`.

## 3. تدفق الشاشات

1. **فحص الجهاز** (إلا في المحاكاة): `devicePixelRatio` عدد صحيح ≥ `protocol.min_dpr`، والنافذة ≥ `protocol.min_viewport`. وإلا فرسالة `device.dpr` أو `device.viewport` وزر إعادة التحميل.
2. **الاستئناف:** إن وُجدت في `localStorage` (المفتاح `r1-session`) جلسة غير مكتملة: `resume`، وخيارا الإكمال أو المحو.
3. **الموافقة:** فقرات `consent.paragraphs` (`{total}` عدد المحاولات كلها بالتدريب، و`{minutes}` = `round(total × 2.6 / 60)`، و`{contact}` من `R1_COLLECTION.contact`، وفي المحاكاة «—»). مربعا `adult` و`agree` إلزاميان لتفعيل `accept`، و`publish` اختياري. و`decline` يُظهر `declined` ولا يحفظ شيئًا.
4. **الأسئلة:** خمسة أسئلة بأزرار اختيار، كل خيار مفتاحه من `R1_TEXTS.questions.<q>.options`. `arabic = other` ← `notEligible` وتنتهي الجلسة بلا حفظ. `vision = uncorrected` ← `wearCorrection` ولا يُتابَع حتى تتغير الإجابة.
5. **التعليمات:** مع مثالين مرسومين بالطريقة نفسها (خلية تدريب بإزاحة `−catch_e` تحت `exampleUp`، و`+catch_e` تحت `exampleDown`). الزر يطلب ملء الشاشة (`requestFullscreen`)، ثم التدريب.
6. **التدريب:** محاولات `protocol.practice` بترتيبها، كل واحدة `e = sign × catch_e` لخليتها (من `practice_cells`، والشريط من `cells`). بعد الإجابة تظهر `practice.correct` أو `wasUp`/`wasDown` ثانية واحدة. الصحيح: `down` إن `sign > 0`، و`up` إن `sign < 0`. ثم `practice.done`.
7. **الأجزاء:** `protocol.blocks` أجزاء، وبينها شاشة `block.done`.
8. **الختام:** `end.*`، والرمز، وزر التنزيل (اسم الملف `r1-<code>.json`، عبر `Blob` ورابط `download`)، ونص الملف في `textarea` للقراءة فقط مع زر النسخ، وزر محو النسخة المؤقتة.

**الإيقاف:** `Esc` في أي وقت من التدريب أو الأجزاء يوقف الجلسة ويُظهر `pause.*`. «أوقف التجربة وامحُ إجاباتي» يطلب تأكيدًا (`confirmHeading` و`confirmBody`، والزر الخطر ليس الافتراضي)، ثم يمحو `localStorage` ويُظهر `stopped`. ورابط الإيقاف نفسه في شاشات الاستراحة.

## 4. QUEST+ (`questplus.js`)

نقل حرفي لـ`../r1/questplus.py` (اقرأ docstring الملف): الشبكة نفسها من `R1_DATA.questplus` (المثيرات `start + step·j`، وقيم μ بالصيغة `(i − 80) / 10`، وσ وλ بقيمها الحرفية)، وترتيب المعاملات `theta = (i·13 + k)·3 + l`، والمسبق المنتظم، ودالة الاحتمال `λ/2 + (1−λ)·Φ((u−μ)/σ)` لـ`down`، وΦ **بالخوارزمية نفسها** في `../r1/normal.py` (الثوابت والترتيب نفسهما). واختيار المثير: أدنى إنتروبيا متوقعة، ومن القيم التي لا تزيد على الأدنى بأكثر من `tie` أصغر فهرس. والإنتروبيا المتوقعة لكل `j`: مجموع على الإجابتين لـ`pr·log(pr) − Σθ xlogx(L[j,θ]·P[θ])`، و`xlogx(0) = 0`. والتحديث ضرب ثم تطبيع. والتقديرات: `mu_mean` و`mu_sd` و`sigma_mean` و`lambda_mean` كما في `estimate`.

الواجهة: `new QuestPlus(grid)`، و`nextIndex()`، و`update(j, "up"|"down")`، و`estimate()`، و`QuestPlus.cdf(x)`، و`QuestPlus.gridFrom(R1_DATA.questplus)`. والجداول (`L_down` وما يلزم) تُحسب مرة واحدة وتتشاركها الخلايا.

**الاختبار الملزم:** `test/questplus.test.cjs` يقرأ `../../golden/questplus-vectors.json` ويتحقق من: الشبكة، وقيم Φ (فرق ≤ 1e-15)، وقيم الاحتمال، والإنتروبيا المتوقعة الأولى (≤ 1e-12)، والفهرس الأول، ثم يعيد كل تسلسل بإجاباته المحفوظة: **الفهرس نفسه في كل محاولة**، والتقديرات بعد كل تحديث ضمن 1e-9.

## 5. الجلسة (`session.js`)

- **المولّد العشوائي:** mulberry32 بالبذرة `seed` (uint32): `a = a + 0x6D2B79F5 | 0; t = Math.imul(a ^ a >>> 15, 1 | a); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 4294967296`. والبذرة في الجلسة البشرية من `crypto.getRandomValues`.
- **قائمة المحاولات** (حتمية من البذرة، وبهذا الترتيب في استهلاك الأعداد):
  1. لكل خلية من `R1_DATA.cells` بترتيبها: `trials_per_cell` بندًا `{cell, kind: "quest"}` ثم `catch_per_cell` بندًا `{cell, kind: "catch"}`.
  2. خلط فيشر–ييتس للقائمة كلها (`for i = n−1..1: j = floor(rng()·(i+1))`).
  3. إشارات محاولات الانتباه: بالتناوب `+1, −1, …` على محاولات الانتباه بترتيبها في القائمة المخلوطة، ثم خلط فيشر–ييتس لمصفوفة الإشارات.
  4. إصلاح التجاور: لكل `i` من 1، إن كانت خليته خلية `i−1` فبدّله بأول `k > i` خليته غيرها. فإن لم يوجد (ذيل القائمة)، فبدّله بأقرب `q < i−1` لا يُحدث التبديل تجاورًا جديدًا عند أيٍّ من الموضعين (وقع ذلك في بذرة واحدة من 1000).
  5. الإزاحة على الشاشة لكل محاولة بالترتيب: `dx = floor(rng()·(2·jx+1)) − jx` ثم `dy` كذلك.
  6. الأجزاء: قطع متتالية متقاربة الطول (الأولى تأخذ الزيادة).
- **المحاولة:**
  - `quest`: `j = qp[cell].nextIndex()`، و`u = start + step·j`، و`e = anchor + u`؛ وبعد الإجابة `qp[cell].update(j, response)`.
  - `catch`: `e = sign × catch_e`، ولا تمسّ QUEST+.
  - حالة QUEST+ لكل خلية تُعاد عند الاستئناف بإعادة تحديثاتها من المحاولات المحفوظة، لا من نسخة محفوظة لمصفوفتها.
- **التحقق من الجهاز:** دالة خالصة تأخذ `{dpr, viewport}` والبروتوكول وتعيد سبب الرفض أو `null`.

## 6. الرسم والتوقيت (`app.js`)

- الصفحة أثناء المحاولات بيضاء (`colors.page`) لا شيء فيها إلا المثير، والمؤشر مخفي (`cursor: none`)، ولا تلميح للمفاتيح.
- **المثير:** `<svg>` بعرض الخلية وارتفاعها (أعداد صحيحة)، موضوع بإحداثيات CSS صحيحة: مركزه مركز النافذة مقرَّبًا إلى عدد صحيح، ثم `+ (dx, dy)`. فيه:
  - `rect`: `x=0.5 y=0.5 width=w−1 height=h−1 rx=button_radius`، والتعبئة `button_fill`، والحد `button_stroke` بعرض 1.
  - للتسمية: `<path d=path fill=text transform="translate(origin_x, h/2 + e + b_ink)">`. والقيم كما هي بلا تقريب.
  - للشريط: `rect` بعرض `bar.width` وارتفاع `bar.height` و`rx=bar.radius`، أفقيًّا في المنتصف `x = (w − bar.width)/2`، ورأسيًّا `y = h/2 + e − bar.height/2`، بلون `text`.
- **التوقيت:** شاشة بيضاء `iti_ms` بعد كل إجابة (يُحسب فيها المثير التالي)، ثم يظهر المثير حتى الإجابة. يبدأ زمن الاستجابة من طابع `requestAnimationFrame` الذي رُسم فيه المثير (`performance.now`)، ويُقرَّب إلى ملّي ثانية. تُهمل المفاتيح المكررة (`event.repeat`) وأي مفتاح قبل ظهور المثير. المفتاحان `keys.up` و`keys.down` وحدهما، و`Esc` للإيقاف.
- **الحفظ المؤقت:** بعد كل محاولة تُكتب الجلسة كلها في `localStorage` (`r1-session`) داخل `try/catch`. ويُمحى المفتاح عند الرفض أو المحو.
- **`dpr`:** يُسجَّل مع كل محاولة؛ وإن تغيّر أثناء الجلسة (تكبير) يُسجَّل في `device.dpr_changes` بالصيغة `{after: <عدد المحاولات المجابة>, dpr}`.

## 7. ملف التصدير `tastir.r1.session/0.1`

JSON بمسافة بادئة 1، والأعداد كما حُسبت:

```json
{
  "format": "tastir.r1.session/0.1",
  "simulation": false,
  "app": {"version": "r1-app/0.1", "protocol": "r1-protocol/0.1", "data_format": "tastir.r1.app-data/0.1",
          "stimuli_sha256": "<R1_DATA.stimuli_sha256>", "consent_version": "r1-consent/0.1"},
  "collection": {"approved": true, "preregistration": "<R1_COLLECTION.preregistration>"},
  "participant": {"code": "K7Q2M9XD", "age_band": "25-34", "arabic": "first", "design": "none",
                  "vision": "normal", "distance": "40-60"},
  "consent": {"adult": true, "participate": true, "publish": false},
  "device": {"dpr": 2, "screen": [1512, 982], "viewport": [1512, 860], "browser": "Chrome 159",
             "os": "macOS", "fullscreen": true, "dpr_changes": []},
  "session": {"seed": 123456789, "date": "2027-01-15", "completed": true, "resumed": 0,
              "duration_s": 1432.5, "blocks": 4, "trials_planned": 525, "overrides": {}},
  "practice": [{"cell": "plex_ar-02", "sign": -1, "e": -5.65, "response": "up", "correct": true, "rt_ms": 940}],
  "trials": [{"i": 0, "block": 0, "cell": "amiri-00", "kind": "quest", "j": 32, "u": 0, "e": -2.2344,
              "sign": null, "response": "down", "rt_ms": 812, "pos": [654, 401], "dpr": 2}],
  "estimates": {"amiri-00": {"anchor": -2.2344, "trials": 20, "mu_mean": 0.41, "mu_sd": 0.3,
                             "sigma_mean": 0.9, "lambda_mean": 0.02, "pse_e": -1.8244}}
}
```

- `participant.code`: ثمانية أحرف من `ABCDEFGHJKLMNPQRSTUVWXYZ23456789` بـ`crypto.getRandomValues`. ولا يُحفظ غير ما في المثال من بيانات المشارك.
- `device.browser` و`os`: من `navigator.userAgentData` (الاسم والنسخة الرئيسية والمنصة)، وإلا من `navigator.userAgent` بنمط `Chrome/(\d+)` وكلمات النظام. **ولا يُحفظ نص `userAgent` كاملًا.**
- `session.date`: التاريخ وحده (بلا وقت). و`duration_s` بالساعة الفعلية من أول محاولة تدريب إلى آخر إجابة، بالاستراحات والتوقف.
- `device.fullscreen`: `true` إن كان المثير في ملء الشاشة في كل محاولة، وإلا `false` (ودائمًا `false` في المحاكاة). و`trials[].pos`: `[left, top]` لعنصر المثير بإحداثيات CSS صحيحة.
- `trials`: المحاولات الأساسية بترتيب عرضها. `j` و`u` لـ`quest` وحدها (`null` لـ`catch`)، و`sign` لـ`catch` وحدها.
- `estimates`: لكل خلية من `R1_DATA.cells`: تقديرات QUEST+ في التطبيق، و`pse_e = anchor + mu_mean`. والتحليل يعيد حسابها من `trials` ولا يعتمد عليها.

## 8. الاختبارات المطلوبة (`node --test research/r1/app/test/`)

1. `questplus.test.cjs`: §4.
2. `session.test.cjs`: لـ1000 بذرة: عدد البنود لكل خلية ونوع، وتوازن إشارات الانتباه (الفرق ≤ 1)، ولا خلية متكررة متتالية، والأجزاء تغطي القائمة بلا تداخل، والبذرة نفسها تعطي القائمة نفسها، وفحص الجهاز (`dpr` 1 و1.5 و2 و2.2 و3، ونوافذ صغيرة).
3. `e2e.test.cjs` (يُتخطى برسالة صريحة إن غاب `playwright-core` أو المتصفح): يفتح `index.html?simulation=1&seed=7&trials=3&iti=0` في Chromium headless shell بناء 1255 (`TASTIR_PLAYWRIGHT_CORE`، وإلا `../../../../probe/node_modules/playwright-core`)، ويمرّ بالشاشات كلها، ويجيب بمراقب اصطناعي يقرأ `data-e` (`down` إن `e > predictions_e.ink + 0.3` من الخلية، وإلا `up`)، ثم ينزّل الملف ويتحقق من: الحقول كلها في §7، و`simulation: true`، وعدد المحاولات، و**أن الصفحة لم تطلب أي عنوان غير `file:`**، وألا أخطاء في وحدة التحكم. ويتحقق أن الصفحة بلا `?simulation=1` تُظهر `closed` ما دام `approved` false. ويحفظ ملف الجلسة الناتج ولقطتين للمثير (تسمية وشريط) في مجلد مؤقت يطبع مساره. ومع `R1_UPDATE_FIXTURE=1` وحده يكتب الجلسة في `research/r1/tests/fixtures/app-simulated-session.json` (موسومة محاكاة)، وهو الملف الذي يقرؤه اختبار التحليل ليتحقق أن إعادة حساب QUEST+ من المحاولات الخام تطابق تقديرات التطبيق.
