//! The repair request and the computation of an edit (ADR-0007). Pure functions; no I/O.
//!
//! A repair is asked as a [`RepairRequest`]: explicit edits (an element, a property, a value),
//! and objectives ([`crate::verify::Objective`]) that the repair must meet. An adapter applies the
//! edits in a copy of the source, measures the copy, and [`crate::verify::diff`] decides. Nothing
//! is declared repaired without that second measurement.
//!
//! **Computing an edit** for an objective that has no explicit edit:
//!
//! 1. *Direct projection onto the contract value* ([`project`]): the deviation an objective
//!    measures (measured − declared) is cancelled by shifting the subject by its opposite along the
//!    objective's axis. The shift is physical ([`Shift`], in the scene's root frame) so the adapter
//!    turns it into its own property (in HTML, `position: relative` offsets).
//! 2. *Sensitivity by trial rendering* ([`secant`]) when the projection is not enough (the medium
//!    defines position by another variable, the frame scales, the renderer snaps): the response of
//!    the deviation to the value is measured between two renders, and the next value is the one
//!    that response predicts cancels it. Each trial is a full render and measurement.

use serde::{Deserialize, Serialize};

use crate::common::{Axis, Direction, ElementId};
use crate::geom::edges::Orientation;
use crate::scene::YAxis;
use crate::verify::Objective;

/// Tag of a repair request.
pub const REQUEST_FORMAT: &str = "tastir.repair-request/0.1";

/// How an adapter writes an edit into an HTML source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Via {
    /// A declaration in the element's own `style` attribute (replacing one for the same property).
    #[default]
    Style,
    /// A rule for the element's selector in a `<style>` element added to the document head,
    /// declared `!important` so it wins over the element's own `style` attribute.
    Rule,
}

/// One edit: set `property` to `value` on `element`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    /// The element, by its scene identifier. Its source anchor comes from the scene.
    pub element: ElementId,
    /// The property (for HTML, a CSS property name such as `left` or `font-size`).
    pub property: String,
    /// The value, verbatim (for HTML, a CSS value such as `208px`).
    pub value: String,
}

/// A repair request: edits to apply together, and objectives they must meet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepairRequest {
    /// [`REQUEST_FORMAT`].
    pub format: String,
    /// How the edits are written in the source.
    #[serde(default)]
    pub via: Via,
    /// Explicit edits.
    #[serde(default)]
    pub edits: Vec<Edit>,
    /// Objectives. One whose subject no explicit edit touches is solved by projection
    /// ([`project`]) when its kind allows it.
    #[serde(default)]
    pub objectives: Vec<Objective>,
}

/// A physical shift in the root frame: `dx` to the right, `dy` along the frame's y axis.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shift {
    /// Horizontal shift, positive to the right.
    pub dx: f64,
    /// Vertical shift, positive along the frame's y axis.
    pub dy: f64,
}

/// The physical shift that moves a point by `logical` along `axis` (positive toward the end of
/// the axis) for the orientation `o` of the containing block: the inverse of the logical axes of
/// [`crate::geom::edges`].
pub fn logical_to_physical(logical: f64, axis: Axis, o: Orientation) -> Shift {
    match axis {
        Axis::Inline => Shift {
            dx: match o.direction {
                Direction::Ltr => logical,
                Direction::Rtl => -logical,
            },
            dy: 0.0,
        },
        Axis::Block => Shift {
            dx: 0.0,
            dy: match o.y_axis {
                YAxis::Down => logical,
                YAxis::Up => -logical,
            },
        },
    }
}

/// Direct projection: the shift of the subject that cancels `deviation` (measured − declared,
/// logical, as [`crate::verify::deviation`] gives it) along the objective's axis (the axis of
/// its edge, for an alignment), for the orientation `o` the deviation was measured in.
pub fn project(objective: &Objective, deviation: f64, o: Orientation) -> Shift {
    let axis = match objective {
        Objective::Center { axis, .. } => *axis,
        Objective::AlignEdge { edge, .. } => match edge {
            crate::common::LogicalEdge::InlineStart | crate::common::LogicalEdge::InlineEnd => {
                Axis::Inline
            }
            crate::common::LogicalEdge::BlockStart | crate::common::LogicalEdge::BlockEnd => {
                Axis::Block
            }
        },
    };
    logical_to_physical(-deviation, axis, o)
}

/// One secant step: given the deviation `r0` at value `v0` and `r1` at `v1` (two renders), the
/// value where the deviation is predicted to vanish, if the response is not flat.
pub fn secant(v0: f64, r0: f64, v1: f64, r1: f64) -> Option<f64> {
    let slope = (r1 - r0) / (v1 - v0);
    (slope.is_finite() && slope.abs() > f64::EPSILON).then(|| v1 - r1 / slope)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::{LogicalEdge, Unit};
    use crate::contract::{CenterTarget, Tolerance};

    fn center(axis: Axis) -> Objective {
        Objective::Center {
            subject: "s".into(),
            container: "c".into(),
            axis,
            target: CenterTarget::Ink,
            offset: None,
            tolerance: Tolerance {
                value: 0.5,
                unit: Unit::CssPx,
                reason: "test".into(),
            },
        }
    }

    #[test]
    fn projection_cancels_the_deviation_in_every_orientation() {
        for direction in [Direction::Ltr, Direction::Rtl] {
            for y_axis in [YAxis::Down, YAxis::Up] {
                let o = Orientation { direction, y_axis };
                // Block: a deviation of +2 (toward block-end) is undone by moving 2 toward block-start.
                let s = project(&center(Axis::Block), 2.0, o);
                assert_eq!(s.dx, 0.0);
                assert_eq!(s.dy, if y_axis == YAxis::Down { -2.0 } else { 2.0 });
                // Inline: +3 toward inline-end is undone by moving toward inline-start.
                let s = project(&center(Axis::Inline), 3.0, o);
                assert_eq!(s.dy, 0.0);
                assert_eq!(
                    s.dx,
                    if direction == Direction::Ltr {
                        -3.0
                    } else {
                        3.0
                    }
                );
            }
        }
    }

    #[test]
    fn mirrored_projection_mirrors_the_shift() {
        let ltr = project(
            &center(Axis::Inline),
            1.25,
            Orientation::css(Direction::Ltr),
        );
        let rtl = project(
            &center(Axis::Inline),
            1.25,
            Orientation::css(Direction::Rtl),
        );
        assert_eq!(ltr.dx, -rtl.dx);
        let align = Objective::AlignEdge {
            subject: "s".into(),
            reference: "r".into(),
            edge: LogicalEdge::BlockEnd,
            geometry: crate::common::GeometryKind::Layout,
            tolerance: Tolerance {
                value: 0.0,
                unit: Unit::CssPx,
                reason: "test".into(),
            },
        };
        assert_eq!(
            project(&align, -4.0, Orientation::css(Direction::Rtl)),
            Shift { dx: 0.0, dy: 4.0 }
        );
    }

    #[test]
    fn secant_finds_the_zero_of_a_linear_response() {
        // r(v) = 2v - 3: zero at 1.5.
        let r = |v: f64| 2.0 * v - 3.0;
        assert_eq!(secant(0.0, r(0.0), 1.0, r(1.0)), Some(1.5));
        assert_eq!(secant(0.0, 1.0, 1.0, 1.0), None);
    }

    #[test]
    fn a_request_reads_strictly() {
        let text = r##"{"format":"tastir.repair-request/0.1","edits":[{"element":"#a","property":"left","value":"8px"}]}"##;
        let r: RepairRequest = serde_json::from_str(text).unwrap();
        assert_eq!(r.via, Via::Style);
        assert_eq!(r.edits[0].property, "left");
        let typo = r##"{"format":"tastir.repair-request/0.1","edit":[]}"##;
        assert!(serde_json::from_str::<RepairRequest>(typo).is_err());
    }
}
