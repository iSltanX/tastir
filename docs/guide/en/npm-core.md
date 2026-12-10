# Tastir in JavaScript: `@tastir/core` (wasm32)

English · [العربية](../ar/npm-core.md) · [Guide index](README.md)

The same core compiled to WebAssembly, for Node 24.16 or later and for the browser. The conformance suite runs through it with answers identical to the command line's in Node 24 and 26, and in Chromium 159 it answers exactly as in Node.

**It reads no files and measures no pages:** you hand it documents and font bytes. Measuring a page needs the [probe](probe.md).

## Install

> **`@tastir/core` is not on npm.** You build it from the repository.

At the repository root:

```bash
bash scripts/package.sh --only core
```

Then in your project, with the repository's path in place of `/path/to/tastir`:

```bash
npm install /path/to/tastir/target/package/dist/tastir-core-0.1.0.tgz
```

## Example

The example reads its files from the repository. Save it as `demo.mjs` in your project, set `root` to the repository's path, and run `node demo.mjs`:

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

## API

`createTastir()` returns an instance of the core with:

| Method | What it does |
|---|---|
| `validate(document)` | Validates a document |
| `check(scene, contract, { tokens, format, maxBytes })` | Checks a scene against a contract. `format: 'sarif'` for SARIF |
| `verify(before, after, { targets, objectives, tolerance, maxBytes })` | Compares two scenes |
| `plan(intent, profile, { maxBytes })` | Plans. First give it every font the intent names, with `addFont`, under the same string |
| `measureText(font, text, { variations })` | Shapes text in an added font and returns its ink |
| `truncate(document, maxBytes)` | Cuts a document to a budget |
| `addFont(name, bytes)` | Hands the core a font |
| `handleLine(line)` | One line of the [conformance protocol](../../../conformance/README.md#الميثاق-json-lines) |

All return JSON text, or an object with `{ asObject: true }`. Failures throw `TastirError`. Types are in `index.d.ts`.

**In the browser**, `createTastir()` fetches `tastir.wasm` from beside the module. If your bundler moves it, pass the bytes or a `Response`.
