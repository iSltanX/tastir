# Lutea في JavaScript: `@lutea/core` (wasm32)

[English](../en/npm-core.md) · العربية · [فهرس الدليل](README.md)

النواة نفسها مبنيةً إلى WebAssembly، لـNode ولِمَا يشغّل wasm. وحزمة المطابقة تقارن أجوبتها بأجوبة النواة الأصلية بايتًا ببايت.

**ولا تقرأ ملفًّا ولا تقيس صفحة:** تعطيها المستندات وبايتات الخطوط. وقياس الصفحات يحتاج [المسبار](probe.md).

## الحزمة (بعد النشر)

> **`@lutea/core` 0.1.0 لم تُنشر بعد.** والمثال أدناه جُرّب في Node 24.16 على بناء محلي للحزمة.

```bash
npm install @lutea/core
```

احفظ المثال باسم `demo.mjs` وشغّله والمجلد الحالي جذرُ مستودع Lutea (فمنه يقرأ ملفاته):

```js
import { readFile } from 'node:fs/promises';
import { createLutea } from '@lutea/core';

const lutea = await createLutea();
const read = (path) => readFile(path, 'utf8');

const scene = await read('examples/research/drift.scene.json');
const contract = await read('examples/research/template.contract.json');
console.log(lutea.check(scene, contract, { asObject: true }).summary);

// The module reads no files: hand it each font's bytes under the name the intent uses.
const intent = await read('demos/mp-intent-to-page/intent.json');
for (const { file } of JSON.parse(intent).fonts) {
  lutea.addFont(file, await readFile(`demos/mp-intent-to-page/${file}`));
}
const profile = await read('examples/profiles/ui.profile.json');
console.log(lutea.plan(intent, profile, { asObject: true }).summary);

const font = 'conformance/fonts/IBMPlexSansArabic-Regular.otf';
lutea.addFont(font, await readFile(font));
const word = lutea.measureText(font, 'حفظ', { asObject: true });
console.log(word.advance, word.ink);
```

```text
{ violation: 3, pass: 17, abstain: 0 }
{ planned: 20, unplanned: 0, feasible: 15, infeasible: 0, abstain: 0 }
1863 [ 50, 0, 1843, 740 ]
```

**ما فيها:** `validate`، و`check` (JSON أو SARIF)، و`verify`، و`plan`، و`measureText`، و`truncate`، و`addFont`. وأنواعها في `index.d.ts`. والخطأ `LuteaError`.

## من المصدر، بلا الحزمة

تبني وحدة wasm وتخاطبها بواجهة ذاكرتها الخام. ودالتها `handle` تتكلم [ميثاق حزمة المطابقة](../../../conformance/README.md#الميثاق-json-lines): سطر JSON للطلب وسطر للجواب.

```bash
cargo build --release --locked -p lutea-wasm --target wasm32-unknown-unknown
```

احفظه باسم `build/wasm-demo.mjs`، وشغّله من جذر المستودع بـ`node build/wasm-demo.mjs`:

```js
import fs from 'node:fs';

const { instance } = await WebAssembly.instantiate(
  fs.readFileSync('target/wasm32-unknown-unknown/release/lutea_wasm.wasm'), {});
const { memory, alloc, dealloc, add_font, handle, out_ptr } = instance.exports;

const put = (bytes) => {
  const ptr = alloc(bytes.length);
  new Uint8Array(memory.buffer, ptr, bytes.length).set(bytes);
  return [ptr, bytes.length];
};
const encode = (s) => new TextEncoder().encode(s);

// The module does no I/O: hand it the font's bytes under the name the request uses.
const font = 'conformance/fonts/IBMPlexSansArabic-Regular.otf';
const [pp, pl] = put(encode(font));
const [dp, dl] = put(fs.readFileSync(font));
add_font(pp, pl, dp, dl);
dealloc(pp, pl);
dealloc(dp, dl);

const ask = (request) => {
  const [ptr, len] = put(encode(JSON.stringify(request)));
  const n = handle(ptr, len);
  dealloc(ptr, len);
  return new TextDecoder().decode(new Uint8Array(memory.buffer, out_ptr(), n));
};

console.log(ask({ id: 'demo', kind: 'measure-text', input: { font, text: 'حفظ' } }));
```

```text
{"id":"demo","output":{"advance":1863,"control":[50.0,0.0,1843.0,740.0],"glyphs":[[727,2,787,0,0,0],[794,1,442,0,0,0],[622,0,634,0,0,0]],"ink":[50.0,0.0,1843.0,740.0]}}
```
