# @tastir/core

The Tastir core compiled to WebAssembly, for Node 24.16 or later and the browser. It checks a scene (the measured geometry of a page) against a declared contract, verifies an edit, plans a typographic and geometric system from intent, turns a probe fragment into a scene, and shapes text with its analytic ink. Arabic is an acceptance criterion, held to the same accuracy standards as Latin. It is the engine of the `tastir` command line: given the same document texts, it answers byte for byte as the Python binding does. (The command line also records the file paths it was given, and a document passed as an object is hashed as `JSON.stringify` writes it.)

## Install

```bash
npm install @tastir/core
```

## Example

Save as `example.mjs` next to any font file named `font.ttf`, then run `node example.mjs`:

```js
import { readFile } from 'node:fs/promises';
import { createTastir } from '@tastir/core';

const tastir = await createTastir();
tastir.addFont('font.ttf', await readFile('font.ttf'));

// Shape an Arabic word: glyphs, advance and ink box, in font units.
const word = tastir.measureText('font.ttf', 'مرحبا', { asObject: true });
console.log(tastir.version, word.advance, word.ink);
```

In a browser, `createTastir()` fetches `tastir.wasm` from beside the module; pass bytes or a `Response` to `createTastir` if your bundler moves it. Fetch fonts yourself and give their bytes to `addFont`.

## Measure and check a page

The core reads no page itself. The probe ([`@tastir/probe`](https://www.npmjs.com/package/@tastir/probe)) reads it in Chromium and writes a fragment, with the web fonts it drew in a `.fonts/` directory beside it:

```bash
npx tastir-probe page.html --out fragment.json --no-system-fonts
```

Give the core every font the fragment names, under any name, then build the scene and check it:

```js
import { readFile, readdir } from 'node:fs/promises';
import { createTastir } from '@tastir/core';

const tastir = await createTastir();
for (const name of await readdir('fragment.fonts')) {
  tastir.addFont(name, await readFile(`fragment.fonts/${name}`));
}
const scene = tastir.measure(await readFile('fragment.json', 'utf8'));
console.log(tastir.check(scene, await readFile('contract.json', 'utf8')));
```

Fonts are matched to the fragment's faces by the SHA-256 of their bytes. A font the fragment names and you did not give is an error that names it; `{ allowMissingFonts: true }` measures anyway and leaves the ink of its text unknown. The scene is the one `tastir measure` writes.

## What it does

`validate`, `check` (JSON or SARIF), `verify`, `plan`, `measure`, `measureText`, `truncate`, and `handleLine` (the conformance-suite protocol). Types are in `index.d.ts`. It reads no file and opens no connection beyond loading its own `.wasm`.

Documentation: the [user guide](https://github.com/iSltanX/tastir/blob/v0.1.0/docs/guide/en/npm-core.md) in the Tastir repository.

## بالعربية

نواة تسطير (Tastir) مبنيّةً إلى WebAssembly، تعمل في Node وفي المتصفح: تفحص بيانات المشهد بعقد تصميم معلن، وتتثبّت من التعديل، وتخطّط نظامًا طباعيًّا وهندسيًّا من وصف التصميم المطلوب، وتحوّل قراءة المسبار إلى بيانات المشهد، وتشكّل النص وتحسب حبره. والعربية فيها معيار للقبول، وتخضع لمعايير الدقة نفسها التي تخضع لها اللاتينية. والدليل العربي في [المستودع](https://github.com/iSltanX/tastir/blob/v0.1.0/docs/guide/ar/npm-core.md).

## License

MIT OR Apache-2.0. Notices of the code compiled into `tastir.wasm` are in `THIRD-PARTY-NOTICES.md`.
