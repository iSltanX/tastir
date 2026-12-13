# Tastir in JavaScript: `@tastir/core` (wasm32)

English · [العربية](../ar/npm-core.md) · [Guide index](README.md)

The same core compiled to WebAssembly, for Node 24.16 or later and for the browser. The conformance suite runs through it with answers identical to the command line's in Node 24 and 26, and in Chromium 159 it answers exactly as in Node.

**It reads no files and runs no browser:** you hand it documents and font bytes. The [probe](probe.md) reads the page, then `measure` builds the scene from the fragment: see [measuring from a probe fragment](#measuring-from-a-probe-fragment).

## Install

```bash
npm install @tastir/core
```

To build it from the repository instead, run this at the repository root:

```bash
bash scripts/package.sh --only core
```

Then in your project, with the repository's path in place of `/path/to/tastir`:

```bash
npm install /path/to/tastir/target/package/dist/tastir-core-0.2.0.tgz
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

## Measuring from a probe fragment

The module runs no browser, so a page is measured in two steps, then checked:

1. **The probe measures the page in Chromium.** It writes a probe fragment (`tastir.probe-fragment/0.1`) and saves the web font bytes in a directory beside it ([the probe](probe.md#the-package)):

   ```bash
   npx tastir-probe page.html --out fragment.json
   ```

2. **`measure` turns the fragment into a scene** with the bytes of the fonts that drew the page. It is the scene `tastir measure` writes from the same fragment and the same fonts.
3. **`check` checks it** against a contract.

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

- **Fonts are matched by fingerprint:** the fragment names each font by the SHA-256 of its bytes, so give every font to `addFont` under any name. The probe saved the web fonts in `fragment.fonts/`; a system font is at the path the fragment records for it (`file.path`).
- **A missing font is an error:** if you did not give a font the fragment names, `measure` throws a `TastirError` that names it: its id, its family and its fingerprint. With `{ allowMissingFonts: true }` it builds the scene anyway, and the ink of that font's text is unknown, with the reason `font-file-unavailable`.
- **`{ withNotes: true }`** returns `{ scene, notes }`: the scene, and what could not be computed in it and why.

## API

`createTastir()` returns an instance of the core with:

| Method | What it does |
|---|---|
| `validate(document)` | Validates a document |
| `check(scene, contract, { tokens, format, maxBytes })` | Checks a scene against a contract. `format: 'sarif'` for SARIF |
| `verify(before, after, { targets, objectives, tolerance, maxBytes })` | Compares two scenes |
| `plan(intent, profile, { maxBytes })` | Plans from an intent. First give it every font the intent names, with `addFont`, under the same string |
| `measure(fragment, { allowMissingFonts, withNotes, maxBytes })` | Builds the scene from a probe fragment, with the fonts given to `addFont`. |
| `measureText(font, text, { variations })` | Shapes text in an added font and returns its ink |
| `truncate(document, maxBytes)` | Cuts a document to a budget |
| `addFont(name, bytes)` | Hands the core a font |
| `handleLine(line)` | One line of the [conformance protocol](../../../conformance/README.md#الميثاق-json-lines) |

All return JSON text, or an object with `{ asObject: true }`. Failures throw `TastirError`. Types are in `index.d.ts`.

- **A document given as an object cannot hold `NaN` or `Infinity`:** JSON has no way to write them, so the document is refused with an error that names the field.
- **Tokens a contract has no place for** (colours, for example) are left out by `check` without a word, because its answer is the findings alone. The command line and the MCP server say what was left out and why. A rule that names such a token is an error everywhere.
- **`truncate`** returns a document that fits whole but written anew: indented, with its keys in alphabetical order.

**In the browser**, `createTastir()` fetches `tastir.wasm` from beside the module. If your bundler moves it, pass the bytes or a `Response`.
