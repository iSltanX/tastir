//! From a line of text, a font, a size and a pen origin to shaped runs and analytic ink in the
//! frame unit (CSS px for HTML), ready to become scene [`TextRun`]s.

use std::collections::BTreeMap;

use crate::common::{Direction, FontId, GeometrySource, Measured, Point, Rect, UnknownReason};
use crate::scene::{self, FontFile, MeasuredMetrics, TextRun};
use crate::text::TextRange;

use super::font::Font;
use super::ink::{InkSummary, font_units_to_css_px, run_ink, union};
use super::segment::{Segment, SegmentError, segment_line, visual_order};
use super::shape::{RunProps, ShapeError, ShapedRun, shape};

/// One line to set.
#[derive(Debug, Clone, PartialEq)]
pub struct LineRequest<'a> {
    /// The whole text of the block (the scene's `TextBlock.content`). Bidi is resolved over its
    /// paragraphs, and clusters count from its start.
    pub text: &'a str,
    /// The line, as a code point range of `text`.
    pub line: TextRange,
    /// Paragraph direction; `None` takes it from the first strong character.
    pub base_direction: Option<Direction>,
    /// BCP 47 language of the text, when known (selects `locl` forms).
    pub language: Option<&'a str>,
    /// Font size in the frame unit (CSS px for HTML).
    pub font_size: f64,
    /// Pen origin of the line on its baseline, in the frame (y down): the **left** end of the
    /// line, where the first run in visual order starts, whatever the direction.
    pub origin: Point,
}

/// A shaped run placed on the line.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedRun {
    /// Script, direction and bidi level of the run.
    pub segment: Segment,
    /// The shaped glyphs (font units).
    pub shaped: ShapedRun,
    /// Pen origin of the run on the baseline (frame unit, y down): its left end.
    pub origin: Point,
    /// Ink of the run in font units, relative to its own pen origin.
    pub ink_font_units: InkSummary,
    /// Ink of the run in the frame (y down).
    pub ink: Option<Rect>,
    /// Control box of the run in the frame (diagnostic).
    pub control: Option<Rect>,
    /// Ink of the run's base glyphs in the frame.
    pub base_ink: Option<Rect>,
    /// Ink of the run's marks in the frame.
    pub marks_ink: Option<Rect>,
}

/// A line set in one font.
#[derive(Debug, Clone, PartialEq)]
pub struct LineLayout {
    /// The runs, in logical order.
    pub runs: Vec<PlacedRun>,
    /// Indices into `runs`, left to right.
    pub visual_order: Vec<usize>,
    /// Total advance of the line, in the frame unit.
    pub advance: f64,
    /// Ink of the line in the frame (y down); `None` when nothing has ink.
    pub ink: Option<Rect>,
    /// Control box of the line (diagnostic).
    pub control: Option<Rect>,
    /// Ink of the base glyphs of the line.
    pub base_ink: Option<Rect>,
    /// Ink of the marks of the line.
    pub marks_ink: Option<Rect>,
    /// False when the font has no GDEF classes, so bases and marks cannot be told apart.
    pub marks_classified: bool,
    /// True when a glyph of the line has no readable outline: the ink is then incomplete, and
    /// its scene forms say `glyph-outline-missing` instead of a value.
    pub outlines_missing: bool,
}

/// Why a line could not be set.
#[derive(Debug, Clone, PartialEq)]
pub enum TypesetError {
    /// Itemisation failed.
    Segment(SegmentError),
    /// Shaping failed.
    Shape(ShapeError),
    /// The font size is not a finite positive number.
    BadFontSize(f64),
}

impl std::fmt::Display for TypesetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TypesetError::Segment(e) => e.fmt(f),
            TypesetError::Shape(e) => e.fmt(f),
            TypesetError::BadFontSize(s) => write!(f, "font size {s} is not finite and positive"),
        }
    }
}

impl std::error::Error for TypesetError {}

/// Set one line: itemise (bidi and script), shape each run, place the runs left to right in
/// visual order from `origin`, and measure the ink of each run and of the line in the frame.
pub fn typeset_line(font: &Font, req: &LineRequest<'_>) -> Result<LineLayout, TypesetError> {
    if !(req.font_size.is_finite() && req.font_size > 0.0) {
        return Err(TypesetError::BadFontSize(req.font_size));
    }
    let segments =
        segment_line(req.text, req.line, req.base_direction).map_err(TypesetError::Segment)?;
    let order = visual_order(&segments);
    let upem = font.units_per_em();
    let scale = req.font_size / f64::from(upem);
    let shaped: Vec<(ShapedRun, InkSummary)> = segments
        .iter()
        .map(|seg| {
            let props = RunProps {
                direction: Some(seg.direction),
                script: Some(seg.script.clone()),
                language: req.language.map(str::to_owned),
            };
            let run = shape(font, req.text, seg.range, &props).map_err(TypesetError::Shape)?;
            let ink = run_ink(font, &run.glyphs);
            Ok((run, ink))
        })
        .collect::<Result<_, TypesetError>>()?;
    let mut pen = 0i64;
    let mut origins = vec![req.origin; segments.len()];
    for &i in &order {
        origins[i] = Point {
            x: req.origin.x + pen as f64 * scale,
            y: req.origin.y,
        };
        pen += shaped[i].0.advance;
    }
    let px = |r: Option<Rect>, o: Point| r.map(|r| font_units_to_css_px(r, o, req.font_size, upem));
    let mut layout = LineLayout {
        runs: Vec::with_capacity(segments.len()),
        visual_order: order,
        advance: pen as f64 * scale,
        ink: None,
        control: None,
        base_ink: None,
        marks_ink: None,
        marks_classified: true,
        outlines_missing: false,
    };
    for ((seg, (run, ink)), origin) in segments.into_iter().zip(shaped).zip(origins) {
        let placed = PlacedRun {
            segment: seg,
            origin,
            ink: px(ink.ink, origin),
            control: px(ink.control, origin),
            base_ink: px(ink.base_ink, origin),
            marks_ink: px(ink.marks_ink, origin),
            ink_font_units: ink,
            shaped: run,
        };
        layout.ink = union(layout.ink, placed.ink);
        layout.control = union(layout.control, placed.control);
        layout.base_ink = union(layout.base_ink, placed.base_ink);
        layout.marks_ink = union(layout.marks_ink, placed.marks_ink);
        layout.marks_classified &= ink.marks_classified;
        layout.outlines_missing |= ink.outlines_missing;
        layout.runs.push(placed);
    }
    if !layout.marks_classified {
        layout.base_ink = None;
        layout.marks_ink = None;
    }
    Ok(layout)
}

/// A known rectangle, or an explicit unknown: `glyph-outline-missing` when a glyph could not be
/// measured (the ink would be incomplete), `not-computed` when the split was impossible (no GDEF
/// classes), `not-applicable` when there is nothing to measure (no ink, no marks).
fn measured(r: Option<Rect>, computable: bool, outlines_missing: bool) -> Measured<Rect> {
    match (r, computable) {
        _ if outlines_missing => Measured::unknown(UnknownReason::GlyphOutlineMissing),
        (Some(r), true) => Measured::Known(r),
        (_, false) => Measured::unknown(UnknownReason::NotComputed),
        (None, true) => Measured::unknown(UnknownReason::NotApplicable),
    }
}

impl PlacedRun {
    /// The scene form of the run, in the element's frame.
    pub fn to_scene(
        &self,
        font: FontId,
        font_size: f64,
        line: Option<u32>,
        language: Option<String>,
    ) -> TextRun {
        let classified = self.ink_font_units.marks_classified;
        let missing = self.ink_font_units.outlines_missing;
        TextRun {
            range: self.segment.range,
            script: self.segment.script.clone(),
            direction: self.segment.direction,
            bidi_level: self.segment.bidi_level,
            language,
            font,
            font_size,
            line,
            origin: Measured::Known(self.origin),
            shaping: Some(self.shaped.to_scene()),
            ink: Some(measured(self.ink, true, missing)),
            base_ink: Some(measured(self.base_ink, classified, missing)),
            marks_ink: Some(measured(self.marks_ink, classified, missing)),
        }
    }
}

impl LineLayout {
    /// The ink of the line as a scene geometry (`core-analytic`), or why it is unknown.
    pub fn ink_geometry(&self) -> Measured<scene::Geometry> {
        if self.outlines_missing {
            return Measured::unknown(UnknownReason::GlyphOutlineMissing);
        }
        match self.ink {
            Some(rect) => Measured::Known(scene::Geometry {
                rect,
                source: GeometrySource::CoreAnalytic,
            }),
            None => Measured::unknown(UnknownReason::NotApplicable),
        }
    }

    /// The control box of the line as a scene geometry (diagnostic, `core-analytic`).
    pub fn control_geometry(&self) -> Measured<scene::Geometry> {
        match self.control {
            Some(rect) => Measured::Known(scene::Geometry {
                rect,
                source: GeometrySource::CoreAnalytic,
            }),
            None => Measured::unknown(UnknownReason::NotApplicable),
        }
    }
}

/// The scene [`scene::FontFace`] of a loaded font: fingerprint, units per em, location, family
/// from the `name` table, and the metrics measured from the glyphs (with `corpus`, the ink
/// ascent and descent too). `file` and `requested` come from the adapter.
pub fn font_face(
    font: &Font,
    id: FontId,
    file: FontFile,
    requested: Option<String>,
    corpus: Option<&[&str]>,
) -> scene::FontFace {
    let metrics: MeasuredMetrics = super::metrics::measured_metrics(font, corpus);
    let (weight, style) = font.weight_and_style();
    scene::FontFace {
        id,
        requested,
        family: match font.family_name() {
            Some(f) => Measured::Known(f),
            None => Measured::unknown(UnknownReason::NotComputed),
        },
        weight: Some(weight),
        style: Some(style.to_owned()),
        variations: font
            .variations()
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect::<BTreeMap<_, _>>(),
        file,
        sha256: Measured::Known(font.sha256().to_owned()),
        units_per_em: Measured::Known(font.units_per_em()),
        measured_metrics: Some(metrics),
    }
}
