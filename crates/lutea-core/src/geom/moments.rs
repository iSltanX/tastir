//! Area moments of Bézier outlines by Green's theorem (charter §7, ADR-0005): the signed area, the
//! centroid (centre of mass of the enclosed region, which is not the centre of its bounding box)
//! and the second moments, computed exactly for lines, quadratic and cubic Béziers.
//!
//! # Method
//!
//! For a closed contour, Green's theorem turns each area integral into a contour integral:
//!
//! ```text
//! A   = ∮ x dy              ∬ x dA  = ½ ∮ x² dy         ∬ y dA  = −½ ∮ y² dx
//! ∬ x² dA = ⅓ ∮ x³ dy       ∬ y² dA = −⅓ ∮ y³ dx        ∬ xy dA = ½ ∮ x² y dy
//! ```
//!
//! On one segment `x(t)`, `y(t)` are polynomials of degree at most 3, so every integrand is a
//! polynomial of degree at most 11 in `t`. It is integrated exactly: the polynomials are kept in
//! Bernstein form, multiplied there (`B_i^n · B_j^m` is a combination of degree `n + m` basis
//! polynomials) and integrated by `∫₀¹ B_k^d dt = 1 / (d + 1)`. There is no flattening, no
//! subdivision and no sampling: the only error is floating-point rounding. Coordinates are
//! translated to the centre of the path's control box first, so a text line far from the origin
//! loses no precision to cancellation.
//!
//! This is an independent derivation. The Python oracle uses fontTools' `MomentsPen` (sympy
//! generated closed forms), and kurbo ships a `Moments` derived from the same fontTools code; the
//! tests below cross-check against kurbo's.
//!
//! # Conventions
//!
//! - **Sign.** The area is signed by the winding of the contour: `A = ∮ x dy` is **positive for a
//!   counter-clockwise contour in a y-up frame** (the usual mathematical orientation; in a y-down
//!   frame the same contour looks clockwise on screen). TrueType outer contours are clockwise in
//!   y-up font space, so their area is negative; CFF outer contours are counter-clockwise. The
//!   area of a path is the *sum* of its contours' signed areas: a hole drawn against the winding
//!   of its outer contour subtracts, a contour drawn over another with the same winding counts
//!   twice. That is the area of the winding-weighted region, not of the union (variable fonts
//!   with overlapping contours are measured as drawn).
//! - **Open contours** are closed implicitly by a straight line back to their start, as every
//!   fill does. A `MoveTo` starts a new contour. (A [`kurbo::BezPath`] always begins with a
//!   `MoveTo`; kurbo refuses to build one that does not.)
//! - **The centroid and covariance do not depend on the orientation**: both are ratios of
//!   quantities that change sign together. [`Covariance`] is the second *central* moment divided
//!   by the area, that is the covariance matrix of a point drawn uniformly from the region
//!   (units: length²). Mirroring the shape about a vertical axis keeps `xx` and `yy` and negates
//!   `xy`. Scaling by `k` multiplies the area and the covariance by `k²`.
//! - **A path of zero area** (a line, a bowtie whose lobes cancel, an empty path) has no centroid:
//!   `A = 0` makes `∬ x dA / A` undefined. It is reported as an explicit unknown
//!   (`NotApplicable`), never as a point at the origin. "Zero" means `|A| <= 1e-12 · d²`, where
//!   `d` is the diagonal of the box of the control points, which absorbs rounding noise (a
//!   collinear path has an area of the order of `1e-16 · d²`) and nothing larger. A non-finite
//!   coordinate gives a NaN area and the same unknown.

use kurbo::{BezPath, PathEl, Point as KPoint};

use crate::common::{Measured, Point, UnknownReason};

/// A path is of zero area when `|A| <= DEGENERATE_AREA · d²` (see the module documentation).
pub const DEGENERATE_AREA: f64 = 1e-12;

/// The centre of mass and the spread of the region a path encloses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Distribution {
    /// The centroid (centre of mass of the enclosed region), in the path's coordinates.
    pub centroid: Point,
    /// The second central moments divided by the area.
    pub covariance: Covariance,
}

/// Second central moments per unit area: `xx = ∬ (x − cx)² dA / A`, `yy` likewise, and
/// `xy = ∬ (x − cx)(y − cy) dA / A`. Units: length².
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Covariance {
    /// Spread along x.
    pub xx: f64,
    /// Spread along y.
    pub yy: f64,
    /// The cross term; its sign says which diagonal the region leans along.
    pub xy: f64,
}

/// The moments of a path.
#[derive(Debug, Clone, PartialEq)]
pub struct Moments {
    /// The signed area (see the sign convention in the module documentation).
    pub area: f64,
    /// Centroid and covariance, or an explicit unknown when the area is zero.
    pub distribution: Measured<Distribution>,
}

/// The moments of `path`.
pub fn path_moments(path: &BezPath) -> Moments {
    let elements = path.elements();
    let origin = control_box_center(elements);
    let diagonal = control_box_diagonal(elements);
    let shift = |p: KPoint| (p.x - origin.x, p.y - origin.y);

    let mut acc = Raw::default();
    let mut start: Option<(f64, f64)> = None;
    let mut current: Option<(f64, f64)> = None;
    for el in elements {
        match *el {
            PathEl::MoveTo(p) => {
                close(&mut acc, current, start);
                let p = shift(p);
                start = Some(p);
                current = Some(p);
            }
            PathEl::LineTo(p) => {
                if let Some(c) = current {
                    let p = shift(p);
                    acc.add(&[c, p]);
                    current = Some(p);
                }
            }
            PathEl::QuadTo(p1, p2) => {
                if let Some(c) = current {
                    let (p1, p2) = (shift(p1), shift(p2));
                    acc.add(&[c, p1, p2]);
                    current = Some(p2);
                }
            }
            PathEl::CurveTo(p1, p2, p3) => {
                if let Some(c) = current {
                    let (p1, p2, p3) = (shift(p1), shift(p2), shift(p3));
                    acc.add(&[c, p1, p2, p3]);
                    current = Some(p3);
                }
            }
            PathEl::ClosePath => {
                close(&mut acc, current, start);
                current = start;
            }
        }
    }
    close(&mut acc, current, start);

    let area = acc.area;
    // A non-finite coordinate gives a NaN area: no distribution either.
    if area.is_nan() || area.abs() <= DEGENERATE_AREA * diagonal * diagonal {
        return Moments {
            area,
            distribution: Measured::unknown(UnknownReason::NotApplicable),
        };
    }
    let (mx, my) = (acc.mx / area, acc.my / area);
    let covariance = Covariance {
        xx: acc.sxx / area - mx * mx,
        yy: acc.syy / area - my * my,
        xy: acc.sxy / area - mx * my,
    };
    Moments {
        area,
        distribution: Measured::Known(Distribution {
            centroid: Point {
                x: origin.x + mx,
                y: origin.y + my,
            },
            covariance,
        }),
    }
}

/// Close the open contour with a straight line back to its start.
fn close(acc: &mut Raw, current: Option<(f64, f64)>, start: Option<(f64, f64)>) {
    if let (Some(c), Some(s)) = (current, start)
        && c != s
    {
        acc.add(&[c, s]);
    }
}

fn control_points(elements: &[PathEl]) -> impl Iterator<Item = KPoint> + '_ {
    elements.iter().flat_map(|el| {
        let pts: [Option<KPoint>; 3] = match *el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => [Some(p), None, None],
            PathEl::QuadTo(a, b) => [Some(a), Some(b), None],
            PathEl::CurveTo(a, b, c) => [Some(a), Some(b), Some(c)],
            PathEl::ClosePath => [None, None, None],
        };
        pts.into_iter().flatten()
    })
}

fn control_box(elements: &[PathEl]) -> Option<(KPoint, KPoint)> {
    let mut it = control_points(elements);
    let first = it.next()?;
    Some(it.fold((first, first), |(lo, hi), p| {
        (
            KPoint::new(lo.x.min(p.x), lo.y.min(p.y)),
            KPoint::new(hi.x.max(p.x), hi.y.max(p.y)),
        )
    }))
}

fn control_box_center(elements: &[PathEl]) -> KPoint {
    match control_box(elements) {
        Some((lo, hi))
            if lo.x.is_finite() && hi.x.is_finite() && lo.y.is_finite() && hi.y.is_finite() =>
        {
            KPoint::new(lo.x + (hi.x - lo.x) / 2.0, lo.y + (hi.y - lo.y) / 2.0)
        }
        _ => KPoint::ORIGIN,
    }
}

fn control_box_diagonal(elements: &[PathEl]) -> f64 {
    control_box(elements).map_or(0.0, |(lo, hi)| (hi.x - lo.x).hypot(hi.y - lo.y))
}

/// Raw integrals about the local origin: `area = ∬ 1`, `mx = ∬ x`, `my = ∬ y`, `sxx = ∬ x²`,
/// `syy = ∬ y²`, `sxy = ∬ xy`.
#[derive(Debug, Default, Clone, Copy)]
struct Raw {
    area: f64,
    mx: f64,
    my: f64,
    sxx: f64,
    syy: f64,
    sxy: f64,
}

impl Raw {
    /// Add one segment given by its control points (2 for a line, 3 for a quadratic, 4 for a
    /// cubic).
    fn add(&mut self, pts: &[(f64, f64)]) {
        let xs: Vec<f64> = pts.iter().map(|p| p.0).collect();
        let ys: Vec<f64> = pts.iter().map(|p| p.1).collect();
        let (x, y) = (Bernstein::new(&xs), Bernstein::new(&ys));
        let (dx, dy) = (x.derivative(), y.derivative());
        let (x2, y2) = (x.mul(&x), y.mul(&y));
        let x3 = x2.mul(&x);
        let y3 = y2.mul(&y);
        self.area += x.mul(&dy).integral();
        self.mx += 0.5 * x2.mul(&dy).integral();
        self.my -= 0.5 * y2.mul(&dx).integral();
        self.sxx += x3.mul(&dy).integral() / 3.0;
        self.syy -= y3.mul(&dx).integral() / 3.0;
        self.sxy += 0.5 * x2.mul(&y).mul(&dy).integral();
    }
}

/// The highest degree met: `x³ · y'` for a cubic, `3 · 3 + 2`.
const MAX_DEGREE: usize = 11;

/// A polynomial on `[0, 1]` in Bernstein form of degree `n`: `Σ c[k] · B_k^n(t)`.
#[derive(Debug, Clone, Copy)]
struct Bernstein {
    n: usize,
    c: [f64; MAX_DEGREE + 1],
}

/// `binomial(n, k)` for `n <= MAX_DEGREE`.
fn binomial(n: usize, k: usize) -> f64 {
    const TABLE: [[f64; MAX_DEGREE + 1]; MAX_DEGREE + 1] = {
        let mut t = [[0.0; MAX_DEGREE + 1]; MAX_DEGREE + 1];
        let mut n = 0;
        while n <= MAX_DEGREE {
            t[n][0] = 1.0;
            let mut k = 1;
            while k <= n {
                t[n][k] = t[n - 1][k - 1] + if k < n { t[n - 1][k] } else { 0.0 };
                k += 1;
            }
            n += 1;
        }
        t
    };
    TABLE[n][k]
}

impl Bernstein {
    fn new(coefficients: &[f64]) -> Self {
        let mut c = [0.0; MAX_DEGREE + 1];
        c[..coefficients.len()].copy_from_slice(coefficients);
        Self {
            n: coefficients.len() - 1,
            c,
        }
    }

    /// `d/dt`: degree `n - 1` with coefficients `n · (c[k+1] - c[k])`. The derivative of a
    /// constant is the zero polynomial of degree 0.
    fn derivative(&self) -> Self {
        if self.n == 0 {
            return Self::new(&[0.0]);
        }
        let n = self.n as f64;
        let d: Vec<f64> = (0..self.n)
            .map(|k| n * (self.c[k + 1] - self.c[k]))
            .collect();
        Self::new(&d)
    }

    /// The product, of degree `n + m`: `c_k = Σ_{i+j=k} C(n,i) C(m,j) / C(n+m,k) · p_i q_j`.
    fn mul(&self, other: &Self) -> Self {
        let (n, m) = (self.n, other.n);
        let mut out = [0.0; MAX_DEGREE + 1];
        for (k, slot) in out.iter_mut().enumerate().take(n + m + 1) {
            let lo = k.saturating_sub(m);
            let hi = k.min(n);
            let mut sum = 0.0;
            for i in lo..=hi {
                let j = k - i;
                sum += binomial(n, i) * binomial(m, j) * self.c[i] * other.c[j];
            }
            *slot = sum / binomial(n + m, k);
        }
        Self { n: n + m, c: out }
    }

    /// `∫₀¹`: every basis polynomial of degree `d` integrates to `1 / (d + 1)`.
    fn integral(&self) -> f64 {
        self.c[..=self.n].iter().sum::<f64>() / (self.n as f64 + 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{Affine, ParamCurveMoments, Shape};
    use proptest::prelude::*;

    fn polygon(pts: &[(f64, f64)]) -> BezPath {
        let mut p = BezPath::new();
        p.move_to(pts[0]);
        for q in &pts[1..] {
            p.line_to(*q);
        }
        p.close_path();
        p
    }

    fn known(m: &Moments) -> Distribution {
        *m.distribution.known().expect("a distribution")
    }

    fn near(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} vs {b} (tolerance {tol})");
    }

    // ---- closed forms known on paper

    #[test]
    fn unit_square() {
        let m = path_moments(&polygon(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]));
        near(m.area, 1.0, 1e-15);
        let d = known(&m);
        near(d.centroid.x, 0.5, 1e-15);
        near(d.centroid.y, 0.5, 1e-15);
        near(d.covariance.xx, 1.0 / 12.0, 1e-15);
        near(d.covariance.yy, 1.0 / 12.0, 1e-15);
        near(d.covariance.xy, 0.0, 1e-15);
    }

    #[test]
    fn sign_is_the_winding_and_the_distribution_does_not_depend_on_it() {
        let ccw = path_moments(&polygon(&[(0.0, 0.0), (3.0, 0.0), (3.0, 2.0), (0.0, 2.0)]));
        let cw = path_moments(&polygon(&[(0.0, 0.0), (0.0, 2.0), (3.0, 2.0), (3.0, 0.0)]));
        assert_eq!(ccw.area, 6.0);
        assert_eq!(cw.area, -6.0);
        let (a, b) = (known(&ccw), known(&cw));
        near(a.centroid.x, b.centroid.x, 1e-15);
        near(a.covariance.xx, b.covariance.xx, 1e-14);
        near(a.covariance.xx, 9.0 / 12.0, 1e-14);
        near(a.covariance.yy, 4.0 / 12.0, 1e-14);
    }

    #[test]
    fn right_triangle() {
        // Legs b = 6 along x and h = 3 along y: A = bh/2, centroid (b/3, h/3), xx = b²/18,
        // yy = h²/18, xy = -bh/36.
        let m = path_moments(&polygon(&[(0.0, 0.0), (6.0, 0.0), (0.0, 3.0)]));
        near(m.area, 9.0, 1e-14);
        let d = known(&m);
        near(d.centroid.x, 2.0, 1e-14);
        near(d.centroid.y, 1.0, 1e-14);
        near(d.covariance.xx, 36.0 / 18.0, 1e-13);
        near(d.covariance.yy, 9.0 / 18.0, 1e-13);
        near(d.covariance.xy, -18.0 / 36.0, 1e-13);
    }

    #[test]
    fn parabolic_segment_from_one_quadratic() {
        // B(t) = (2t, 4t(1-t)): the region under y = 1 - (x-1)² for x in [0, 2], closed by the
        // chord. Archimedes: A = 2/3 of the triangle of the three control points (area 2) = 4/3.
        // Centroid (1, 2/5); xx = 1/5; yy = 12/175; xy = 0.
        let mut p = BezPath::new();
        p.move_to((0.0, 0.0));
        p.quad_to((1.0, 2.0), (2.0, 0.0));
        p.close_path();
        let m = path_moments(&p);
        // Up and over to the right, back along the chord: clockwise, so the area is negative.
        near(m.area, -4.0 / 3.0, 1e-14);
        let d = known(&m);
        near(d.centroid.x, 1.0, 1e-14);
        near(d.centroid.y, 0.4, 1e-14);
        near(d.covariance.xx, 0.2, 1e-14);
        near(d.covariance.yy, 12.0 / 175.0, 1e-14);
        near(d.covariance.xy, 0.0, 1e-14);
    }

    #[test]
    fn circle_from_four_cubics_is_close_to_the_true_circle() {
        let r = 100.0;
        let k = 0.552_284_749_830_793_4 * r; // the standard four-arc constant
        let mut p = BezPath::new();
        p.move_to((r, 0.0));
        p.curve_to((r, k), (k, r), (0.0, r));
        p.curve_to((-k, r), (-r, k), (-r, 0.0));
        p.curve_to((-r, -k), (-k, -r), (0.0, -r));
        p.curve_to((k, -r), (r, -k), (r, 0.0));
        p.close_path();
        let m = path_moments(&p);
        // The four-arc circle deviates from the true one by 2.7e-4 of the radius at most.
        assert!((m.area / (std::f64::consts::PI * r * r) - 1.0).abs() < 4e-4);
        let d = known(&m);
        near(d.centroid.x, 0.0, 1e-9);
        near(d.centroid.y, 0.0, 1e-9);
        assert!((d.covariance.xx / (r * r / 4.0) - 1.0).abs() < 1e-3);
        assert!((d.covariance.xx - d.covariance.yy).abs() < 1e-9);
        near(d.covariance.xy, 0.0, 1e-9);
    }

    #[test]
    fn a_hole_drawn_against_the_winding_subtracts() {
        let mut p = polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]);
        // The hole, clockwise, 4 x 4 centred in the square.
        p.move_to((3.0, 3.0));
        p.line_to((3.0, 7.0));
        p.line_to((7.0, 7.0));
        p.line_to((7.0, 3.0));
        p.close_path();
        let m = path_moments(&p);
        near(m.area, 84.0, 1e-12);
        let d = known(&m);
        near(d.centroid.x, 5.0, 1e-12);
        near(d.centroid.y, 5.0, 1e-12);
        // ∬ (x-5)² = 100·(100/12) - 16·(16/12) per unit of area 84.
        near(
            d.covariance.xx,
            (100.0 * 100.0 / 12.0 - 16.0 * 16.0 / 12.0) / 84.0,
            1e-12,
        );
    }

    #[test]
    fn open_contours_are_closed_implicitly() {
        let mut open = BezPath::new();
        open.move_to((0.0, 0.0));
        open.line_to((4.0, 0.0));
        open.line_to((4.0, 4.0));
        let closed = polygon(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0)]);
        assert_eq!(path_moments(&open), path_moments(&closed));
    }

    #[test]
    fn zero_area_has_no_centroid() {
        let unknown = Measured::<Distribution>::unknown(UnknownReason::NotApplicable);
        // A line, a collinear "triangle", an empty path.
        assert_eq!(
            path_moments(&polygon(&[(0.0, 0.0), (5.0, 0.0)])).distribution,
            unknown
        );
        let collinear = path_moments(&polygon(&[(0.0, 0.0), (5.0, 5.0), (10.0, 10.0)]));
        assert_eq!(collinear.distribution, unknown);
        assert!(collinear.area.abs() < 1e-12);
        let empty = path_moments(&BezPath::new());
        assert_eq!((empty.area, empty.distribution), (0.0, unknown.clone()));
        // A bowtie: two lobes of equal area and opposite winding cancel.
        let bowtie = path_moments(&polygon(&[
            (0.0, 0.0),
            (10.0, 10.0),
            (10.0, 0.0),
            (0.0, 10.0),
        ]));
        assert_eq!(bowtie.distribution, unknown);
        assert!(bowtie.area.abs() < 1e-9);
        // A non-finite coordinate.
        let nan = path_moments(&polygon(&[(0.0, 0.0), (f64::NAN, 1.0), (1.0, 5.0)]));
        assert_eq!(nan.distribution, unknown);
    }

    #[test]
    fn a_far_away_shape_loses_no_precision() {
        // 1e7 away from the origin: the local origin keeps the result exact to ~1e-8.
        let far = 1.0e7;
        let m = path_moments(&polygon(&[
            (far, far),
            (far + 1.0, far),
            (far + 1.0, far + 1.0),
            (far, far + 1.0),
        ]));
        near(m.area, 1.0, 1e-9);
        let d = known(&m);
        near(d.centroid.x, far + 0.5, 1e-8);
        near(d.covariance.xx, 1.0 / 12.0, 1e-9);
    }

    // ---- random closed paths: star-shaped, so the area is never near zero

    fn star_path() -> impl Strategy<Value = BezPath> {
        (3usize..8)
            .prop_flat_map(|n| {
                (
                    proptest::collection::vec(20.0f64..100.0, n),
                    proptest::collection::vec(0u8..3, n),
                    proptest::collection::vec(10.0f64..140.0, n * 2),
                    -50.0f64..50.0,
                    -50.0f64..50.0,
                )
            })
            .prop_map(|(radii, kinds, ctrl, cx, cy)| {
                let n = radii.len();
                let at = |r: f64, k: f64| {
                    let a = std::f64::consts::TAU * k / n as f64;
                    (cx + r * a.cos(), cy + r * a.sin())
                };
                let mut p = BezPath::new();
                p.move_to(at(radii[0], 0.0));
                for i in 0..n {
                    let j = (i + 1) % n;
                    let end = at(radii[j], (i + 1) as f64);
                    match kinds[i] {
                        0 => p.line_to(end),
                        1 => p.quad_to(at(ctrl[2 * i], i as f64 + 0.5), end),
                        _ => p.curve_to(
                            at(ctrl[2 * i], i as f64 + 0.3),
                            at(ctrl[2 * i + 1], i as f64 + 0.7),
                            end,
                        ),
                    }
                }
                p.close_path();
                p
            })
    }

    fn transformed(p: &BezPath, a: Affine) -> BezPath {
        let mut q = p.clone();
        q.apply_affine(a);
        q
    }

    proptest! {
        /// A shift moves the centroid and nothing else.
        #[test]
        fn translation_moves_only_the_centroid(p in star_path(), dx in -1000.0f64..1000.0, dy in -1000.0f64..1000.0) {
            let (a, b) = (path_moments(&p), path_moments(&transformed(&p, Affine::translate((dx, dy)))));
            let (da, db) = (known(&a), known(&b));
            prop_assert!((b.area - a.area).abs() <= 1e-8 * a.area.abs());
            prop_assert!((db.centroid.x - (da.centroid.x + dx)).abs() <= 1e-8);
            prop_assert!((db.centroid.y - (da.centroid.y + dy)).abs() <= 1e-8);
            let tol = 1e-8 * a.area.abs();
            prop_assert!((db.covariance.xx - da.covariance.xx).abs() <= tol);
            prop_assert!((db.covariance.yy - da.covariance.yy).abs() <= tol);
            prop_assert!((db.covariance.xy - da.covariance.xy).abs() <= tol);
        }

        /// Uniform scaling by k: area and covariance by k², the centroid by k.
        #[test]
        fn scaling_multiplies_area_and_covariance_by_k_squared(p in star_path(), k in 0.1f64..10.0) {
            let a = path_moments(&p);
            let b = path_moments(&transformed(&p, Affine::scale(k)));
            let (da, db) = (known(&a), known(&b));
            let k2 = k * k;
            prop_assert!((b.area - a.area * k2).abs() <= 1e-9 * (a.area * k2).abs());
            prop_assert!((db.centroid.x - da.centroid.x * k).abs() <= 1e-9 * (1.0 + (da.centroid.x * k).abs()));
            prop_assert!((db.centroid.y - da.centroid.y * k).abs() <= 1e-9 * (1.0 + (da.centroid.y * k).abs()));
            let tol = 1e-9 * (a.area * k2).abs();
            prop_assert!((db.covariance.xx - da.covariance.xx * k2).abs() <= tol);
            prop_assert!((db.covariance.yy - da.covariance.yy * k2).abs() <= tol);
            prop_assert!((db.covariance.xy - da.covariance.xy * k2).abs() <= tol);
        }

        /// A mirror flips the area's sign, keeps xx and yy and negates xy.
        #[test]
        fn mirror_keeps_xx_and_yy_and_flips_xy(p in star_path()) {
            let a = path_moments(&p);
            let da = known(&a);
            let tol = 1e-9 * a.area.abs();
            // About the y axis (x -> -x) and about the x axis (y -> -y).
            for flip in [Affine::new([-1.0, 0.0, 0.0, 1.0, 0.0, 0.0]), Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, 0.0])] {
                let b = path_moments(&transformed(&p, flip));
                let db = known(&b);
                prop_assert!((b.area + a.area).abs() <= tol);
                prop_assert!((db.covariance.xx - da.covariance.xx).abs() <= tol);
                prop_assert!((db.covariance.yy - da.covariance.yy).abs() <= tol);
                prop_assert!((db.covariance.xy + da.covariance.xy).abs() <= tol);
            }
        }

        /// A quarter turn swaps xx and yy (and keeps the area).
        #[test]
        fn quarter_turn_swaps_the_axes(p in star_path()) {
            let a = path_moments(&p);
            let b = path_moments(&transformed(&p, Affine::rotate(std::f64::consts::FRAC_PI_2)));
            let (da, db) = (known(&a), known(&b));
            let tol = 1e-8 * a.area.abs();
            prop_assert!((b.area - a.area).abs() <= tol);
            prop_assert!((db.covariance.xx - da.covariance.yy).abs() <= tol);
            prop_assert!((db.covariance.yy - da.covariance.xx).abs() <= tol);
            prop_assert!((db.covariance.xy + da.covariance.xy).abs() <= tol);
        }

        /// Reversing a contour flips the area's sign and nothing else.
        #[test]
        fn reversal_flips_only_the_sign(p in star_path()) {
            let a = path_moments(&p);
            let b = path_moments(&p.reverse_subpaths());
            let (da, db) = (known(&a), known(&b));
            let tol = 1e-9 * a.area.abs();
            prop_assert!((b.area + a.area).abs() <= tol);
            prop_assert!((db.centroid.x - da.centroid.x).abs() <= 1e-9 * 100.0);
            prop_assert!((db.covariance.xx - da.covariance.xx).abs() <= tol);
        }

        /// Exactness: one cubic equals the same cubic split at t = 1/2 (no flattening error), and
        /// a quadratic equals its cubic elevation.
        #[test]
        fn closed_forms_are_exact_under_split_and_elevation(
            pts in proptest::collection::vec((-100.0f64..100.0, -100.0f64..100.0), 4),
            q in proptest::collection::vec((-100.0f64..100.0, -100.0f64..100.0), 3),
        ) {
            use kurbo::{CubicBez, ParamCurve, QuadBez};
            let c = CubicBez::new(pts[0], pts[1], pts[2], pts[3]);
            let (c1, c2) = c.subdivide();
            let mut whole = BezPath::new();
            whole.move_to(c.p0);
            whole.curve_to(c.p1, c.p2, c.p3);
            whole.line_to((150.0, -150.0));
            whole.close_path();
            let mut split = BezPath::new();
            split.move_to(c.p0);
            split.curve_to(c1.p1, c1.p2, c1.p3);
            split.curve_to(c2.p1, c2.p2, c2.p3);
            split.line_to((150.0, -150.0));
            split.close_path();
            let (a, b) = (path_moments(&whole), path_moments(&split));
            prop_assert!((a.area - b.area).abs() <= 1e-9 * (1.0 + a.area.abs()));
            let quad = QuadBez::new(q[0], q[1], q[2]);
            let cub = quad.raise();
            let mut pq = BezPath::new();
            pq.move_to(quad.p0);
            pq.quad_to(quad.p1, quad.p2);
            pq.line_to((-150.0, 150.0));
            pq.close_path();
            let mut pc = BezPath::new();
            pc.move_to(cub.p0);
            pc.curve_to(cub.p1, cub.p2, cub.p3);
            pc.line_to((-150.0, 150.0));
            pc.close_path();
            let (a, b) = (path_moments(&pq), path_moments(&pc));
            prop_assert!((a.area - b.area).abs() <= 1e-9 * (1.0 + a.area.abs()));
        }

        /// Agreement with kurbo's own `Moments` (derived from fontTools): the area equals kurbo's
        /// `Shape::area`, the centroid and covariance equal those built from its raw moments.
        #[test]
        fn agrees_with_kurbo(p in star_path()) {
            let mine = path_moments(&p);
            let theirs = p.moments();
            let area = p.area();
            prop_assert!((mine.area - area).abs() <= 1e-9 * area.abs());
            let d = known(&mine);
            let (cx, cy) = (theirs.moment_x / area, theirs.moment_y / area);
            prop_assert!((d.centroid.x - cx).abs() <= 1e-8);
            prop_assert!((d.centroid.y - cy).abs() <= 1e-8);
            let tol = 1e-7 * (1.0 + (theirs.moment_xx / area).abs());
            prop_assert!((d.covariance.xx - (theirs.moment_xx / area - cx * cx)).abs() <= tol);
            prop_assert!((d.covariance.yy - (theirs.moment_yy / area - cy * cy)).abs() <= tol);
            prop_assert!((d.covariance.xy - (theirs.moment_xy / area - cx * cy)).abs() <= tol);
        }
    }
}
