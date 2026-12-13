# المسبار: `@tastir/probe`

[English](../en/probe.md) · العربية · [فهرس الدليل](README.md)

يفتح المسبار صفحة HTML في Chromium ويكتب ما يعرفه المتصفح عنها: الصناديق، وأسطر النص، وخطوط الأساس، والأنماط المحسوبة، وملف الخط الذي رُسم به كل نص. ويسمّى ما يكتبه «قراءة المسبار» (`tastir.probe-fragment/0.1`).

**ولا يحسب الحبر ولا يشكّل النص.** ذلك عمل النواة حين تبني بيانات المشهد من قراءة المسبار.

**ولا تحتاج في الغالب إلى تشغيله بنفسك:** [`tastir measure`](cli.md#measure) يشغّله ويبني ملف المشهد في أمر واحد.

## يحتاج متصفحًا

Node 24.16 أو أحدث، وChromium headless shell بناء 1255، وهو الذي تتوقعه اعتماديته الوحيدة `playwright-core` 1.65.2. ويسمّي الخيار `--chrome` متصفحًا آخر، لكن التجربة على البناء المذكور وحده.

## من المصدر

من جذر المستودع، مرة واحدة:

```bash
npm --prefix probe ci
mkdir -p build
```

ثم:

```bash
node probe/src/cli.ts demos/mp-intent-to-page/page.html --viewport 1280x1100 --dpr 2 --out build/fragment.json
```

```text
probe: 11 elements, 2 web font file(s) -> build/fragment.json
```

وتبني النواة ملف المشهد من هذه القراءة، بلا متصفح:

```bash
tastir measure --fragment build/fragment.json --out build/scene.json
```

وتُحفظ بايتات خطوط الويب في `build/fragment.fonts/`، ومنها تقرأ النواة.

وتبني بيانات المشهد من هذه القراءة أيضًا الدالة `measure` في [`@tastir/core`](npm-core.md#القياس-من-قراءة-المسبار) و[Python](python.md#القياس-من-قراءة-المسبار).

## الخيارات

| الخيار | المعنى |
|---|---|
| `--out <file>` | ملف القراءة. والافتراضي المخرج القياسي |
| `--viewport WxH` · `--dpr n` | نافذة العرض ونسبة البكسل. والافتراضي 1280×800 و1 |
| `--fonts-dir <dir>` · `--no-fonts` | أين تُحفظ خطوط الويب، أو لا تُحفظ |
| `--no-system-fonts` | لا يبحث عن ملفات خطوط النظام. وهو أسرع |
| `--screenshot <png>` | لقطة تُؤخذ قبل أن يمسّ المسبار الصفحة |
| `--settle <ms>` | مدة انتظار بعد التحميل |
| `--chrome <path>` | متصفح آخر |

## ما يجب أن تعرفه

- **لا يخمّن:** ما لم يستطع قراءته يكتبه «مجهولًا» مع سببه، لا صفرًا.
- **خط الويب الذي لم يُحمَّل** يُنبَّه إليه لكل وجه من وجوه الخط، ويطبع `tastir measure` التنبيه. ومثاله وسم `<base>` يأتي بعد ورقة الأنماط، فلا يحمّل Chromium خطوطها، ويقيس المسبار الخط البديل الذي رُسم فعلًا.
- **لا يقرأ** ما في `iframe` ولا Shadow DOM، ولا نص `::before` و`::after`، ولا نص حقول النماذج (`input` و`textarea` و`select`). وأسطر النص المدوَّر أو العمودي تبقى مجهولة.
- **حبر النص يُعلن حيث يوافق الخطُّ المتصفحَ وحده.** تقارن النواة موضع كل حرف بما رسمه المتصفح، ضمن نصف بكسل. وما يغيّره CSS ولا يحاكيه تسطير يبقى حبره مجهولًا، وتذكر الملاحظة السبب: `letter-spacing` في اللاتينية، و`text-transform`، و`font-feature-settings`، وغامق أو مائل ليس في ملف الخط فجسّمه المتصفح. أما `justify` و`word-spacing` و`zoom` فتُقاس.
- **على Linux** يطفئ المسبار تلميح الخطوط (hinting) في Chromium، فتقع الحروف حيث تقع على macOS وWindows. وقد يضعها متصفح الزائر على Linux على بُعد بضعة بكسلات من ذلك، إن كان نظامه يقرّب عرض الحروف إلى بكسل كامل.
- **خطوط النظام** جُرِّب ربطها بملفاتها على macOS وحده.
- **يعمل Chromium بعزله (sandbox).** وحيث لا تعطيه البيئة عزلًا (حاوية Docker بلا امتيازات، أو Ubuntu 23.10 وما بعدها) يفشل القياس ويقول ذلك. ويطفئه `TASTIR_PROBE_NO_SANDBOX=1`، لصفحة تثق بها أو حيث يعزل المتصفحَ شيءٌ آخر، ويُقال في كل تشغيل إنه مطفأ. ويرثه المسبار حين يشغّله `tastir measure` أو `tastir repair` أو خادم MCP.

والتفصيل، ومعه صيغة القراءة، في [`probe/README.md`](../../../probe/README.md).

## الحزمة

في مشروعك:

```bash
npm install @tastir/probe
```

ولتبنيها من المستودع، شغّل في جذره:

```bash
bash scripts/package.sh --only probe
```

ثم في مشروعك، وضع مسار المستودع مكان `/path/to/tastir`:

```bash
npm install /path/to/tastir/target/package/dist/tastir-probe-0.2.0.tgz
```

الحزمة لا تحمل المتصفح ولا تنزّله عند التثبيت، فنزّله بنفسك:

```bash
npx playwright-core@1.65.2 install chromium-headless-shell
```

```bash
npx tastir-probe page.html --out fragment.json
```

ويجد سطر الأوامر هذه الحزمة وحده، فيقيس الصفحات ويصلحها بها، حين تشغّله من مجلد مشروعك أو مجلد تحته ([أين يبحث عنها](cli.md#measure)). فإن شغّلته من مكان آخر، فسمِّ له نصّها بهذا الأمر من مجلد مشروعك:

```bash
export TASTIR_PROBE="$PWD/node_modules/@tastir/probe/dist/cli.js"
```
