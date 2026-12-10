//! Analytic ink of glyphs, clusters, runs and lines, with marks kept apart from bases.
//!
//! `ink` is the tight bounds of the outlines after shaping: each glyph's Bézier extrema are solved
//! analytically (kurbo), then the boxes are moved to the glyph's position and united. `control` is
//! the bounds of every on- and off-curve point, what font extents report; it is kept apart, for
//! diagnosis only, and never stands in for `ink` (ADR-0005).

use crate::common::{Point, Rect};
use crate::scene::ShapedGlyph;

use super::font::{Font, GlyphInk};

/// Smallest rectangle containing both.
pub fn union(a: Option<Rect>, b: Option<Rect>) -> Option<Rect> {
    match (a, b) {
        (None, r) | (r, None) => r,
        (Some(a), Some(b)) => Some(Rect {
            x0: a.x0.min(b.x0),
            y0: a.y0.min(b.y0),
            x1: a.x1.max(b.x1),
            y1: a.y1.max(b.y1),
        }),
    }
}

fn translate(r: Rect, dx: f64, dy: f64) -> Rect {
    Rect {
        x0: r.x0 + dx,
        y0: r.y0 + dy,
        x1: r.x1 + dx,
        y1: r.y1 + dy,
    }
}

/// Ink of a sequence of shaped glyphs, in font units (y up), relative to the pen origin of the
/// first glyph on the baseline.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct InkSummary {
    /// Tight ink of every glyph.
    pub ink: Option<Rect>,
    /// Control box of every glyph (diagnostic).
    pub control: Option<Rect>,
    /// Ink of the glyphs GDEF does not class as marks. `None` when there are none, or when
    /// `marks_classified` is false.
    pub base_ink: Option<Rect>,
    /// Ink of the glyphs GDEF classes as marks (class 3). `None` when there are none, or when
    /// `marks_classified` is false.
    pub marks_ink: Option<Rect>,
    /// False when at least one inked glyph could not be classed (the font has no GDEF glyph
    /// classes): then the split is unknown, and `base_ink` and `marks_ink` are left empty.
    pub marks_classified: bool,
    /// True when a glyph has no readable outline (a bitmap or SVG-only glyph, a broken outline):
    /// then `ink` is the ink of the other glyphs only, a lower bound, and must not be reported as
    /// the ink of the whole run.
    pub outlines_missing: bool,
}

/// The ink of one cluster of a run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClusterInk {
    /// The cluster: code point offset from the start of the text.
    pub cluster: u32,
    /// Its ink, base ink and marks ink, positioned like the run's (see [`InkSummary`]).
    pub ink: InkSummary,
}

struct Acc {
    sum: InkSummary,
}

impl Acc {
    fn new() -> Self {
        Acc {
            sum: InkSummary {
                marks_classified: true,
                ..InkSummary::default()
            },
        }
    }
    fn add(&mut self, glyph: &GlyphInk, is_mark: Option<bool>, dx: f64, dy: f64) {
        if *glyph == GlyphInk::Missing {
            self.sum.outlines_missing = true;
        }
        if let GlyphInk::Bounds { ink, control } = glyph {
            let ink = translate(*ink, dx, dy);
            self.sum.ink = union(self.sum.ink, Some(ink));
            self.sum.control = union(self.sum.control, Some(translate(*control, dx, dy)));
            match is_mark {
                Some(true) => self.sum.marks_ink = union(self.sum.marks_ink, Some(ink)),
                Some(false) => self.sum.base_ink = union(self.sum.base_ink, Some(ink)),
                None => self.sum.marks_classified = false,
            }
        }
    }
    fn finish(mut self) -> InkSummary {
        if !self.sum.marks_classified {
            self.sum.base_ink = None;
            self.sum.marks_ink = None;
        }
        self.sum
    }
}

/// Position of each glyph: `(pen_x + x_offset, pen_y + y_offset)`, the pen starting at 0.
fn positions(glyphs: &[ShapedGlyph]) -> Vec<(f64, f64)> {
    let (mut x, mut y) = (0.0f64, 0.0f64);
    glyphs
        .iter()
        .map(|g| {
            let p = (x + f64::from(g.x_offset), y + f64::from(g.y_offset));
            x += f64::from(g.x_advance);
            y += f64::from(g.y_advance);
            p
        })
        .collect()
}

/// Ink, control box and the base/marks split of shaped glyphs (one run), in font units.
pub fn run_ink(font: &Font, glyphs: &[ShapedGlyph]) -> InkSummary {
    let lookup = font.glyphs();
    let mut acc = Acc::new();
    for (g, (dx, dy)) in glyphs.iter().zip(positions(glyphs)) {
        acc.add(&lookup.ink(g.glyph_id), g.is_mark, dx, dy);
    }
    acc.finish()
}

/// Ink of each cluster of a run, in the order clusters first appear (visual order).
pub fn cluster_inks(font: &Font, glyphs: &[ShapedGlyph]) -> Vec<ClusterInk> {
    let lookup = font.glyphs();
    let mut order: Vec<u32> = Vec::new();
    let mut accs: Vec<Acc> = Vec::new();
    for (g, (dx, dy)) in glyphs.iter().zip(positions(glyphs)) {
        let i = match order.iter().position(|c| *c == g.cluster) {
            Some(i) => i,
            None => {
                order.push(g.cluster);
                accs.push(Acc::new());
                order.len() - 1
            }
        };
        accs[i].add(&lookup.ink(g.glyph_id), g.is_mark, dx, dy);
    }
    order
        .into_iter()
        .zip(accs)
        .map(|(cluster, acc)| ClusterInk {
            cluster,
            ink: acc.finish(),
        })
        .collect()
}

/// A rectangle in font units (y up, pen origin at 0 on the baseline) placed in CSS px (y down):
/// `[ox + x0·s, oy − y1·s, ox + x1·s, oy − y0·s]` with `s = font_size / units_per_em` and the pen
/// origin at `origin` on the baseline. This is the D2 prediction that matched the Chromium raster.
pub fn font_units_to_css_px(r: Rect, origin: Point, font_size: f64, units_per_em: u16) -> Rect {
    let s = font_size / f64::from(units_per_em);
    Rect {
        x0: origin.x + r.x0 * s,
        y0: origin.y - r.y1 * s,
        x1: origin.x + r.x1 * s,
        y1: origin.y - r.y0 * s,
    }
}
