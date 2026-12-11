// Where an element of the parsed document sits among the start tags of its source: what the
// repair adapter needs to edit the element's own `style` attribute in the HTML text (P2.2).
//
// Usage: node probe/src/locate.ts <page.html|url> <selector>... [--viewport WxH] [--chrome <path>]
// Prints a JSON array, one entry per selector:
//   {selector, matches, tag, ordinal, count, id, attributes}
// `matches` is how many elements the selector matched (an edit needs exactly 1). `tag` is the
// element's local name in lower case, `ordinal` its index among the elements of that tag in
// document order and `count` their number, so the caller can pick the ordinal-th `<tag` start tag
// of the source when the source has `count` of them (the parser made no element of that tag up and
// dropped none). `attributes` are the element's attributes as parsed, for the caller to confirm the
// start tag it found is this element's.

import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

import { launchChromium } from './browser.ts';
import { ProbeLaunchError, SandboxSettingError } from './sandbox.ts';

export type Location = {
  selector: string;
  matches: number;
  tag: string | null;
  ordinal: number | null;
  count: number | null;
  id: string | null;
  attributes: [string, string][] | null;
};

function sourceUri(source: string): string {
  return /^[a-zA-Z][a-zA-Z0-9+.-]*:\/\//.test(source) || source.startsWith('file:') ? source : pathToFileURL(resolve(source)).href;
}

export async function locate(
  source: string,
  selectors: string[],
  opts: { viewport?: { width: number; height: number }; executablePath?: string } = {},
): Promise<Location[]> {
  const { browser } = await launchChromium(opts.executablePath); // sandboxed unless TASTIR_PROBE_NO_SANDBOX=1
  try {
    const page = await browser.newPage({ viewport: opts.viewport ?? { width: 1280, height: 800 } });
    await page.goto(sourceUri(source), { waitUntil: 'load' });
    return await page.evaluate((sels: string[]) => sels.map((selector) => {
      let found: Element[];
      try { found = Array.from(document.querySelectorAll(selector)); } catch { found = []; }
      if (found.length !== 1) return { selector, matches: found.length, tag: null, ordinal: null, count: null, id: null, attributes: null };
      const el = found[0];
      const tag = el.localName.toLowerCase();
      const same = Array.from(document.querySelectorAll('*')).filter((e) => e.localName.toLowerCase() === tag);
      return {
        selector, matches: 1, tag, ordinal: same.indexOf(el), count: same.length, id: el.id || null,
        attributes: Array.from(el.attributes).map((a) => [a.name, a.value] as [string, string]),
      };
    }), selectors);
  } finally {
    await browser.close();
  }
}

if (import.meta.main) {
  const args = process.argv.slice(2);
  const fail = (m: string): never => { process.stderr.write(m + '\n'); process.exit(2); };
  let source: string | undefined;
  const selectors: string[] = [];
  let viewport: { width: number; height: number } | undefined;
  let chrome: string | undefined;
  for (let i = 0; i < args.length; i++) {
    const a = args[i];
    if (a === '--viewport') {
      const m = /^(\d+)x(\d+)$/.exec(args[++i] ?? '');
      if (!m) fail('--viewport expects WxH');
      viewport = { width: Number(m![1]), height: Number(m![2]) };
    } else if (a === '--chrome') chrome = args[++i] ?? fail('--chrome needs a value');
    else if (source === undefined) source = a;
    else selectors.push(a);
  }
  if (!source || selectors.length === 0) fail('usage: node probe/src/locate.ts <page.html|url> <selector>... [--viewport WxH] [--chrome <path>]');
  try {
    process.stdout.write(JSON.stringify(await locate(source!, selectors, { viewport, executablePath: chrome })) + '\n');
  } catch (e) {
    const said = e instanceof ProbeLaunchError || e instanceof SandboxSettingError;
    process.stderr.write(`locate failed: ${said ? (e as Error).message : (e as Error).stack ?? e}\n`);
    process.exit(1);
  }
}
