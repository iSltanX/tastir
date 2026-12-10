# تطبيق تجربة R1

صفحة محلية بلا شبكة تنفّذ بروتوكول R1. المرجع الملزم: [`SPEC.md`](SPEC.md).

## التشغيل

- **محاكاة (للاختبار، ليست بيانات بشرية):** افتح `index.html` في Chromium بالعنوان `index.html?simulation=1`، ويقبل أيضًا `seed` و`trials` و`iti` و`blocks` (للاختبار وحده).
- **جلسة بشرية:** ترفضها الصفحة وتعرض `closed` ما دام `approved` في `collection.js` غير `true` أو `contact` فارغًا. ولا يعدّل `collection.js` إلا سلطان بعد اعتماد التسجيل المسبق.

## الاختبارات

```
node --test research/r1/app/test/*.test.cjs
```

(في Node 24 يُمرَّر النمط لا اسم المجلد). اختبار `e2e.test.cjs` يحتاج `playwright-core` (`TASTIR_PLAYWRIGHT_CORE` أو `probe/node_modules`) ومتصفح Chromium headless shell، ويُتخطى برسالة إن غابا. ويطبع مسار لقطتي المثير وملف الجلسة الناتج. ولا يعيد كتابة الملف المتتبَّع `research/r1/tests/fixtures/app-simulated-session.json` (الذي يقرؤه اختبار التحليل) إلا مع `R1_UPDATE_FIXTURE=1`.

## صيغة التصدير

`tastir.r1.session/0.1`، موصوفة في [`SPEC.md`](SPEC.md) §7.
