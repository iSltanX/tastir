//! Logical ↔ physical mapping (ADR-0006). Version 0 covers horizontal writing (`horizontal-tb`).
//!
//! The direction that decides `inline-start` is the direction of the *containing block*, not of
//! the text inside an element: an Arabic title in a left-to-right page still starts at the page's
//! left edge.

use crate::common::{Direction, LogicalEdge, Rect};
use crate::scene::YAxis;

/// A physical edge of a rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PhysicalEdge {
    /// Smallest x.
    Left,
    /// Largest x.
    Right,
    /// The visual top (smallest y when y grows down, largest when y grows up).
    Top,
    /// The visual bottom.
    Bottom,
}

/// The physical edge a logical edge maps to, for a containing block of direction `dir`.
pub fn physical_edge(edge: LogicalEdge, dir: Direction) -> PhysicalEdge {
    match (edge, dir) {
        (LogicalEdge::InlineStart, Direction::Ltr) | (LogicalEdge::InlineEnd, Direction::Rtl) => {
            PhysicalEdge::Left
        }
        (LogicalEdge::InlineEnd, Direction::Ltr) | (LogicalEdge::InlineStart, Direction::Rtl) => {
            PhysicalEdge::Right
        }
        (LogicalEdge::BlockStart, _) => PhysicalEdge::Top,
        (LogicalEdge::BlockEnd, _) => PhysicalEdge::Bottom,
    }
}

/// Coordinate of a physical edge of `r` in a frame whose y axis is `y_axis`.
pub fn physical_coordinate(r: &Rect, edge: PhysicalEdge, y_axis: YAxis) -> f64 {
    match (edge, y_axis) {
        (PhysicalEdge::Left, _) => r.x0,
        (PhysicalEdge::Right, _) => r.x1,
        (PhysicalEdge::Top, YAxis::Down) | (PhysicalEdge::Bottom, YAxis::Up) => r.y0,
        (PhysicalEdge::Bottom, YAxis::Down) | (PhysicalEdge::Top, YAxis::Up) => r.y1,
    }
}

/// Logical position of an edge: the distance from the containing block's matching start edge,
/// growing in the logical direction. Mirroring a layout leaves logical positions unchanged.
pub fn logical_position(
    r: &Rect,
    edge: LogicalEdge,
    dir: Direction,
    container: &Rect,
    y_axis: YAxis,
) -> f64 {
    let pe = physical_edge(edge, dir);
    let c = physical_coordinate(r, pe, y_axis);
    match (edge, dir) {
        (LogicalEdge::InlineStart | LogicalEdge::InlineEnd, Direction::Ltr) => c - container.x0,
        (LogicalEdge::InlineStart | LogicalEdge::InlineEnd, Direction::Rtl) => container.x1 - c,
        (LogicalEdge::BlockStart | LogicalEdge::BlockEnd, _) => match y_axis {
            YAxis::Down => c - container.y0,
            YAxis::Up => container.y1 - c,
        },
    }
}

/// Mirror a rectangle about the vertical axis of `container` (what an RTL version of a
/// template does to every box).
pub fn mirror_inline(r: &Rect, container: &Rect) -> Rect {
    Rect {
        x0: container.x0 + container.x1 - r.x1,
        y0: r.y0,
        x1: container.x0 + container.x1 - r.x0,
        y1: r.y1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn rect() -> impl Strategy<Value = Rect> {
        (0.0f64..500.0, 0.0f64..500.0, 0.0f64..200.0, 0.0f64..200.0).prop_map(|(x, y, w, h)| Rect {
            x0: x,
            y0: y,
            x1: x + w,
            y1: y + h,
        })
    }

    const PAGE: Rect = Rect {
        x0: 0.0,
        y0: 0.0,
        x1: 720.0,
        y1: 440.0,
    };

    proptest! {
        /// An LTR layout and its RTL mirror have the same logical positions on every edge.
        #[test]
        fn mirror_preserves_logical_positions(r in rect()) {
            let m = mirror_inline(&r, &PAGE);
            for edge in [LogicalEdge::InlineStart, LogicalEdge::InlineEnd, LogicalEdge::BlockStart, LogicalEdge::BlockEnd] {
                let a = logical_position(&r, edge, Direction::Ltr, &PAGE, YAxis::Down);
                let b = logical_position(&m, edge, Direction::Rtl, &PAGE, YAxis::Down);
                prop_assert!((a - b).abs() < 1e-9, "{edge:?}: {a} vs {b}");
            }
        }

        /// Translating the whole layout (box and container) leaves logical positions unchanged.
        #[test]
        fn translation_invariance(r in rect(), dx in -300.0f64..300.0, dy in -300.0f64..300.0) {
            let t = |q: &Rect| Rect { x0: q.x0 + dx, y0: q.y0 + dy, x1: q.x1 + dx, y1: q.y1 + dy };
            for dir in [Direction::Ltr, Direction::Rtl] {
                for edge in [LogicalEdge::InlineStart, LogicalEdge::BlockEnd] {
                    let a = logical_position(&r, edge, dir, &PAGE, YAxis::Down);
                    let b = logical_position(&t(&r), edge, dir, &t(&PAGE), YAxis::Down);
                    prop_assert!((a - b).abs() < 1e-9);
                }
            }
        }

        /// Uniform scaling scales logical positions by the same factor.
        #[test]
        fn uniform_scaling(r in rect(), k in 0.25f64..4.0) {
            let s = |q: &Rect| Rect { x0: q.x0 * k, y0: q.y0 * k, x1: q.x1 * k, y1: q.y1 * k };
            let a = logical_position(&r, LogicalEdge::InlineStart, Direction::Rtl, &PAGE, YAxis::Down);
            let b = logical_position(&s(&r), LogicalEdge::InlineStart, Direction::Rtl, &s(&PAGE), YAxis::Down);
            prop_assert!((a * k - b).abs() < 1e-6);
        }
    }

    #[test]
    fn rtl_inline_start_is_the_right_edge() {
        assert_eq!(
            physical_edge(LogicalEdge::InlineStart, Direction::Rtl),
            PhysicalEdge::Right
        );
        assert_eq!(
            physical_edge(LogicalEdge::InlineEnd, Direction::Rtl),
            PhysicalEdge::Left
        );
    }

    #[test]
    fn y_up_frames_swap_top_and_bottom() {
        let r = Rect {
            x0: 0.0,
            y0: 10.0,
            x1: 5.0,
            y1: 30.0,
        };
        assert_eq!(physical_coordinate(&r, PhysicalEdge::Top, YAxis::Up), 30.0);
        assert_eq!(
            physical_coordinate(&r, PhysicalEdge::Top, YAxis::Down),
            10.0
        );
    }
}
