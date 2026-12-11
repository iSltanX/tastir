// The installed @tastir/core in a real browser: every conformance request, answered in Chromium,
// must give the bytes Node gave.
//
//   node browser.mjs <installed-package-dir> <requests.jsonl> <node-answers.jsonl> <repo-root>
//
// scripts/package-verify.sh copies this file beside an installed `playwright-core` (the probe's
// dependency). Nothing goes to the network: the browser's requests to http://tastir.test/ are
// answered here from the installed package and from the repository's fonts.
import fs from 'node:fs';
import { join, resolve, sep } from 'node:path';
import { chromium } from 'playwright-core';

const [pkg, requestsPath, answersPath, repo] = process.argv.slice(2);
if (!repo) {
  process.stderr.write('usage: node browser.mjs <package-dir> <requests.jsonl> <answers.jsonl> <repo-root>\n');
  process.exit(2);
}
const TYPES = { '.js': 'text/javascript', '.wasm': 'application/wasm', '.html': 'text/html' };

// With Chromium's sandbox, as the probe launches it (probe/src/browser.ts): playwright-core turns
// it off unless told otherwise. The page here is the repository's own; no exit is read.
const browser = await chromium.launch({ headless: true, chromiumSandbox: true });
try {
  const page = await browser.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  await page.route('http://tastir.test/**', async (route) => {
    const path = decodeURIComponent(new URL(route.request().url()).pathname);
    if (path === '/') return route.fulfill({ contentType: 'text/html', body: '<!doctype html><meta charset="utf-8">' });
    const [base, rest] = path.startsWith('/pkg/') ? [pkg, path.slice(5)] : [repo, path.slice('/repo/'.length)];
    const file = resolve(join(base, rest));
    if (!file.startsWith(resolve(base) + sep) || !fs.existsSync(file)) return route.fulfill({ status: 404, body: '' });
    const type = TYPES[file.slice(file.lastIndexOf('.'))] ?? 'application/octet-stream';
    return route.fulfill({ contentType: type, body: fs.readFileSync(file) });
  });
  await page.goto('http://tastir.test/');
  const requests = fs.readFileSync(requestsPath, 'utf8').split('\n').filter(Boolean);
  const answers = await page.evaluate(async (lines) => {
    const { createTastir } = await import('http://tastir.test/pkg/index.js');
    const tastir = await createTastir(); // fetches tastir.wasm beside the module
    const given = new Set();
    const provide = async (path) => {
      if (typeof path !== 'string' || given.has(path)) return;
      given.add(path);
      const response = await fetch('http://tastir.test/repo/' + path);
      if (response.ok) tastir.addFont(path, await response.arrayBuffer());
    };
    const out = [];
    for (const line of lines) {
      let input;
      try { input = JSON.parse(line)?.input; } catch { input = undefined; }
      await provide(input?.font);
      for (const f of input?.intent?.fonts ?? []) await provide(f?.file);
      out.push(tastir.handleLine(line));
    }
    return out;
  }, requests);
  const got = answers.map((a) => a + '\n').join('');
  const want = fs.readFileSync(answersPath, 'utf8');
  if (errors.length) throw new Error(`page errors: ${errors.join(' | ')}`);
  if (got !== want) throw new Error('the browser answers differ from the Node answers');
  process.stdout.write(`browser (Chromium ${browser.version()}): ${answers.length} answers, byte for byte as in Node\n`);
} finally {
  await browser.close();
}
