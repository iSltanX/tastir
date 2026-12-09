//! Loading a font from its bytes: fingerprint, units per em, variation location, outlines and
//! the GDEF glyph class.
//!
//! The core never reads a file. A surface (CLI, wasm host, Python binding) reads the bytes and
//! hands them over; everything here is a pure function of those bytes and a location.

use std::collections::BTreeMap;
use std::fmt;

use harfrust::font::Source;
use kurbo::{BezPath, PathEl, Point, Shape};
use sha2::{Digest, Sha256};
use skrifa::MetadataProvider;
use skrifa::outline::pen::PathStyle;
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::prelude::{LocationRef, Size};
use skrifa::raw::TableProvider;
use skrifa::string::StringId;

use crate::common::Rect;

/// Why a font could not be loaded or instanced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FontError {
    /// The bytes are not a font that the shaper and the outline reader can both open.
    NotAFont,
    /// A variation axis tag is not four printable ASCII characters.
    BadAxisTag(String),
    /// The font has no axis with this tag (a non-variable font has none at all).
    UnknownAxis(String),
    /// A variation value is not a finite number.
    BadAxisValue(String),
}

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FontError::NotAFont => write!(f, "the bytes are not a supported font"),
            FontError::BadAxisTag(t) => write!(f, "`{t}` is not a four-character axis tag"),
            FontError::UnknownAxis(t) => write!(f, "the font has no variation axis `{t}`"),
            FontError::BadAxisValue(t) => write!(f, "the value of axis `{t}` is not finite"),
        }
    }
}

impl std::error::Error for FontError {}

/// A variation axis of the font, in user (design) space.
#[derive(Debug, Clone, PartialEq)]
pub struct Axis {
    /// Four-character tag (`wght`, `wdth`, `opsz`…).
    pub tag: String,
    /// Smallest value.
    pub min: f64,
    /// Default value.
    pub default: f64,
    /// Largest value.
    pub max: f64,
}

/// What a glyph id holds.
#[derive(Debug, Clone, PartialEq)]
pub enum GlyphInk {
    /// The glyph has an outline: its analytic ink box and its control box, in font units
    /// (y up), relative to the glyph's own origin.
    Bounds {
        /// Tight bounds of the outline: the curve extrema solved analytically (kurbo).
        ink: Rect,
        /// Bounds of every on- and off-curve point (what font extents report). Diagnostic only.
        control: Rect,
    },
    /// The glyph exists and draws nothing (a space, a zero-width joiner).
    Empty,
    /// The glyph id is not in the font, or its outline could not be read.
    Missing,
}

impl GlyphInk {
    /// The ink box, when the glyph has an outline.
    pub fn ink(&self) -> Option<Rect> {
        match self {
            GlyphInk::Bounds { ink, .. } => Some(*ink),
            _ => None,
        }
    }
    /// The control box, when the glyph has an outline.
    pub fn control(&self) -> Option<Rect> {
        match self {
            GlyphInk::Bounds { control, .. } => Some(*control),
            _ => None,
        }
    }
}

/// A font loaded from its bytes, at one variation location.
///
/// Cloning is cheap: the bytes and the parsed tables are shared.
#[derive(Clone)]
pub struct Font {
    inner: harfrust::Font,
    sha256: String,
    units_per_em: u16,
    variations: BTreeMap<String, f64>,
}

impl fmt::Debug for Font {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Font")
            .field("sha256", &self.sha256)
            .field("units_per_em", &self.units_per_em)
            .field("variations", &self.variations)
            .finish()
    }
}

/// SHA-256 of `bytes`, lowercase hex: the fingerprint of a font file.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest.iter() {
        out.push(char::from(b"0123456789abcdef"[usize::from(b >> 4)]));
        out.push(char::from(b"0123456789abcdef"[usize::from(b & 0xf)]));
    }
    out
}

fn parse_tag(tag: &str) -> Result<skrifa::Tag, FontError> {
    let bytes: [u8; 4] = tag
        .as_bytes()
        .try_into()
        .map_err(|_| FontError::BadAxisTag(tag.to_owned()))?;
    if !bytes.iter().all(|b| (0x20..=0x7e).contains(b)) {
        return Err(FontError::BadAxisTag(tag.to_owned()));
    }
    Ok(skrifa::Tag::new(&bytes))
}

impl Font {
    /// Load a font (the first face of the data) at its default location.
    pub fn from_bytes(data: Vec<u8>) -> Result<Font, FontError> {
        let sha256 = sha256_hex(&data);
        let inner = harfrust::Font::new(data, 0).ok_or(FontError::NotAFont)?;
        let font = Font {
            units_per_em: inner.units_per_em(),
            inner,
            sha256,
            variations: BTreeMap::new(),
        };
        // The outline reader must open the same bytes, or nothing downstream can work.
        skrifa::FontRef::new(font.bytes()).map_err(|_| FontError::NotAFont)?;
        Ok(font)
    }

    /// The same font at another variation location, in **user space** (the values of `fvar`,
    /// such as `wght` 700), the space CSS `font-variation-settings` uses. Axes left out take their
    /// default; values outside an axis range are clamped (OpenType normalisation, as HarfBuzz
    /// does). The location is normalised once, with `avar`, to 2.14 coordinates that both the
    /// shaper and the outline reader use. An empty map gives the default location.
    pub fn with_variations(&self, variations: &BTreeMap<String, f64>) -> Result<Font, FontError> {
        let axes = self.axes();
        let mut settings = Vec::with_capacity(variations.len());
        for (tag, value) in variations {
            let t = parse_tag(tag)?;
            if !axes.iter().any(|a| a.tag == *tag) {
                return Err(FontError::UnknownAxis(tag.clone()));
            }
            if !value.is_finite() {
                return Err(FontError::BadAxisValue(tag.clone()));
            }
            settings.push((t, *value as f32));
        }
        let inner = self
            .inner
            .instance_builder()
            .variations(settings.iter())
            .build();
        Ok(Font {
            inner,
            sha256: self.sha256.clone(),
            units_per_em: self.units_per_em,
            variations: variations.clone(),
        })
    }

    /// The font bytes.
    pub fn bytes(&self) -> &[u8] {
        match self.inner.source() {
            Source::Blob(blob) => blob,
            // `from_bytes` always builds the font from a flat buffer.
            _ => &[],
        }
    }

    /// SHA-256 of the font bytes, lowercase hex.
    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    /// Units per em.
    pub fn units_per_em(&self) -> u16 {
        self.units_per_em
    }

    /// The variation location this instance was built with, in user space, as given.
    pub fn variations(&self) -> &BTreeMap<String, f64> {
        &self.variations
    }

    /// Number of glyphs in the font.
    pub fn glyph_count(&self) -> u32 {
        self.inner.num_glyphs()
    }

    /// The variation axes (empty for a static font).
    pub fn axes(&self) -> Vec<Axis> {
        let Ok(f) = skrifa::FontRef::new(self.bytes()) else {
            return Vec::new();
        };
        f.axes()
            .iter()
            .map(|a| Axis {
                tag: a.tag().to_string(),
                min: f64::from(a.min_value()),
                default: f64::from(a.default_value()),
                max: f64::from(a.max_value()),
            })
            .collect()
    }

    /// The typographic family name (`name` ID 16, else ID 1), if the font has one.
    pub fn family_name(&self) -> Option<String> {
        let f = skrifa::FontRef::new(self.bytes()).ok()?;
        [StringId::TYPOGRAPHIC_FAMILY_NAME, StringId::FAMILY_NAME]
            .into_iter()
            .find_map(|id| f.localized_strings(id).english_or_first())
            .map(|s| s.to_string())
    }

    /// Weight (1–1000) and style (`normal`, `italic`, `oblique`) at this instance's location:
    /// `OS/2` (or `head`) for the default instance, the `wght` and `slnt`/`ital` axes for a varied
    /// one (read-fonts `Attributes::from_variations`).
    pub fn weight_and_style(&self) -> (f64, &'static str) {
        let settings: Vec<(skrifa::Tag, f32)> = self
            .variations
            .iter()
            .filter_map(|(t, v)| parse_tag(t).ok().map(|t| (t, *v as f32)))
            .collect();
        let a = harfrust::font::attribute::Attributes::from_variations(&self.inner, settings);
        let style = match a.style {
            harfrust::font::attribute::Style::Normal => "normal",
            harfrust::font::attribute::Style::Italic => "italic",
            harfrust::font::attribute::Style::Oblique(_) => "oblique",
        };
        (f64::from(a.weight.value()), style)
    }

    /// The shaping font (harfrust) at this instance's location.
    pub(crate) fn shaper(&self) -> &harfrust::Font {
        &self.inner
    }

    /// Glyph lookups for many glyphs: parse the tables once.
    pub(crate) fn glyphs(&self) -> Glyphs<'_> {
        Glyphs {
            font: skrifa::FontRef::new(self.bytes()).ok(),
            coords: self.inner.normalized_coords(),
        }
    }

    /// Ink and control boxes of one glyph, in font units, relative to the glyph's own origin.
    pub fn glyph_ink(&self, glyph_id: u32) -> GlyphInk {
        self.glyphs().ink(glyph_id)
    }

    /// True when the font's GDEF table classes the glyph as a mark (class 3); `None` when the
    /// font has no GDEF glyph classes, so marks cannot be told from bases.
    pub fn is_mark(&self, glyph_id: u32) -> Option<bool> {
        self.glyphs().is_mark(glyph_id)
    }

    /// The glyph the `cmap` maps `c` to, without shaping.
    pub fn nominal_glyph(&self, c: char) -> Option<u32> {
        self.glyphs().nominal(c)
    }
}

/// Outline and table access for one font instance, parsed once.
pub(crate) struct Glyphs<'a> {
    font: Option<skrifa::FontRef<'a>>,
    coords: &'a [skrifa::instance::NormalizedCoord],
}

struct Pen(BezPath);

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((f64::from(x), f64::from(y)));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((f64::from(x), f64::from(y)));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0
            .quad_to((f64::from(cx), f64::from(cy)), (f64::from(x), f64::from(y)));
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.curve_to(
            (f64::from(cx0), f64::from(cy0)),
            (f64::from(cx1), f64::from(cy1)),
            (f64::from(x), f64::from(y)),
        );
    }
    fn close(&mut self) {
        self.0.close_path();
    }
}

/// Bounds of every point of the path, on- and off-curve.
fn control_box(path: &BezPath) -> Option<kurbo::Rect> {
    let mut r: Option<kurbo::Rect> = None;
    let mut add = |p: Point| {
        r = Some(r.map_or(kurbo::Rect::from_points(p, p), |r| r.union_pt(p)));
    };
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => add(p),
            PathEl::QuadTo(a, p) => {
                add(a);
                add(p);
            }
            PathEl::CurveTo(a, b, p) => {
                add(a);
                add(b);
                add(p);
            }
            PathEl::ClosePath => {}
        }
    }
    r
}

pub(crate) fn to_rect(r: kurbo::Rect) -> Rect {
    Rect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
    }
}

impl Glyphs<'_> {
    /// The outline of a glyph in font units (y up), unhinted, at the instance location.
    pub(crate) fn path(&self, glyph_id: u32) -> Result<Option<BezPath>, ()> {
        let font = self.font.as_ref().ok_or(())?;
        let outlines = font.outline_glyphs();
        let glyph = outlines.get(skrifa::GlyphId::new(glyph_id)).ok_or(())?;
        let mut pen = Pen(BezPath::new());
        glyph
            .draw(
                DrawSettings::unhinted(Size::unscaled(), LocationRef::new(self.coords))
                    .with_path_style(PathStyle::HarfBuzz),
                &mut pen,
            )
            .map_err(|_| ())?;
        Ok(if pen.0.elements().is_empty() {
            None
        } else {
            Some(pen.0)
        })
    }

    pub(crate) fn ink(&self, glyph_id: u32) -> GlyphInk {
        match self.path(glyph_id) {
            Err(()) => GlyphInk::Missing,
            Ok(None) => GlyphInk::Empty,
            Ok(Some(path)) => match control_box(&path) {
                Some(control) => GlyphInk::Bounds {
                    // `bounding_box` solves the Bézier extrema: the tight (analytic) ink.
                    ink: to_rect(path.bounding_box()),
                    control: to_rect(control),
                },
                None => GlyphInk::Empty,
            },
        }
    }

    pub(crate) fn is_mark(&self, glyph_id: u32) -> Option<bool> {
        let gdef = self.font.as_ref()?.gdef().ok()?;
        let classes = gdef.glyph_class_def()?.ok()?;
        Some(classes.get(skrifa::GlyphId::new(glyph_id)) == 3)
    }

    pub(crate) fn nominal(&self, c: char) -> Option<u32> {
        self.font.as_ref()?.charmap().map(c).map(|g| g.to_u32())
    }
}
