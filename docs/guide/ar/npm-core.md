# تسطير (Tastir) في JavaScript: `@tastir/core` (wasm32)

[English](../en/npm-core.md) · العربية · [فهرس الدليل](README.md)

النواة نفسها مبنيّةً إلى WebAssembly، لـNode 24.16 فأحدث وللمتصفح. وتجتاز اختباراتِ المطابقة بأجوبة مطابقة لأجوبة سطر الأوامر في Node 24 و26، وأجوبتها في Chromium 159 مطابقة لأجوبتها في Node.

**ولا تقرأ ملفًّا ولا تقيس صفحة:** تعطيها المستندات وبايتات الخطوط. وقياس الصفحات يحتاج [المسبار](probe.md).

## التثبيت

> **`@tastir/core` لم تُنشر في npm.** تبنيها من المستودع.

في جذر المستودع:

```bash
bash scripts/package.sh --only core
```

ثم في مشروعك، وضع مسار المستودع مكان `/path/to/tastir`:

```bash
npm install /path/to/tastir/target/package/dist/tastir-core-0.1.0.tgz
```

## مثال

يقرأ المثال ملفاته من المستودع. فاحفظه باسم `demo.mjs` في مشروعك، وغيّر `root` إلى مسار المستودع، ثم شغّله بـ`node demo.mjs`:

```js
import { readFile } from 'node:fs/promises';
import { createTastir } from '@tastir/core';

const root = '/path/to/tastir';
const read = (path) => readFile(`${root}/${path}`, 'utf8');
const bytes = (path) => readFile(`${root}/${path}`);

const tastir = await createTastir();

const scene = await read('examples/research/drift.scene.json');
const contract = await read('examples/research/template.contract.json');
console.log(tastir.check(scene, contract, { asObject: true }).summary);

// The module reads no files: hand it each font's bytes under the name the intent uses.
const intent = await read('demos/mp-intent-to-page/intent.json');
for (const { file } of JSON.parse(intent).fonts) {
  tastir.addFont(file, await bytes(`demos/mp-intent-to-page/${file}`));
}
const profile = await read('examples/profiles/ui.profile.json');
console.log(tastir.plan(intent, profile, { asObject: true }).summary);

tastir.addFont('plex', await bytes('conformance/fonts/IBMPlexSansArabic-Regular.otf'));
const word = tastir.measureText('plex', 'حفظ', { asObject: true });
console.log(word.advance, word.ink);
```

```text
{ violation: 3, pass: 17, abstain: 0 }
{ planned: 20, unplanned: 0, feasible: 15, infeasible: 0, abstain: 0 }
1863 [ 50, 0, 1843, 740 ]
```

## الواجهة البرمجية

`createTastir()` تعيد نسخة من النواة، وفيها:

| الدالة | ما تفعله |
|---|---|
| `validate(document)` | تتحقق من صحة مستند |
| `check(scene, contract, { tokens, format, maxBytes })` | تفحص بيانات مشهد بعقد. و`format: 'sarif'` لـSARIF |
| `verify(before, after, { targets, objectives, tolerance, maxBytes })` | تقارن بيانات مشهدين |
| `plan(intent, profile, { maxBytes })` | تخطّط من مواصفات التصميم. وأعطها قبلها بـ`addFont` كل خط تسمّيه المواصفات، بالاسم نفسه |
| `measureText(font, text, { variations })` | تشكّل نصًّا بخط أضفته بـ`addFont`، وتعيد حبره |
| `truncate(document, maxBytes)` | تقصّر مستندًا إلى سقف |
| `addFont(name, bytes)` | تعطي النواة خطًّا |
| `handleLine(line)` | سطر من [بروتوكول اختبارات المطابقة](../../../conformance/README.md#الميثاق-json-lines) |

وكلها تعيد نص JSON، أو كائنًا بـ`{ asObject: true }`. وتفشل بالخطأ `TastirError`. والأنواع في `index.d.ts`.

**في المتصفح** تجلب `createTastir()` الملف `tastir.wasm` من جانب الوحدة. فإن نقلته أداة التجميع، فمرّر إلى الدالة بايتاته أو كائن `Response`.
