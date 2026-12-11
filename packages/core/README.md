# @tastir/core

The Tastir core compiled to WebAssembly, for Node ≥ 24.16 and the browser. It checks a scene (the measured geometry of a page) against a declared contract, verifies an edit, plans a typographic and geometric system from intent, and shapes text with its analytic ink. Arabic is a first-class acceptance case. It is the engine of the `tastir` command line: given the same document texts, it answers byte for byte as the Python binding does. (The command line also records the file paths it was given, and a document passed as an object is hashed as `JSON.stringify` writes it.)

## Install

Not published to npm yet. Install the tarball built by `scripts/package.sh`:

```bash
npm install ./tastir-core-0.1.0.tgz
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

## What it does

`validate`, `check` (JSON or SARIF), `verify`, `plan`, `measureText`, `truncate`, and `handleLine` (the conformance-suite protocol). Types are in `index.d.ts`. It reads no file and opens no connection beyond loading its own `.wasm`. Measuring an HTML page needs the browser probe, `@tastir/probe`.

Documentation: the `docs/` directory of the Tastir repository.

## بالعربية

نواة تسطير (Tastir) مبنيّةً إلى WebAssembly، تعمل في Node وفي المتصفح: تفحص بيانات المشهد بعقد تصميم معلن، وتتثبّت من التعديل، وتخطّط نظامًا طباعيًّا وهندسيًّا من وصف التصميم المطلوب، وتشكّل النص وتحسب حبره. والعربية فيها معيار للقبول، وتخضع لمعايير الدقة نفسها التي تخضع لها اللاتينية. ولم تُنشر في npm بعد.

## License

MIT OR Apache-2.0. Notices of the code compiled into `tastir.wasm` are in `THIRD-PARTY-NOTICES.md`.
