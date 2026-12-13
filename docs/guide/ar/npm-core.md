# تسطير (Tastir) في JavaScript: `@tastir/core` (wasm32)

[English](../en/npm-core.md) · العربية · [فهرس الدليل](README.md)

النواة نفسها مبنيّةً إلى WebAssembly، لـNode 24.16 فأحدث وللمتصفح. وتجتاز اختباراتِ المطابقة بأجوبة مطابقة لأجوبة سطر الأوامر في Node 24 و26، وأجوبتها في Chromium 159 مطابقة لأجوبتها في Node.

**ولا تقرأ ملفًّا ولا تشغّل متصفحًا:** تعطيها المستندات وبايتات الخطوط. ويقرأ [المسبار](probe.md) الصفحة، ثم تبني `measure` بيانات المشهد من قراءته: [القياس من قراءة المسبار](#القياس-من-قراءة-المسبار).

## التثبيت

```bash
npm install @tastir/core
```

ولتبنيها من المستودع، شغّل في جذره:

```bash
bash scripts/package.sh --only core
```

ثم في مشروعك، وضع مسار المستودع مكان `/path/to/tastir`:

```bash
npm install /path/to/tastir/target/package/dist/tastir-core-0.2.0.tgz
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

## القياس من قراءة المسبار

النواة هنا لا تشغّل متصفحًا، فتُقاس الصفحة في خطوتين، ثم تُفحص:

1. **يقيس المسبار الصفحة في Chromium**، ويكتب قراءته (`tastir.probe-fragment/0.1`)، ويحفظ بايتات خطوط الويب في مجلد بجانبها ([المسبار](probe.md#الحزمة)):

   ```bash
   npx tastir-probe page.html --out fragment.json
   ```

2. **تحوّل `measure` قراءة المسبار إلى بيانات المشهد** ببايتات الخطوط التي رسمت الصفحة. وهي بيانات المشهد التي يكتبها `tastir measure` من القراءة نفسها والخطوط نفسها.
3. **تفحصها `check`** بالعقد.

```js
import { readFile, readdir } from 'node:fs/promises';
import { createTastir } from '@tastir/core';

const tastir = await createTastir();
// The probe saved the page's web fonts beside the fragment, as <sha256>.<ext>.
for (const name of await readdir('fragment.fonts')) {
  tastir.addFont(name, await readFile(`fragment.fonts/${name}`));
}
const scene = tastir.measure(await readFile('fragment.json', 'utf8'));
const findings = tastir.check(scene, await readFile('contract.json', 'utf8'), { asObject: true });
console.log(findings.summary);
```

- **الخطوط تُعرف ببصماتها:** تسمّي القراءة كل خط ببصمة SHA-256 لبايتاته، فأعطِ `addFont` كل خط بأي اسم. وخطوط الويب حفظها المسبار في `fragment.fonts/`، وخط النظام في المسار الذي تسجّله له القراءة (`file.path`).
- **الخط الغائب خطأ:** إن لم تعطِ `addFont` خطًّا تسمّيه القراءة، فشلت `measure` بالخطأ `TastirError`، وسمّته: معرّفه، وعائلته، وبصمته. وبـ`{ allowMissingFonts: true }` تبني بيانات المشهد مع ذلك، ويبقى حبر النص المرسوم به مجهولًا بالسبب `font-file-unavailable`.
- **وبـ`{ withNotes: true }`** تعيد `{ scene, notes }`: بيانات المشهد، وما لم يُحسب فيها وسببه.

## الواجهة البرمجية

`createTastir()` تعيد نسخة من النواة، وفيها:

| الدالة | ما تفعله |
|---|---|
| `validate(document)` | تتحقق من صحة مستند |
| `check(scene, contract, { tokens, format, maxBytes })` | تفحص بيانات مشهد بعقد. و`format: 'sarif'` لـSARIF |
| `verify(before, after, { targets, objectives, tolerance, maxBytes })` | تقارن بيانات مشهدين |
| `plan(intent, profile, { maxBytes })` | تخطّط من مواصفات التصميم. وأعطها قبلها بـ`addFont` كل خط تسمّيه المواصفات، بالاسم نفسه |
| `measure(fragment, { allowMissingFonts, withNotes, maxBytes })` | تبني بيانات المشهد من قراءة المسبار، بالخطوط التي أضفتها بـ`addFont`. |
| `measureText(font, text, { variations })` | تشكّل نصًّا بخط أضفته بـ`addFont`، وتعيد حبره |
| `truncate(document, maxBytes)` | تقصّر مستندًا إلى سقف |
| `addFont(name, bytes)` | تعطي النواة خطًّا |
| `handleLine(line)` | سطر من [بروتوكول اختبارات المطابقة](../../../conformance/README.md#الميثاق-json-lines) |

وكلها تعيد نص JSON، أو كائنًا بـ`{ asObject: true }`. وتفشل بالخطأ `TastirError`. والأنواع في `index.d.ts`.

- **المستند الذي تعطيه كائنًا لا يحمل `NaN` ولا `Infinity`:** لا تمثيل لهما في JSON، فيُرفض المستند بخطأ يسمّي الحقل.
- **رموز التصميم التي لا مكان لها في العقد** (كالألوان) تتركها `check` ولا تذكرها، لأن جوابها النتائج وحدها. وسطر الأوامر وخادم MCP يذكران ما تُرك وسببه. والقاعدة التي تسمّي رمزًا متروكًا خطأ في كل الأحوال.
- **`truncate`** تعيد المستند الذي يسعه السقف كاملًا، مكتوبًا من جديد: بأسطر ومسافات، ومفاتيحه مرتّبة أبجديًّا.

**في المتصفح** تجلب `createTastir()` الملف `tastir.wasm` من جانب الوحدة. فإن نقلته أداة التجميع، فمرّر إلى الدالة بايتاته أو كائن `Response`.
