// Every tool of the installed @lutea/core on the cases of tools/package/parity.json, one file per
// answer. tools/package/parity.py does the same through the installed wheel; the two directories
// must be identical, byte for byte. Run (from the install directory) with:
//   node parity.mjs <repo-root> <out-dir>
import fs from 'node:fs';
import { dirname, join } from 'node:path';
import { createLutea, LuteaError } from '@lutea/core';

const [repo, out] = process.argv.slice(2);
const cases = JSON.parse(fs.readFileSync(join(repo, 'tools/package/parity.json'), 'utf8'));
const read = (p) => fs.readFileSync(join(repo, p), 'utf8');
const lutea = await createLutea();
fs.mkdirSync(out, { recursive: true });
let answered = 0;

for (const c of cases) {
  let result;
  try {
    if (c.op === 'validate') result = lutea.validate(read(c.document));
    else if (c.op === 'check') result = lutea.check(read(c.scene), read(c.contract), { format: c.format, maxBytes: c.max_bytes });
    else if (c.op === 'verify') result = lutea.verify(read(c.before), read(c.after), { tolerance: c.tolerance, maxBytes: c.max_bytes });
    else if (c.op === 'plan') {
      const intent = read(c.intent);
      for (const f of JSON.parse(intent).fonts) lutea.addFont(f.file, fs.readFileSync(join(repo, dirname(c.intent), f.file)));
      result = lutea.plan(intent, read(c.profile), { maxBytes: c.max_bytes });
    } else if (c.op === 'measure-text') {
      lutea.addFont(c.font, fs.readFileSync(join(repo, c.font)));
      result = lutea.measureText(c.font, c.text, { variations: c.variations });
    } else if (c.op === 'truncate') result = lutea.truncate(read(c.document), c.max_bytes);
    else throw new Error(`unknown op ${c.op}`);
    answered++;
  } catch (e) {
    if (!(e instanceof LuteaError)) throw e;
    result = `ERROR: ${e.message}\n`;
  }
  fs.writeFileSync(join(out, c.name), result);
}
process.stdout.write(`@lutea/core ${lutea.version}: ${cases.length} cases, ${answered} answered, ${cases.length - answered} refused\n`);
