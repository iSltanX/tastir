// Unit tests of the pure parts of the probe: no browser, no dependency. Run: node --test probe/test/
// (the browser-dependent checks are the hostile pages: conformance/probe-pages/run.test.ts)

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { OffsetError, assignLines, clusterRect, codepointToUtf16, exactBands, groupBands, lineBands, offsetMap, utf16ToCodepoint } from '../src/text.ts';
import { IDENTITY, apply, intersect, invert, isAxisAligned, mapRect, mulLinear, multiply, quadFrame, round6, sameLinear } from '../src/geometry.ts';
import { paintOrder } from '../src/paint-order.ts';
import type { PaintNode } from '../src/paint-order.ts';
import { dataUrlFonts, familyList, parseFontBytes, sha256Hex, synthesis, weightRange } from '../src/fonts.ts';
import type { FontInfo } from '../src/fonts.ts';
import { validate } from '../src/schema-validate.ts';

const HERE = dirname(fileURLToPath(import.meta.url));
const FONTS = join(HERE, '../../conformance/fonts');
const PAGE_FONTS = join(HERE, '../../conformance/probe-pages/fonts');

describe('text offsets (UTF-16 to code points, ADR-0006)', () => {
  it('counts a surrogate pair as one code point and refuses to land inside it', () => {
    const data = 'A𝒳B 😀 ج'; // 𝒳 is U+1D4B3 and 😀 is U+1F600: two UTF-16 units each
    const m = offsetMap(data);
    assert.equal(data.length, 9);
    assert.equal(m.length, 7);
    assert.deepEqual(m.utf16, [0, 1, 3, 4, 5, 7, 8, 9]);
    assert.equal(utf16ToCodepoint(m, 3), 2);
    assert.equal(utf16ToCodepoint(m, 9), 7);
    assert.throws(() => utf16ToCodepoint(m, 2), OffsetError); // inside 𝒳
    assert.throws(() => utf16ToCodepoint(m, 6), OffsetError); // inside 😀
    assert.equal(codepointToUtf16(m, 5), 7);
    assert.throws(() => codepointToUtf16(m, 8), OffsetError);
  });
  it('round-trips every boundary, Arabic with marks and a ZWJ family included', () => {
    for (const data of ['مِيزَانٌ', 'a👨‍👩‍👧b', '', 'abc']) {
      const m = offsetMap(data);
      for (let cp = 0; cp <= m.length; cp++) assert.equal(utf16ToCodepoint(m, codepointToUtf16(m, cp)), cp);
      assert.equal(m.length, Array.from(data).length);
    }
  });
  it('a lone surrogate is one code point', () => {
    assert.equal(offsetMap('a\ud800b').length, 3);
  });
});

describe('lines from client rects', () => {
  const r = (x0: number, y0: number, x1: number, y1: number) => ({ x0, y0, x1, y1 });
  it('keeps mixed fonts of one line together and separates the next line', () => {
    // Arabic content area 22+9 high and Latin 21+6 high, same baseline; then the next line 37.4 lower.
    const bands = groupBands([r(100, 0, 150, 31), r(60, 1, 100, 28), r(0, 37.4, 40, 68.4)]);
    assert.equal(bands.length, 2);
    assert.equal(bands[0].fragments.length, 2);
    assert.deepEqual(bands[0].rect, r(60, 0, 150, 31));
  });
  it('does not merge adjacent lines whose leading is tighter than the content area', () => {
    const bands = groupBands([r(0, 0, 50, 30), r(0, 20, 50, 50)]); // 10 of 30 overlap
    assert.equal(bands.length, 2);
  });
  it('assigns clusters to lines in logical order; a cluster without a rect stays on the previous line', () => {
    const bands = groupBands([r(0, 0, 100, 20), r(0, 30, 100, 50)]);
    const lines = assignLines([
      { s: 0, e: 1, rect: r(0, 0, 10, 20) },
      { s: 1, e: 2, rect: null },
      { s: 2, e: 3, rect: r(0, 30, 10, 50) },
      { s: 3, e: 4, rect: null },
    ], bands);
    assert.deepEqual(lines, [0, 0, 1, 1]);
  });
  it('line indices never decrease, whatever the geometry says (a flipped frame must be mapped before grouping)', () => {
    const bands = groupBands([r(0, 0, 100, 20), r(0, 30, 100, 50)]);
    const lines = assignLines([{ s: 0, e: 1, rect: r(0, 30, 10, 50) }, { s: 1, e: 2, rect: r(0, 0, 10, 20) }], bands);
    assert.deepEqual(lines, [1, 1]);
  });
  it('exactBands merges rects with the same top and bottom and drops empty ones', () => {
    assert.deepEqual(exactBands([r(10, 0, 20, 5), r(0, 0, 10, 5), r(5, 0, 5, 0), r(0, 9, 3, 12)]), [[0, 5, 0, 20], [9, 12, 0, 3]]);
  });
});

describe('affine maps', () => {
  it('quadFrame recovers scale, rotation and flip from the quad and the CSS linear part, with the exact size', () => {
    const scale = quadFrame([100, 50, 460, 50, 460, 185, 100, 185], [1.5, 0, 0, 1.5])!;
    assert.deepEqual(scale.m.map(round6), [1.5, 0, 0, 1.5, 100, 50]);
    assert.deepEqual([scale.w, scale.h], [240, 90]);
    // A box 62.09375 wide (fractional: a browser's box model would say 62) at scale 1.
    assert.equal(quadFrame([16, 16, 78.09375, 16, 78.09375, 60, 16, 60], [1, 0, 0, 1])!.w, 62.09375);
    const rot = quadFrame([10, 0, 10, 20, -30, 20, -30, 0], [0, 1, -1, 0])!; // quarter turn: local (w,h) = (20,40)
    assert.deepEqual([rot.w, rot.h], [20, 40]);
    assert.deepEqual(apply(rot.m, { x: 20, y: 40 }), { x: -30, y: 20 });
    const flip = quadFrame([200, 0, 100, 0, 100, 50, 200, 50], [-1, 0, 0, 1])!;
    assert.deepEqual(flip.m.map(round6), [-1, 0, 0, 1, 200, 0]);
    assert.deepEqual([flip.w, flip.h], [100, 50]);
    assert.equal(quadFrame([0, 0, 100, 0, 90, 50, 0, 50], [1, 0, 0, 1]), null, 'a trapezoid is not an affine image of a rectangle');
    assert.equal(quadFrame([0, 0, 100, 0, 100, 50, 0, 50], [1, 2, 2, 4]), null, 'a singular transform has no frame');
    assert.deepEqual(mulLinear([2, 0, 0, 3], [0, 1, -1, 0]), [0, 3, -2, 0]); // rotate a quarter turn, then scale (2, 3)
  });
  it('inverse, composition and rectangles', () => {
    const m = [1.5, 0, 0, 2, 10, 20] as const;
    const inv = invert([...m])!;
    assert.deepEqual(multiply(inv, [...m]).map(round6), IDENTITY);
    assert.equal(invert([1, 2, 2, 4, 0, 0]), null, 'a singular map has no inverse');
    assert.deepEqual(mapRect([...m], { x0: 0, y0: 0, x1: 100, y1: 10 }), { x0: 10, y0: 20, x1: 160, y1: 40 });
    assert.deepEqual(mapRect([-1, 0, 0, 1, 200, 0], { x0: 100, y0: 0, x1: 150, y1: 10 }), { x0: 50, y0: 0, x1: 100, y1: 10 }, 'a flip yields an ordered rectangle');
    assert.ok(isAxisAligned([2, 0, 0, 3, 0, 0]) && isAxisAligned([0, 1, -1, 0, 0, 0]) && !isAxisAligned([0.8, 0.6, -0.6, 0.8, 0, 0]));
    assert.ok(sameLinear([1.000002, 0, 0, 0.999999, 5, 5], IDENTITY, 1e-4));
  });
  it('an empty intersection is a degenerate rectangle, never an inverted one', () => {
    const r = intersect({ x0: 0, y0: 0, x1: 10, y1: 10 }, { x0: 20, y0: 5, x1: 30, y1: 8 });
    assert.ok(r.x1 >= r.x0 && r.y1 >= r.y0);
    assert.equal(r.x1 - r.x0, 0);
  });
});

describe('paint order (CSS 2.1 Appendix E)', () => {
  const node = (index: number, parent: number, over: Partial<PaintNode> = {}): PaintNode => ({
    index, parent, display: 'block', position: 'static', zIndex: 'auto', float: 'none', parentDisplay: 'block', creates: null, hasText: false, ...over,
  });
  const root = (): PaintNode => node(0, -1, { creates: 'root' });
  it('negative z-index, then blocks, floats, inline text, positioned, then positive z-index', () => {
    const nodes = [
      root(),
      node(1, 0, { position: 'absolute', zIndex: '-1', creates: 'z-index' }), // negative
      node(2, 0), // block
      node(3, 0, { float: 'left' }), // float
      node(4, 0, { display: 'inline', hasText: true }), // inline with text
      node(5, 0, { position: 'absolute' }), // positioned, z auto
      node(6, 0, { position: 'absolute', zIndex: '2', creates: 'z-index' }),
      node(7, 0, { position: 'relative', zIndex: '1', creates: 'z-index' }),
    ];
    const { box, text } = paintOrder(nodes);
    const sequence = [1, 2, 3, 4, 5, 7, 6].map((i) => box[i]);
    assert.deepEqual(sequence, [...sequence].sort((a, b) => a - b));
    assert.ok(box[0] < box[1]);
    assert.ok(text[4]! > box[2], 'text paints after the block backgrounds');
  });
  it('tree order decides between equal z-index; opacity makes a stacking context at level 0', () => {
    const nodes = [root(), node(1, 0, { position: 'absolute' }), node(2, 0, { creates: 'opacity' }), node(3, 0, { position: 'absolute', zIndex: '0', creates: 'z-index' })];
    const { box } = paintOrder(nodes);
    assert.ok(box[1] < box[2] && box[2] < box[3]);
  });
  it('flex items paint like inline blocks, after the block boxes', () => {
    const nodes = [root(), node(1, 0, { display: 'flex' }), node(2, 1, { parentDisplay: 'flex' }), node(3, 0)];
    const { box } = paintOrder(nodes);
    assert.ok(box[3] < box[2], 'a following block paints before the flex item (inline-level content comes later)');
  });
  it('a nested stacking context keeps its descendants together', () => {
    const nodes = [root(), node(1, 0, { position: 'relative', zIndex: '1', creates: 'z-index' }), node(2, 1, { position: 'absolute', zIndex: '99', creates: 'z-index' }), node(3, 0, { position: 'relative', zIndex: '2', creates: 'z-index' })];
    const { box } = paintOrder(nodes);
    assert.ok(box[2] < box[3], 'z-index 99 inside a z-index 1 context stays below z-index 2');
  });
});

describe('font files', () => {
  const read = (p: string) => readFileSync(p);
  it('reads the identity of OpenType CFF, TrueType, WOFF and WOFF2 files', () => {
    const cases: [string, string, string, number, boolean][] = [
      [join(FONTS, 'IBMPlexSansArabic-Regular.otf'), 'IBMPlexSansArabic', 'sfnt', 1000, false],
      [join(FONTS, 'NotoSansArabic.ttf'), 'NotoSansArabic-Regular', 'sfnt', 1000, true], // a variable font: wght 100-900, wdth 62.5-100 (fontTools)
      [join(PAGE_FONTS, 'IBMPlexSans-Regular.woff'), 'IBMPlexSans', 'woff', 1000, false],
      [join(PAGE_FONTS, 'IBMPlexSansArabic-Regular.woff2'), 'IBMPlexSansArabic', 'woff2', 1000, false],
    ];
    for (const [path, ps, format, upm, variable] of cases) {
      const info = parseFontBytes(read(path));
      assert.equal(info.postscriptName, ps, path);
      assert.equal(info.format, format, path);
      assert.equal(info.unitsPerEm, upm, path);
      assert.equal(info.variable, variable, path);
      assert.ok(info.weightClass !== null);
    }
  });
  it('the bundled fonts keep the hashes recorded in conformance/fonts/README.md', () => {
    assert.equal(sha256Hex(read(join(FONTS, 'IBMPlexSansArabic-Regular.otf'))), '43e49963739117096e589ab50e776535d8028fd10a1cd716320616c15168f60e');
    assert.equal(sha256Hex(read(join(FONTS, 'NotoSansArabic.ttf'))), '930b71f4cb4ae3eebe1efccbd5eecda5dd0c7de642af3f62c838bbdeac7afc18');
  });
  it('garbage and truncated files are unknown, never an exception', () => {
    assert.equal(parseFontBytes(Buffer.from('not a font at all')).format, 'unknown');
    assert.equal(parseFontBytes(read(join(FONTS, 'NotoSansArabic.ttf')).subarray(0, 30)).postscriptName, null);
    assert.equal(parseFontBytes(Buffer.alloc(0)).format, 'unknown');
  });
  it('selects the face of a collection by PostScript name', { skip: !existsSync('/System/Library/Fonts/Helvetica.ttc') }, () => {
    const buf = read('/System/Library/Fonts/Helvetica.ttc');
    const first = parseFontBytes(buf);
    assert.equal(first.collection, true);
    const bold = parseFontBytes(buf, 'Helvetica-Bold');
    assert.equal(bold.postscriptName, 'Helvetica-Bold');
    assert.ok(bold.faceIndex !== null && bold.faceIndex > 0);
  });
  it('finds the data: fonts of an @font-face src', () => {
    const bytes = Buffer.from('hello');
    const src = `url("data:font/otf;base64,${bytes.toString('base64')}") format("opentype"), url(data:font/woff;charset=x,%68%69)`;
    const found = dataUrlFonts(src);
    assert.equal(found.length, 2);
    assert.deepEqual(found[0].bytes, bytes);
    assert.equal(found[1].bytes.toString('latin1'), 'hi');
  });
});

describe('the fragment schema validator', () => {
  const schema = JSON.parse(readFileSync(join(HERE, '../fragment.schema.json'), 'utf8'));
  it('is itself consistent: every $ref resolves', () => {
    const refs: string[] = [];
    JSON.stringify(schema, (k, v) => { if (k === '$ref') refs.push(v); return v; });
    assert.ok(refs.length > 20);
    for (const ref of refs) {
      let cur: any = schema;
      for (const part of ref.slice(2).split('/')) cur = cur?.[part];
      assert.ok(cur, `unresolved ${ref}`);
    }
  });
  it('rejects what the format forbids: a missing field, a stray field, a null where a value or an unknown belongs', () => {
    const rect = schema.$defs.Rect;
    assert.deepEqual(validate({ ...schema, ...rect }, { x0: 0, y0: 0, x1: 1, y1: 1 }), []);
    assert.ok(validate({ ...schema, ...rect }, { x0: 0, y0: 0, x1: 1 }).some((e) => e.includes('missing "y1"')));
    assert.ok(validate({ ...schema, ...rect }, { x0: 0, y0: 0, x1: 1, y1: 1, z: 1 }).some((e) => e.includes('unexpected "z"')));
    const m = { $ref: '#/$defs/MeasuredNumber', $defs: schema.$defs };
    assert.deepEqual(validate(m, 3), []);
    assert.deepEqual(validate(m, { unknown: 'not-computed', detail: 'x' }), []);
    assert.notDeepEqual(validate(m, null), [], 'null is neither a number nor an unknown');
    assert.notDeepEqual(validate(m, { unknown: 'because' }), [], 'unknown reasons are an enumeration');
    assert.notDeepEqual(validate(m, { unknown: 7 }), []);
  });
  it('a document without the required parts is rejected', () => {
    assert.ok(validate(schema, { format: 'tastir.probe-fragment/0.1' }).length >= 6);
    assert.ok(validate(schema, { format: 'tastir.probe-fragment/0.2' }).some((e) => e.includes('expected "tastir.probe-fragment/0.1"')));
  });
});

describe('variable fonts: named instances (found by the M2 gate deck)', () => {
  it('reads the PostScript names of fvar named instances, so a face drawn at wght 700 resolves to its file', () => {
    const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
    const noto = parseFontBytes(readFileSync(join(root, 'conformance/fonts/NotoSansArabic.ttf')));
    assert.equal(noto.variable, true);
    assert.equal(noto.postscriptName, 'NotoSansArabic-Regular');
    assert.ok(noto.instancePostscriptNames.includes('NotoSansArabic-Bold'), noto.instancePostscriptNames.join(' '));
    const plex = parseFontBytes(readFileSync(join(root, 'conformance/fonts/IBMPlexSansArabic-Regular.otf')));
    assert.deepEqual(plex.instancePostscriptNames, []);
  });
});

describe('what the browser synthesises of a face', () => {
  // As Chromium 159 drew them (scripts/ink-gate.sh compares such texts with the raster).
  const file = (weightClass: number, over: Partial<FontInfo> = {}): FontInfo => ({
    format: 'sfnt', postscriptName: 'F', family: 'F', fullName: 'F', unitsPerEm: 1000, collection: false, faceIndex: null,
    weightClass, italic: false, instancePostscriptNames: [], variable: false, axes: {}, ...over,
  });
  const variable = file(400, { variable: true, axes: { wght: [100, 900] } });
  const ask = (weight: number, style = 'normal', synth = 'auto') => ({ weight, style, synthesisWeight: synth, synthesisStyle: synth });
  const rule = (weight: string, style = 'auto') => ({ weight, style });

  it('a bold: asked for, not declared, and not in the file', () => {
    const bold = (f: FontInfo, weight: number, declared: string, synth = 'auto') => synthesis(f, ask(weight, 'normal', synth), rule(declared), true).bold;
    assert.equal(bold(file(400), 700, 'auto'), true);
    assert.equal(bold(file(400), 600, 'auto'), true);
    assert.equal(bold(file(400), 500, 'auto'), false);
    assert.equal(bold(file(400), 700, '700'), false); // the rule says the file is the bold
    assert.equal(bold(file(700), 700, 'auto'), false);
    assert.equal(bold(file(700), 700, '400'), false); // a bold file is not emboldened again
    assert.equal(bold(file(400), 700, 'auto', 'none'), false);
    assert.equal(bold(variable, 900, 'auto'), false); // its axis reaches the weight
    assert.equal(bold(variable, 900, '100 900'), false);
    assert.equal(bold(variable, 900, '400'), true);
    assert.equal(bold(variable, 900, '100 500'), true);
    assert.equal(bold(variable, 900, '400 600'), false);
  });
  it('an italic: from 14 degrees, from an upright face', () => {
    const italic = (f: FontInfo, style: string, declared = 'auto', synth = 'auto') => synthesis(f, ask(400, style, synth), rule('auto', declared), true).italic;
    assert.equal(italic(file(400), 'italic'), true);
    assert.equal(italic(file(400), 'oblique 10deg'), false);
    assert.equal(italic(file(400), 'oblique 15deg'), true);
    assert.equal(italic(file(400), 'italic', 'italic'), false);
    assert.equal(italic(file(400, { italic: true }), 'italic'), false);
    assert.equal(italic(file(400), 'italic', 'auto', 'none'), false);
    assert.equal(italic(variable, 'italic'), true);
    assert.equal(italic(file(400, { variable: true, axes: { slnt: [-10, 0] } }), 'italic'), null);
  });
  it('a system font has what its file has; the instance of a variable one is the system\'s to choose', () => {
    assert.deepEqual(synthesis(file(400), ask(700, 'italic'), null, false), { bold: true, italic: true });
    assert.deepEqual(synthesis(variable, ask(700, 'italic'), null, false), { bold: null, italic: null });
  });
  it('reads descriptors, family lists and axes', () => {
    assert.deepEqual(weightRange('400 600'), [400, 600]);
    assert.deepEqual(weightRange('bold'), [700, 700]);
    assert.equal(weightRange('auto'), null);
    assert.deepEqual(familyList('"Noto Sans, Arabic", plex_ar, \'a b\', serif'), ['Noto Sans, Arabic', 'plex_ar', 'a b', 'serif']);
    const noto = parseFontBytes(readFileSync(join(FONTS, 'NotoSansArabic.ttf')));
    assert.deepEqual(noto.axes.wght, [100, 900]);
  });
});

describe('clusters and columns', () => {
  const r = (x0: number, y0: number, x1: number, y1: number) => ({ x0, y0, x1, y1 });
  it('a cluster at a line break is on one line, not across two', () => {
    // The space a line breaks at: no width, at the end of one line and at the start of the next.
    assert.deepEqual(clusterRect([r(50, 0, 50, 20), r(300, 20, 300, 40)]), r(50, 0, 50, 20));
    // The letter after a soft hyphen: its own rectangle is on the next line.
    assert.deepEqual(clusterRect([r(90, 0, 90, 20), r(0, 20, 12, 40)]), r(0, 20, 12, 40));
    assert.deepEqual(clusterRect([r(0, 0, 10, 20), r(10, 0, 20, 20)]), r(0, 0, 20, 20));
    assert.equal(clusterRect([]), null);
  });
  it('text that goes on above where it was is in another column', () => {
    const bands = lineBands([r(200, 0, 300, 20), r(200, 20, 300, 40), r(0, 0, 100, 20), r(0, 20, 100, 40)]);
    assert.deepEqual(bands.map((b) => b.rect), [r(200, 0, 300, 20), r(200, 20, 300, 40), r(0, 0, 100, 20), r(0, 20, 100, 40)]);
    const clusters = [r(280, 0, 300, 20), r(280, 20, 300, 40), r(80, 0, 100, 20), r(80, 20, 100, 40)];
    assert.deepEqual(assignLines(clusters.map((rect, i) => ({ s: i, e: i + 1, rect })), bands), [0, 1, 2, 3]);
  });
});
