# Lutea في JavaScript: `@lutea/core` (wasm32)

[English](../en/npm-core.md) · العربية · [فهرس الدليل](README.md)

النواة نفسها مبنيةً إلى WebAssembly، لـNode 24.16 فأحدث وللمتصفح. حزمة المطابقة تمرّ بها متطابقةً مع سطر الأوامر في Node 24 و26، وأجوبتها في Chromium 159 متطابقة مع Node.

**ولا تقرأ ملفًّا ولا تقيس صفحة:** تعطيها المستندات وبايتات الخطوط. وقياس الصفحات يحتاج [المسبار](probe.md).

## التثبيت

> **`@lutea/core` لم تُنشر في npm.** تبنيها من المستودع.

في جذر المستودع:

```bash
bash scripts/package.sh --only core
```

ثم في مشروعك، وضع مسار المستودع مكان `/path/to/lutea`:

```bash
npm install /path/to/lutea/target/package/dist/lutea-core-0.1.0.tgz
```

## مثال

يقرأ المثال ملفاته من المستودع. فاحفظه باسم `demo.mjs` في مشروعك، وغيّر `root` إلى مسار المستودع، ثم `node demo.mjs`:

```js
import { readFile } from 'node:fs/promises';
import { createLutea } from '@lutea/core';

const root = '/path/to/lutea';
const read = (path) => readFile(`${root}/${path}`, 'utf8');
const bytes = (path) => readFile(`${root}/${path}`);

const lutea = await createLutea();

const scene = await read('examples/research/drift.scene.json');
const contract = await read('examples/research/template.contract.json');
console.log(lutea.check(scene, contract, { asObject: true }).summary);

// The module reads no files: hand it each font's bytes under the name the intent uses.
const intent = await read('demos/mp-intent-to-page/intent.json');
for (const { file } of JSON.parse(intent).fonts) {
  lutea.addFont(file, await bytes(`demos/mp-intent-to-page/${file}`));
}
const profile = await read('examples/profiles/ui.profile.json');
console.log(lutea.plan(intent, profile, { asObject: true }).summary);

lutea.addFont('plex', await bytes('conformance/fonts/IBMPlexSansArabic-Regular.otf'));
const word = lutea.measureText('plex', 'حفظ', { asObject: true });
console.log(word.advance, word.ink);
```

```text
{ violation: 3, pass: 17, abstain: 0 }
{ planned: 20, unplanned: 0, feasible: 15, infeasible: 0, abstain: 0 }
1863 [ 50, 0, 1843, 740 ]
```

## الواجهة

`createLutea()` تعيد نسخة من النواة، وفيها:

| الدالة | ما تفعله |
|---|---|
| `validate(document)` | تتحقق من مستند |
| `check(scene, contract, { tokens, format, maxBytes })` | تفحص مشهدًا بعقد. و`format: 'sarif'` لـSARIF |
| `verify(before, after, { targets, objectives, tolerance, maxBytes })` | تقارن مشهدين |
| `plan(intent, profile, { maxBytes })` | تخطّط. أعطها قبلها كل خط تسمّيه النية بـ`addFont`، بالاسم نفسه |
| `measureText(font, text, { variations })` | تشكّل نصًّا بخط أضيف، وتعيد حبره |
| `truncate(document, maxBytes)` | تقصّر مستندًا إلى ميزانية |
| `addFont(name, bytes)` | تعطي النواة خطًّا |
| `handleLine(line)` | سطر من [ميثاق المطابقة](../../../conformance/README.md#الميثاق-json-lines) |

وكلها تعيد نص JSON، أو كائنًا بـ`{ asObject: true }`. والفشل `LuteaError`. والأنواع في `index.d.ts`.

**في المتصفح** تجلب `createLutea()` الملف `lutea.wasm` من جانب الوحدة. وإن نقلته أداة التجميع، فمرّر إلى الدالة بايتاته أو `Response`.
