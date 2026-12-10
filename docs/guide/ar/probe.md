# المسبار: `@tastir/probe`

[English](../en/probe.md) · العربية · [فهرس الدليل](README.md)

يفتح صفحة HTML في Chromium ويكتب ما يعرفه المتصفح عنها: الصناديق، وأسطر النص، وخطوط الأساس، والأنماط المحسوبة، وملف الخط الذي رُسم به كل نص. والمخرج «جزء مسبار» (`tastir.probe-fragment/0.1`).

**وهو لا يحسب الحبر ولا يشكّل النص.** ذلك عمل النواة، حين تبني المشهد من الجزء.

**أغلب الوقت لا تشغّله بنفسك:** [`tastir measure`](cli.md#measure) يشغّله ويبني المشهد في أمر واحد.

## يحتاج متصفحًا

Node 24.16 أو أحدث، وChromium headless shell بناء 1255، وهو الذي تتوقعه اعتماديته الوحيدة `playwright-core` 1.65.2. وخيار `--chrome` يسمّي متصفحًا آخر، لكن التجربة على البناء المذكور وحده.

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

وتبني النواة المشهد من الجزء، بلا متصفح:

```bash
tastir measure --fragment build/fragment.json --out build/scene.json
```

وتُحفظ بايتات خطوط الويب في `build/fragment.fonts/`، ومنها تقرأ النواة.

## الخيارات

| الخيار | المعنى |
|---|---|
| `--out <file>` | ملف الجزء. والافتراضي المخرج القياسي |
| `--viewport WxH` · `--dpr n` | نافذة العرض ونسبة البكسل. الافتراضي 1280×800 و1 |
| `--fonts-dir <dir>` · `--no-fonts` | أين تُحفظ خطوط الويب، أو لا تُحفظ |
| `--no-system-fonts` | لا يحلّ خطوط النظام إلى ملفات. أسرع |
| `--screenshot <png>` | لقطة تُؤخذ قبل أن يمسّ المسبار الصفحة |
| `--settle <ms>` | انتظار بعد التحميل |
| `--chrome <path>` | متصفح آخر |

## ما يجب أن تعرفه

- **لا يخمّن:** ما لم يستطع قراءته يكتبه «مجهولًا» بسببه، لا صفرًا.
- **خط الويب الذي لم يُحمَّل** يُحذَّر منه لكل وجه، ويطبع `tastir measure` التحذير. ومثاله `<base>` يأتي بعد ورقة الأنماط، فلا يحمّل Chromium خطوطها، ويقيس المسبار الخط البديل الذي رُسم فعلًا.
- **لا يقرأ** ما في `iframe` ولا Shadow DOM، ولا نص `::before` و`::after`. والنص المدوَّر أو العمودي أسطره مجهولة.
- **خطوط النظام** جُرّب حلّها على macOS وحده.

والتفصيل، ومعه صيغة الجزء، في [`probe/README.md`](../../../probe/README.md).

## الحزمة

> **`@tastir/probe` لم تُنشر في npm.** تبنيها من المستودع.

في جذر المستودع:

```bash
bash scripts/package.sh --only probe
```

ثم في مشروعك، وضع مسار المستودع مكان `/path/to/tastir`:

```bash
npm install /path/to/tastir/target/package/dist/tastir-probe-0.1.0.tgz
```

الحزمة لا تحمل المتصفح ولا تنزّله عند التثبيت:

```bash
npx playwright-core@1.65.2 install chromium-headless-shell
```

```bash
npx tastir-probe page.html --out fragment.json
```

وليقيس سطر الأوامر الصفحات ويصلحها بها، من مجلد مشروعك:

```bash
export TASTIR_PROBE="$PWD/node_modules/@tastir/probe/dist/cli.js"
```
