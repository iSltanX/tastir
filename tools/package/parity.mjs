// Every tool of the installed @tastir/core on the cases of tools/package/parity.json, one file per
// answer. tools/package/parity.py does the same through the installed wheel; the two directories
// must be identical, byte for byte. Run (from the install directory) with:
//   node parity.mjs <repo-root> <out-dir>
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { dirname, join } from 'node:path';
import { createTastir, TastirError } from '@tastir/core';

const [repo, out] = process.argv.slice(2);
const cases = JSON.parse(fs.readFileSync(join(repo, 'tools/package/parity.json'), 'utf8'));
const read = (p) => fs.readFileSync(join(repo, p), 'utf8');
const tastir = await createTastir();
fs.mkdirSync(out, { recursive: true });
let answered = 0;

for (const c of cases) {
  let result;
  try {
    if (c.op === 'validate') result = tastir.validate(read(c.document));
    else if (c.op === 'check') {
      result = tastir.check(read(c.scene), read(c.contract), { tokens: c.tokens?.map(read), format: c.format, maxBytes: c.max_bytes });
    } else if (c.op === 'verify') {
      result = tastir.verify(read(c.before), read(c.after), {
        targets: c.targets, objectives: c.objectives && read(c.objectives), tolerance: c.tolerance, maxBytes: c.max_bytes,
      });
    }
    else if (c.op === 'plan') {
      const intent = read(c.intent);
      for (const f of JSON.parse(intent).fonts) tastir.addFont(f.file, fs.readFileSync(join(repo, dirname(c.intent), f.file)));
      result = tastir.plan(intent, read(c.profile), { maxBytes: c.max_bytes });
    } else if (c.op === 'measure-text') {
      tastir.addFont(c.font, fs.readFileSync(join(repo, c.font)));
      result = tastir.measureText(c.font, c.text, { variations: c.variations });
    } else if (c.op === 'truncate') result = tastir.truncate(read(c.document), c.max_bytes);
    else throw new Error(`unknown op ${c.op}`);
    answered++;
    assert.ok(!c.refused, `${c.name} should have been refused`);
  } catch (e) {
    if (!(e instanceof TastirError)) throw e;
    assert.ok(c.refused, `${c.name} was refused: ${e.message}`);
    result = `ERROR: ${e.message}\n`;
  }
  fs.writeFileSync(join(out, c.name), result);
}
// What only the JavaScript face does: options of the wrong type are refused, never replaced by a
// default; documents may be objects; `asObject` parses the same text.
const scene = read('examples/research/clean.scene.json');
const contract = read('examples/research/template.contract.json');
for (const options of [{ tolerance: NaN }, { tolerance: Infinity }, { tolerance: '5' }, { tolerance: -1 },
  { targets: 'title' }, { maxBytes: NaN }, { maxBytes: -1 }]) {
  assert.throws(() => tastir.verify(scene, scene, options), TastirError, `verify accepted ${Object.entries(options)}`);
}
assert.throws(() => tastir.check(scene, contract, { format: 1 }), TastirError);
assert.throws(() => tastir.check(scene, contract, { tokens: '{}' }), TastirError);
assert.equal(tastir.verify(scene, scene, { objectives: null, maxBytes: Number.MAX_SAFE_INTEGER }), tastir.verify(scene, scene));
assert.deepEqual(tastir.check(scene, contract, { asObject: true }), JSON.parse(tastir.check(scene, contract)));
assert.deepEqual(tastir.check(JSON.parse(scene), JSON.parse(contract), { asObject: true }).findings,
  tastir.check(scene, contract, { asObject: true }).findings);
const intentPath = 'examples/intent/ui-bilingual.intent.json';
const profile = read('examples/profiles/ui.profile.json');
const fromText = tastir.plan(read(intentPath), profile, { asObject: true });
const fromObject = tastir.plan(JSON.parse(read(intentPath)), profile, { asObject: true });
assert.equal(typeof fromText.contract.intent.sha256, 'string');
assert.equal(fromObject.contract.intent.sha256, undefined, 'an intent given as an object has no bytes to hash');

process.stdout.write(`@tastir/core ${tastir.version}: ${cases.length} cases, ${answered} answered, ${cases.length - answered} refused\n`);
