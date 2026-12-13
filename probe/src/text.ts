// Text offsets and line reconstruction.
//
// The DOM counts UTF-16 code units; a scene counts Unicode scalar values (ADR-0006). The conversion is
// done here, once, and refuses to land inside a surrogate pair.

import type { Rect } from './geometry.ts';
import { union } from './geometry.ts';

export class OffsetError extends Error {}

export type OffsetMap = {
  /** utf16[i] = UTF-16 offset of code point i; utf16[length] = data.length. */
  utf16: number[];
  /** Number of code points. */
  length: number;
};

/** Code point boundaries of `data`. A lone surrogate counts as one code point (it is a scalar-value error upstream, not here). */
export function offsetMap(data: string): OffsetMap {
  const utf16: number[] = [];
  for (let i = 0; i < data.length; ) {
    utf16.push(i);
    const c = data.charCodeAt(i);
    const hi = c >= 0xd800 && c <= 0xdbff;
    const next = i + 1 < data.length ? data.charCodeAt(i + 1) : 0;
    i += hi && next >= 0xdc00 && next <= 0xdfff ? 2 : 1;
  }
  utf16.push(data.length);
  return { utf16, length: utf16.length - 1 };
}

/** UTF-16 offset to code point offset. Throws if the offset falls inside a surrogate pair. */
export function utf16ToCodepoint(map: OffsetMap, offset: number): number {
  let lo = 0, hi = map.length;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const v = map.utf16[mid];
    if (v === offset) return mid;
    if (v < offset) lo = mid + 1; else hi = mid - 1;
  }
  throw new OffsetError(`UTF-16 offset ${offset} falls inside a surrogate pair`);
}

export function codepointToUtf16(map: OffsetMap, offset: number): number {
  if (offset < 0 || offset > map.length) throw new OffsetError(`code point offset ${offset} out of range 0..${map.length}`);
  return map.utf16[offset];
}

export type Band = { rect: Rect; fragments: Rect[] };

/**
 * The rectangle of a cluster, from the client rects the browser gives for its range. At a line break it gives a
 * cluster two: one with no width where the previous line ends, and its own on the next (after a soft hyphen), or two
 * with no width (the space the line breaks at), the first where the text before it ends. A union of them would span
 * both lines.
 */
export function clusterRect(rects: Rect[]): Rect | null {
  const drawn = rects.filter((r) => r.x1 - r.x0 > 0);
  return drawn.length > 0 ? union(drawn) : (rects[0] ?? null);
}

/**
 * The lines of a text node, in order. The browser lists its client rects line by line; where the next one lies wholly
 * above the one before it the text went on in another column (or another fragment of its container), whose lines are
 * beside the previous ones, not on them.
 */
export function lineBands(rects: Rect[]): Band[] {
  const columns: Rect[][] = [[]];
  let last: Rect | null = null;
  for (const r of rects) {
    if (last && r.y1 <= last.y0) columns.push([]);
    columns[columns.length - 1].push(r);
    if (r.y1 - r.y0 > 0) last = r;
  }
  return columns.flatMap((c) => groupBands(c));
}

/**
 * Groups the client rects of a text node into lines. Two rects are on one line when their vertical
 * extents overlap by more than `minOverlap` of the shorter one: rects of mixed fonts on one line have
 * different heights (each font brings its own ascent and descent) but overlap almost entirely, while
 * adjacent lines overlap only through their leading.
 */
export function groupBands(rects: Rect[], minOverlap = 0.7): Band[] {
  const items = rects.filter((r) => r.x1 - r.x0 > 0 || r.y1 - r.y0 > 0).sort((a, b) => a.y0 - b.y0 || a.x0 - b.x0);
  const bands: { y0: number; y1: number; fragments: Rect[] }[] = [];
  for (const r of items) {
    const h = r.y1 - r.y0;
    let placed = false;
    for (const b of bands) {
      const ov = Math.min(b.y1, r.y1) - Math.max(b.y0, r.y0);
      const shorter = Math.min(b.y1 - b.y0, h);
      if (shorter <= 0 ? ov >= 0 : ov / shorter > minOverlap) {
        b.fragments.push(r);
        b.y0 = Math.min(b.y0, r.y0);
        b.y1 = Math.max(b.y1, r.y1);
        placed = true;
        break;
      }
    }
    if (!placed) bands.push({ y0: r.y0, y1: r.y1, fragments: [r] });
  }
  return bands
    .sort((a, b) => a.y0 - b.y0)
    .map((b) => ({ rect: union(b.fragments)!, fragments: b.fragments.sort((p, q) => p.x0 - q.x0) }));
}

/** Banding used to check that the marker left the lines of a text node unchanged: [top, bottom, left, right] per band, merged by identical top and bottom (the same function runs in the page). */
export function exactBands(rects: Rect[]): [number, number, number, number][] {
  const m = new Map<string, [number, number, number, number]>();
  for (const q of rects) {
    if (q.x1 - q.x0 === 0 && q.y1 - q.y0 === 0) continue;
    const k = q.y0.toFixed(3) + '|' + q.y1.toFixed(3);
    const cur = m.get(k);
    if (!cur) m.set(k, [q.y0, q.y1, q.x0, q.x1]);
    else { cur[2] = Math.min(cur[2], q.x0); cur[3] = Math.max(cur[3], q.x1); }
  }
  return Array.from(m.values()).sort((a, b) => a[0] - b[0] || a[2] - b[2]);
}

export type ClusterIn = { s: number; e: number; rect: Rect | null };

/**
 * Assigns each cluster (in logical order) to a line band and returns, per line, the first and last
 * cluster index. Line breaks happen in logical order, so line indices never decrease along the text;
 * a cluster without a rect (collapsed whitespace) stays with the line of the cluster before it.
 */
export function assignLines(clusters: ClusterIn[], bands: Band[]): number[] {
  const out: number[] = [];
  let prev = 0;
  for (const c of clusters) {
    let line = prev;
    if (c.rect && bands.length > 0) {
      let best = -1, bestOv = -Infinity;
      const cy = (c.rect.y0 + c.rect.y1) / 2;
      bands.forEach((b, i) => {
        const ov = Math.min(b.rect.y1, c.rect.y1) - Math.max(b.rect.y0, c.rect.y0);
        // Overlap decides, then the side (the lines of two columns are at the same heights); ties (and zero-height
        // rects) go to the band whose centre is nearest.
        const aside = Math.max(b.rect.x0 - c.rect!.x1, c.rect!.x0 - b.rect.x1, 0);
        const score = ov - aside * 1e-3 - Math.abs((b.rect.y0 + b.rect.y1) / 2 - cy) * 1e-6;
        if (score > bestOv) { bestOv = score; best = i; }
      });
      line = best;
    }
    line = Math.max(line, prev);
    out.push(line);
    prev = line;
  }
  return out;
}
