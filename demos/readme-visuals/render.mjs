// Make the images of docs/assets/examples/ from runs of Tastir: every number and every overlay line
// in them comes from a scene, a findings document, a repair or a plan made here, never typed by hand.
//
//   cargo build --release --locked -p tastir-cli
//   node demos/readme-visuals/render.mjs [--texts <json>] [--out <dir>] [--tastir <binary>]
//
// Needs the probe's dependency (npm --prefix probe ci) and Chromium headless shell build 1255.
// The words in the images are in texts.json beside this file; the measurements fill its {places}.
import { execFileSync } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';
import { chromium } from '../../probe/node_modules/playwright-core/index.mjs';

const HERE = fileURLToPath(new URL('.', import.meta.url));
const ROOT = resolve(HERE, '../..');
const { values: options } = parseArgs({
  options: {
    texts: { type: 'string', default: join(HERE, 'texts.json') },
    out: { type: 'string', default: join(ROOT, 'docs/assets/examples') },
    tastir: { type: 'string', default: join(ROOT, 'target/release/tastir') },
    // Keep the HTML frames the images are taken from, and say where: for checking their layout.
    keep: { type: 'boolean', default: false },
  },
});
const TEXTS = JSON.parse(readFileSync(resolve(options.texts), 'utf8'));
const OUT = resolve(options.out);
const TASTIR = resolve(options.tastir);

// A copy of what the pages load, so that variants and repaired pages are written outside the repository.
const WORK = mkdtempSync(join(tmpdir(), 'tastir-visuals-'));
for (const dir of ['conformance/fonts', 'demos/readme-visuals/specimens', 'examples/check-arabic-page', 'demos/mp-intent-to-page', 'examples/profiles']) {
  cpSync(join(ROOT, dir), join(WORK, dir), { recursive: true });
}
const SPECIMENS = join(WORK, 'demos/readme-visuals/specimens');

function tastir(args, { cwd = WORK, allow = [0] } = {}) {
  try {
    return execFileSync(TASTIR, args, {
      cwd,
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'pipe'],
      maxBuffer: 64 * 1024 * 1024,
      env: { ...process.env, TASTIR_PROBE: join(ROOT, 'probe/src/cli.ts') },
    });
  } catch (error) {
    if (allow.includes(error.status)) return error.stdout;
    throw new Error(`tastir ${args.join(' ')}\n${error.stderr}`);
  }
}
const json = (path) => JSON.parse(readFileSync(path, 'utf8'));

function measure(page, viewport = '1280x800', dpr = 1) {
  const out = join(WORK, 'scene.json');
  tastir(['measure', page, '--viewport', viewport, '--dpr', String(dpr), '--out', out]);
  return json(out);
}
const element = (scene, id) => scene.elements.find((e) => e.id === id);
const rect = (scene, id, kind = 'layout') => element(scene, id).geometry[kind].rect;
const centre = (r) => (r.y0 + r.y1) / 2;

function check(scene, contract) {
  const scenePath = join(WORK, 'check.scene.json');
  const contractPath = join(WORK, 'check.contract.json');
  writeFileSync(scenePath, JSON.stringify(scene));
  writeFileSync(contractPath, JSON.stringify(contract));
  return JSON.parse(tastir(['check', scenePath, contractPath], { allow: [0, 1] }));
}

const browser = await chromium.launch();

// A part of a page as Chromium draws it, `zoom` times its size, at twice that for sharp output.
async function shot(file, { css = '', clip, viewport = { width: 1280, height: 800 }, scale = 8 }) {
  const page = await browser.newPage({ viewport, deviceScaleFactor: scale });
  await page.goto(pathToFileURL(file).href);
  if (css) await page.addStyleTag({ content: css });
  await page.evaluate(() => document.fonts.ready);
  const png = await page.screenshot({ clip });
  await page.close();
  return `data:image/png;base64,${png.toString('base64')}`;
}
const around = (r, pad) => ({ x: r.x0 - pad, y: r.y0 - pad, width: r.x1 - r.x0 + 2 * pad, height: r.y1 - r.y0 + 2 * pad });

// ------------------------------------------------------------------ 1. ink and box in an Arabic badge
const badgePage = join(SPECIMENS, 'badge.html');
const badgeContract = {
  format: 'tastir.contract/0.3',
  id: 'badge',
  profile: { id: 'ui', version: '0' },
  roles: [{ id: 'label', select: { elements: ['#label'] } }],
  rules: [{
    id: 'label.ink-centred',
    applies_to: ['label'],
    kind: { type: 'center', axis: 'block', target: 'ink' },
    tolerance: { value: 0.25, unit: 'css-px', reason: 'a quarter of a CSS pixel' },
  }],
};
const badgeBefore = measure(badgePage);
tastir(['repair', badgePage, '--center', '#label', '--in', '#badge', '--axis', 'block', '--target', 'ink',
  '--tolerance', '0.25', '--report', join(WORK, 'badge.repair.json')]);
const badgeRepairedPage = join(SPECIMENS, 'badge.repaired.html');
const badgeAfter = measure(badgeRepairedPage);
const offset = (scene) => check(scene, badgeContract).findings[0].outcome.measured.value;
const badge = { before: offset(badgeBefore), after: offset(badgeAfter) };

// ------------------------------------------------------------------ 2. line height: 1.2 and the planned one
const planIntent = join(WORK, 'demos/mp-intent-to-page/intent.json');
const plan = JSON.parse(tastir(['plan', planIntent, '--profile', join(WORK, 'examples/profiles/ui.profile.json')]));
const token = (name) => plan.contract.tokens[name].$value.value;
const linesSource = readFileSync(join(SPECIMENS, 'lines.html'), 'utf8');
const fontSize = token('font.size.body');
const planned = token('line-height.body');

function lines(lineHeight, name) {
  const file = join(SPECIMENS, `${name}.html`);
  writeFileSync(file, linesSource.replace('line-height: 1.2;', `line-height: ${lineHeight};`));
  const scene = measure(file);
  const first = rect(scene, '#first', 'ink');
  const second = rect(scene, '#second', 'ink');
  return { file, first, second, gap: second.y0 - first.y1 };
}
const tight = lines('1.2', 'lines-default');
const safe = lines(`${planned}px`, 'lines-planned');
const lineNumbers = { fontSize, defaultPx: fontSize * 1.2, planned, overlap: -tight.gap, gap: safe.gap };
if (!(tight.gap < 0 && safe.gap > 0)) throw new Error(`the line specimen no longer shows the case: ${JSON.stringify(lineNumbers)}`);

// ------------------------------------------------------------------ 3. the three outcomes
const statesPage = join(WORK, 'examples/check-arabic-page/page.html');
const statesContract = json(join(WORK, 'examples/check-arabic-page/contract.json'));
const statesScene = measure(statesPage);
const statesFindings = check(statesScene, statesContract).findings;
const state = (status) => statesFindings.find((f) => f.outcome.status === status);
const tolerance = statesContract.rules[0].tolerance.value;

// ------------------------------------------------------------------ 4. from the intent to the page
const demoPage = join(WORK, 'demos/mp-intent-to-page/page.html');
const demoScene = measure(demoPage, '390x1100');
const demoSummary = check(demoScene, plan.contract).summary;
const intent = json(planIntent);
const grid = plan.contract.system.grids.find((g) => g.id === 'compact');
const planNumbers = {
  base: intent.choices.type_scale.definition.base,
  ratio: intent.choices.type_scale.definition.ratio,
  clearance: intent.choices.line_height.clearance.value,
  fonts: intent.fonts.map((f) => f.family),
  lineHeight: planned,
  latinSize: token('font.harmonized-size.body'),
  columns: grid.columns,
  column: grid.column_width,
  pass: demoSummary.pass,
  violation: demoSummary.violation,
};

const px = (value) => String(+value.toFixed(2));
const numbers = {
  before: px(Math.abs(badge.before)),
  after: px(Math.abs(badge.after)),
  default_px: px(lineNumbers.defaultPx),
  planned: px(planned),
  overlap: px(lineNumbers.overlap),
  gap: px(lineNumbers.gap),
  tolerance: px(tolerance),
  violation: px(Math.abs(state('violation').outcome.measured.value)),
  pass: px(Math.abs(state('pass').outcome.measured.value)),
  base: px(planNumbers.base),
  ratio: px(planNumbers.ratio),
  clearance: px(planNumbers.clearance),
  font_a: planNumbers.fonts[0],
  font_b: planNumbers.fonts[1],
  latin_size: px(planNumbers.latinSize),
  columns: px(planNumbers.columns),
  column: px(planNumbers.column),
  passes: String(planNumbers.pass),
  violations: String(planNumbers.violation),
};

// ------------------------------------------------------------------ the frame
const THEMES = {
  light: {
    paper: '#ffffff', panel: '#f5f5f4', ink: '#0f0f0f', mute: '#575757', line: '#dcdcdc', box: '#7d7d7d',
    violation: '#c70d12', pass: '#13978c', abstain: '#727272', expected: '#1f4cd8', chip: '#ececea', mark: 'tastir-mark.svg',
  },
  dark: {
    paper: '#0d1117', panel: '#151a21', ink: '#f5f5f5', mute: '#a3a3a3', line: '#2a3038', box: '#8b929a',
    violation: '#ff5a50', pass: '#2bb5a8', abstain: '#9a9a9a', expected: '#6b93ff', chip: '#2a3038', mark: 'tastir-mark-white.svg',
  },
};
const dataUri = (path, type) => `data:${type};base64,${readFileSync(path).toString('base64')}`;
const font = (file) => dataUri(join(HERE, 'fonts', file), 'font/ttf');
const brand = (file) => dataUri(join(ROOT, 'docs/assets/brand', file), 'image/svg+xml');
const FONTS = `
@font-face{font-family:"Cairo";src:url(${font('Cairo-ExtraBold.ttf')});font-weight:800}
@font-face{font-family:"Almarai";src:url(${font('Almarai-Regular.ttf')});font-weight:400}
@font-face{font-family:"Almarai";src:url(${font('Almarai-Bold.ttf')});font-weight:700}`;

const escape = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
// A text of texts.json with its numbers; `code` between backticks, and a number with its unit, are
// kept left to right as one piece.
const plain = (text) => text.replace(/\{(\w+)\}/g, (whole, key) => {
  if (!(key in numbers)) throw new Error(`texts: no number named ${whole}`);
  return numbers[key];
});
function fill(text) {
  return escape(plain(text))
    .replace(/\n/g, '<br>')
    .replace(/`([^`]+)`/g, '<code dir="ltr">$1</code>')
    .replace(/(\d+(?:\.\d+)?px)(?![^<]*<\/code>)/g, '<bdi dir="ltr">$1</bdi>');
}

function frame(theme, lang, body, { title, sub, note }) {
  const c = THEMES[theme];
  return `<!doctype html><html lang="${lang}" dir="${lang === 'ar' ? 'rtl' : 'ltr'}"><meta charset="utf-8"><title>${escape(plain(title))}</title><style>${FONTS}
:root{${Object.entries(c).filter(([k]) => k !== 'mark').map(([k, v]) => `--${k}:${v}`).join(';')}}
*{box-sizing:border-box;margin:0;padding:0}
body{width:880px;background:var(--paper);color:var(--ink);font:17px/1.7 "Almarai",sans-serif;padding:28px 28px 24px}
header{display:flex;gap:20px;align-items:flex-start;justify-content:space-between;margin-bottom:20px}
h1{font:800 29px/1.45 "Cairo",sans-serif;text-wrap:balance}
.sub{color:var(--mute);margin-top:4px;max-width:700px;text-wrap:pretty}
header img{width:44px;height:44px;flex:none;margin-top:4px}
code{font:0.88em ui-monospace,Menlo,monospace;display:inline-block}
bdi{display:inline-block}
.panels{display:grid;gap:16px}
.panel{background:var(--panel);border-radius:10px;padding:16px;display:flex;flex-direction:column;gap:12px;min-width:0}
.panel h2{font:800 19px/1.6 "Cairo",sans-serif}
.panel p{font-size:16px;line-height:1.65}
.specimen{position:relative;margin-inline:auto;direction:ltr}
.specimen img{display:block;width:100%;height:100%;border-radius:4px}
.specimen svg{position:absolute;inset:0;width:100%;height:100%;overflow:visible}
.state{display:flex;align-items:center;gap:8px;font:800 19px/1.6 "Cairo",sans-serif}
.mark{width:14px;height:14px;flex:none}
.mark.violation{background:var(--violation)}
.mark.pass{background:var(--pass);border-radius:50%}
.mark.abstain{border:2px dashed var(--abstain)}
.row{flex-direction:row;align-items:center;justify-content:space-between;gap:24px;padding:16px}
.row .specimen{margin-inline:0;flex:none}
.row .state code{color:var(--mute);font:400 14px ui-monospace,Menlo,monospace;margin-inline-start:4px}
ul{list-style:none;display:grid;gap:12px}
li{border-block-start:1px solid var(--line);padding-top:8px;font-size:17px;line-height:1.6}
.legend{display:flex;flex-wrap:wrap;gap:8px 24px;margin-top:16px;color:var(--mute);font-size:15px}
.legend span{display:flex;align-items:center;gap:8px}
.legend i{width:22px;height:0;border-top:2px solid}
footer{margin-top:16px;color:var(--mute);font-size:14px}
</style><body>
<header><div><h1>${fill(title)}</h1><p class="sub">${fill(sub)}</p></div><img src="${brand(c.mark)}" alt=""></header>
${body}
${note ? `<footer>${fill(note)}</footer>` : ''}
</body></html>`;
}

const line = (x0, x1, y, color, { dash = '', width = 2 } = {}) =>
  `<line x1="${x0}" x2="${x1}" y1="${y}" y2="${y}" stroke="var(--${color})" stroke-width="${width}" stroke-dasharray="${dash}" vector-effect="non-scaling-stroke"/>`;
const box = (r, color, { dash = '', width = 2 } = {}) =>
  `<rect x="${r.x0}" y="${r.y0}" width="${r.x1 - r.x0}" height="${r.y1 - r.y0}" fill="none" stroke="var(--${color})" stroke-width="${width}" stroke-dasharray="${dash}" vector-effect="non-scaling-stroke"/>`;
const specimen = (image, clip, zoom, overlay = '') =>
  `<div class="specimen" style="width:${clip.width * zoom}px;height:${clip.height * zoom}px"><img src="${image}" alt=""><svg viewBox="${clip.x} ${clip.y} ${clip.width} ${clip.height}">${overlay}</svg></div>`;

async function inkFigure(theme, t) {
  const c = THEMES[theme];
  const css = `body{background:${c.panel}}.badge{background:${c.chip};color:${c.ink}}`;
  const panel = async (scene, file, label, note, color) => {
    const b = rect(scene, '#badge');
    const ink = rect(scene, '#label', 'ink');
    const text = rect(scene, '#label');
    const clip = around(b, 4);
    const overlay = box(text, 'box', { dash: '5 4', width: 1.5 }) + box(ink, color)
      + line(b.x0 - 3, b.x1 + 3, centre(b), 'expected') + line(ink.x0 - 3, ink.x1 + 3, centre(ink), color, { dash: '6 3' });
    return `<section class="panel"><h2>${fill(label)}</h2>${specimen(await shot(file, { css, clip }), clip, 4.2, overlay)}
<p class="state"><span class="mark ${color}"></span><span>${fill(note)}</span></p></section>`;
  };
  const body = `<div class="panels" style="grid-template-columns:1fr 1fr">
${await panel(badgeBefore, badgePage, t.before_label, t.before_note, 'violation')}
${await panel(badgeAfter, badgeRepairedPage, t.after_label, t.after_note, 'pass')}
</div><div class="legend">
<span><i style="border-color:var(--box);border-top-style:dashed"></i>${fill(t.legend_box)}</span>
<span><i style="border-color:var(--ink)"></i>${fill(t.legend_ink)}</span>
<span><i style="border-color:var(--expected)"></i>${fill(t.legend_centre)}</span></div>`;
  return body;
}

// Two lines drawn separately, so that where both put ink on the same pixel is found and painted.
async function collisionImage(variant, theme, clip) {
  const c = THEMES[theme];
  const only = (id) => shot(variant.file, { clip, scale: 6, css: `body{background:#fff;color:transparent}#${id}{color:#000}` });
  const [a, b] = [await only('first'), await only('second')];
  const page = await browser.newPage();
  const result = await page.evaluate(async ({ a, b, colors }) => {
    const load = (src) => new Promise((done) => { const i = new Image(); i.onload = () => done(i); i.src = src; });
    const images = [await load(a), await load(b)];
    const { width, height } = images[0];
    const canvas = Object.assign(document.createElement('canvas'), { width, height });
    const context = canvas.getContext('2d');
    const [first, second] = images.map((image) => {
      context.clearRect(0, 0, width, height);
      context.drawImage(image, 0, 0);
      return context.getImageData(0, 0, width, height).data;
    });
    const out = context.createImageData(width, height);
    const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
    const [paper, ink, hit] = colors.map(rgb);
    let shared = 0;
    // Where the shared pixels are: those within 24 image px of each other make one spot.
    const spots = [];
    const mark = (x, y) => {
      const near = spots.find((s) => x >= s.x0 - 24 && x <= s.x1 + 24 && y >= s.y0 - 24 && y <= s.y1 + 24);
      if (!near) spots.push({ x0: x, y0: y, x1: x, y1: y });
      else Object.assign(near, { x0: Math.min(near.x0, x), y0: Math.min(near.y0, y), x1: Math.max(near.x1, x), y1: Math.max(near.y1, y) });
    };
    for (let i = 0; i < out.data.length; i += 4) {
      const one = 1 - first[i] / 255;
      const two = 1 - second[i] / 255;
      const both = one > 0.5 && two > 0.5;
      if (both) {
        shared += 1;
        mark((i / 4) % width, Math.floor(i / 4 / width));
      }
      const cover = Math.max(one, two);
      const colour = both ? hit : ink;
      for (let k = 0; k < 3; k += 1) out.data[i + k] = Math.round(paper[k] + (colour[k] - paper[k]) * cover);
      out.data[i + 3] = 255;
    }
    context.putImageData(out, 0, 0);
    return { image: canvas.toDataURL(), shared, spots };
  }, { a, b, colors: [c.panel, c.ink, c.violation] });
  // In the page's CSS px, as the screenshot was taken at 6 image px to one.
  result.spots = result.spots.map((s) => ({ x: clip.x + (s.x0 + s.x1) / 12, y: clip.y + (s.y0 + s.y1) / 12, r: Math.max(s.x1 - s.x0, s.y1 - s.y0) / 12 + 3 }));
  await page.close();
  return result;
}

async function linesFigure(theme, t) {
  const panel = async (variant, label, note, status) => {
    const { first, second } = variant;
    const x0 = Math.min(first.x0, second.x0) - 4;
    const clip = {
      x: x0, y: first.y0 - 3,
      width: Math.max(first.x1, second.x1) + 4 - x0, height: second.y1 + 3 - (first.y0 - 3),
    };
    const { image, shared, spots } = await collisionImage(variant, theme, clip);
    if ((status === 'violation') !== shared > 0) throw new Error(`${label}: ${shared} shared pixels`);
    const zoom = Math.min(3.4, 760 / clip.width);
    const edge = [clip.x, clip.x + clip.width];
    const overlap = status === 'violation'
      ? `<rect x="${clip.x}" y="${second.y0}" width="${clip.width}" height="${first.y1 - second.y0}" fill="var(--violation)" opacity="0.13"/>`
      : '';
    const rings = spots.map((s) => `<circle cx="${s.x}" cy="${s.y}" r="${s.r}" fill="none" stroke="var(--violation)" stroke-width="2.5" vector-effect="non-scaling-stroke"/>`).join('');
    const overlay = overlap + line(...edge, first.y1, status, { dash: '6 4', width: 1.5 }) + line(...edge, second.y0, status, { width: 1.5 }) + rings;
    return `<section class="panel"><h2>${fill(label)}</h2>${specimen(image, clip, zoom, overlay)}
<p class="state"><span class="mark ${status}"></span><span>${fill(note)}</span></p></section>`;
  };
  return `<div class="panels">
${await panel(tight, t.default_label, t.default_note, 'violation')}
${await panel(safe, t.planned_label, t.planned_note, 'pass')}
</div><div class="legend">
<span><i style="border-color:var(--ink);border-top-style:dashed"></i>${fill(t.legend_first)}</span>
<span><i style="border-color:var(--ink)"></i>${fill(t.legend_second)}</span></div>`;
}

async function statesFigure(theme, t) {
  const c = THEMES[theme];
  const css = `body{background:${c.panel};color:${c.ink}}.badge{background:${c.chip}}h1{visibility:hidden}`;
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  await page.goto(pathToFileURL(statesPage).href);
  const bounds = {};
  for (const id of ['new', 'delivery', 'paid']) bounds[id] = await page.locator(`.badge:has(#${id})`).boundingBox();
  await page.close();
  // One window size for the three, wide and tall enough for the widest, so that they share a scale.
  const width = Math.ceil(Math.max(...Object.values(bounds).map((b) => b.width))) + 12;
  const height = Math.ceil(Math.max(...Object.values(bounds).map((b) => b.height))) + 8;
  const panel = async (status, id, name, note) => {
    const b = bounds[id];
    const cx = b.x + b.width / 2;
    const cy = b.y + b.height / 2;
    const clip = { x: cx - width / 2, y: cy - height / 2, width, height };
    let overlay = '';
    if (status !== 'abstain') {
      const ink = rect(statesScene, `#${id}`, 'ink');
      overlay = box(ink, status, { width: 1.5 })
        + line(b.x - 4, b.x + b.width + 4, cy, 'expected', { width: 1.5 })
        + line(ink.x0 - 3, ink.x1 + 3, centre(ink), status, { dash: '5 3', width: 1.5 });
    }
    const only = `${css}.badge:not(:has(#${id})){visibility:hidden}`;
    return `<section class="panel row">
<div><p class="state"><span class="mark ${status}"></span><span>${fill(name)}</span><code dir="ltr">${status}</code></p>
<p>${fill(note)}</p></div>
${specimen(await shot(statesPage, { css: only, clip }), clip, 380 / width, overlay)}</section>`;
  };
  return `<div class="panels">
${await panel('violation', 'new', t.violation_name, t.violation_note)}
${await panel('pass', 'delivery', t.pass_name, t.pass_note)}
${await panel('abstain', 'paid', t.abstain_name, t.abstain_note)}
</div><div class="legend">
<span><i style="border-color:var(--ink)"></i><span>${fill(t.legend_ink)}</span></span>
<span><i style="border-color:var(--expected)"></i><span>${fill(t.legend_centre)}</span></span></div>`;
}

async function planFigure(theme, t) {
  const demo = await shot(demoPage, { viewport: { width: 390, height: 1100 }, clip: { x: 0, y: 0, width: 390, height: demoHeight }, scale: 2 });
  const list = (items) => `<ul>${items.map((i) => `<li>${fill(i)}</li>`).join('')}</ul>`;
  return `<div class="panels" style="grid-template-columns:1fr 340px;align-items:stretch">
<div class="panels" style="grid-template-rows:1fr 1fr">
<section class="panel"><h2>${fill(t.declare_title)}</h2>${list(t.declare_items)}</section>
<section class="panel"><h2>${fill(t.plan_title)}</h2>${list(t.plan_items)}</section></div>
<section class="panel"><h2>${fill(t.page_title)}</h2><img src="${demo}" alt="" style="width:308px;border:1px solid var(--line);border-radius:4px">
<p class="state"><span class="mark pass"></span><span>${fill(t.page_note)}</span></p></section></div>`;
}
const demoHeight = Math.ceil(Math.max(...demoScene.elements.filter((e) => e.id !== 'html' && e.id !== 'html > body').map((e) => e.geometry.layout?.rect?.y1 ?? 0))) + 24;

// The image for posts that explain the idea: the badge before and after, under the wordmark. Always
// dark, as the brand's. (The repository's own social image stays docs/assets/brand/tastir-social.png.)
async function shareImage(lang, t) {
  const c = THEMES.dark;
  const css = `body{background:${c.panel}}.badge{background:${c.chip};color:${c.ink}}`;
  const one = async (scene, file, note, color) => {
    const b = rect(scene, '#badge');
    const ink = rect(scene, '#label', 'ink');
    const clip = around(b, 4);
    const overlay = box(ink, color, { width: 3 }) + line(b.x0 - 3, b.x1 + 3, centre(b), 'expected', { width: 3 })
      + line(ink.x0 - 3, ink.x1 + 3, centre(ink), color, { dash: '9 5', width: 3 });
    return `<section>${specimen(await shot(file, { css, clip }), clip, 5.4, overlay)}
<p><span class="mark ${color}"></span><span>${fill(note)}</span></p></section>`;
  };
  return `<!doctype html><html lang="${lang}" dir="${lang === 'ar' ? 'rtl' : 'ltr'}"><meta charset="utf-8"><title>${escape(plain(t.title))}</title><style>${FONTS}
:root{${Object.entries(c).filter(([k]) => k !== 'mark').map(([k, v]) => `--${k}:${v}`).join(';')}}
*{box-sizing:border-box;margin:0;padding:0}
body{width:1280px;height:640px;background:var(--paper);color:var(--ink);font-family:"Almarai",sans-serif;padding:52px 64px;display:flex;flex-direction:column;justify-content:space-between;align-items:center;overflow:hidden}
body>img{height:54px}
h1{font:800 52px/1.5 "Cairo",sans-serif;text-align:center;text-wrap:balance}
.pair{display:flex;gap:56px}
section{display:flex;flex-direction:column;align-items:center;gap:16px}
.specimen{position:relative;direction:ltr}
.specimen img{display:block;width:100%;height:100%;border-radius:8px}
.specimen svg{position:absolute;inset:0;width:100%;height:100%;overflow:visible}
p{display:flex;align-items:center;gap:12px;font-size:30px;font-weight:700}
.mark{width:22px;height:22px;flex:none}
.mark.violation{background:var(--violation)}
.mark.pass{background:var(--pass);border-radius:50%}
bdi{display:inline-block}
</style><body>
<img src="${brand('tastir-wordmark-h-white.svg')}" alt="">
<h1>${fill(t.title)}</h1>
<div class="pair">${await one(badgeBefore, badgePage, t.before_note, 'violation')}${await one(badgeAfter, badgeRepairedPage, t.after_note, 'pass')}</div>
</body></html>`;
}

async function save(name, html, width) {
  const file = join(WORK, `${name}.frame.html`);
  for (const made of [file, join(OUT, name)]) mkdirSync(dirname(made), { recursive: true });
  writeFileSync(file, html);
  // A viewport shorter than any figure, so that the image is as tall as its content.
  const page = await browser.newPage({ viewport: { width, height: 200 }, deviceScaleFactor: width === 1280 ? 1 : 2 });
  await page.goto(pathToFileURL(file).href);
  await page.evaluate(() => document.fonts.ready);
  await page.screenshot({ path: join(OUT, `${name}.png`), fullPage: true });
  await page.close();
  console.log(`${name}.png`);
}

mkdirSync(OUT, { recursive: true });
const FIGURES = { ink: inkFigure, lines: linesFigure, outcomes: statesFigure, plan: planFigure };
for (const lang of Object.keys(TEXTS)) {
  for (const [name, figure] of Object.entries(FIGURES)) {
    const t = TEXTS[lang][name];
    for (const theme of Object.keys(THEMES)) {
      await save(`${name}-${lang}-${theme}`, frame(theme, lang, await figure(theme, t), t), 880);
    }
  }
  await save(`posts/ink-${lang}`, await shareImage(lang, TEXTS[lang].share), 1280);
}
writeFileSync(join(OUT, 'numbers.json'), `${JSON.stringify(numbers, null, 2)}\n`);
// The alternative texts with their numbers, for the pages that show the images.
const alts = Object.fromEntries(Object.entries(TEXTS).map(([lang, figures]) =>
  [lang, Object.fromEntries(Object.entries(figures).map(([name, t]) => [name, plain(t.alt)]))]));
writeFileSync(join(OUT, 'alt.json'), `${JSON.stringify(alts, null, 2)}\n`);
await browser.close();
if (options.keep) console.log(`frames kept in ${WORK}`);
else rmSync(WORK, { recursive: true, force: true });
console.log(JSON.stringify(numbers));
