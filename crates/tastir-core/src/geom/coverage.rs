//! The area a nonzero fill paints (ADR-0024): the exact signed area of the outlines, less the ink
//! they count more than once.
//!
//! # Method
//!
//! Closed outlines give every point a winding number `w`, and a nonzero fill paints where
//! `w ≠ 0`. Green's theorem gives `∬ w dA` exactly ([`super::moments`]), but that integral counts
//! a point covered twice twice. Orient the winding so that the outlines' total signed area is not
//! negative (`v = s·w`, `s = ±1`). Then, for every integer `v`,
//!
//! ```text
//! [v ≠ 0] = v − e(v),   e(v) = v − [v ≠ 0],   so   painted = s·∬ w dA − ∬ e(v) dA.
//! ```
//!
//! `e` is zero where `v` is 0 or 1. The second term, the **excess**, lives only where ink overlaps
//! (`v ≥ 2`, counted `v − 1` times too many) or where a contour runs against the orientation
//! (`v < 0`, painted all the same: `e = v − 1`).
//!
//! The excess is measured on the outlines flattened into straight edges: each segment is cut
//! into `n` chords of equal parameter, `n = ⌈√(k·M / 4τ)⌉`, where `M` is the length of the
//! largest second difference of its control points and `k` is 1 for a quadratic, 3 for a cubic.
//! That bounds the distance from every chord to its curve by the tolerance `τ` (the chord error
//! of a curve is at most `h²/8 · max |B″|`, with `h = 1/n`). The flattened winding differs from
//! the true one only within `τ` of the curves, and where `v` goes from 0 to 1 the difference
//! changes nothing. So the error of the excess is at most `τ` times the length of the outlines
//! that bound the overlaps and the reversed contours, and outlines that never overlap have an
//! excess of exactly zero.
//!
//! The excess of the polygons is integrated exactly, band by band. Between two successive vertex
//! heights, and once the band is cut where two edges cross, the order of the crossings is fixed
//! and each crossing moves linearly with `y`. So the length where `e ≠ 0` is linear in `y`, and
//! its value at the middle of the band times the band's height is its integral.
//!
//! Only `+ − × ÷`, `sqrt` and `ceil` are used, and every sum runs in a fixed order. IEEE 754
//! rounds those identically on every target, so native and wasm32 answer byte for byte.

use kurbo::{BezPath, PathEl, Point};

/// A straight edge of a flattened outline, from `(x0, y0)` to `(x1, y1)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edge {
    /// Start, x.
    pub x0: f64,
    /// Start, y.
    pub y0: f64,
    /// End, x.
    pub x1: f64,
    /// End, y.
    pub y1: f64,
}

/// The most chords one segment is cut into. Font outlines never come near it (coordinates are
/// 16-bit); it bounds the work on a malformed path.
pub const MAX_CHORDS: f64 = 65536.0;

/// The number of chords that keeps every chord within `tolerance` of its curve, for a segment
/// whose largest second difference has length `m`, with `k` = 1 (quadratic) or 3 (cubic).
fn chords(k: f64, m: f64, tolerance: f64) -> usize {
    let n = (k * m / (4.0 * tolerance)).sqrt().ceil();
    // `NaN` (a non-finite coordinate) gives one chord: the area is NaN anyway.
    if n >= 1.0 {
        n.min(MAX_CHORDS) as usize
    } else {
        1
    }
}

fn length(x: f64, y: f64) -> f64 {
    (x * x + y * y).sqrt()
}

/// Every chord of `path` flattened within `tolerance` of its curves (see the module
/// documentation), in path order, horizontal ones included. Every contour is closed, an open one
/// by a straight line back to its start, as every fill does.
fn chords_of(path: &BezPath, tolerance: f64, mut emit: impl FnMut(Point, Point)) {
    let mut start: Option<Point> = None;
    let mut current: Option<Point> = None;
    let close =
        |current: Option<Point>, start: Option<Point>, emit: &mut dyn FnMut(Point, Point)| {
            if let (Some(c), Some(s)) = (current, start)
                && c != s
            {
                emit(c, s);
            }
        };
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                close(current, start, &mut emit);
                start = Some(p);
                current = Some(p);
            }
            PathEl::LineTo(p) => {
                if let Some(c) = current {
                    emit(c, p);
                    current = Some(p);
                }
            }
            PathEl::QuadTo(p1, p2) => {
                if let Some(p0) = current {
                    let m = length(p0.x - 2.0 * p1.x + p2.x, p0.y - 2.0 * p1.y + p2.y);
                    let n = chords(1.0, m, tolerance);
                    let mut prev = p0;
                    for k in 1..=n {
                        let q = if k == n {
                            p2
                        } else {
                            let t = k as f64 / n as f64;
                            let mt = 1.0 - t;
                            Point::new(
                                mt * mt * p0.x + 2.0 * mt * t * p1.x + t * t * p2.x,
                                mt * mt * p0.y + 2.0 * mt * t * p1.y + t * t * p2.y,
                            )
                        };
                        emit(prev, q);
                        prev = q;
                    }
                    current = Some(p2);
                }
            }
            PathEl::CurveTo(p1, p2, p3) => {
                if let Some(p0) = current {
                    let m = length(p0.x - 2.0 * p1.x + p2.x, p0.y - 2.0 * p1.y + p2.y)
                        .max(length(p1.x - 2.0 * p2.x + p3.x, p1.y - 2.0 * p2.y + p3.y));
                    let n = chords(3.0, m, tolerance);
                    let mut prev = p0;
                    for k in 1..=n {
                        let q = if k == n {
                            p3
                        } else {
                            let t = k as f64 / n as f64;
                            let mt = 1.0 - t;
                            let (a, b, c, d) =
                                (mt * mt * mt, 3.0 * mt * mt * t, 3.0 * mt * t * t, t * t * t);
                            Point::new(
                                a * p0.x + b * p1.x + c * p2.x + d * p3.x,
                                a * p0.y + b * p1.y + c * p2.y + d * p3.y,
                            )
                        };
                        emit(prev, q);
                        prev = q;
                    }
                    current = Some(p3);
                }
            }
            PathEl::ClosePath => {
                close(current, start, &mut emit);
                current = start;
            }
        }
    }
    close(current, start, &mut emit);
}

/// Append to `out` the edges of `path`, flattened within `tolerance` of its curves (see the module
/// documentation) and then translated by `(dx, dy)`. Every contour is closed. Horizontal edges are
/// left out: they cross no horizontal line.
pub fn flatten(path: &BezPath, dx: f64, dy: f64, tolerance: f64, out: &mut Vec<Edge>) {
    chords_of(path, tolerance, |a, b| {
        let (y0, y1) = (a.y + dy, b.y + dy);
        if y0 != y1 {
            out.push(Edge {
                x0: a.x + dx,
                y0,
                x1: b.x + dx,
                y1,
            });
        }
    });
}

/// An edge with its low end first, and the sign it adds to the winding of the points on its left
/// (+1 when it goes up).
#[derive(Debug, Clone, Copy)]
struct Span {
    ylo: f64,
    xlo: f64,
    yhi: f64,
    xhi: f64,
    dir: i32,
}

impl Span {
    /// Where the edge crosses the horizontal line at `y` (`ylo ≤ y ≤ yhi`), its ends exactly.
    fn x_at(&self, y: f64) -> f64 {
        if y == self.ylo {
            self.xlo
        } else if y == self.yhi {
            self.xhi
        } else {
            self.xlo + (self.xhi - self.xlo) * (y - self.ylo) / (self.yhi - self.ylo)
        }
    }
}

/// `∬ f(w) dA` over the plane, for the winding number `w` of the closed polygons the edges draw
/// (with `f(0) = 0`).
fn integrate(edges: &[Edge], f: impl Fn(i32) -> f64) -> f64 {
    let mut spans: Vec<Span> = edges
        .iter()
        .filter(|e| {
            e.y0 != e.y1
                && e.x0.is_finite()
                && e.y0.is_finite()
                && e.x1.is_finite()
                && e.y1.is_finite()
        })
        .map(|e| {
            if e.y0 < e.y1 {
                Span {
                    ylo: e.y0,
                    xlo: e.x0,
                    yhi: e.y1,
                    xhi: e.x1,
                    dir: 1,
                }
            } else {
                Span {
                    ylo: e.y1,
                    xlo: e.x1,
                    yhi: e.y0,
                    xhi: e.x0,
                    dir: -1,
                }
            }
        })
        .collect();
    if spans.len() < 2 {
        return 0.0;
    }
    spans.sort_by(|a, b| a.ylo.total_cmp(&b.ylo));
    let mut ys: Vec<f64> = spans.iter().flat_map(|s| [s.ylo, s.yhi]).collect();
    ys.sort_by(f64::total_cmp);
    ys.dedup();

    // The length of the band's line at `x`s (sorted, with their signs) where `f` is not zero,
    // times `f`: the winding of an interval is the sum of the signs to its right.
    let line = |xs: &[(f64, i32)]| -> f64 {
        let (mut w, mut len) = (0, 0.0);
        for j in (1..xs.len()).rev() {
            w += xs[j].1;
            let fw = f(w);
            if fw != 0.0 {
                len += fw * (xs[j].0 - xs[j - 1].0);
            }
        }
        len
    };

    let (mut total, mut next) = (0.0, 0);
    let mut active: Vec<usize> = Vec::new();
    let mut cross: Vec<(f64, f64, i32)> = Vec::new();
    let mut xs: Vec<(f64, i32)> = Vec::new();
    let mut cuts: Vec<f64> = Vec::new();
    for band in ys.windows(2) {
        let (y0, y1) = (band[0], band[1]);
        active.retain(|&i| spans[i].yhi > y0);
        while next < spans.len() && spans[next].ylo <= y0 {
            active.push(next);
            next += 1;
        }
        if active.len() < 2 {
            continue;
        }
        cross.clear();
        cross.extend(active.iter().map(|&i| {
            let s = &spans[i];
            (s.x_at(y0), s.x_at(y1), s.dir)
        }));
        cross.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        if cross.windows(2).all(|p| p[0].1 <= p[1].1) {
            // No two edges cross inside the band: the order holds, the middle is sorted too.
            xs.clear();
            xs.extend(cross.iter().map(|c| (0.5 * (c.0 + c.1), c.2)));
            total += line(&xs) * (y1 - y0);
            continue;
        }
        // Cut the band where edges cross, and integrate each piece at its middle.
        cuts.clear();
        for p in 0..cross.len() {
            for q in p + 1..cross.len() {
                if cross[q].1 < cross[p].1 {
                    let (d0, d1) = (cross[q].0 - cross[p].0, cross[q].1 - cross[p].1);
                    let yc = y0 + (y1 - y0) * d0 / (d0 - d1);
                    if y0 < yc && yc < y1 {
                        cuts.push(yc);
                    }
                }
            }
        }
        cuts.sort_by(f64::total_cmp);
        cuts.dedup();
        let mut a = y0;
        for &b in cuts.iter().chain(std::iter::once(&y1)) {
            let ym = 0.5 * (a + b);
            xs.clear();
            xs.extend(
                cross
                    .iter()
                    .map(|c| (c.0 + (c.1 - c.0) * (ym - y0) / (y1 - y0), c.2)),
            );
            xs.sort_by(|p, q| p.0.total_cmp(&q.0));
            total += line(&xs) * (b - a);
            a = b;
        }
    }
    total
}

/// The excess `∬ e(s·w) dA` of the closed polygons the edges draw, `e(v) = v − [v ≠ 0]`, for the
/// orientation `s` (+1 or −1): the ink a signed area counts more than once, less the reversed
/// ink it subtracts (see the module documentation). Zero when no two contours overlap and none
/// runs against the orientation.
pub fn excess(edges: &[Edge], orientation: i32) -> f64 {
    integrate(edges, |w| {
        let v = orientation * w;
        f64::from(v - i32::from(v != 0))
    })
}

/// The area a nonzero fill paints of `paths`, each translated by its offset: their exact signed
/// area, oriented, less the [`excess`] measured on them flattened within `tolerance`.
pub fn painted_area(paths: &[(&BezPath, f64, f64)], tolerance: f64) -> f64 {
    let signed: f64 = paths
        .iter()
        .map(|(p, _, _)| super::moments::path_moments(p).area)
        .sum();
    let orientation = if signed >= 0.0 { 1 } else { -1 };
    let mut edges = Vec::new();
    for (p, dx, dy) in paths {
        flatten(p, *dx, *dy, tolerance, &mut edges);
    }
    f64::from(orientation) * signed - excess(&edges, orientation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{Affine, Circle, ParamCurveNearest, Shape};

    fn polygon(pts: &[(f64, f64)]) -> BezPath {
        let mut p = BezPath::new();
        p.move_to(pts[0]);
        for &q in &pts[1..] {
            p.line_to(q);
        }
        p.close_path();
        p
    }

    fn edges_of(paths: &[&BezPath]) -> Vec<Edge> {
        let mut out = Vec::new();
        for p in paths {
            flatten(p, 0.0, 0.0, 0.01, &mut out);
        }
        out
    }

    fn square(x: f64, y: f64, side: f64) -> BezPath {
        polygon(&[(x, y), (x + side, y), (x + side, y + side), (x, y + side)])
    }

    #[test]
    fn one_contour_has_no_excess_and_paints_its_area() {
        let s = square(0.0, 0.0, 3.0);
        assert_eq!(excess(&edges_of(&[&s]), 1), 0.0);
        assert_eq!(painted_area(&[(&s, 0.0, 0.0)], 0.01), 9.0);
        // Clockwise: the orientation follows the area, the painted area does not change.
        let cw = s.reverse_subpaths();
        assert_eq!(painted_area(&[(&cw, 0.0, 0.0)], 0.01), 9.0);
    }

    #[test]
    fn overlap_is_counted_once() {
        // Two 4×4 squares overlapping in a 2×2 square, same winding.
        let (a, b) = (square(0.0, 0.0, 4.0), square(2.0, 2.0, 4.0));
        assert_eq!(excess(&edges_of(&[&a, &b]), 1), 4.0);
        assert_eq!(painted_area(&[(&a, 0.0, 0.0), (&b, 0.0, 0.0)], 0.01), 28.0);
        // The same square three times: covered thrice, painted once.
        assert_eq!(
            painted_area(&[(&a, 0.0, 0.0), (&a, 0.0, 0.0), (&a, 0.0, 0.0)], 0.01),
            16.0
        );
        // Translated by their offsets: apart, nothing overlaps.
        assert_eq!(painted_area(&[(&a, 0.0, 0.0), (&a, 4.0, 0.0)], 0.01), 32.0);
    }

    #[test]
    fn a_hole_stays_a_hole_and_a_reversed_contour_is_painted() {
        let outer = square(0.0, 0.0, 4.0);
        let hole = square(1.0, 1.0, 2.0).reverse_subpaths();
        assert_eq!(excess(&edges_of(&[&outer, &hole]), 1), 0.0);
        assert_eq!(
            painted_area(&[(&outer, 0.0, 0.0), (&hole, 0.0, 0.0)], 0.01),
            12.0
        );
        // A reversed square apart from the rest: subtracted by the signed area, painted by the fill.
        let apart = square(10.0, 0.0, 2.0).reverse_subpaths();
        assert_eq!(excess(&edges_of(&[&outer, &apart]), 1), -8.0);
        assert_eq!(
            painted_area(&[(&outer, 0.0, 0.0), (&apart, 0.0, 0.0)], 0.01),
            20.0
        );
        // A bowtie: its two lobes wind opposite ways, and both are painted.
        let bowtie = polygon(&[(0.0, 0.0), (2.0, 2.0), (2.0, 0.0), (0.0, 2.0)]);
        assert_eq!(painted_area(&[(&bowtie, 0.0, 0.0)], 0.01), 2.0);
    }

    #[test]
    fn edges_that_cross_inside_a_band_cut_it() {
        // Two triangles whose slanted edges cross at mid-height: their overlap is 4.
        let up = polygon(&[(0.0, 0.0), (4.0, 0.0), (2.0, 4.0)]);
        let down = polygon(&[(0.0, 4.0), (2.0, 0.0), (4.0, 4.0)]);
        assert_eq!(excess(&edges_of(&[&up, &down]), 1), 4.0);
        assert_eq!(
            painted_area(&[(&up, 0.0, 0.0), (&down, 0.0, 0.0)], 0.01),
            12.0
        );
    }

    /// A pseudo-random sequence (LCG), so the test is reproducible without a dependency.
    fn lcg(seed: &mut u64) -> f64 {
        *seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (*seed >> 11) as f64 / (1u64 << 53) as f64
    }

    #[test]
    fn the_winding_integral_is_the_signed_area() {
        // ∬ w dA is the shoelace area, for random polygons that cross themselves and each other.
        let mut seed = 7;
        for _ in 0..200 {
            let mut paths = Vec::new();
            for _ in 0..3 {
                let n = 3 + (lcg(&mut seed) * 6.0) as usize;
                let pts: Vec<(f64, f64)> = (0..n)
                    .map(|_| {
                        (
                            (lcg(&mut seed) * 100.0).round(),
                            (lcg(&mut seed) * 100.0).round(),
                        )
                    })
                    .collect();
                paths.push(polygon(&pts));
            }
            let refs: Vec<&BezPath> = paths.iter().collect();
            let edges = edges_of(&refs);
            let shoelace: f64 = paths
                .iter()
                .map(|p| crate::geom::moments::path_moments(p).area)
                .sum();
            let w = integrate(&edges, f64::from);
            assert!(
                (w - shoelace).abs() <= 1e-9 * shoelace.abs().max(1.0),
                "{w} {shoelace}"
            );
            // `[w ≠ 0] ≤ |w|`: the painted area is at most the area counted with multiplicity.
            let painted = integrate(&edges, |w| f64::from(i32::from(w != 0)));
            let multiple = integrate(&edges, |w| f64::from(w.abs()));
            assert!(
                painted >= 0.0 && painted <= multiple + 1e-9,
                "{painted} {multiple}"
            );
        }
    }

    #[test]
    fn the_flattening_error_is_bounded_by_the_tolerance_on_the_overlap() {
        // Two overlapping circles (kurbo's cubic approximation): their lens is the excess. The
        // exact signed area does not depend on the tolerance; the excess converges as it shrinks.
        let a = Circle::new((0.0, 0.0), 500.0).to_path(1e-9);
        let b = Affine::translate((400.0, 0.0)) * a.clone();
        let fine = painted_area(&[(&a, 0.0, 0.0), (&b, 0.0, 0.0)], 1e-5);
        // The lens is bounded by two arcs of about 1300 units each.
        for tolerance in [1.0, 0.1, 0.01] {
            let coarse = painted_area(&[(&a, 0.0, 0.0), (&b, 0.0, 0.0)], tolerance);
            assert!(
                (coarse - fine).abs() <= tolerance * 2.0 * 1300.0,
                "{tolerance}: {coarse} {fine}"
            );
        }
        // Against the closed form of a lens of two circles of radius r at distance d.
        let (r, d) = (500.0_f64, 400.0_f64);
        let lens = 2.0 * r * r * (d / (2.0 * r)).acos() - 0.5 * d * (4.0 * r * r - d * d).sqrt();
        let circle = std::f64::consts::PI * r * r;
        // kurbo's circle is a cubic approximation, closer than 1e-6 relative here.
        assert!(
            (fine - (2.0 * circle - lens)).abs() <= 1e-6 * circle,
            "{fine}"
        );
    }

    #[test]
    fn every_chord_is_within_the_tolerance() {
        let mut p = BezPath::new();
        p.move_to((0.0, 0.0));
        p.quad_to((300.0, 900.0), (600.0, 0.0));
        p.curve_to((700.0, -400.0), (-200.0, -700.0), (0.0, 0.0));
        for tolerance in [1.0, 0.1, 0.01] {
            let mut lines = Vec::new();
            chords_of(&p, tolerance, |a, b| lines.push(kurbo::Line::new(a, b)));
            for seg in p.segments() {
                // Every point of the curve is within the tolerance of some chord.
                for i in 0..=200 {
                    let q = kurbo::ParamCurve::eval(&seg, f64::from(i) / 200.0);
                    let near = lines
                        .iter()
                        .map(|l| l.nearest(q, 1e-12).distance_sq.sqrt())
                        .fold(f64::INFINITY, f64::min);
                    assert!(near <= tolerance * (1.0 + 1e-9), "{tolerance}: {near}");
                }
            }
        }
    }
}
