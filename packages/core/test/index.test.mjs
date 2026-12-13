// The JavaScript face of the core: what it refuses before the engine sees it. Needs the module:
//   cargo build --release --locked -p tastir-wasm --target wasm32-unknown-unknown
//   node --test packages/core/test/index.test.mjs        (TASTIR_WASM=<file> for another build)
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';

import { createTastir, TastirError } from '../index.js';

const root = new URL('../../../', import.meta.url);
const read = (path) => readFile(new URL(path, root), 'utf8');
const wasm = process.env.TASTIR_WASM
  ?? new URL('target/wasm32-unknown-unknown/release/tastir_wasm.wasm', root);
const tastir = await createTastir(await readFile(wasm));
const scene = await read('examples/research/drift.scene.json');
const contract = await read('examples/research/template.contract.json');

test('a number JSON cannot write is refused, not read as "not given"', () => {
  for (const value of [NaN, Infinity, -Infinity]) {
    const c = JSON.parse(contract);
    c.rules.push({
      id: 'centre', applies_to: ['panel'],
      kind: { type: 'center', axis: 'inline', target: 'box', offset: value },
      tolerance: { value: 1, unit: 'css-px', reason: 'test' },
    });
    const refused = (f) => assert.throws(f, (e) => e instanceof TastirError
      && e.message === `the document holds ${value} at \`offset\`: JSON has no such number`);
    // The check used to run as if no offset were declared.
    refused(() => tastir.check(scene, c));
    refused(() => tastir.validate(c));
    refused(() => tastir.truncate(c, 0));
    const tokens = [{ size: { $type: 'number', $value: { offset: value } } }];
    refused(() => tastir.check(scene, contract, { tokens }));
  }
  assert.throws(() => tastir.measureText('f', 'ا', { variations: { wght: NaN } }), TastirError);
});

test('a document given as an object answers as its text does', () => {
  const summary = { violation: 3, pass: 17, abstain: 0 };
  assert.deepEqual(tastir.check(scene, contract, { asObject: true }).summary, summary);
  const asObjects = tastir.check(JSON.parse(scene), JSON.parse(contract), { asObject: true });
  assert.deepEqual(asObjects.summary, summary);
});

test('a token file that extends its own container is an error, and the instance lives on', () => {
  const tokens = [{ a: { b: { $extends: '{a}' } } }];
  assert.throws(() => tastir.check(scene, contract, { tokens }), /`\$extends` cycle through `a`/);
  assert.equal(tastir.check(scene, contract, { asObject: true }).summary.violation, 3);
});
