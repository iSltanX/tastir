//! Predicates: what a scene says about how elements relate (charter §5.2, layer `measure`).
//!
//! Alignment on a logical edge, distance along a logical axis, containment, overlap, clipping and
//! centring by a named target. Every predicate returns **the measured value with its unit and the
//! geometry it was measured on** (charter §5.4, rule 1), never a verdict: judging a value against
//! a tolerance is the business of `check` (M2). A predicate whose geometry is missing returns an
//! explicit unknown with its reason (rule 8), never a zero.
//!
//! Two levels:
//!
//! - [`rect`]: the same measures on bare rectangles, as numbers. Pure and easy to test.
//! - [`predicates`]: the measures on the elements of a [`view::SceneView`], which maps their
//!   geometries to the root frame (composing the frame transforms), picks the geometry by name,
//!   and reads logical edges for the direction of the containing block.
//!
//! # Conventions
//!
//! - Values are in the unit of the **root frame**; areas are in that unit squared.
//! - Signs are logical: along the inline axis positive points toward `inline-end` (left in RTL),
//!   along the block axis toward `block-end`. Mirroring a scene about a vertical axis of the root
//!   frame (flipping the directions with it) leaves every value unchanged.
//! - The direction that decides `inline-start` is the one of the **containing block**
//!   ([`view::SceneView::container_orientation`]), passed explicitly as an
//!   [`Orientation`](crate::geom::Orientation) so a comparison never guesses it.
//! - A box whose frame is rotated or skewed relative to the root has no exact image as a box: its
//!   geometry reads as unknown (`not-applicable`) instead of being widened silently.

pub mod predicates;
pub mod rect;
pub mod view;

use crate::common::{Axis, ElementId, GeometryKind, LogicalEdge, Measured, Quantity, Rect, Unit};
use crate::geom::edges::Sides;
use crate::geom::frames::FrameError;

pub use predicates::{align_edge, center, clip, contains, distance, overlap};
pub use view::SceneView;

/// What part of an element a measurement used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Basis {
    /// One of the named geometries (ADR-0005).
    Geometry(GeometryKind),
    /// The alphabetic baseline of a single-line text element (centring by `baseline`).
    Baseline,
}

/// A measured value with its unit and what it was measured on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measurement {
    /// The value, in the unit of the root frame.
    pub value: Quantity,
    /// What was measured on the first element (the subject).
    pub subject: Basis,
    /// What was measured on the other element (the reference or container).
    pub reference: Basis,
    /// The axis, for axis-bound measures.
    pub axis: Option<Axis>,
    /// The edge, for edge-bound measures.
    pub edge: Option<LogicalEdge>,
}

/// How a box sits inside another (see [`contains`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Containment {
    /// How far the inner box is inside the outer one on each logical side: positive inside,
    /// negative where it sticks out.
    pub insets: Sides,
    /// Unit of the insets.
    pub unit: Unit,
    /// True when no side sticks out (every inset is at least 0). A convenience: the insets are
    /// the measurement.
    pub contained: bool,
    /// Geometry used for the inner element.
    pub inner: GeometryKind,
    /// Geometry used for the outer element.
    pub outer: GeometryKind,
}

/// How two boxes overlap (see [`overlap`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Overlap {
    /// The intersection, if the boxes meet (also when they only touch).
    pub intersection: Option<Rect>,
    /// Width of the intersection (0 when they do not meet).
    pub width: f64,
    /// Height of the intersection (0 when they do not meet).
    pub height: f64,
    /// Area of the intersection, in `unit` squared.
    pub area: f64,
    /// The unit of `width` and `height`, and the unit the area is squared in.
    pub unit: Unit,
    /// The area as a fraction of the first box's area (`None` when that box has no area).
    pub fraction_of_first: Option<f64>,
    /// The area as a fraction of the second box's area (`None` when that box has no area).
    pub fraction_of_second: Option<f64>,
    /// Geometry used for the first element.
    pub first: GeometryKind,
    /// Geometry used for the second element.
    pub second: GeometryKind,
}

/// What a clip box cuts off a subject (see [`clip`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clip {
    /// How far the subject extends beyond the clip box on each logical side (never negative).
    pub overflow: Sides,
    /// Unit of the overflow.
    pub unit: Unit,
    /// Area of the subject outside the clip box, in `unit` squared.
    pub clipped_area: f64,
    /// Area of the whole subject, in `unit` squared.
    pub subject_area: f64,
    /// The share of the subject's area that stays visible (`None` when it has no area).
    pub visible_fraction: Option<f64>,
    /// Geometry of the subject that was clipped.
    pub subject: GeometryKind,
    /// What the clip box was.
    pub bounds: ClipSource,
}

/// What a [`Clip`] was measured against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipSource {
    /// A geometry of another element.
    Element(GeometryKind),
    /// The subject's own recorded clip rectangle.
    OwnClip,
}

/// The clip box a subject is measured against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipBounds<'a> {
    /// A geometry of another element (typically the parent's `layout`).
    Element {
        /// The element.
        id: &'a ElementId,
        /// Which of its geometries.
        geometry: GeometryKind,
    },
    /// The clip rectangle recorded on the subject itself (`Element::clip`).
    OwnClip,
}

/// Why a predicate could not even be asked: the scene refers to something that is not there.
/// This is not an unknown measurement; a valid scene (see `validate`) never produces it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MeasureError {
    /// No element has this id.
    UnknownElement(ElementId),
    /// A frame could not be resolved.
    Frame(FrameError),
}

impl std::fmt::Display for MeasureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MeasureError::UnknownElement(id) => write!(f, "no element `{id}`"),
            MeasureError::Frame(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for MeasureError {}

impl From<FrameError> for MeasureError {
    fn from(e: FrameError) -> Self {
        MeasureError::Frame(e)
    }
}

/// The result of a predicate: an error when the scene is broken, an explicit unknown when the
/// data needed is missing, the measurement otherwise.
pub type Reading<T> = Result<Measured<T>, MeasureError>;
