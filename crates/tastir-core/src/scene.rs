//! The Scene format: the geometric model of what was actually rendered (charter §5.1).
//!
//! Physical coordinates live here, each in a declared frame; contracts and findings are logical.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{
    Direction, ElementId, FontId, FrameId, GeometrySource, Measured, Point, Rect, Unit,
};
use crate::text::TextRange;

/// Format tag of a scene document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum SceneFormat {
    /// Scene format, major version 0, minor version 2 (ADR-0012).
    #[serde(rename = "tastir.scene/0.2")]
    V0_2,
}

/// A scene: the elements of one rendered document (or page) with their geometries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    /// Format tag.
    pub format: SceneFormat,
    /// The rendered document this scene describes.
    pub source: SourceDocument,
    /// The adapter that produced the scene.
    pub adapter: AdapterInfo,
    /// The frame every other frame descends from.
    pub root_frame: FrameId,
    /// Coordinate frames.
    pub frames: Vec<Frame>,
    /// Font faces used by text runs.
    #[serde(default)]
    pub fonts: Vec<FontFace>,
    /// Elements, in document order.
    pub elements: Vec<Element>,
}

/// The rendered document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceDocument {
    /// The medium.
    pub media: Media,
    /// Where the document was read from, if it has a location.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uri: Option<String>,
    /// SHA-256 of the document bytes, lowercase hex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// Medium of a rendered document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Media {
    /// HTML rendered by a browser.
    Html,
    /// SVG.
    Svg,
    /// PDF.
    Pdf,
    /// Another medium, through a dedicated adapter.
    Other,
}

/// The program that produced the scene.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AdapterInfo {
    /// Adapter name.
    pub name: String,
    /// Adapter version.
    pub version: String,
    /// Rendering engine and version (for example `Chromium 159.0.8154.6`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// Operating system and architecture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
}

/// Orientation of the y axis of a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum YAxis {
    /// y grows downwards (CSS, SVG).
    Down,
    /// y grows upwards (PDF, font design space).
    Up,
}

/// A coordinate frame: the unit, orientation and placement of the numbers that refer to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    /// Frame identifier.
    pub id: FrameId,
    /// The frame this one is placed in. Absent for the root frame only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<FrameId>,
    /// Unit of every coordinate in this frame.
    pub unit: Unit,
    /// Orientation of the y axis.
    pub y_axis: YAxis,
    /// Inline base direction of the content laid out directly in this frame: for a page or a
    /// viewport, the direction of the document's root element. It decides `inline-start` for
    /// elements without a parent element. Required on the root frame (validation
    /// `root-direction-missing`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Direction>,
    /// Affine map `[a, b, c, d, e, f]` from this frame to its parent:
    /// `x' = a·x + c·y + e`, `y' = b·x + d·y + f`. Identity for the root frame.
    pub transform: [f64; 6],
    /// Device pixel ratio of the rendering, when the frame was rasterised.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_pixel_ratio: Option<f64>,
    /// Extent of the frame (viewport, page, artboard), in its own unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extent: Option<Rect>,
}

/// The identity transform.
pub const IDENTITY: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// A font face used by the document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FontFace {
    /// Face identifier within the scene.
    pub id: FontId,
    /// Family requested by the document (for example the CSS `font-family` stack), verbatim.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested: Option<String>,
    /// Family name of the face the renderer actually used. Unknown when the adapter could not
    /// tell which face a fallback resolved to.
    pub family: Measured<String>,
    /// Weight (100–1000), when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
    /// Style (`normal`, `italic`, `oblique`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    /// Variation axis values (`wght`, `opsz`…), for variable fonts.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variations: BTreeMap<String, f64>,
    /// Where the font bytes come from.
    pub file: FontFile,
    /// SHA-256 of the font file: the font's fingerprint.
    pub sha256: Measured<String>,
    /// Units per em of the font.
    pub units_per_em: Measured<u16>,
    /// Metrics measured from the glyphs themselves (not the declared tables), in font units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measured_metrics: Option<MeasuredMetrics>,
}

/// Where the bytes of a font face come from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum FontFile {
    /// A web font, by the URL it was loaded from.
    Web {
        /// URL of the font resource.
        uri: String,
    },
    /// A system font, by its resolved path.
    System {
        /// Path of the font file on the rendering machine.
        path: String,
    },
    /// A font embedded in the document (PDF, SVG).
    Embedded {
        /// Reference to the embedded font object.
        reference: String,
    },
    /// The font file could not be identified.
    Unresolved,
}

/// Metrics measured from glyph outlines, in font units (y up, baseline at 0).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MeasuredMetrics {
    /// Ink height of lowercase Latin (`x`), when the font covers it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_height: Option<Measured<f64>>,
    /// Ink height of uppercase Latin (`H`), when the font covers it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cap_height: Option<Measured<f64>>,
    /// Vertical band of the Arabic letter body (the "teeth" band), when the font covers Arabic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arabic_body: Option<Measured<Band>>,
    /// Highest ink over the measured corpus, marks included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ink_ascent: Option<Measured<f64>>,
    /// Lowest ink over the measured corpus, marks included (negative below the baseline).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ink_descent: Option<Measured<f64>>,
}

/// A vertical band `[bottom, top]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Band {
    /// Lower limit.
    pub bottom: f64,
    /// Upper limit.
    pub top: f64,
}

/// What an element is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ElementKind {
    /// A box that may paint a background or border.
    Box,
    /// A box whose content is text.
    Text,
    /// A raster image.
    Image,
    /// A vector path.
    Path,
    /// A group without its own paint.
    Group,
}

/// Where an element lives in its editable source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum SourceAnchor {
    /// A CSS selector that matches exactly this element.
    CssSelector {
        /// The selector.
        selector: String,
    },
    /// An SVG element id.
    SvgId {
        /// The id.
        id: String,
    },
    /// A PDF object reference (for example `12 0 R`).
    PdfObject {
        /// The reference.
        reference: String,
    },
    /// No editable source location is known.
    None,
}

/// One element of the scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Element {
    /// Stable identifier.
    pub id: ElementId,
    /// What the element is.
    pub kind: ElementKind,
    /// Location in the editable source.
    pub anchor: SourceAnchor,
    /// The frame its coordinates are in.
    pub frame: FrameId,
    /// Parent element, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<ElementId>,
    /// Paint order: larger paints later (on top).
    pub paint_order: u32,
    /// Source element type (`h1`, `rect`…), as reported by the adapter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// Inline base direction of the element's own content.
    pub direction: Direction,
    /// Clip rectangle applied to the element, if any, in the element's own frame (`frame`):
    /// the intersection of the clipping ancestors' clip boxes, mapped into that frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<Rect>,
    /// Paint, if the element paints.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paint: Option<Paint>,
    /// The named geometries.
    pub geometry: Geometries,
    /// Text content, for text elements.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<TextBlock>,
    /// Computed style values reported by the adapter (`font-size`, `line-height`…), verbatim.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub computed: BTreeMap<String, String>,
}

/// How an element paints.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Paint {
    /// Fill or text colour, as a CSS colour string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Background colour, as a CSS colour string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// Opacity in `[0, 1]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
}

/// A geometry with its source.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Geometry {
    /// The bounds, in the element's frame.
    pub rect: Rect,
    /// Where they came from.
    pub source: GeometrySource,
}

/// Visible presence after compositing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Visible {
    /// Bounds of the visible footprint.
    pub rect: Rect,
    /// Presence weight vᵢ in `[0, 1]` from the Porter–Duff composition.
    pub weight: f64,
    /// Where it came from.
    pub source: GeometrySource,
}

/// The named geometries of an element (ADR-0005).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Geometries {
    /// The layout box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<Geometry>,
    /// Analytic ink bounds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ink: Option<Measured<Geometry>>,
    /// Control-point bounds (diagnostic).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<Measured<Geometry>>,
    /// Visible presence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<Measured<Visible>>,
}

/// The text of a text element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TextBlock {
    /// The logical text.
    pub content: String,
    /// Lines, in block order.
    #[serde(default)]
    pub lines: Vec<TextLine>,
    /// Runs: maximal ranges with one script, direction, font and size.
    #[serde(default)]
    pub runs: Vec<TextRun>,
}

/// One line of laid-out text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TextLine {
    /// The logical range of the line.
    pub range: TextRange,
    /// The line's rectangle as the adapter reports it. For HTML (the browser probe) it is the
    /// union of the line's text rectangles: the content area of the font used (ascent plus
    /// descent), not the CSS line box, whose height comes from `line-height`.
    pub layout: Rect,
    /// y of the line's alphabetic baseline, in the element's frame.
    pub baseline: Measured<f64>,
}

/// A run: one script, direction, bidi level, font and size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TextRun {
    /// The logical range of the run.
    pub range: TextRange,
    /// Script, as an ISO 15924 code (`Arab`, `Latn`…).
    pub script: String,
    /// Resolved direction of the run.
    pub direction: Direction,
    /// Unicode bidi embedding level (UAX #9).
    pub bidi_level: u8,
    /// Language, as a BCP 47 tag, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The font face.
    pub font: FontId,
    /// Font size, in the element's frame unit.
    pub font_size: f64,
    /// Index of the line the run sits on, when lines are known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// Pen origin of the run on the baseline, in the element's frame: the point from which its
    /// glyphs are placed left to right in visual order, so its visual left edge whatever the
    /// run's direction (an RTL run starts logically at its right).
    pub origin: Measured<Point>,
    /// Shaped glyphs, when the run was shaped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shaping: Option<Shaping>,
    /// Analytic ink of the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ink: Option<Measured<Rect>>,
    /// Analytic ink of base glyphs only (marks excluded).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_ink: Option<Measured<Rect>>,
    /// Analytic ink of marks only (harakat and other combining marks).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marks_ink: Option<Measured<Rect>>,
}

/// Unit of shaped glyph quantities. Only font design units in version 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum GlyphUnit {
    /// Font design units of the run's font (y up).
    FontUnit,
}

/// The output of shaping a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Shaping {
    /// Unit of advances, offsets and glyph ink below.
    pub unit: GlyphUnit,
    /// Unit of the `cluster` offsets below. Code points in a scene.
    pub cluster_unit: crate::text::OffsetUnit,
    /// Shaper and version (for example `harfrust 0.16.2`).
    pub shaper: String,
    /// Glyphs in visual order.
    pub glyphs: Vec<ShapedGlyph>,
}

/// One shaped glyph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShapedGlyph {
    /// Glyph id in the font.
    pub glyph_id: u32,
    /// Start of the cluster this glyph belongs to, relative to the start of the text content.
    pub cluster: u32,
    /// Horizontal advance.
    pub x_advance: i32,
    /// Vertical advance.
    pub y_advance: i32,
    /// Horizontal offset.
    pub x_offset: i32,
    /// Vertical offset.
    pub y_offset: i32,
    /// True for a mark glyph (from the font's GDEF class), when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_mark: Option<bool>,
    /// Analytic ink of the glyph in font units (y up), relative to the glyph's own origin: the
    /// pen position before its advance, before `x_offset` and `y_offset` are applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ink: Option<Measured<Rect>>,
}
