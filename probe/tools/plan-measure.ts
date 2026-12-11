// Chromium measurements for the PP.2 acceptance (docs/adr/0017-typographic-planning.md): the pages
// that tools/pp2_gate.py generates from planned contracts, measured as Chromium draws them.
//
//   node probe/tools/plan-measure.ts <jobs.json> <out-dir> [--dpr 4]
//
// `jobs.json` lists pages: {"pages": [{"id", "html", "kind": "collision" | "lines"}]}.
//
// - A `collision` page stacks single-line blocks (`.l`, each of class `c0`, `c1` or `c2` by its index
//   modulo 3, ending in a zero-size inline-block `.m` that sits on the baseline). It is shot three
//   times, the body carrying `show-0`, `show-1` or `show-2`, which leaves only that class's lines
//   opaque (the page's own CSS makes the others transparent: colour changes nothing in the layout).
//   So each line's ink is alone in one shot, and two consecutive lines are never in the same one.
//   Written: `<id>-<r>.png` and, per line, its baseline and its box in CSS px.
// - A `lines` page holds paragraphs (`p[data-id]`, each with one `span`); the number of lines of
//   each is the number of distinct line tops among the span's client rectangles (rectangles of one
//   line, cut by bidi, share their top within 1 px).
//
// Chromium is the headless shell build that playwright-core 1.65.2 expects (the probe's own); no
// network is used: the pages and their fonts are files.
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

import { launchChromium } from '../src/browser.ts';

const [jobsPath, outDir, ...rest] = process.argv.slice(2);
if (!jobsPath || !outDir) {
  process.stderr.write('usage: node probe/tools/plan-measure.ts <jobs.json> <out-dir> [--dpr n]\n');
  process.exit(2);
}
const dprAt = rest.indexOf('--dpr');
const dpr = dprAt >= 0 ? Number(rest[dprAt + 1]) : 4;
const jobs = JSON.parse(readFileSync(jobsPath, 'utf8')) as {
  pages: { id: string; html: string; kind: 'collision' | 'lines'; width?: number }[];
};
mkdirSync(outDir, { recursive: true });

const { browser } = await launchChromium(); // sandboxed unless TASTIR_PROBE_NO_SANDBOX=1
const results: Record<string, unknown> = {};
try {
  for (const job of jobs.pages) {
    const context = await browser.newContext({
      viewport: { width: job.width ?? 900, height: 600 },
      deviceScaleFactor: dpr,
    });
    const page = await context.newPage();
    await page.goto(pathToFileURL(resolve(job.html)).href);
    await page.evaluate(() => document.fonts.ready);
    const fonts = await page.evaluate(() =>
      [...document.fonts].map((f) => ({ family: f.family, status: f.status })),
    );
    if (job.kind === 'collision') {
      const lines = await page.evaluate(() =>
        [...document.querySelectorAll('.l')].map((el) => {
          const m = el.querySelector('.m')!.getBoundingClientRect();
          const r = el.getBoundingClientRect();
          return { k: Number((el as HTMLElement).dataset.k), baseline: m.bottom, box: [r.left, r.top, r.right, r.bottom] };
        }),
      );
      const shots: string[] = [];
      for (const r of [0, 1, 2]) {
        await page.evaluate((cls) => {
          document.body.className = cls;
        }, `show-${r}`);
        const file = `${job.id}-${r}.png`;
        await page.screenshot({ path: join(outDir, file), fullPage: true });
        shots.push(file);
      }
      results[job.id] = { kind: job.kind, dpr, fonts, lines, shots };
    } else {
      const paragraphs = await page.evaluate(() =>
        [...document.querySelectorAll('p[data-id]')].map((p) => {
          const tops: number[] = [];
          for (const r of p.querySelector('span')!.getClientRects()) {
            if (r.width > 0 && !tops.some((t) => Math.abs(t - r.top) < 1)) tops.push(r.top);
          }
          return { id: (p as HTMLElement).dataset.id, lines: tops.length, width: p.getBoundingClientRect().width };
        }),
      );
      results[job.id] = { kind: job.kind, dpr, fonts, paragraphs };
    }
    await context.close();
  }
} finally {
  await browser.close();
}
writeFileSync(join(outDir, 'measured.json'), JSON.stringify(results, null, 1) + '\n');
process.stdout.write(`measured ${jobs.pages.length} pages into ${outDir}\n`);
