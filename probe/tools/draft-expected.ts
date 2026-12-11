// Drafts the expected file of a probe page from what the probe reports now. It is a DRAFT: a person reviews every
// number against an independent source before it is committed (conformance/probe-pages/README.md says which).
// It never overwrites an existing expected file unless --force is given, and then prints what changed.
//
//   node probe/tools/draft-expected.ts <page-name> [--force]       e.g. abs-span
//   node probe/tools/draft-expected.ts --all [--force]

import { existsSync } from 'node:fs';
import { readFile, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { probe } from '../src/probe.ts';
import { PAGES } from '../../conformance/probe-pages/pages.config.ts';
import { normalizedFaces, normalizedSegments } from '../../conformance/probe-pages/normalize.ts';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '../../conformance/probe-pages');
const args = process.argv.slice(2);
const force = args.includes('--force');
const names = args.includes('--all') ? Object.keys(PAGES) : args.filter((a) => !a.startsWith('--'));
if (names.length === 0) { console.error('usage: draft-expected.ts <page-name>|--all [--force]'); process.exit(2); }

const round = (v: number) => Math.round(v * 1e6) / 1e6;
const rect = (r: any) => (r && typeof r.x0 === 'number' ? { x0: round(r.x0), y0: round(r.y0), x1: round(r.x1), y1: round(r.y1) } : r);

for (const name of names) {
  const cfg = PAGES[name];
  if (!cfg) { console.error(`no config for ${name}`); process.exit(2); }
  const { fragment } = await probe({ source: join(ROOT, 'pages', cfg.file ?? name + '.html'), viewport: cfg.viewport ?? { width: 800, height: 600 }, deviceScaleFactor: cfg.dpr ?? 1, systemFonts: cfg.systemFonts ?? false });
  const f = fragment as any;
  const elements: Record<string, unknown> = {};
  for (const sel of cfg.selectors) {
    const e = f.elements.find((x: any) => x.id === sel);
    if (!e) { console.error(`${name}: no element ${sel}`); process.exit(1); }
    if ((cfg.extra as any)?.machine_dependent) { elements[sel] = { tag: e.tag, direction: e.direction }; continue; }
    const out: Record<string, unknown> = {
      tag: e.tag, direction: e.direction, frame: e.frame, layout: rect(e.geometry.layout.rect ?? e.geometry.layout), paint_order: e.paint_order,
      ...(e.paint_order_text !== undefined ? { paint_order_text: e.paint_order_text } : {}),
      ...(e.stacking_context ? { stacking_context: e.stacking_context } : {}),
      clip: rect(e.clip), ...(e.clip_by.length ? { clip_by: e.clip_by } : {}),
    };
    if (e.text) {
      out.text = {
        content: e.text.content,
        nodes: e.text.nodes.map((n: any) => ({
          joins_previous: n.joins_previous,
          faces: normalizedFaces(f, n.faces),
          segments: normalizedSegments(f, n.segments),
          lines: Array.isArray(n.lines) ? n.lines.map((l: any) => ({ range: [l.range.start, l.range.end], box: rect(l.box), fragments: l.fragments.length, baseline: typeof l.baseline === 'number' ? round(l.baseline) : { unknown: l.baseline.unknown } })) : n.lines,
          clusters: Array.isArray(n.clusters) ? n.clusters.map((c: any) => ({ range: [c.range.start, c.range.end], x0: typeof c.rect.x0 === 'number' ? round(c.rect.x0) : null, x1: typeof c.rect.x1 === 'number' ? round(c.rect.x1) : null, line: c.line })) : n.clusters,
        })),
      };
    }
    elements[sel] = out;
  }
  const doc = {
    page: `pages/${cfg.file ?? name + '.html'}`,
    purpose: cfg.purpose,
    viewport: cfg.viewport ?? { width: 800, height: 600 },
    device_pixel_ratio: cfg.dpr ?? 1,
    engine: f.adapter.engine,
    platform: f.adapter.platform,
    provenance: cfg.provenance,
    tolerance: cfg.tolerance,
    root_direction: f.page.direction,
    frames: (cfg.extra as any)?.machine_dependent ? undefined : f.frames.map((fr: any) => ({ id: fr.id, parent: fr.parent, transform: fr.transform.map(round) })),
    fonts: (cfg.extra as any)?.machine_dependent ? undefined : f.fonts.filter((x: any) => x.custom).map((x: any) => ({ postscript_name: x.postscript_name, custom: x.custom, sha256: typeof x.sha256 === 'string' ? x.sha256 : null, format: x.format ?? null })),
    elements,
    ...(cfg.extra ?? {}),
  };
  const path = join(ROOT, 'expected', name + '.json');
  const text = JSON.stringify(doc, null, 1) + '\n';
  if (existsSync(path)) {
    const old = await readFile(path, 'utf8');
    if (old === text) { console.log(`${name}: unchanged`); continue; }
    if (!force) { console.log(`${name}: differs from the saved expectation (use --force to overwrite after review)`); continue; }
  }
  await writeFile(path, text);
  console.log(`${name}: written`);
}
