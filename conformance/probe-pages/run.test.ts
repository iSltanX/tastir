// The hostile page suite of the browser probe (ADR-0004). Run: node --test conformance/probe-pages/
//
// For every page in expected/: (1) the fragment validates against probe/fragment.schema.json, (2) it equals the
// saved expectation within the tolerance the file declares and justifies, (3) the invariants hold that do not
// depend on the saved numbers (they come from CSS, from the font files and from Unicode), and for the two pages
// of the E4 and D2 faults (4) a deliberately faulty marker is rejected by the very same checks.

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtemp, readdir, readFile, stat } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { basename, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { probe } from '../../probe/src/probe.ts';
import { validate } from '../../probe/src/schema-validate.ts';
import { faceLabel, normalizedFaces, normalizedSegments } from './normalize.ts';

const HERE = dirname(fileURLToPath(import.meta.url));
const schema = JSON.parse(await readFile(join(HERE, '../../probe/fragment.schema.json'), 'utf8'));
const files = (await readdir(join(HERE, 'expected'))).filter((f) => f.endsWith('.json')).sort();

type Tol = { value: number; unit: string; reason: string };
type Json = any;

const cache = new Map<string, Promise<Json>>();
function run(file: string, expected: Json, extra: { naive?: boolean; fontsDir?: string } = {}): Promise<Json> {
  const key = `${file}|${extra.naive ? 'naive' : ''}|${extra.fontsDir ?? ''}`;
  if (!cache.has(key)) {
    cache.set(key, probe({
      source: join(HERE, file), viewport: expected.viewport, deviceScaleFactor: expected.device_pixel_ratio,
      systemFonts: !!expected.machine_dependent, naiveMarker: extra.naive, fontsDir: extra.fontsDir,
    }).then((r) => r.fragment as Json));
  }
  return cache.get(key)!;
}

const near = (a: number, b: number, tol: number) => Math.abs(a - b) <= tol;
const byId = (f: Json, id: string) => {
  const e = f.elements.find((x: Json) => x.id === id);
  assert.ok(e, `element ${id} is missing from the fragment`);
  return e;
};
const cpLength = (s: string) => Array.from(s).length;

function rectEq(actual: Json, expected: Json, tol: number, what: string) {
  if (expected === null) { assert.equal(actual, null, `${what}: expected null`); return; }
  assert.ok(actual && typeof actual.x0 === 'number', `${what}: expected a rectangle, got ${JSON.stringify(actual)}`);
  for (const k of ['x0', 'y0', 'x1', 'y1']) assert.ok(near(actual[k], expected[k], tol), `${what}.${k}: ${actual[k]} vs expected ${expected[k]} (tolerance ${tol})`);
}

/** PostScript name of a face (for the ascent rule, which only applies to web fonts whose metrics we know). */
function faceName(f: Json, id: any): any {
  return typeof id === 'string' ? f.fonts.find((x: Json) => x.id === id).postscript_name : id;
}
void faceLabel;

// ---------------------------------------------------------------- (2) the saved expectation

function compareExpected(f: Json, exp: Json) {
  const tl = (exp.tolerance.layout as Tol).value, tb = (exp.tolerance.baseline as Tol).value;
  assert.equal(f.adapter.engine, exp.engine, `the expectation was recorded with ${exp.engine}; this run used ${f.adapter.engine}`);
  if (exp.root_direction) assert.equal(f.page.direction, exp.root_direction, 'root direction');
  if (exp.frames) {
    assert.equal(f.frames.length, exp.frames.length, `frame count ${f.frames.map((x: Json) => x.id)}`);
    exp.frames.forEach((fr: Json, i: number) => {
      assert.equal(f.frames[i].id, fr.id);
      assert.equal(f.frames[i].parent, fr.parent);
      fr.transform.forEach((v: number, k: number) => assert.ok(near(f.frames[i].transform[k], v, tl), `frame ${fr.id} transform[${k}]: ${f.frames[i].transform[k]} vs ${v}`));
    });
  }
  if (exp.fonts) {
    assert.deepEqual(f.fonts.filter((x: Json) => x.custom).map((x: Json) => [x.postscript_name, x.custom, typeof x.sha256 === 'string' ? x.sha256 : null, x.format ?? null]),
      exp.fonts.map((x: Json) => [x.postscript_name, x.custom, x.sha256, x.format]), 'faces (PostScript name, custom, sha256, format)');
  }
  for (const [id, want] of Object.entries<Json>(exp.elements)) {
    const e = byId(f, id);
    assert.equal(e.tag, want.tag, `${id} tag`);
    assert.equal(e.direction, want.direction, `${id} direction`);
    if (want.frame) assert.equal(e.frame, want.frame, `${id} frame`);
    // Text drawn partly with system fallback fonts has operating-system dependent widths and heights: its numbers are
    // not part of the saved expectation (their structure, ranges and faces are).
    const systemGeometry = (want.text?.nodes ?? []).some((wn: Json) => wn.faces.some((x: Json) => x.postscript_name === '<system>'));
    if (want.layout && !systemGeometry) rectEq(e.geometry.layout.rect, want.layout, tl, `${id}.layout`);
    if (want.paint_order !== undefined) assert.equal(e.paint_order, want.paint_order, `${id} paint_order`);
    if (want.paint_order_text !== undefined) assert.equal(e.paint_order_text, want.paint_order_text, `${id} paint_order_text`);
    if (want.stacking_context !== undefined) assert.equal(e.stacking_context, want.stacking_context, `${id} stacking_context`);
    if (want.clip !== undefined) rectEq(e.clip, want.clip, tl, `${id}.clip`);
    if (want.clip_by) assert.deepEqual(e.clip_by, want.clip_by, `${id} clip_by`);
    if (!want.text) { assert.equal(e.text, undefined, `${id} has text the expectation does not`); continue; }
    assert.equal(e.text.content, want.text.content, `${id} text`);
    assert.equal(e.text.nodes.length, want.text.nodes.length, `${id} text node count`);
    want.text.nodes.forEach((wn: Json, ni: number) => {
      const n = e.text.nodes[ni];
      const here = `${id} node ${ni}`;
      // Whether the browser shapes the node with the one before it (recorded since the <br> fix;
      // an older expectation without it does not compare it).
      if ('joins_previous' in wn) assert.equal(n.joins_previous, wn.joins_previous, `${here} joins_previous`);
      assert.deepEqual(normalizedFaces(f, n.faces), wn.faces, `${here} faces`);
      assert.deepEqual(normalizedSegments(f, n.segments), wn.segments, `${here} segments`);
      assert.equal(n.lines.length, wn.lines.length, `${here} line count`);
      wn.lines.forEach((wl: Json, li: number) => {
        const l = n.lines[li];
        assert.deepEqual([l.range.start, l.range.end], wl.range, `${here} line ${li} range`);
        if (!systemGeometry) rectEq(l.box, wl.box, tl, `${here} line ${li} box`);
        if (!systemGeometry) assert.equal(l.fragments.length, wl.fragments, `${here} line ${li} fragments`);
        if (systemGeometry) { /* baseline of a line with a fallback font: not recorded */ } else if (typeof wl.baseline === 'number') {
          assert.equal(typeof l.baseline, 'number', `${here} line ${li} baseline is ${JSON.stringify(l.baseline)}, expected ${wl.baseline}`);
          assert.ok(near(l.baseline, wl.baseline, tb), `${here} line ${li} baseline ${l.baseline} vs ${wl.baseline}`);
        } else {
          // An unknown is compared by its reason; the explanation text (offsets tried…) is for people.
          assert.equal(l.baseline?.unknown, wl.baseline.unknown, `${here} line ${li} baseline ${JSON.stringify(l.baseline)}`);
          assert.ok(typeof l.baseline.detail === 'string' && l.baseline.detail.length > 0, `${here} line ${li}: an unknown carries its reason`);
        }
      });
      assert.equal(n.clusters.length, wn.clusters.length, `${here} cluster count`);
      wn.clusters.forEach((wc: Json, ci: number) => {
        const c = n.clusters[ci];
        assert.deepEqual([c.range.start, c.range.end], wc.range, `${here} cluster ${ci} range`);
        assert.equal(c.line, wc.line, `${here} cluster ${ci} line`);
        if (systemGeometry) return;
        if (wc.x0 === null) assert.ok(c.rect.unknown, `${here} cluster ${ci} should have no rect`);
        else {
          assert.ok(near(c.rect.x0, wc.x0, tl) && near(c.rect.x1, wc.x1, tl), `${here} cluster ${ci} x ${c.rect.x0}..${c.rect.x1} vs ${wc.x0}..${wc.x1}`);
        }
      });
    });
  }
}

// ---------------------------------------------------------------- (3) invariants

type Violation = string;

/** Checks that hold on any fragment, from text, Unicode and CSS alone. */
function invariants(f: Json, exp: Json): Violation[] {
  const v: Violation[] = [];
  const tl = (exp.tolerance.layout as Tol).value, tb = (exp.tolerance.baseline as Tol).value;
  const ids = new Set<string>();
  for (const e of f.elements) {
    if (ids.has(e.id)) v.push(`duplicate id ${e.id}`);
    ids.add(e.id);
    if (!e.anchor.unique) v.push(`anchor of ${e.id} is not unique`);
    if (e.parent !== null && !ids.has(e.parent)) v.push(`parent ${e.parent} of ${e.id} does not precede it`);
    if (!e.text) continue;
    const content = e.text.content as string;
    let cursor = 0;
    for (const n of e.text.nodes) {
      const here = `${e.id}[${n.child_index}]`;
      const len = cpLength(n.content);
      if (n.range.start !== cursor || n.range.end !== cursor + len) v.push(`${here}: node range ${n.range.start}..${n.range.end} is not ${cursor}..${cursor + len} (code points)`);
      const base = n.range.start;
      cursor = n.range.end;
      if (n.range.unit !== 'codepoint') v.push(`${here}: unit ${n.range.unit}`);
      // clusters tile the node and sit on code point boundaries
      if (Array.isArray(n.clusters)) {
        let at = base;
        n.clusters.forEach((c: Json, i: number) => {
          if (c.range.start !== at) v.push(`${here}: cluster ${i} starts at ${c.range.start}, expected ${at}`);
          if (!(c.range.end > c.range.start)) v.push(`${here}: cluster ${i} is empty`);
          at = c.range.end;
        });
        if (at !== base + len) v.push(`${here}: clusters end at ${at}, node ends at ${base + len}`);
      }
      // lines partition the node, and contain their clusters and their baseline
      if (Array.isArray(n.lines)) {
        let at = base;
        n.lines.forEach((l: Json, li: number) => {
          if (l.range.start !== at) v.push(`${here}: line ${li} starts at ${l.range.start}, expected ${at}`);
          at = l.range.end;
          const clusters = (n.clusters as Json[]).filter((c) => c.line === li);
          const cps = Array.from(n.content as string);
          for (const c of clusters) {
            // A trailing space at a wrap hangs outside the line's text rects: the browser still gives it a cluster rect.
            const hanging = /^\s+$/.test(cps.slice(c.range.start - base, c.range.end - base).join(''));
            if (c.range.start < l.range.start || c.range.end > l.range.end) v.push(`${here}: cluster ${c.range.start} claims line ${li} outside its range`);
            if (!hanging && c.rect.x0 !== undefined && c.rect.x1 - c.rect.x0 > 0 && (c.rect.x0 < l.box.x0 - tl || c.rect.x1 > l.box.x1 + tl || c.rect.y0 < l.box.y0 - tl || c.rect.y1 > l.box.y1 + tl)) v.push(`${here}: cluster ${c.range.start} lies outside the box of line ${li}`);
          }
          if (typeof l.baseline === 'number' && !(l.baseline >= l.box.y0 - tb && l.baseline <= l.box.y1 + tb)) v.push(`${here}: baseline ${l.baseline} of line ${li} is outside its box ${l.box.y0}..${l.box.y1}`);
          if (typeof l.baseline !== 'number' && !l.baseline.unknown) v.push(`${here}: baseline of line ${li} is neither a number nor an explicit unknown`);
        });
        if (at !== base + len) v.push(`${here}: lines end at ${at}, node ends at ${base + len}`);
      }
      // segments partition the node
      if (Array.isArray(n.segments)) {
        let at = base;
        for (const s of n.segments) { if (s.range.start !== at) v.push(`${here}: segment starts at ${s.range.start}, expected ${at}`); at = s.range.end; }
        if (at !== base + len) v.push(`${here}: segments end at ${at}, node ends at ${base + len}`);
      }
    }
    if (cursor !== cpLength(content)) v.push(`${e.id}: node ranges end at ${cursor}, content has ${cpLength(content)} code points`);
  }
  if (f.diagnostics.marker.restored !== true) v.push(`the page was not restored: ${f.diagnostics.marker.detail}`);
  if (!exp.machine_dependent && f.diagnostics.warnings.length) v.push(`warnings: ${f.diagnostics.warnings.join(' | ')}`);
  return v;
}

/** The baseline rule that does not depend on the marker at all. */
function baselineFromMetrics(f: Json, exp: Json): Violation[] {
  const v: Violation[] = [];
  const asc = exp.independent?.baseline_from_font_metrics?.ascent;
  if (!asc) return v;
  const tb = (exp.tolerance.baseline as Tol).value;
  for (const [id] of Object.entries(exp.elements)) {
    const e = byId(f, id);
    if (!e.text) continue;
    if (exp.expects_unknown_baseline?.includes(id)) continue; // its baseline is an explicit unknown by design (checked in pageInvariants)
    const size = parseFloat(e.computed['font-size']);
    for (const n of e.text.nodes) {
      if (typeof n.font !== 'string' || !Array.isArray(n.lines)) continue;
      const ps = faceName(f, n.font);
      const a = asc[ps];
      if (!a) continue;
      const want = Math.round((a.units * size) / a.units_per_em);
      n.lines.forEach((l: Json, li: number) => {
        if (typeof l.baseline !== 'number') { v.push(`${id} line ${li}: baseline is ${JSON.stringify(l.baseline)}, the metrics say ${l.box.y0 + want}`); return; }
        const got = l.baseline - l.box.y0;
        if (!near(got, want, tb)) v.push(`${id} line ${li}: baseline − line top = ${got}, ascent rule (${a.units}/${a.units_per_em} × ${size}px, rounded) says ${want}`);
      });
    }
  }
  return v;
}

function pageInvariants(f: Json, exp: Json, tag: string): Violation[] {
  const v: Violation[] = [];
  const tl = (exp.tolerance.layout as Tol).value, tb = (exp.tolerance.baseline as Tol).value;
  const names: string[] = exp.invariants ?? [];
  if (names.includes('all')) v.push(...invariants(f, exp), ...baselineFromMetrics(f, exp));
  if (names.includes('partition')) v.push(...invariants(f, exp));
  if (exp.code_points) {
    for (const [id, n] of Object.entries<number>(exp.code_points)) {
      const e = byId(f, id);
      const len = e.text.nodes[0].range.end;
      const utf16 = e.text.content.length;
      if (len !== n) v.push(`${id}: ${len} code points reported, Unicode says ${n}`);
      if (utf16 === len) v.push(`${id}: the text has no astral character; the page does not test UTF-16`);
      for (const c of e.text.nodes[0].clusters) if (c.range.end > n) v.push(`${id}: cluster ends at ${c.range.end}, beyond the ${n} code points`);
    }
  }
  if (exp.line_pitch) {
    for (const id of exp.line_pitch.selectors) {
      const e = byId(f, id);
      const lh = parseFloat(e.computed['line-height']);
      const lines = e.text.nodes[0].lines;
      for (let i = 1; i < lines.length; i++) {
        const d = lines[i].baseline - lines[i - 1].baseline;
        if (!near(d, lh, tb + 0.02)) v.push(`${id}: baselines of lines ${i - 1} and ${i} are ${d} apart, line-height is ${lh}`);
      }
    }
  }
  if (names.includes('letter-spacing-widens-clusters')) {
    const a = byId(f, '#la-0').text.nodes[0].clusters, b = byId(f, '#la-4').text.nodes[0].clusters;
    a.forEach((c: Json, i: number) => {
      const wa = c.rect.x1 - c.rect.x0, wb = b[i].rect.x1 - b[i].rect.x0;
      if (!near(wb - wa, 4, tl + 0.02)) v.push(`cluster ${i}: letter-spacing 4px widened it by ${wb - wa}`);
    });
    const spacing = byId(f, '#la-4').computed['letter-spacing'];
    if (spacing !== '4px') v.push(`computed letter-spacing is ${spacing}`);
  }
  if (exp.baseline_order) {
    const bl = (id: string) => byId(f, id).text.nodes[0].lines[0].baseline;
    const o = exp.baseline_order;
    if (!(bl(o.above) < bl(o.line))) v.push(`${o.above} (${bl(o.above)}) should sit above the line baseline ${bl(o.line)}`);
    if (!(bl(o.below) > bl(o.line))) v.push(`${o.below} (${bl(o.below)}) should sit below the line baseline ${bl(o.line)}`);
  }
  if (exp.paint_order_sequence) {
    const seq = exp.paint_order_sequence.map((id: string) => byId(f, id).paint_order);
    for (let i = 1; i < seq.length; i++) if (!(seq[i] > seq[i - 1])) v.push(`paint order: ${exp.paint_order_sequence[i - 1]} (${seq[i - 1]}) should paint before ${exp.paint_order_sequence[i]} (${seq[i]})`);
  }
  if (exp.expects_unknown_baseline) {
    for (const id of Object.keys(exp.elements)) {
      const e = byId(f, id);
      if (!e.text) continue;
      const b = e.text.nodes[0].lines[0].baseline;
      const should = exp.expects_unknown_baseline.includes(id);
      if (should && !(typeof b === 'object' && b.unknown === 'adapter-perturbed' && b.detail)) v.push(`${id}: baseline should be an explicit unknown with a reason, got ${JSON.stringify(b)}`);
      if (!should && typeof b !== 'number') v.push(`${id}: baseline should be known, got ${JSON.stringify(b)}`);
    }
  }
  if (names.includes('structure')) {
    for (const x of f.fonts) {
      if (x.file.kind === 'system') { if (typeof x.sha256 !== 'string' && !x.sha256.unknown) v.push(`${x.postscript_name}: system face without hash or reason`); }
      else if (x.file.kind === 'unresolved') { if (!(x.sha256.unknown && x.sha256.detail)) v.push(`${x.postscript_name}: unresolved face without an explicit unknown and its reason`); }
      else v.push(`${x.postscript_name}: ${x.file.kind} face on a page with no @font-face`);
    }
  }
  void tag;
  return v;
}

// ---------------------------------------------------------------- (4) the transformed frame equals the untransformed page

async function referenceDiffs(f: Json, exp: Json): Promise<Violation[]> {
  const ref = await run(exp.equals_reference.page, exp);
  const tl = (exp.tolerance.layout as Tol).value, tb = (exp.tolerance.baseline as Tol).value;
  const out: Violation[] = [];
  const o = byId(ref, '#scaled').geometry.layout.rect; // the frame origin on the reference page
  for (const id of exp.equals_reference.selectors) {
    const a = byId(f, id), b = byId(ref, id);
    const shift = (r: Json) => ({ x0: r.x0 + (id === '#scaled' ? -o.x0 : -o.x0), y0: r.y0 - o.y0, x1: r.x1 - o.x0, y1: r.y1 - o.y0 });
    const cmp = (x: Json, y: Json, what: string, t = tl) => { for (const k of ['x0', 'y0', 'x1', 'y1']) if (!near(x[k], y[k], t)) out.push(`${id} ${what}.${k}: ${x[k]} in the frame, ${y[k]} on the reference page`); };
    cmp(a.geometry.layout.rect, shift(b.geometry.layout.rect), 'layout');
    if (!a.text) continue;
    a.text.nodes.forEach((n: Json, ni: number) => {
      const m = b.text.nodes[ni];
      n.lines.forEach((l: Json, li: number) => {
        cmp(l.box, shift(m.lines[li].box), `line ${li} box`);
        if (!near(l.baseline, m.lines[li].baseline - o.y0, tb)) out.push(`${id} line ${li} baseline: ${l.baseline} in the frame, ${m.lines[li].baseline - o.y0} on the reference page`);
      });
      n.clusters.forEach((c: Json, ci: number) => cmp(c.rect, shift(m.clusters[ci].rect), `cluster ${ci}`));
    });
  }
  return out;
}

// ---------------------------------------------------------------- the tests

for (const file of files) {
  const exp: Json = JSON.parse(await readFile(join(HERE, 'expected', file), 'utf8'));
  const name = basename(file, '.json');
  const skip = exp.machine_dependent && (process.env.TASTIR_PROBE_SKIP_SYSTEM_FONTS || !['darwin', 'linux'].includes(process.platform))
    ? 'system font resolution needs macOS or Linux (set by TASTIR_PROBE_SKIP_SYSTEM_FONTS or the platform)' : false;

  describe(`probe page ${name}`, { skip }, () => {
    it('declares tolerances with a reason, and says what it is for', () => {
      assert.ok(exp.purpose && exp.provenance, 'purpose and provenance are required');
      for (const [k, t] of Object.entries<Tol>(exp.tolerance)) assert.ok(t.value > 0 && t.unit && t.reason.length > 20, `tolerance ${k} needs a value, a unit and a reason`);
    });

    it('the fragment validates against fragment.schema.json', async () => {
      const f = await run(exp.page, exp);
      assert.deepEqual(validate(schema, f).slice(0, 10), []);
    });

    if (!exp.machine_dependent) {
      it('equals the saved expectation', async () => { compareExpected(await run(exp.page, exp), exp); });
    }

    it('satisfies the invariants that do not depend on the saved numbers', async () => {
      assert.deepEqual(pageInvariants(await run(exp.page, exp), exp, name), []);
    });

    if (exp.equals_reference) {
      it('inside the transformed frame, every value equals the untransformed reference page', async () => {
        assert.deepEqual(await referenceDiffs(await run(exp.page, exp), exp), []);
      });
    }

    if (exp.negative_control) {
      it('a probe with the faulty marker of E4 / D2 FAILS the same checks (the page is hostile)', async () => {
        const bad = await run(exp.page, exp, { naive: true });
        const violations = baselineFromMetrics(bad, exp);
        assert.ok(violations.length > 0, 'the faulty marker passed: this page does not catch the fault');
      });
    }
  });
}

describe('web font bytes', () => {
  it('the hash of each web font is that of the bytes (WOFF2, WOFF, data URL), and the bytes are saved under their hash', async () => {
    const exp = JSON.parse(await readFile(join(HERE, 'expected/webfonts.json'), 'utf8'));
    const dir = await mkdtemp(join(tmpdir(), 'tastir-probe-fonts-'));
    const f = await run(exp.page, exp, { fontsDir: dir });
    const html = await readFile(join(HERE, exp.page), 'utf8');
    const dataBytes = Buffer.from(/base64,([A-Za-z0-9+/=]+)/.exec(html)![1], 'base64');
    const want: Record<string, string> = {
      IBMPlexSansArabic: createHash('sha256').update(await readFile(join(HERE, 'fonts/IBMPlexSansArabic-Regular.woff2'))).digest('hex'),
      IBMPlexSans: createHash('sha256').update(await readFile(join(HERE, 'fonts/IBMPlexSans-Regular.woff'))).digest('hex'),
      ProbeDataSubset: createHash('sha256').update(dataBytes).digest('hex'),
    };
    const formats: Record<string, string> = { IBMPlexSansArabic: 'woff2', IBMPlexSans: 'woff', ProbeDataSubset: 'sfnt' };
    for (const x of f.fonts) {
      assert.equal(x.sha256, want[x.postscript_name], `${x.postscript_name} hash`);
      assert.equal(x.format, formats[x.postscript_name], `${x.postscript_name} format`);
      assert.equal(x.units_per_em, 1000);
      assert.ok((await stat(join(dir, x.bytes_path))).size === x.byte_length, `${x.bytes_path} is saved`);
      assert.equal(createHash('sha256').update(await readFile(join(dir, x.bytes_path))).digest('hex'), x.sha256);
    }
    assert.equal(f.fonts.length, 3);
  });
});

describe('web fonts through <base> (MR, PR.1)', () => {
  const opts = { viewport: { width: 800, height: 200 }, device_pixel_ratio: 1 };
  const disk = async (f: string) => createHash('sha256').update(await readFile(join(HERE, 'fonts', f))).digest('hex');

  it('a base before the style sheet: the bytes fetched through it are recorded, with their hash', async () => {
    const dir = await mkdtemp(join(tmpdir(), 'tastir-probe-base-'));
    const f = await run('pages/base-fonts.html', opts, { fontsDir: dir });
    assert.deepEqual(validate(schema, f).slice(0, 10), []);
    const want: Record<string, string> = {
      IBMPlexSansArabic: await disk('IBMPlexSansArabic-Regular.woff2'),
      IBMPlexSans: await disk('IBMPlexSans-Regular.woff'),
    };
    assert.deepEqual(f.fonts.map((x: Json) => x.postscript_name).sort(), Object.keys(want).sort());
    for (const x of f.fonts) {
      assert.equal(x.file.kind, 'web', `${x.postscript_name}: ${JSON.stringify(x.file)}`);
      assert.match(x.file.uri, /\/conformance\/probe-pages\/fonts\//, 'fetched through the base, from fonts/');
      assert.equal(x.sha256, want[x.postscript_name], `${x.postscript_name} hash`);
      assert.equal(createHash('sha256').update(await readFile(join(dir, x.bytes_path))).digest('hex'), x.sha256);
    }
    assert.deepEqual(f.diagnostics.warnings ?? [], []);
  });

  it('a base after the style sheet: the browser does not load the faces, and the probe says so', async () => {
    const f = await run('pages/base-late.html', opts);
    assert.deepEqual(validate(schema, f).slice(0, 10), []);
    const warnings: string[] = f.diagnostics.warnings ?? [];
    for (const family of ['w1', 'w2']) {
      assert.ok(warnings.includes(`font face "${family}" has status "error"`), `${family}: ${JSON.stringify(warnings)}`);
    }
    for (const x of f.fonts) assert.notEqual(x.file.kind, 'web', `${x.postscript_name} claims a web file it did not load`);
  });
});

describe('boxes the page turns, scrolls, splits and scales', () => {
  const at = () => run('pages/boxes.html', { viewport: { width: 800, height: 600 }, device_pixel_ratio: 1 });
  const rectOf = (e: Json) => ['x0', 'y0', 'x1', 'y1'].map((k) => e.geometry.layout.rect[k]);
  const close = (a: number[], b: number[], what: string) => a.forEach((v, i) => assert.ok(near(v, b[i], 1e-3), `${what}: ${a} vs ${b}`));

  it('is a valid fragment, read at the origin of a page that scrolls smoothly on load', async () => {
    const f = await at();
    assert.deepEqual(validate(schema, f), []);
    assert.deepEqual(f.page.scroll, { x: 0, y: 0 });
    close(rectOf(byId(f, '#flat')), [40, 200, 240, 230], '#flat');
  });
  it('a child of a rotated box keeps its own size and place in it', async () => {
    const f = await at();
    const e = byId(f, '#inside');
    assert.equal(e.frame, 'frame:#turned');
    close(rectOf(e), [10, 10, 110, 30], '#inside');
  });
  it('the text of an element without a box is read on it, beside the box that holds it', async () => {
    const f = await at();
    const e = byId(f, '#boxless');
    assert.equal(e.parent, '#flat');
    assert.equal(e.geometry.layout.unknown, 'not-computed');
    assert.equal(e.text.content.trim(), 'نص بلا صندوق');
    assert.equal(typeof e.text.nodes[0].lines[0].baseline, 'number');
    assert.equal(byId(f, '#bold').parent, '#flat');
  });
  it('the lines of two columns are apart, though at the same heights', async () => {
    const f = await at();
    const nodes = byId(f, '#columns').text.nodes;
    const lines = nodes.flatMap((n: Json) => n.lines.map((l: Json) => l.box));
    assert.equal(lines.length, 4);
    assert.ok(near(lines[0].y0, lines[2].y0, 1e-3) && near(lines[1].y0, lines[3].y0, 1e-3));
    // Right to left: the second column is the left one.
    assert.ok(lines[2].x1 <= lines[0].x0 && lines[3].x1 <= lines[1].x0, JSON.stringify(lines));
  });
  it('a box that clips on one axis has no edge on the other', async () => {
    const { clip, clip_by } = byId(await at(), '#tall');
    assert.deepEqual(clip_by, ['#one-axis']);
    assert.ok(near(clip.x0, 40, 1e-3) && near(clip.x1, 140, 1e-3), JSON.stringify(clip));
    assert.ok(clip.y0 < -1e6 && clip.y1 > 1e6, JSON.stringify(clip));
  });
  it('a clip inside a zoomed box is in the pixels of the page, as boxes are', async () => {
    const f = await at();
    close(rectOf(byId(f, '#zoomed')), [40, 680, 240, 760], '#zoomed');
    const e = byId(f, '#within');
    assert.equal(e.zoom, 2);
    close(['x0', 'y0', 'x1', 'y1'].map((k) => e.clip[k]), [50, 690, 230, 750], 'the padding box of #zoomed');
  });
  it('a text on a motion path or under a 3D transform has no lines in any frame', async () => {
    const f = await at();
    for (const id of ['#path', '#deep']) {
      const e = byId(f, id);
      assert.equal(e.geometry.layout.unknown, 'not-computed', id);
      assert.equal(e.text.nodes[0].lines.unknown, 'unsupported-by-adapter', id);
    }
  });
  it('a surrogate without its pair is the character the browser draws for it', async () => {
    const f = await at();
    const text = byId(f, '#lone').text;
    assert.equal(text.content, 'قبل \ufffd بعد');
    assert.equal(JSON.parse(JSON.stringify(f)).elements.length, f.elements.length);
  });
});

describe('Arabic is the benchmark (charter 5.4, rule 10)', () => {
  it('the pages with Arabic text are at least as many as the pages with Latin text', async () => {
    const pages = (await readdir(join(HERE, 'pages'))).filter((f) => f.endsWith('.html') && !f.endsWith('.ref.html'));
    let arabic = 0, latin = 0;
    for (const f of pages) {
      const html = await readFile(join(HERE, 'pages', f), 'utf8');
      const body = (html.split(/<body[^>]*>/)[1] ?? '').replace(/<[^>]*>/g, ' ');
      if (/[\u0600-\u06FF]/.test(body)) arabic++;
      if (/[A-Za-z]{3}/.test(body)) latin++;
    }
    assert.ok(pages.length >= 12, `${pages.length} pages`);
    assert.ok(arabic >= latin, `${arabic} Arabic pages against ${latin} Latin pages`);
  });
});
