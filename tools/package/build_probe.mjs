// The JavaScript of the package @tastir/probe, from the TypeScript of probe/src.
//
//   node tools/package/build_probe.mjs <out-dir>
//
// Node refuses to strip types from files under node_modules, so the package ships JavaScript. The
// types are stripped by Node's own `stripTypeScriptTypes` (they become spaces, so lines and
// columns do not move): no compiler, no dependency. Only relative `.ts` import specifiers are
// rewritten to `.js`.
import { mkdirSync, readFileSync, readdirSync, writeFileSync, chmodSync } from 'node:fs';
import { stripTypeScriptTypes } from 'node:module';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const out = process.argv[2];
if (!out) {
  process.stderr.write('usage: node tools/package/build_probe.mjs <out-dir>\n');
  process.exit(2);
}
const src = fileURLToPath(new URL('../../probe/src/', import.meta.url));
const ENTRY = 'cli.ts'; // the `bin` of the package
const SPECIFIER = /(\bfrom\s+|\bimport\s*\(\s*)(['"])(\.{1,2}\/[^'"]+)\.ts\2/g;

mkdirSync(out, { recursive: true });
const files = readdirSync(src).filter((f) => f.endsWith('.ts')).sort();
for (const file of files) {
  let js = stripTypeScriptTypes(readFileSync(join(src, file), 'utf8'), { mode: 'strip' });
  js = js.replace(SPECIFIER, '$1$2$3.js$2');
  if (file === ENTRY) js = '#!/usr/bin/env node\n' + js;
  const target = join(out, file.replace(/\.ts$/, '.js'));
  writeFileSync(target, js);
  if (file === ENTRY) chmodSync(target, 0o755);
}
process.stdout.write(`probe: ${files.length} files stripped into ${out}\n`);
