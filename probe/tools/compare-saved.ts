// Runs the probe on the pages of the research archive and compares what it reports with the boxes the
// research probes saved at the time (P1.2 acceptance: "matches the saved research boxes").
//
//   node probe/tools/compare-saved.ts [--research <dir>] [--only d2|fixtures|challenges|e4] [--json <file>]
//
// The research archive is read only. Pages that the archive does not keep are rebuilt in a temporary
// directory from the same code the research probe used (E4) or from the saved fixture with the same edit (challenges).
// X2 (live production sites) has no saved pages and cannot be compared: it is listed as not compared.

import { existsSync } from 'node:fs';
import { mkdtemp, readFile, writeFile, mkdir } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { probe } from '../src/probe.ts';

type Frag = { elements: any[]; frames: any[] };
const args = process.argv.slice(2);
const opt = (name: string) => { const i = args.indexOf(name); return i >= 0 ? args[i + 1] : undefined; };
// Absolute, always: the E4 page names its fonts by `file://` URLs built from this path, and a relative
// one (`scripts/probe.sh` passes `research` by default) makes a URL whose host is "research", so the
// fonts do not load and every E4 box differs.
const RESEARCH = resolve(opt('--research') ?? process.env.TASTIR_RESEARCH ?? join(dirname(fileURLToPath(import.meta.url)), '../../research'));
if (!existsSync(join(RESEARCH, 'archive')) || !existsSync(join(RESEARCH, 'decisive'))) {
  console.error(`no research archive at ${RESEARCH} (give --research <dir> or TASTIR_RESEARCH)`);
  process.exit(2);
}
const only = opt('--only');
const VG = join(RESEARCH, 'archive/visual-geometry');
const FONTS = join(VG, 'type/fonts') + '/';

class Stat {
  name: string; n = 0; max = 0; maxWhere = ''; sum = 0; over: string[] = [];
  constructor(name: string) { this.name = name; }
  add(a: number, b: number, where: string) {
    const d = Math.abs(a - b);
    this.n++; this.sum += d;
    if (d > this.max) { this.max = d; this.maxWhere = where; }
    if (!(d <= 1e-3)) this.over.push(`${where}: ${a} vs ${b}`);
  }
  line() { return `${this.name.padEnd(34)} n=${String(this.n).padStart(5)}  max |diff| = ${this.max.toExponential(3)} px${this.max > 0 ? '  (at ' + this.maxWhere + ')' : ''}`; }
}
const stats: Stat[] = [];
const stat = (name: string) => { let s = stats.find((x) => x.name === name); if (!s) { s = new Stat(name); stats.push(s); } return s; };
const notes: string[] = [];
const byId = (f: Frag) => new Map<string, any>(f.elements.map((e) => [e.id, e]));
const layout = (e: any) => e.geometry.layout.rect as { x0: number; y0: number; x1: number; y1: number };

async function tmp(): Promise<string> { return mkdtemp(join(tmpdir(), 'tastir-probe-compare-')); }

async function runD2() {
  const saved = JSON.parse(await readFile(join(RESEARCH, 'decisive/d2-arabic-ink-in-browser/results/probe.json'), 'utf8'));
  const { fragment } = await probe({ source: join(RESEARCH, 'decisive/d2-arabic-ink-in-browser/results/page.html'), viewport: { width: 2440, height: 900 }, deviceScaleFactor: 4, systemFonts: false });
  const f = fragment as unknown as Frag;
  const ids = byId(f);
  notes.push(`D2: engine ${saved.chromium} saved, ${(fragment.adapter as any).engine} now; ${saved.buttons.length} buttons`);
  for (const b of saved.buttons) {
    const btn = ids.get(`#${b.id}`);
    if (!btn) { stat('D2 missing element').add(1, 0, b.id); continue; }
    const r = layout(btn);
    const sb = b.box as number[];
    for (const [k, a, c] of [['x0', r.x0, sb[0]], ['y0', r.y0, sb[1]], ['x1', r.x1, sb[2]], ['y1', r.y1, sb[3]]] as const) stat('D2 button box edge').add(a, c, `${b.id}.${k}`);
    const t = f.elements.find((e) => e.text && e.id.startsWith(`#${b.id} >`));
    if (!t) { stat('D2 missing text element').add(1, 0, b.id); continue; }
    const line = t.text.nodes[0].lines[0];
    const lr = line.box;
    for (const [k, a, c] of [['x0', lr.x0, b.run[0]], ['y0', lr.y0, b.run[1]], ['x1', lr.x1, b.run[2]], ['y1', lr.y1, b.run[3]]] as const) stat('D2 text rect edge').add(a, c, `${b.id}.${k}`);
    if (typeof line.baseline === 'number') stat('D2 baseline').add(line.baseline, b.baseline, b.id);
    else stat('D2 baseline unknown').add(1, 0, b.id);
    stat('D2 text content differs (count)').add(t.text.content !== b.text ? 1 : 0, 0, b.id);
  }
}

async function runFixtures() {
  const saved = JSON.parse(await readFile(join(VG, 'results/browser.json'), 'utf8'));
  notes.push(`fixtures: engine ${saved.engine} / playwright ${saved.playwright} saved`);
  for (const name of ['clean', 'drift', 'alternate']) {
    const { fragment } = await probe({ source: join(VG, 'fixtures', name + '.html'), viewport: { width: 720, height: 440 }, deviceScaleFactor: 1, systemFonts: false });
    const ids = byId(fragment as unknown as Frag);
    for (const s of saved.scenes[name]) {
      const e = ids.get('#' + s.id);
      if (!e) { stat('fixtures missing element').add(1, 0, `${name}/${s.id}`); continue; }
      const r = layout(e);
      for (const [k, a, c] of [['x', r.x0, s.x], ['y', r.y0, s.y], ['w', r.x1 - r.x0, s.w], ['h', r.y1 - r.y0, s.h]] as const) stat('fixtures element box').add(a, c, `${name}/${s.id}.${k}`);
      if (s.font !== null) stat('fixtures font-size').add(parseFloat(e.computed['font-size']), s.font, `${name}/${s.id}`);
      stat('fixtures direction differs (count)').add(e.computed['direction'] !== s.dir ? 1 : 0, 0, `${name}/${s.id}`);
      stat('fixtures weight differs (count)').add(String(e.computed['font-weight']) !== String(s.weight) ? 1 : 0, 0, `${name}/${s.id}`);
      stat('fixtures text differs (count)').add((e.text?.content ?? '') !== s.text ? 1 : 0, 0, `${name}/${s.id}`);
    }
  }
}

async function runChallenges() {
  const cases = JSON.parse(await readFile(join(VG, 'fixtures/challenge.json'), 'utf8'));
  const saved = JSON.parse(await readFile(join(VG, 'results/challenges.json'), 'utf8'));
  const dir = await tmp();
  const sources: Record<string, string> = {};
  for (const item of cases) {
    sources[item.source] ??= await readFile(join(VG, 'fixtures', item.source + '.html'), 'utf8');
    // The research edit: element.style[property] = computed + delta (px). The fixtures set `left` inline.
    const html = sources[item.source].replace(new RegExp(`(id="${item.change.id}"[^>]*style="[^"]*?${item.change.property}:)(-?[\\d.]+)px`), (_m, pre, v) => `${pre}${parseFloat(v) + item.change.delta}px`);
    const file = join(dir, item.case + '.html');
    await writeFile(file, html);
    const { fragment } = await probe({ source: file, viewport: { width: 720, height: 440 }, deviceScaleFactor: 1, systemFonts: false });
    const ids = byId(fragment as unknown as Frag);
    for (const s of saved.scenes[item.case]) {
      const e = ids.get('#' + s.id);
      if (!e) { stat('challenges missing element').add(1, 0, `${item.case}/${s.id}`); continue; }
      const r = layout(e);
      for (const [k, a, c] of [['x', r.x0, s.x], ['y', r.y0, s.y], ['w', r.x1 - r.x0, s.w], ['h', r.y1 - r.y0, s.h]] as const) stat('challenges .mark box').add(a, c, `${item.case}/${s.id}.${k}`);
    }
  }
  notes.push(`challenges: ${cases.length} cases rebuilt from the saved fixtures with the research edit`);
}

async function runE4() {
  const evidence = join(RESEARCH, 'archive/study-a/evidence/2026-12-09-independent-study');
  const saved = JSON.parse(await readFile(join(evidence, 'e4-browser.json'), 'utf8'));
  const cases: { id: string; fam: string; file: string; size: number; text: string; dir: string }[] = [];
  for (const [fam, file] of [['PlexAr', 'IBMPlexSansArabic-Regular.otf'], ['NotoAr', 'NotoSansArabic.ttf'], ['PlexLa', 'IBMPlexSans-Regular.otf']])
    for (const size of [16, 32, 48, 120])
      for (const text of fam === 'PlexLa' ? ['Geometry', 'gyp', 'HOxo'] : ['ميزان', 'مِيزَانٌ', 'دفتر القياس', 'خ'])
        cases.push({ id: `c${cases.length}`, fam, file, size, text, dir: fam === 'PlexLa' ? 'ltr' : 'rtl' });
  // The page of e4_probe.cjs, rebuilt with the same template (the archive does not keep e4.html).
  const html = `<!doctype html><meta charset=utf-8><style>
@font-face{font-family:PlexAr;src:url("file://${FONTS}IBMPlexSansArabic-Regular.otf")}
@font-face{font-family:NotoAr;src:url("file://${FONTS}NotoSansArabic.ttf")}
@font-face{font-family:PlexLa;src:url("file://${FONTS}IBMPlexSans-Regular.otf")}
body{margin:0;background:#fff} span{position:absolute;white-space:pre;line-height:1.5;color:#000;font-kerning:normal}
</style><body>${cases.map((c, i) => `<span id="${c.id}" dir="${c.dir}" style="font-family:${c.fam};font-size:${c.size}px;left:${40}px;top:${20 + (i % 12) * 0}px">${c.text}</span>`).join('')}`;
  const dir = await tmp();
  await mkdir(dir, { recursive: true });
  const file = join(dir, 'e4.html');
  await writeFile(file, html);
  const { fragment } = await probe({ source: file, viewport: { width: 1400, height: 260 }, deviceScaleFactor: 4, systemFonts: false });
  const ids = byId(fragment as unknown as Frag);
  notes.push(`E4: ${saved.cases.length} runs; page rebuilt from e4_probe.cjs (all spans are position:absolute, the E4 fault)`);
  for (const c of saved.cases) {
    const e = ids.get('#' + c.id);
    if (!e || !e.text) { stat('E4 missing element').add(1, 0, c.id); continue; }
    const line = e.text.nodes[0].lines[0];
    const rs = c.rects as number[][];
    const u = [Math.min(...rs.map((r) => r[0])), Math.min(...rs.map((r) => r[1])), Math.max(...rs.map((r) => r[2])), Math.max(...rs.map((r) => r[3]))];
    for (const [k, a, b] of [['x0', line.box.x0, u[0]], ['y0', line.box.y0, u[1]], ['x1', line.box.x1, u[2]], ['y1', line.box.y1, u[3]]] as const) stat('E4 text rect edge').add(a, b, `${c.id}.${k}`);
    if (typeof line.baseline === 'number') stat('E4 baseline').add(line.baseline, c.baseline, c.id);
    else stat('E4 baseline unknown').add(1, 0, c.id);
  }
}

if (!only || only === 'd2') await runD2();
if (!only || only === 'fixtures') await runFixtures();
if (!only || only === 'challenges') await runChallenges();
if (!only || only === 'e4') await runE4();
notes.push('X2: not compared (live production sites; the archive keeps no pages)');

console.log(notes.join('\n'));
console.log();
for (const s of stats) console.log(s.line());
const bad = stats.filter((s) => s.over.length > 0);
const json = opt('--json');
if (json) await writeFile(json, JSON.stringify({ notes, stats: stats.map((s) => ({ name: s.name, n: s.n, max: s.max, where: s.maxWhere, over: s.over.slice(0, 20) })) }, null, 1));
if (bad.length) {
  console.log('\nbeyond 1e-3 px:');
  for (const s of bad) console.log(`  ${s.name}: ${s.over.length} of ${s.n}, first: ${s.over.slice(0, 3).join('; ')}`);
  process.exit(1);
}
