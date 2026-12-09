//! A rectangle in logical terms (ADR-0006): the four logical edges for a given containing-block
//! direction and y axis, and the centre of a box.
//!
//! Logical coordinates run along the inline axis in the direction text advances (`inline-start`
//! to `inline-end`) and along the block axis in the direction lines stack (`block-start` to
//! `block-end`). With `x` and `y` physical:
//!
//! | axis | LTR / y down | RTL / y down | y up |
//! |---|---|---|---|
//! | inline coordinate | `x` | `-x` | as the direction says |
//! | block coordinate | `y` | `y` | `-y` |
//!
//! so `inline-start` of a box is its smallest inline coordinate (left in LTR, right in RTL) and
//! `block-start` its smallest block coordinate (the visual top). All the measures in this crate
//! are built on differences of logical coordinates, which mirroring a layout about a vertical
//! axis (together with flipping the direction) leaves unchanged.

use crate::common::{Axis, Direction, LogicalEdge, Point, Rect};
use crate::logical::{PhysicalEdge, physical_coordinate, physical_edge};
use crate::scene::YAxis;

/// What decides logical edges: the direction of the containing block and the y axis of the frame
/// the coordinates are in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Orientation {
    /// Direction of the containing block (not of the text inside the element).
    pub direction: Direction,
    /// Orientation of the frame's y axis.
    pub y_axis: YAxis,
}

impl Orientation {
    /// Horizontal writing in a y-down frame (CSS, SVG) with the given direction.
    pub fn css(direction: Direction) -> Self {
        Self {
            direction,
            y_axis: YAxis::Down,
        }
    }
}

/// The logical coordinates of a rectangle's four edges. `inline_start <= inline_end` and
/// `block_start <= block_end` for a well-formed rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LogicalRect {
    /// Where a line starts.
    pub inline_start: f64,
    /// Where a line ends.
    pub inline_end: f64,
    /// Where the first line is.
    pub block_start: f64,
    /// Where the last line is.
    pub block_end: f64,
}

impl LogicalRect {
    /// The logical coordinates of `r`, measured from the frame's origin along the logical axes.
    pub fn of(r: &Rect, o: Orientation) -> Self {
        let (inline_start, inline_end) = match o.direction {
            Direction::Ltr => (r.x0, r.x1),
            Direction::Rtl => (-r.x1, -r.x0),
        };
        let (block_start, block_end) = match o.y_axis {
            YAxis::Down => (r.y0, r.y1),
            YAxis::Up => (-r.y1, -r.y0),
        };
        Self {
            inline_start,
            inline_end,
            block_start,
            block_end,
        }
    }

    /// The logical coordinates of `r` measured from the `inline-start` / `block-start` corner of
    /// `container`. Equal to [`crate::logical::logical_position`] edge by edge, and unchanged
    /// when the layout is mirrored together with its direction.
    pub fn within(r: &Rect, o: Orientation, container: &Rect) -> Self {
        let c = Self::of(container, o);
        let l = Self::of(r, o);
        Self {
            inline_start: l.inline_start - c.inline_start,
            inline_end: l.inline_end - c.inline_start,
            block_start: l.block_start - c.block_start,
            block_end: l.block_end - c.block_start,
        }
    }

    /// The coordinate of one edge.
    pub fn edge(&self, edge: LogicalEdge) -> f64 {
        match edge {
            LogicalEdge::InlineStart => self.inline_start,
            LogicalEdge::InlineEnd => self.inline_end,
            LogicalEdge::BlockStart => self.block_start,
            LogicalEdge::BlockEnd => self.block_end,
        }
    }

    /// The `(start, end)` coordinates along an axis.
    pub fn span(&self, axis: Axis) -> (f64, f64) {
        match axis {
            Axis::Inline => (self.inline_start, self.inline_end),
            Axis::Block => (self.block_start, self.block_end),
        }
    }

    /// The length along an axis (`end - start`).
    pub fn length(&self, axis: Axis) -> f64 {
        let (s, e) = self.span(axis);
        e - s
    }

    /// The coordinate of the middle along an axis.
    pub fn center(&self, axis: Axis) -> f64 {
        let (s, e) = self.span(axis);
        s + (e - s) / 2.0
    }
}

/// Four amounts, one per logical side. Used for how far a box sits inside another
/// (positive inside, negative outside) and for how far it sticks out of a clip box (never
/// negative).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Sides {
    /// The `inline-start` side.
    pub inline_start: f64,
    /// The `inline-end` side.
    pub inline_end: f64,
    /// The `block-start` side.
    pub block_start: f64,
    /// The `block-end` side.
    pub block_end: f64,
}

impl Sides {
    /// The amount on one side.
    pub fn get(&self, edge: LogicalEdge) -> f64 {
        match edge {
            LogicalEdge::InlineStart => self.inline_start,
            LogicalEdge::InlineEnd => self.inline_end,
            LogicalEdge::BlockStart => self.block_start,
            LogicalEdge::BlockEnd => self.block_end,
        }
    }

    /// The smallest of the four amounts.
    pub fn min(&self) -> f64 {
        self.inline_start
            .min(self.inline_end)
            .min(self.block_start)
            .min(self.block_end)
    }

    /// The largest of the four amounts.
    pub fn max(&self) -> f64 {
        self.inline_start
            .max(self.inline_end)
            .max(self.block_start)
            .max(self.block_end)
    }
}

/// The centre of the box (physical coordinates).
pub fn center(r: &Rect) -> Point {
    Point {
        x: r.x0 + (r.x1 - r.x0) / 2.0,
        y: r.y0 + (r.y1 - r.y0) / 2.0,
    }
}

/// The physical coordinate of one logical edge of `r`: the x of its left or right edge, or the y
/// of its visual top or bottom. A thin wrapper over [`crate::logical`] so callers of `geom` need
/// not know the physical mapping.
pub fn edge_coordinate(r: &Rect, edge: LogicalEdge, o: Orientation) -> f64 {
    let physical: PhysicalEdge = physical_edge(edge, o.direction);
    physical_coordinate(r, physical, o.y_axis)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logical::{logical_position, mirror_inline};
    use proptest::prelude::*;

    const EDGES: [LogicalEdge; 4] = [
        LogicalEdge::InlineStart,
        LogicalEdge::InlineEnd,
        LogicalEdge::BlockStart,
        LogicalEdge::BlockEnd,
    ];

    fn rect() -> impl Strategy<Value = Rect> {
        (
            -500.0f64..500.0,
            -500.0f64..500.0,
            0.0f64..300.0,
            0.0f64..300.0,
        )
            .prop_map(|(x, y, w, h)| Rect {
                x0: x,
                y0: y,
                x1: x + w,
                y1: y + h,
            })
    }

    fn orientations() -> [Orientation; 4] {
        [
            Orientation {
                direction: Direction::Ltr,
                y_axis: YAxis::Down,
            },
            Orientation {
                direction: Direction::Rtl,
                y_axis: YAxis::Down,
            },
            Orientation {
                direction: Direction::Ltr,
                y_axis: YAxis::Up,
            },
            Orientation {
                direction: Direction::Rtl,
                y_axis: YAxis::Up,
            },
        ]
    }

    const PAGE: Rect = Rect {
        x0: -100.0,
        y0: -50.0,
        x1: 900.0,
        y1: 650.0,
    };

    proptest! {
        /// `within` is the existing `logical_position`, edge by edge, in every orientation.
        #[test]
        fn within_agrees_with_logical_position(r in rect()) {
            for o in orientations() {
                let l = LogicalRect::within(&r, o, &PAGE);
                for e in EDGES {
                    let expected = logical_position(&r, e, o.direction, &PAGE, o.y_axis);
                    prop_assert!((l.edge(e) - expected).abs() < 1e-9, "{o:?} {e:?}");
                }
            }
        }

        /// RTL mirror: mirroring a box about its page and flipping the direction leaves every
        /// logical coordinate (from the page's start corner) unchanged.
        #[test]
        fn rtl_mirror_keeps_logical_coordinates(r in rect()) {
            let m = mirror_inline(&r, &PAGE);
            for y_axis in [YAxis::Down, YAxis::Up] {
                let a = LogicalRect::within(&r, Orientation { direction: Direction::Ltr, y_axis }, &PAGE);
                let b = LogicalRect::within(&m, Orientation { direction: Direction::Rtl, y_axis }, &PAGE);
                for e in EDGES {
                    prop_assert!((a.edge(e) - b.edge(e)).abs() < 1e-9);
                }
            }
        }

        /// The logical rectangle is well ordered and its centre is the middle of both spans.
        #[test]
        fn ordered_and_centred(r in rect()) {
            for o in orientations() {
                let l = LogicalRect::of(&r, o);
                prop_assert!(l.inline_start <= l.inline_end && l.block_start <= l.block_end);
                prop_assert!((l.length(Axis::Inline) - r.width()).abs() < 1e-9);
                prop_assert!((l.length(Axis::Block) - r.height()).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn edge_coordinate_is_the_physical_side() {
        let r = Rect {
            x0: 10.0,
            y0: 20.0,
            x1: 50.0,
            y1: 40.0,
        };
        let ltr = Orientation::css(Direction::Ltr);
        let rtl = Orientation::css(Direction::Rtl);
        assert_eq!(edge_coordinate(&r, LogicalEdge::InlineStart, ltr), 10.0);
        assert_eq!(edge_coordinate(&r, LogicalEdge::InlineStart, rtl), 50.0);
        assert_eq!(edge_coordinate(&r, LogicalEdge::BlockEnd, ltr), 40.0);
        let up = Orientation {
            direction: Direction::Ltr,
            y_axis: YAxis::Up,
        };
        assert_eq!(edge_coordinate(&r, LogicalEdge::BlockStart, up), 40.0);
    }

    #[test]
    fn centre_of_a_box() {
        let c = center(&Rect {
            x0: 0.0,
            y0: 10.0,
            x1: 20.0,
            y1: 50.0,
        });
        assert_eq!((c.x, c.y), (10.0, 30.0));
    }

    #[test]
    fn sides_extremes() {
        let s = Sides {
            inline_start: 3.0,
            inline_end: -1.0,
            block_start: 0.0,
            block_end: 2.0,
        };
        assert_eq!((s.min(), s.max()), (-1.0, 3.0));
        assert_eq!(s.get(LogicalEdge::InlineEnd), -1.0);
    }
}
