// The number of pixels that differ between two PNG images of the same size (exact: any channel,
// any amount). Usage: node probe/tools/pixel-diff.ts <a.png> <b.png> [--expect <n>]
// Prints one JSON object. Exit 0 when compared (and, with --expect, when the count is n), 1 when
// the count is not the expected one, 2 on a usage or read error.

import { readFileSync } from 'node:fs';
import { decodePng, pixelDiff } from '../src/png.ts';

const args = process.argv.slice(2);
const files: string[] = [];
let expect: number | undefined;
for (let i = 0; i < args.length; i++) {
  if (args[i] === '--expect') expect = Number(args[++i]);
  else files.push(args[i]);
}
if (files.length !== 2 || (expect !== undefined && !Number.isInteger(expect))) {
  process.stderr.write('usage: node probe/tools/pixel-diff.ts <a.png> <b.png> [--expect <n>]\n');
  process.exit(2);
}
try {
  const [a, b] = files.map((f) => decodePng(readFileSync(f)));
  const d = pixelDiff(a, b);
  process.stdout.write(JSON.stringify({ a: files[0], b: files[1], ...d, ...(expect !== undefined ? { expected: expect } : {}) }) + '\n');
  process.exit(expect === undefined || d.different_pixels === expect ? 0 : 1);
} catch (e) {
  process.stderr.write(`pixel-diff: ${(e as Error).message}\n`);
  process.exit(2);
}
