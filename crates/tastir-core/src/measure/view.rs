//! A read-only view of a scene for measuring: elements and frames indexed, geometries mapped to
//! the root frame.

use std::collections::BTreeMap;

use crate::common::{Direction, ElementId, GeometryKind, Measured, Rect, Unit, UnknownReason};
use crate::geom::edges::Orientation;
use crate::geom::frames::{self, FrameTree};
use crate::measure::{MeasureError, Reading};
use crate::scene::{Element, Scene, YAxis};

/// A scene prepared for measuring. Cheap to build (two indexes); all geometry comes out in the
/// root frame, in the root frame's unit and y orientation.
#[derive(Debug, Clone)]
pub struct SceneView<'a> {
    scene: &'a Scene,
    frames: FrameTree<'a>,
    elements: BTreeMap<&'a ElementId, &'a Element>,
}

fn unknown<T>(reason: UnknownReason) -> Reading<T> {
    Ok(Measured::unknown(reason))
}

impl<'a> SceneView<'a> {
    /// Index `scene`.
    pub fn new(scene: &'a Scene) -> Self {
        Self {
            scene,
            frames: FrameTree::new(scene),
            elements: scene.elements.iter().map(|e| (&e.id, e)).collect(),
        }
    }

    /// The scene.
    pub fn scene(&self) -> &'a Scene {
        self.scene
    }

    /// The element with this id.
    pub fn element(&self, id: &ElementId) -> Result<&'a Element, MeasureError> {
        self.elements
            .get(id)
            .copied()
            .ok_or_else(|| MeasureError::UnknownElement(id.clone()))
    }

    /// The unit every measured value is in: the unit of the root frame.
    pub fn unit(&self) -> Result<Unit, MeasureError> {
        Ok(self.frames.root()?.unit)
    }

    /// The orientation of the root frame's y axis.
    pub fn y_axis(&self) -> Result<YAxis, MeasureError> {
        Ok(self.frames.root()?.y_axis)
    }

    /// Logical edges for a containing block of direction `direction`, in the root frame.
    pub fn orientation(&self, direction: Direction) -> Result<Orientation, MeasureError> {
        Ok(Orientation {
            direction,
            y_axis: self.y_axis()?,
        })
    }

    /// The orientation of the **content of `id`**: the one its children's `inline-start` follows.
    /// The element's own `direction`; to centre a child in its parent, use the parent's.
    pub fn content_orientation(&self, id: &ElementId) -> Result<Orientation, MeasureError> {
        self.orientation(self.element(id)?.direction)
    }

    /// The orientation of the **containing block of `id`** (ADR-0006): the direction of its
    /// parent element when it has one, otherwise the direction of the frame it sits in. An Arabic
    /// title in a left-to-right page starts at the page's left edge: its own direction does not
    /// decide that. A scene whose frames declare no direction up to the root (invalid) reads as
    /// left-to-right.
    pub fn container_orientation(&self, id: &ElementId) -> Result<Orientation, MeasureError> {
        let element = self.element(id)?;
        let direction = match &element.parent {
            Some(parent) => self.element(parent)?.direction,
            None => self
                .frames
                .direction_of(&element.frame)?
                .unwrap_or(Direction::Ltr),
        };
        self.orientation(direction)
    }

    /// A rectangle of `id`, given in the element's frame, in the root frame. Unknown
    /// (`not-applicable`) when the rectangle is ill-formed or the frame is rotated or skewed
    /// relative to the root.
    fn to_root(&self, id: &ElementId, rect: &Rect) -> Reading<Rect> {
        if !rect.is_well_formed() {
            return unknown(UnknownReason::NotApplicable);
        }
        let element = self.element(id)?;
        match frames::rect_to_root(&self.frames, &element.frame, rect)? {
            Some(r) => Ok(Measured::Known(r)),
            None => unknown(UnknownReason::NotApplicable),
        }
    }

    /// The rectangle of the named geometry of `id`, in the root frame. A geometry the adapter did
    /// not provide is unknown (`not-computed`); one it reported unknown keeps its reason.
    pub fn rect(&self, id: &ElementId, kind: GeometryKind) -> Reading<Rect> {
        let g = &self.element(id)?.geometry;
        let found: Option<Measured<Rect>> = match kind {
            GeometryKind::Layout => g.layout.map(|g| Measured::Known(g.rect)),
            GeometryKind::Ink => g.ink.as_ref().map(|m| match m {
                Measured::Known(g) => Measured::Known(g.rect),
                Measured::Unknown(u) => Measured::Unknown(*u),
            }),
            GeometryKind::Control => g.control.as_ref().map(|m| match m {
                Measured::Known(g) => Measured::Known(g.rect),
                Measured::Unknown(u) => Measured::Unknown(*u),
            }),
            GeometryKind::Visible => g.visible.as_ref().map(|m| match m {
                Measured::Known(v) => Measured::Known(v.rect),
                Measured::Unknown(u) => Measured::Unknown(*u),
            }),
        };
        match found {
            None => unknown(UnknownReason::NotComputed),
            Some(Measured::Unknown(u)) => Ok(Measured::Unknown(u)),
            Some(Measured::Known(r)) => self.to_root(id, &r),
        }
    }

    /// The clip rectangle recorded on `id`, in the root frame. Unknown (`not-applicable`) when
    /// the element is not clipped.
    pub fn clip_rect(&self, id: &ElementId) -> Reading<Rect> {
        match self.element(id)?.clip {
            Some(r) => self.to_root(id, &r),
            None => unknown(UnknownReason::NotApplicable),
        }
    }

    /// The y coordinate, in the root frame, of the alphabetic baseline of a single-line text
    /// element. Unknown when the element has no text, no measured lines (`not-computed`), more
    /// than one line (a block has no single baseline: `not-applicable`), or its frame turns or
    /// skews the baseline.
    pub fn baseline(&self, id: &ElementId) -> Reading<f64> {
        let element = self.element(id)?;
        let Some(text) = &element.text else {
            return unknown(UnknownReason::NotApplicable);
        };
        let line = match text.lines.as_slice() {
            [] => return unknown(UnknownReason::NotComputed),
            [one] => one,
            _ => return unknown(UnknownReason::NotApplicable),
        };
        let y = match line.baseline {
            Measured::Known(y) if y.is_finite() => y,
            Measured::Known(_) => return unknown(UnknownReason::NotApplicable),
            Measured::Unknown(u) => return Ok(Measured::Unknown(u)),
        };
        let [_, b, c, d, _, f] = self.frames.to_root(&element.frame)?.as_coeffs();
        // A horizontal baseline stays one only when y' depends on y alone.
        if b.abs() > 1e-12 * d.abs() || c.abs() > 1e-12 * d.abs() {
            return unknown(UnknownReason::NotApplicable);
        }
        Ok(Measured::Known(d * y + f))
    }
}
