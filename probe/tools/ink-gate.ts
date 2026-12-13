// The ink of a scene against the raster of its page, text by text. Usage:
//   node probe/tools/ink-gate.ts <page.html> <scene.json> <screenshot.png> --dpr <n>
// The page is a grid of cells (conformance/ink-pages/text-setting.html), one text in each, marked with what the
// scene must do: `data-ink="known"` (the ink is given, every edge within TOLERANCE of the pixels of its cell) or
// `data-ink="unknown"` (it is not given: the core does not model how CSS set the text). Prints one line per text and
// exits 1 when a text does neither, or when the Arabic texts are fewer than the Latin ones. Exit 2 on a read error.

import { readFileSync } from 'node:fs';
import { decodePng } from '../src/png.ts';

/** CSS px: the tolerance of the ink predictions of the conformance suite (the largest edge error of D2 is 0.62 px). */
const TOLERANCE = 0.75;
/** A pixel is ink below this luminance, as D2 and the M1 gate read the raster. */
const DARK = 128;
const CELL = { width: 400, height: 120, columns: 3 };

type Box = [number, number, number, number];
const args = process.argv.slice(2);
const at = args.indexOf('--dpr');
const dpr = at >= 0 ? Number(args.splice(at, 2)[1]) : 1;
if (args.length !== 3 || !(dpr > 0)) {
  process.stderr.write('usage: node probe/tools/ink-gate.ts <page.html> <scene.json> <screenshot.png> --dpr <n>\n');
  process.exit(2);
}

/** The bounds of the dark pixels of a cell, in CSS px. */
function raster(image: ReturnType<typeof decodePng>, cell: Box): Box | null {
  const [x0, y0, x1, y1] = cell.map((v) => Math.round(v * dpr));
  let box: Box | null = null;
  for (let y = y0; y < Math.min(y1, image.height); y++) {
    for (let x = x0; x < Math.min(x1, image.width); x++) {
      const o = (y * image.width + x) * image.channels;
      const luminance = 0.299 * image.data[o] + 0.587 * image.data[o + 1] + 0.114 * image.data[o + 2];
      if (luminance >= DARK) continue;
      box = box ? [Math.min(box[0], x), Math.min(box[1], y), Math.max(box[2], x + 1), Math.max(box[3], y + 1)] : [x, y, x + 1, y + 1];
    }
  }
  return box && (box.map((v) => v / dpr) as Box);
}

try {
  const [html, scene, image] = [readFileSync(args[0], 'utf8'), JSON.parse(readFileSync(args[1], 'utf8')), decodePng(readFileSync(args[2]))];
  const frames = new Map<string, any>(scene.frames.map((f: any) => [f.id, f]));
  const toPage = (frame: string | undefined, r: any): Box => {
    let pts = [[r.x0, r.y0], [r.x1, r.y0], [r.x1, r.y1], [r.x0, r.y1]];
    for (let f = frames.get(frame!); f && f.id !== scene.root_frame; f = frames.get(f.parent)) {
      const [a, b, c, d, e, g] = f.transform;
      pts = pts.map(([x, y]) => [a * x + c * y + e, b * x + d * y + g]);
    }
    const xs = pts.map((p) => p[0]), ys = pts.map((p) => p[1]);
    return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
  };
  const cells = html.split('<div class="cell"').slice(1);
  let failures = 0, worst = 0;
  const scripts = { Arab: 0, Latn: 0 };
  cells.forEach((cell, i) => {
    const marked = /id="([^"]+)"[^>]*data-ink="(known|unknown)"/.exec(cell);
    if (!marked) throw new Error(`cell ${i} marks no text with data-ink`);
    const [, id, want] = marked;
    const element = scene.elements.find((e: any) => e.id === `#${id}`);
    const right = CELL.columns * CELL.width - (i % CELL.columns) * CELL.width; // the page is right to left
    const top = Math.floor(i / CELL.columns) * CELL.height;
    const drawn = raster(image, [right - CELL.width, top, right, top + CELL.height]);
    const ink = element?.geometry.ink;
    let said: string, ok: boolean;
    if (!element) [said, ok] = ['is not in the scene', false];
    else if (!drawn) [said, ok] = ['draws nothing in its cell', false];
    else if (ink && 'rect' in ink) {
      const box = toPage(element.frame, ink.rect);
      const off = Math.max(...box.map((v, k) => Math.abs(v - drawn[k])));
      worst = want === 'known' ? Math.max(worst, off) : worst;
      ok = want === 'known' && off <= TOLERANCE;
      said = `ink ${off.toFixed(2)} px from the raster at most`;
    } else [said, ok] = [`ink unknown (${ink?.unknown ?? 'absent'})`, want === 'unknown'];
    if (element && /\p{Script=Arabic}/u.test(element.text?.content ?? '')) scripts.Arab++; else scripts.Latn++;
    if (!ok) failures++;
    process.stdout.write(`${ok ? 'ok  ' : 'FAIL'} ${id}: ${said}; wanted ${want}\n`);
  });
  if (scripts.Arab < scripts.Latn) { failures++; process.stdout.write(`FAIL fewer Arabic texts (${scripts.Arab}) than Latin ones (${scripts.Latn})\n`); }
  process.stdout.write(`ink gate: ${cells.length} texts (${scripts.Arab} with Arabic), ${failures} failures; the ink given is within ${worst.toFixed(2)} px of the raster (tolerance ${TOLERANCE})\n`);
  process.exit(failures ? 1 : 0);
} catch (e) {
  process.stderr.write(`ink-gate: ${(e as Error).message}\n`);
  process.exit(2);
}
