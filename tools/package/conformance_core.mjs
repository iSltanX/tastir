// The conformance suite's protocol, answered by the installed package @lutea/core.
//
// scripts/package-verify.sh copies this file into a directory where the package was installed from
// its tarball (so that `@lutea/core` resolves to the installed copy, never to the repository) and
// runs it under conformance/run.py, whose working directory is the repository root. It is
// tools/conformance-wasm.mjs, over the package's API instead of the raw module.
//
// LUTEA_REQUESTS and LUTEA_ANSWERS, when set, name files that get a copy of every request line and
// every answer, for the browser step (tools/package/browser.mjs).
import fs from 'node:fs';
import { createLutea } from '@lutea/core';

const lutea = await createLutea();
const given = new Set();
function provideFont(path) {
  if (typeof path !== 'string' || given.has(path)) return;
  given.add(path);
  let data;
  try {
    data = fs.readFileSync(path);
  } catch {
    return; // the core answers with an `error` naming the missing font
  }
  lutea.addFont(path, data);
}

// Lines are split at U+000A alone: a JSON string may hold U+2028 unescaped.
async function* lines(stream) {
  let pending = Buffer.alloc(0);
  for await (const chunk of stream) {
    pending = Buffer.concat([pending, chunk]);
    let at;
    while ((at = pending.indexOf(0x0a)) >= 0) {
      yield pending.subarray(0, at).toString('utf8').replace(/\r$/, '');
      pending = pending.subarray(at + 1);
    }
  }
  if (pending.length) yield pending.toString('utf8');
}

const { LUTEA_REQUESTS: requests, LUTEA_ANSWERS: answers } = process.env;
for await (const line of lines(process.stdin)) {
  if (!line.trim()) continue;
  try {
    const input = JSON.parse(line)?.input;
    provideFont(input?.font);
    for (const f of input?.intent?.fonts ?? []) provideFont(f?.file);
  } catch {
    // not JSON: the core reports it
  }
  const answer = lutea.handleLine(line);
  if (requests) fs.appendFileSync(requests, line + '\n');
  if (answers) fs.appendFileSync(answers, answer + '\n');
  process.stdout.write(answer + '\n');
}
