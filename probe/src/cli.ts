// Usage: node probe/src/cli.ts <page.html|url> --out <fragment.json> [options]
// Needs Node >= 24 (types are stripped by Node itself; there is no build step).

import { basename, dirname, join, resolve } from 'node:path';
import { probe, writeFragment } from './probe.ts';

const HELP = `tastir-probe: a browser page to a probe fragment (tastir.probe-fragment/0.1)

usage: node probe/src/cli.ts <page.html|url> [options]

  --out <file>        write the fragment here (default: standard output)
  --fonts-dir <dir>   write the bytes of web fonts here as <sha256>.<ext>
                      (default with --out: <out without .json>.fonts/)
  --no-fonts          do not write font bytes at all
  --viewport WxH      viewport in CSS px (default 1280x800)
  --dpr <n>           device pixel ratio (default 1)
  --no-system-fonts   do not resolve system fonts to files (saves ~10 s on macOS)
  --chrome <path>     Chromium headless shell to use (default: the one playwright-core expects, build 1255)
  --settle <ms>       wait this long after load
  --screenshot <png>  also write a PNG of the viewport at the page's device pixel ratio, taken
                      before the probe touches the document (the fragment does not change)
  -h, --help          this text
`;

function fail(msg: string): never {
  process.stderr.write(msg + '\n');
  process.exit(2);
}

const args = process.argv.slice(2);
if (args.length === 0 || args.includes('-h') || args.includes('--help')) {
  process.stdout.write(HELP);
  process.exit(args.length === 0 ? 2 : 0);
}

let source: string | undefined;
let out: string | undefined;
let fontsDir: string | undefined;
let noFonts = false;
let viewport = { width: 1280, height: 800 };
let dpr = 1;
let systemFonts = true;
let chrome: string | undefined;
let settle = 0;
let screenshot: string | undefined;

for (let i = 0; i < args.length; i++) {
  const a = args[i];
  const val = () => args[++i] ?? fail(`${a} needs a value`);
  if (a === '--out') out = val();
  else if (a === '--fonts-dir') fontsDir = val();
  else if (a === '--no-fonts') noFonts = true;
  else if (a === '--viewport') {
    const m = /^(\d+)x(\d+)$/.exec(val());
    if (!m) fail('--viewport expects WxH, for example 1280x800');
    viewport = { width: Number(m[1]), height: Number(m[2]) };
  } else if (a === '--dpr') dpr = Number(val());
  else if (a === '--no-system-fonts') systemFonts = false;
  else if (a === '--chrome') chrome = val();
  else if (a === '--settle') settle = Number(val());
  else if (a === '--screenshot') screenshot = val();
  else if (a.startsWith('-')) fail(`unknown option ${a}\n\n${HELP}`);
  else if (source === undefined) source = a;
  else fail(`unexpected argument ${a}`);
}
if (!source) fail('no page given\n\n' + HELP);
if (!Number.isFinite(dpr) || dpr <= 0) fail('--dpr must be a positive number');

if (!noFonts && !fontsDir && out) {
  const o = resolve(out);
  fontsDir = join(dirname(o), basename(o).replace(/\.json$/i, '') + '.fonts');
}

try {
  const { fragment, fontFiles } = await probe({
    source, viewport, deviceScaleFactor: dpr, systemFonts, executablePath: chrome, settleMs: settle,
    screenshotPath: screenshot,
    fontsDir: noFonts ? undefined : fontsDir,
  });
  if (out) {
    await writeFragment(out, fragment);
    const n = (fragment.elements as unknown[]).length;
    process.stderr.write(`probe: ${n} elements, ${fontFiles.size} web font file(s) -> ${out}\n`);
  } else {
    process.stdout.write(JSON.stringify(fragment, null, 1) + "\n");
  }
} catch (e) {
  process.stderr.write(`probe failed: ${(e as Error).stack ?? e}\n`);
  process.exit(1);
}
