// The Tastir core compiled to wasm32, as a conformance-suite implementation (conformance/README.md).
//
//   node tools/conformance-wasm.mjs target/wasm32-unknown-unknown/release/tastir_wasm.wasm
//
// It speaks the same JSON Lines protocol as `tastir conformance-impl`, on stdin/stdout. The module
// does no I/O: for each request that names a font (`input.font`, or for a `plan` case the `file` of
// each font of `input.intent`; paths relative to the working directory, which the runner sets to the
// repository root), this host reads the file once and hands its bytes to the module (`add_font`),
// then passes the request line through unchanged and writes the module's answer verbatim. So native
// and wasm32 answers can be compared byte for byte.
import fs from 'node:fs';

const wasmPath = process.argv[2];
if (!wasmPath) {
  process.stderr.write('usage: node tools/conformance-wasm.mjs <tastir_wasm.wasm>\n');
  process.exit(2);
}
const { instance } = await WebAssembly.instantiate(fs.readFileSync(wasmPath), {});
const { memory, alloc, dealloc, add_font, handle, out_ptr } = instance.exports;

const encoder = new TextEncoder();
function put(bytes) {
  const ptr = alloc(bytes.length);
  new Uint8Array(memory.buffer, ptr, bytes.length).set(bytes);
  return [ptr, bytes.length];
}

const given = new Set();
function provideFont(path) {
  if (typeof path !== 'string' || given.has(path)) return;
  given.add(path);
  let data;
  try {
    data = fs.readFileSync(path);
  } catch {
    return; // the module answers with an `error` naming the missing font
  }
  const [pp, pl] = put(encoder.encode(path));
  const [dp, dl] = put(data);
  add_font(pp, pl, dp, dl);
  dealloc(pp, pl);
  dealloc(dp, dl);
}

// Request lines are split at U+000A alone. (`node:readline` also ends a line at U+2028 and
// U+2029, which a JSON string may hold unescaped: a text sample with a paragraph separator.)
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

for await (const line of lines(process.stdin)) {
  if (!line.trim()) continue;
  try {
    const input = JSON.parse(line)?.input;
    provideFont(input?.font);
    for (const f of input?.intent?.fonts ?? []) provideFont(f?.file);
  } catch {
    // not JSON: the module reports it
  }
  const [lp, ll] = put(encoder.encode(line));
  const len = handle(lp, ll);
  dealloc(lp, ll);
  // Copy before writing: the answer lives in module memory until the next call.
  const answer = Buffer.from(new Uint8Array(memory.buffer, out_ptr(), len));
  process.stdout.write(Buffer.concat([answer, Buffer.from('\n')]));
}
