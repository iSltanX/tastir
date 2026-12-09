// Rectangles and affine maps. Matrices follow the scene format: [a, b, c, d, e, f] with
// x' = a·x + c·y + e and y' = b·x + d·y + f (frame to parent frame).

export type Rect = { x0: number; y0: number; x1: number; y1: number };
export type Point = { x: number; y: number };
export type Matrix = [number, number, number, number, number, number];

export const IDENTITY: Matrix = [1, 0, 0, 1, 0, 0];

/** Round to 1e-6: removes the noise of inverse maps without hiding anything a layout engine can express (1/64 px). */
export function round6(v: number): number {
  const r = Math.round(v * 1e6) / 1e6;
  return Object.is(r, -0) ? 0 : r;
}

export function rect(x0: number, y0: number, x1: number, y1: number): Rect {
  return { x0: round6(x0), y0: round6(y0), x1: round6(x1), y1: round6(y1) };
}

export function rectFromArray(a: readonly number[]): Rect {
  return { x0: a[0], y0: a[1], x1: a[2], y1: a[3] };
}

export function union(rs: Rect[]): Rect | null {
  if (rs.length === 0) return null;
  return {
    x0: Math.min(...rs.map((r) => r.x0)), y0: Math.min(...rs.map((r) => r.y0)),
    x1: Math.max(...rs.map((r) => r.x1)), y1: Math.max(...rs.map((r) => r.y1)),
  };
}

export function intersect(a: Rect, b: Rect): Rect {
  const x0 = Math.max(a.x0, b.x0), y0 = Math.max(a.y0, b.y0);
  const x1 = Math.min(a.x1, b.x1), y1 = Math.min(a.y1, b.y1);
  // An empty intersection is reported as a degenerate rectangle, never an inverted one.
  return { x0, y0, x1: Math.max(x0, x1), y1: Math.max(y0, y1) };
}

export function apply(m: Matrix, p: Point): Point {
  return { x: m[0] * p.x + m[2] * p.y + m[4], y: m[1] * p.x + m[3] * p.y + m[5] };
}

export function det(m: Matrix): number {
  return m[0] * m[3] - m[1] * m[2];
}

export function invert(m: Matrix): Matrix | null {
  const d = det(m);
  if (!Number.isFinite(d) || Math.abs(d) < 1e-12) return null;
  const a = m[3] / d, b = -m[1] / d, c = -m[2] / d, dd = m[0] / d;
  return [a, b, c, dd, -(a * m[4] + c * m[5]), -(b * m[4] + dd * m[5])];
}

/** a ∘ b: apply `b` first, then `a`. */
export function multiply(a: Matrix, b: Matrix): Matrix {
  return [
    a[0] * b[0] + a[2] * b[1], a[1] * b[0] + a[3] * b[1],
    a[0] * b[2] + a[2] * b[3], a[1] * b[2] + a[3] * b[3],
    a[0] * b[4] + a[2] * b[5] + a[4], a[1] * b[4] + a[3] * b[5] + a[5],
  ];
}

export function sameLinear(a: Matrix, b: Matrix, eps = 1e-6): boolean {
  return [0, 1, 2, 3].every((i) => Math.abs(a[i] - b[i]) <= eps);
}

/** Scale, flip and translate (also a quarter turn): maps axis-aligned rectangles to axis-aligned rectangles exactly. */
export function isAxisAligned(m: Matrix, eps = 1e-9): boolean {
  return (Math.abs(m[1]) < eps && Math.abs(m[2]) < eps) || (Math.abs(m[0]) < eps && Math.abs(m[3]) < eps);
}

export function mapRect(m: Matrix, r: Rect): Rect {
  const pts = [apply(m, { x: r.x0, y: r.y0 }), apply(m, { x: r.x1, y: r.y0 }), apply(m, { x: r.x1, y: r.y1 }), apply(m, { x: r.x0, y: r.y1 })];
  return rect(Math.min(...pts.map((p) => p.x)), Math.min(...pts.map((p) => p.y)), Math.max(...pts.map((p) => p.x)), Math.max(...pts.map((p) => p.y)));
}

export type Linear = [number, number, number, number];

/** Composition of linear parts: `outer` ∘ `inner` (apply `inner` first). */
export function mulLinear(outer: Linear, inner: Linear): Linear {
  return [
    outer[0] * inner[0] + outer[2] * inner[1], outer[1] * inner[0] + outer[3] * inner[1],
    outer[0] * inner[2] + outer[2] * inner[3], outer[1] * inner[2] + outer[3] * inner[3],
  ];
}

/**
 * The map from an element's local border box (origin at its top-left corner, unscaled CSS px) to the page, given
 * the linear part of its cumulative transform (known exactly from the CSS) and the quad the browser reports for
 * its border box (top-left, top-right, bottom-right, bottom-left corners, in page coordinates). The quad fixes the
 * translation and, through the linear part, the untransformed width and height (the box model of a browser rounds
 * them to integers, the quad does not). Null when the quad is not the image of a rectangle under that linear part
 * (a perspective projection, for example) or the linear part is singular.
 */
export function quadFrame(q: readonly number[], lin: Linear, eps = 0.02): { m: Matrix; w: number; h: number } | null {
  if (q.length < 8) return null;
  const [x0, y0, x1, y1, x2, y2, x3, y3] = q;
  const n0 = lin[0] * lin[0] + lin[1] * lin[1], n1 = lin[2] * lin[2] + lin[3] * lin[3];
  if (!(n0 > 1e-18) || !(n1 > 1e-18) || Math.abs(lin[0] * lin[3] - lin[1] * lin[2]) < 1e-12) return null;
  const w = ((x1 - x0) * lin[0] + (y1 - y0) * lin[1]) / n0;
  const h = ((x3 - x0) * lin[2] + (y3 - y0) * lin[3]) / n1;
  if (w < -eps || h < -eps) return null;
  const m: Matrix = [lin[0], lin[1], lin[2], lin[3], x0, y0];
  const p1 = apply(m, { x: w, y: 0 }), p3 = apply(m, { x: 0, y: h }), p2 = apply(m, { x: w, y: h });
  const bad = (p: Point, qx: number, qy: number) => Math.abs(p.x - qx) > eps || Math.abs(p.y - qy) > eps;
  if (bad(p1, x1, y1) || bad(p3, x3, y3) || bad(p2, x2, y2)) return null;
  return { m, w: Math.max(0, w), h: Math.max(0, h) };
}
