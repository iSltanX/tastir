//! The measures on bare rectangles: pure numbers, in the unit of the rectangles. The scene-level
//! predicates in [`super::predicates`] resolve elements and geometries and wrap these values with
//! their unit and the geometry used.
//!
//! Every function takes the [`Orientation`] of the containing block, and works on logical
//! coordinates (see [`crate::geom::edges`]). Signs are therefore logical: a positive offset on
//! the inline axis points toward `inline-end` whichever side that is on the page. Mirroring a
//! layout about a vertical axis while flipping the direction leaves every value unchanged;
//! translating everything leaves every value unchanged; scaling by `k` multiplies lengths by `k`
//! and areas by `k²`.

use crate::common::{Axis, LogicalEdge, Rect};
use crate::geom::edges::{LogicalRect, Orientation, Sides};

/// How far the `edge` of `b` lies from the same `edge` of `a`, along the logical direction:
/// `edge(b) - edge(a)`. Positive when `b`'s edge is further toward the end of its axis.
pub fn edge_offset(a: &Rect, b: &Rect, edge: LogicalEdge, o: Orientation) -> f64 {
    LogicalRect::of(b, o).edge(edge) - LogicalRect::of(a, o).edge(edge)
}

/// The signed gap between `a` and `b` along `axis`: the free space between the nearer edges when
/// the two do not meet along that axis (positive), minus the shortest push that would separate
/// them when they do (negative or zero). Symmetric in `a` and `b`.
pub fn gap(a: &Rect, b: &Rect, axis: Axis, o: Orientation) -> f64 {
    let (a0, a1) = LogicalRect::of(a, o).span(axis);
    let (b0, b1) = LogicalRect::of(b, o).span(axis);
    (b0 - a1).max(a0 - b1)
}

/// How far `inner` lies inside `outer` on each logical side: positive when the side of `inner`
/// is inside, negative when it sticks out. `inner` is contained when [`Sides::min`] is not
/// negative.
pub fn insets(inner: &Rect, outer: &Rect, o: Orientation) -> Sides {
    let i = LogicalRect::of(inner, o);
    let c = LogicalRect::of(outer, o);
    Sides {
        inline_start: i.inline_start - c.inline_start,
        inline_end: c.inline_end - i.inline_end,
        block_start: i.block_start - c.block_start,
        block_end: c.block_end - i.block_end,
    }
}

/// The area of a rectangle.
pub fn area(r: &Rect) -> f64 {
    r.width() * r.height()
}

/// The intersection of two rectangles. `Some` also when they only touch (zero width or height,
/// zero area); `None` when they are apart.
pub fn intersection(a: &Rect, b: &Rect) -> Option<Rect> {
    let r = Rect {
        x0: a.x0.max(b.x0),
        y0: a.y0.max(b.y0),
        x1: a.x1.min(b.x1),
        y1: a.y1.min(b.y1),
    };
    (r.x0 <= r.x1 && r.y0 <= r.y1).then_some(r)
}

/// The area of the intersection (0 when apart or touching).
pub fn overlap_area(a: &Rect, b: &Rect) -> f64 {
    intersection(a, b).map_or(0.0, |r| area(&r))
}

/// How far `subject` extends beyond `bounds` on each logical side. Never negative: a side that
/// stays inside is 0. This is what a clip rectangle cuts off.
pub fn overflow(subject: &Rect, bounds: &Rect, o: Orientation) -> Sides {
    let outside = |inset: f64| (-inset).max(0.0);
    let i = insets(subject, bounds, o);
    Sides {
        inline_start: outside(i.inline_start),
        inline_end: outside(i.inline_end),
        block_start: outside(i.block_start),
        block_end: outside(i.block_end),
    }
}

/// The area of `subject` that lies outside `bounds`.
pub fn clipped_area(subject: &Rect, bounds: &Rect) -> f64 {
    (area(subject) - overlap_area(subject, bounds)).max(0.0)
}

/// How far the centre of `subject` is from the centre of `container` along `axis`:
/// `centre(subject) - centre(container)`, in logical direction.
pub fn center_offset(subject: &Rect, container: &Rect, axis: Axis, o: Orientation) -> f64 {
    LogicalRect::of(subject, o).center(axis) - LogicalRect::of(container, o).center(axis)
}

/// How far a horizontal line at physical `y` lies from the centre of `container` along the block
/// axis: `block(y) - centre_block(container)`. Positive when the line is below the centre (in
/// block order).
pub fn line_offset_from_center(y: f64, container: &Rect, o: Orientation) -> f64 {
    let block = match o.y_axis {
        crate::scene::YAxis::Down => y,
        crate::scene::YAxis::Up => -y,
    };
    block - LogicalRect::of(container, o).center(Axis::Block)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::Direction;
    use crate::logical::mirror_inline;
    use crate::scene::YAxis;
    use proptest::prelude::*;

    const PAGE: Rect = Rect {
        x0: 0.0,
        y0: 0.0,
        x1: 800.0,
        y1: 600.0,
    };
    const EDGES: [LogicalEdge; 4] = [
        LogicalEdge::InlineStart,
        LogicalEdge::InlineEnd,
        LogicalEdge::BlockStart,
        LogicalEdge::BlockEnd,
    ];
    const LTR: Orientation = Orientation {
        direction: Direction::Ltr,
        y_axis: YAxis::Down,
    };
    const RTL: Orientation = Orientation {
        direction: Direction::Rtl,
        y_axis: YAxis::Down,
    };

    fn rect() -> impl Strategy<Value = Rect> {
        (0.0f64..600.0, 0.0f64..400.0, 0.0f64..200.0, 0.0f64..200.0).prop_map(|(x, y, w, h)| Rect {
            x0: x,
            y0: y,
            x1: x + w,
            y1: y + h,
        })
    }

    fn mirror(r: &Rect) -> Rect {
        mirror_inline(r, &PAGE)
    }

    fn shift(r: &Rect, dx: f64, dy: f64) -> Rect {
        Rect {
            x0: r.x0 + dx,
            y0: r.y0 + dy,
            x1: r.x1 + dx,
            y1: r.y1 + dy,
        }
    }

    fn scale(r: &Rect, k: f64) -> Rect {
        Rect {
            x0: r.x0 * k,
            y0: r.y0 * k,
            x1: r.x1 * k,
            y1: r.y1 * k,
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs()))
    }

    fn sides_close(a: &Sides, b: &Sides) -> bool {
        EDGES.iter().all(|e| close(a.get(*e), b.get(*e)))
    }

    proptest! {
        /// RTL mirror: the mirrored layout read as RTL has the same logical values.
        #[test]
        fn mirror_keeps_every_value(a in rect(), b in rect()) {
            let (ma, mb) = (mirror(&a), mirror(&b));
            for e in EDGES {
                prop_assert!(close(edge_offset(&a, &b, e, LTR), edge_offset(&ma, &mb, e, RTL)));
            }
            for axis in [Axis::Inline, Axis::Block] {
                prop_assert!(close(gap(&a, &b, axis, LTR), gap(&ma, &mb, axis, RTL)));
                prop_assert!(close(center_offset(&a, &b, axis, LTR), center_offset(&ma, &mb, axis, RTL)));
            }
            prop_assert!(sides_close(&insets(&a, &b, LTR), &insets(&ma, &mb, RTL)));
            prop_assert!(sides_close(&overflow(&a, &b, LTR), &overflow(&ma, &mb, RTL)));
            prop_assert!(close(overlap_area(&a, &b), overlap_area(&ma, &mb)));
            prop_assert!(close(clipped_area(&a, &b), clipped_area(&ma, &mb)));
        }

        /// A translation of the whole layout changes nothing relative.
        #[test]
        fn translation_changes_nothing(a in rect(), b in rect(), dx in -500.0f64..500.0, dy in -500.0f64..500.0) {
            let (ta, tb) = (shift(&a, dx, dy), shift(&b, dx, dy));
            for o in [LTR, RTL] {
                for e in EDGES {
                    prop_assert!(close(edge_offset(&a, &b, e, o), edge_offset(&ta, &tb, e, o)));
                }
                for axis in [Axis::Inline, Axis::Block] {
                    prop_assert!(close(gap(&a, &b, axis, o), gap(&ta, &tb, axis, o)));
                    prop_assert!(close(center_offset(&a, &b, axis, o), center_offset(&ta, &tb, axis, o)));
                }
                prop_assert!(sides_close(&insets(&a, &b, o), &insets(&ta, &tb, o)));
                prop_assert!(sides_close(&overflow(&a, &b, o), &overflow(&ta, &tb, o)));
            }
            prop_assert!(close(overlap_area(&a, &b), overlap_area(&ta, &tb)));
        }

        /// Uniform scaling by k: distances by k, areas by k².
        #[test]
        fn scaling_multiplies_distances_by_k_and_areas_by_k_squared(a in rect(), b in rect(), k in 0.25f64..8.0) {
            let (sa, sb) = (scale(&a, k), scale(&b, k));
            for o in [LTR, RTL] {
                for e in EDGES {
                    prop_assert!(close(edge_offset(&a, &b, e, o) * k, edge_offset(&sa, &sb, e, o)));
                }
                for axis in [Axis::Inline, Axis::Block] {
                    prop_assert!(close(gap(&a, &b, axis, o) * k, gap(&sa, &sb, axis, o)));
                    prop_assert!(close(center_offset(&a, &b, axis, o) * k, center_offset(&sa, &sb, axis, o)));
                }
                let (i, si) = (insets(&a, &b, o), insets(&sa, &sb, o));
                prop_assert!(EDGES.iter().all(|e| close(i.get(*e) * k, si.get(*e))));
                let (v, sv) = (overflow(&a, &b, o), overflow(&sa, &sb, o));
                prop_assert!(EDGES.iter().all(|e| close(v.get(*e) * k, sv.get(*e))));
            }
            prop_assert!(close(overlap_area(&a, &b) * k * k, overlap_area(&sa, &sb)));
            prop_assert!(close(clipped_area(&a, &b) * k * k, clipped_area(&sa, &sb)));
            // Ratios are scale-free.
            let (oa, sa_area) = (overlap_area(&a, &b), area(&a));
            if sa_area > 1e-6 {
                prop_assert!(close(oa / sa_area, overlap_area(&sa, &sb) / area(&sa)));
            }
        }

        /// Overlap and clip are two views of one intersection.
        #[test]
        fn clip_and_overlap_add_up_to_the_box(a in rect(), b in rect()) {
            prop_assert!(close(overlap_area(&a, &b) + clipped_area(&a, &b), area(&a)));
        }

        /// `a` is inside `b` exactly when no inset is negative, and then nothing overflows.
        #[test]
        fn containment_and_overflow_agree(a in rect(), b in rect()) {
            for o in [LTR, RTL] {
                let inside = insets(&a, &b, o).min() >= 0.0;
                let out = overflow(&a, &b, o);
                prop_assert_eq!(inside, out.max() == 0.0);
                if inside {
                    prop_assert!(close(clipped_area(&a, &b), 0.0));
                }
            }
        }
    }

    #[test]
    fn alignment_on_the_inline_start_edge_follows_the_direction() {
        // Two boxes in a 800-wide page: a at x 100..300, b at x 130..230.
        let a = Rect {
            x0: 100.0,
            y0: 0.0,
            x1: 300.0,
            y1: 50.0,
        };
        let b = Rect {
            x0: 130.0,
            y0: 60.0,
            x1: 230.0,
            y1: 110.0,
        };
        // LTR: inline-start is the left edge, b starts 30 further along.
        assert_eq!(edge_offset(&a, &b, LogicalEdge::InlineStart, LTR), 30.0);
        // RTL on the same pixels: inline-start is the right edge; b's right edge (230) lies 70
        // to the left of a's (300), that is 70 further along the inline direction.
        assert_eq!(edge_offset(&a, &b, LogicalEdge::InlineStart, RTL), 70.0);
        // The block axis does not care about the direction.
        assert_eq!(edge_offset(&a, &b, LogicalEdge::BlockStart, RTL), 60.0);
    }

    #[test]
    fn gap_is_positive_apart_and_negative_when_meeting() {
        let a = Rect {
            x0: 0.0,
            y0: 0.0,
            x1: 10.0,
            y1: 10.0,
        };
        let apart = Rect {
            x0: 25.0,
            y0: 0.0,
            x1: 40.0,
            y1: 10.0,
        };
        assert_eq!(gap(&a, &apart, Axis::Inline, LTR), 15.0);
        assert_eq!(gap(&apart, &a, Axis::Inline, LTR), 15.0);
        let overlapping = Rect {
            x0: 6.0,
            y0: 0.0,
            x1: 20.0,
            y1: 10.0,
        };
        assert_eq!(gap(&a, &overlapping, Axis::Inline, LTR), -4.0);
        // Containment: the shortest push out is the smaller of the two ways.
        let inside = Rect {
            x0: 2.0,
            y0: 0.0,
            x1: 4.0,
            y1: 10.0,
        };
        assert_eq!(gap(&a, &inside, Axis::Inline, LTR), -4.0);
        // Along the block axis the same boxes share their whole extent.
        assert_eq!(gap(&a, &apart, Axis::Block, LTR), -10.0);
    }

    #[test]
    fn insets_and_overflow() {
        let outer = Rect {
            x0: 0.0,
            y0: 0.0,
            x1: 100.0,
            y1: 40.0,
        };
        let inner = Rect {
            x0: 10.0,
            y0: 5.0,
            x1: 108.0,
            y1: 38.0,
        };
        let i = insets(&inner, &outer, LTR);
        assert_eq!(
            (i.inline_start, i.inline_end, i.block_start, i.block_end),
            (10.0, -8.0, 5.0, 2.0)
        );
        let v = overflow(&inner, &outer, LTR);
        assert_eq!(
            (v.inline_start, v.inline_end, v.block_start, v.block_end),
            (0.0, 8.0, 0.0, 0.0)
        );
        // The same pixels read in RTL: the 8 that sticks out on the right is past `inline-start`.
        let v = overflow(&inner, &outer, RTL);
        assert_eq!((v.inline_start, v.inline_end), (8.0, 0.0));
        // 8 wide, 33 tall strip is outside.
        assert_eq!(clipped_area(&inner, &outer), 8.0 * 33.0);
    }

    #[test]
    fn touching_boxes_intersect_in_a_line_of_zero_area() {
        let a = Rect {
            x0: 0.0,
            y0: 0.0,
            x1: 10.0,
            y1: 10.0,
        };
        let b = Rect {
            x0: 10.0,
            y0: 0.0,
            x1: 20.0,
            y1: 10.0,
        };
        assert!(intersection(&a, &b).is_some());
        assert_eq!(overlap_area(&a, &b), 0.0);
        let far = Rect {
            x0: 11.0,
            y0: 0.0,
            x1: 20.0,
            y1: 10.0,
        };
        assert!(intersection(&a, &far).is_none());
    }

    #[test]
    fn centre_offset_points_toward_the_end_of_the_axis() {
        let container = Rect {
            x0: 0.0,
            y0: 0.0,
            x1: 100.0,
            y1: 40.0,
        };
        let child = Rect {
            x0: 20.0,
            y0: 10.0,
            x1: 60.0,
            y1: 30.0,
        };
        // child centre x = 40, container centre x = 50: 10 toward inline-start in LTR...
        assert_eq!(center_offset(&child, &container, Axis::Inline, LTR), -10.0);
        // ...and 10 toward inline-end in RTL (the same pixels, read from the right).
        assert_eq!(center_offset(&child, &container, Axis::Inline, RTL), 10.0);
        assert_eq!(center_offset(&child, &container, Axis::Block, LTR), 0.0);
        // A baseline at y = 26 against a centre line at y = 20: 6 below.
        assert_eq!(line_offset_from_center(26.0, &container, LTR), 6.0);
    }
}
