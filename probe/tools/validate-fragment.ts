// Checks probe fragments against probe/fragment.schema.json.
//   node probe/tools/validate-fragment.ts <fragment.json>...

import { readFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { validate } from '../src/schema-validate.ts';

const schema = JSON.parse(await readFile(join(dirname(fileURLToPath(import.meta.url)), '../fragment.schema.json'), 'utf8'));
const files = process.argv.slice(2);
if (files.length === 0) { console.error('usage: validate-fragment.ts <fragment.json>...'); process.exit(2); }
let bad = 0;
for (const f of files) {
  const errors = validate(schema, JSON.parse(await readFile(f, 'utf8')));
  if (errors.length === 0) console.log(`${f}: valid`);
  else { bad++; console.log(`${f}: ${errors.length} problem(s)`); for (const e of errors.slice(0, 20)) console.log(`  ${e}`); }
}
process.exit(bad ? 1 : 0);
