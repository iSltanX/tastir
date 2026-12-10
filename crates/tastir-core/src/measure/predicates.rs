//! The predicates over the elements of a scene. See the [module documentation](super) for the
//! conventions; each function states what its value is and which geometries it used.

use crate::common::{
    Axis, ElementId, GeometryKind, LogicalEdge, Measured, Quantity, UnknownReason,
};
use crate::contract::CenterTarget;
use crate::geom::edges::Orientation;
use crate::measure::rect;
use crate::measure::view::SceneView;
use crate::measure::{
    Basis, Clip, ClipBounds, ClipSource, Containment, Measurement, Overlap, Reading,
};

/// Unwrap a known value or return the unknown (with its reason) from the enclosing function.
macro_rules! known {
    ($reading:expr) => {
        match $reading? {
            Measured::Known(v) => v,
            Measured::Unknown(u) => return Ok(Measured::Unknown(u)),
        }
    };
}

fn unknown<T>(reason: UnknownReason) -> Reading<T> {
    Ok(Measured::unknown(reason))
}

/// How far the `edge` of `b` lies from the same edge of `a`: `edge(b) - edge(a)` in logical
/// coordinates (positive when `b`'s edge is further toward the end of its axis), both measured on
/// `geometry`. Aligned edges give 0. The orientation is that of the containing block the two
/// elements share (see [`SceneView::container_orientation`]).
pub fn align_edge(
    view: &SceneView<'_>,
    a: &ElementId,
    b: &ElementId,
    edge: LogicalEdge,
    geometry: GeometryKind,
    o: Orientation,
) -> Reading<Measurement> {
    let ra = known!(view.rect(a, geometry));
    let rb = known!(view.rect(b, geometry));
    Ok(Measured::Known(Measurement {
        value: Quantity {
            value: rect::edge_offset(&ra, &rb, edge, o),
            unit: view.unit()?,
        },
        subject: Basis::Geometry(geometry),
        reference: Basis::Geometry(geometry),
        axis: None,
        edge: Some(edge),
    }))
}

/// The signed gap between `a` and `b` along `axis`, both measured on `geometry`: positive free
/// space between the nearer edges when they do not meet along that axis, negative (minus the
/// shortest push that separates them) when they do. Symmetric in `a` and `b`.
pub fn distance(
    view: &SceneView<'_>,
    a: &ElementId,
    b: &ElementId,
    axis: Axis,
    geometry: GeometryKind,
    o: Orientation,
) -> Reading<Measurement> {
    let ra = known!(view.rect(a, geometry));
    let rb = known!(view.rect(b, geometry));
    Ok(Measured::Known(Measurement {
        value: Quantity {
            value: rect::gap(&ra, &rb, axis, o),
            unit: view.unit()?,
        },
        subject: Basis::Geometry(geometry),
        reference: Basis::Geometry(geometry),
        axis: Some(axis),
        edge: None,
    }))
}

/// How far the `inner` element's geometry sits inside the `outer` element's, on each logical
/// side (the four insets are the measurement; `contained` only says none is negative).
pub fn contains(
    view: &SceneView<'_>,
    outer: &ElementId,
    outer_geometry: GeometryKind,
    inner: &ElementId,
    inner_geometry: GeometryKind,
    o: Orientation,
) -> Reading<Containment> {
    let ro = known!(view.rect(outer, outer_geometry));
    let ri = known!(view.rect(inner, inner_geometry));
    let insets = rect::insets(&ri, &ro, o);
    Ok(Measured::Known(Containment {
        insets,
        unit: view.unit()?,
        contained: insets.min() >= 0.0,
        inner: inner_geometry,
        outer: outer_geometry,
    }))
}

/// The intersection of two elements' geometries: its rectangle, extents and area.
pub fn overlap(
    view: &SceneView<'_>,
    first: &ElementId,
    first_geometry: GeometryKind,
    second: &ElementId,
    second_geometry: GeometryKind,
) -> Reading<Overlap> {
    let ra = known!(view.rect(first, first_geometry));
    let rb = known!(view.rect(second, second_geometry));
    let intersection = rect::intersection(&ra, &rb);
    let area = rect::overlap_area(&ra, &rb);
    let share = |box_area: f64| (box_area > 0.0).then(|| area / box_area);
    Ok(Measured::Known(Overlap {
        intersection,
        width: intersection.map_or(0.0, |r| r.width()),
        height: intersection.map_or(0.0, |r| r.height()),
        area,
        unit: view.unit()?,
        fraction_of_first: share(rect::area(&ra)),
        fraction_of_second: share(rect::area(&rb)),
        first: first_geometry,
        second: second_geometry,
    }))
}

/// What a clip box cuts off the `subject_geometry` of `subject`: the overflow on each logical
/// side, the clipped area and the share that stays visible.
pub fn clip(
    view: &SceneView<'_>,
    subject: &ElementId,
    subject_geometry: GeometryKind,
    bounds: ClipBounds<'_>,
    o: Orientation,
) -> Reading<Clip> {
    let rs = known!(view.rect(subject, subject_geometry));
    let (rb, source) = match bounds {
        ClipBounds::Element { id, geometry } => (
            known!(view.rect(id, geometry)),
            ClipSource::Element(geometry),
        ),
        ClipBounds::OwnClip => (known!(view.clip_rect(subject)), ClipSource::OwnClip),
    };
    let subject_area = rect::area(&rs);
    let clipped_area = rect::clipped_area(&rs, &rb);
    Ok(Measured::Known(Clip {
        overflow: rect::overflow(&rs, &rb, o),
        unit: view.unit()?,
        clipped_area,
        subject_area,
        visible_fraction: (subject_area > 0.0).then(|| 1.0 - clipped_area / subject_area),
        subject: subject_geometry,
        bounds: source,
    }))
}

/// How far `subject` is from the centre of `container` along `axis`, centring by the named
/// `target` (ADR-0005): the value is `position(subject) - centre(container)` in logical
/// direction, so 0 is centred, positive is displaced toward the end of the axis.
///
/// The container is always taken on its `layout` box. The subject is taken as:
///
/// - [`CenterTarget::Box`]: its `layout` box, centre to centre;
/// - [`CenterTarget::Ink`]: its analytic `ink` bounds, centre to centre (the centre of the ink
///   *box*, not the centre of mass; the latter is [`crate::geom::moments`]);
/// - [`CenterTarget::Baseline`]: the baseline of a single-line text element against the
///   container's centre line, on the block axis only. The contract's declared offset is not
///   applied here: the rule compares this value with it. On the inline axis, or for an element
///   without exactly one measured line, the answer is unknown (`not-applicable`).
pub fn center(
    view: &SceneView<'_>,
    subject: &ElementId,
    container: &ElementId,
    axis: Axis,
    target: CenterTarget,
    o: Orientation,
) -> Reading<Measurement> {
    let unit = view.unit()?;
    let container_box = known!(view.rect(container, GeometryKind::Layout));
    let reference = Basis::Geometry(GeometryKind::Layout);
    let (value, subject_basis) = match target {
        CenterTarget::Box | CenterTarget::Ink => {
            let kind = if target == CenterTarget::Box {
                GeometryKind::Layout
            } else {
                GeometryKind::Ink
            };
            let r = known!(view.rect(subject, kind));
            (
                rect::center_offset(&r, &container_box, axis, o),
                Basis::Geometry(kind),
            )
        }
        CenterTarget::Baseline => {
            if axis != Axis::Block {
                return unknown(UnknownReason::NotApplicable);
            }
            let y = known!(view.baseline(subject));
            (
                rect::line_offset_from_center(y, &container_box, o),
                Basis::Baseline,
            )
        }
    };
    Ok(Measured::Known(Measurement {
        value: Quantity { value, unit },
        subject: subject_basis,
        reference,
        axis: Some(axis),
        edge: None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::{Direction, GeometrySource, Rect, Unit};
    use crate::logical::mirror_inline;
    use crate::measure::MeasureError;
    use crate::scene::{
        AdapterInfo, Element, ElementKind, Frame, Geometries, Geometry, Media, Scene, SceneFormat,
        SourceAnchor, SourceDocument, TextBlock, TextLine, YAxis,
    };
    use crate::text::{OffsetUnit, TextRange};
    use proptest::prelude::*;

    const PAGE: Rect = Rect {
        x0: 0.0,
        y0: 0.0,
        x1: 800.0,
        y1: 600.0,
    };

    fn r(x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
        Rect { x0, y0, x1, y1 }
    }

    /// One element: layout box, optional ink box (or explicit unknown), optional parent and
    /// optional single-line baseline.
    struct Spec {
        id: &'static str,
        parent: Option<&'static str>,
        layout: Rect,
        ink: Option<Measured<Rect>>,
        baseline: Option<f64>,
        clip: Option<Rect>,
    }

    fn spec(id: &'static str, parent: Option<&'static str>, layout: Rect) -> Spec {
        Spec {
            id,
            parent,
            layout,
            ink: None,
            baseline: None,
            clip: None,
        }
    }

    fn geometry(rect: Rect, source: GeometrySource) -> Geometry {
        Geometry { rect, source }
    }

    fn scene(direction: Direction, specs: &[Spec]) -> Scene {
        let root = Frame {
            id: "page".into(),
            parent: None,
            unit: Unit::CssPx,
            y_axis: YAxis::Down,
            direction: Some(direction),
            transform: crate::scene::IDENTITY,
            device_pixel_ratio: None,
            extent: Some(PAGE),
        };
        let elements = specs
            .iter()
            .enumerate()
            .map(|(i, s)| Element {
                id: s.id.into(),
                kind: if s.baseline.is_some() {
                    ElementKind::Text
                } else {
                    ElementKind::Box
                },
                anchor: SourceAnchor::None,
                frame: "page".into(),
                parent: s.parent.map(ElementId::from),
                paint_order: i as u32,
                tag: None,
                direction,
                clip: s.clip,
                paint: None,
                geometry: Geometries {
                    layout: Some(geometry(s.layout, GeometrySource::Adapter)),
                    ink: s.ink.clone().map(|m| match m {
                        Measured::Known(rect) => {
                            Measured::Known(geometry(rect, GeometrySource::CoreAnalytic))
                        }
                        Measured::Unknown(u) => Measured::Unknown(u),
                    }),
                    control: None,
                    visible: None,
                },
                text: s.baseline.map(|baseline| TextBlock {
                    content: "x".into(),
                    lines: vec![TextLine {
                        range: TextRange {
                            start: 0,
                            end: 1,
                            unit: OffsetUnit::Codepoint,
                        },
                        layout: s.layout,
                        baseline: Measured::Known(baseline),
                    }],
                    runs: vec![],
                }),
                computed: Default::default(),
            })
            .collect();
        Scene {
            format: SceneFormat::V0_2,
            source: SourceDocument {
                media: Media::Html,
                uri: None,
                sha256: None,
            },
            adapter: AdapterInfo {
                name: "t".into(),
                version: "0".into(),
                engine: None,
                platform: None,
            },
            root_frame: "page".into(),
            frames: vec![root],
            fonts: vec![],
            elements,
        }
    }

    /// The same scene as an RTL page: every rectangle mirrored about the page, directions
    /// flipped.
    fn mirrored(specs: &[Spec]) -> Vec<Spec> {
        specs
            .iter()
            .map(|s| Spec {
                id: s.id,
                parent: s.parent,
                layout: mirror_inline(&s.layout, &PAGE),
                ink: s.ink.clone().map(|m| match m {
                    Measured::Known(rect) => Measured::Known(mirror_inline(&rect, &PAGE)),
                    u => u,
                }),
                baseline: s.baseline,
                clip: s.clip.map(|c| mirror_inline(&c, &PAGE)),
            })
            .collect()
    }

    fn id(s: &str) -> ElementId {
        s.into()
    }

    fn value(m: Reading<Measurement>) -> f64 {
        match m.unwrap() {
            Measured::Known(m) => m.value.value,
            Measured::Unknown(u) => panic!("unknown: {u:?}"),
        }
    }

    #[test]
    fn alignment_is_the_logical_edge_difference_with_unit_and_geometry() {
        let specs = [
            spec("a", None, r(100.0, 0.0, 300.0, 50.0)),
            spec("b", None, r(130.0, 60.0, 230.0, 110.0)),
        ];
        let ltr = scene(Direction::Ltr, &specs);
        let view = SceneView::new(&ltr);
        let o = view.container_orientation(&id("a")).unwrap();
        let m = align_edge(
            &view,
            &id("a"),
            &id("b"),
            LogicalEdge::InlineStart,
            GeometryKind::Layout,
            o,
        )
        .unwrap()
        .known()
        .copied()
        .unwrap();
        assert_eq!(
            m.value,
            Quantity {
                value: 30.0,
                unit: Unit::CssPx
            }
        );
        assert_eq!(m.subject, Basis::Geometry(GeometryKind::Layout));
        assert_eq!(m.edge, Some(LogicalEdge::InlineStart));
    }

    #[test]
    fn every_predicate_gives_the_same_logical_values_on_the_rtl_mirror() {
        let mut inked = spec("c", Some("box"), r(40.0, 20.0, 160.0, 60.0));
        inked.ink = Some(Measured::Known(r(52.0, 24.0, 150.0, 58.0)));
        inked.baseline = Some(50.0);
        let mut clipped = spec("d", Some("box"), r(10.0, 5.0, 190.0, 75.0));
        clipped.clip = Some(r(0.0, 0.0, 180.0, 70.0));
        let ltr_specs = [
            spec("box", None, r(100.0, 100.0, 300.0, 180.0)),
            spec("a", None, r(100.0, 0.0, 300.0, 50.0)),
            spec("b", None, r(130.0, 60.0, 230.0, 110.0)),
            inked,
            clipped,
        ];
        // Children of `box` are given relative to the box in this fixture only for readability;
        // they are page coordinates, so move them onto the box.
        let place = |s: &Spec| Spec {
            id: s.id,
            parent: s.parent,
            layout: if s.parent.is_some() {
                shift(&s.layout, 100.0, 100.0)
            } else {
                s.layout
            },
            ink: s.ink.clone().map(|m| match m {
                Measured::Known(rect) => Measured::Known(shift(&rect, 100.0, 100.0)),
                u => u,
            }),
            baseline: s.baseline.map(|b| b + 100.0),
            clip: s.clip.map(|c| shift(&c, 100.0, 100.0)),
        };
        let ltr_specs: Vec<Spec> = ltr_specs.iter().map(place).collect();
        let rtl_specs = mirrored(&ltr_specs);
        let (ltr, rtl) = (
            scene(Direction::Ltr, &ltr_specs),
            scene(Direction::Rtl, &rtl_specs),
        );
        let (vl, vr) = (SceneView::new(&ltr), SceneView::new(&rtl));
        let (ol, or) = (
            vl.orientation(Direction::Ltr).unwrap(),
            vr.orientation(Direction::Rtl).unwrap(),
        );
        // The orientation helpers agree with the explicit ones.
        assert_eq!(vl.container_orientation(&id("c")).unwrap(), ol);
        assert_eq!(vr.container_orientation(&id("c")).unwrap(), or);

        for edge in [
            LogicalEdge::InlineStart,
            LogicalEdge::InlineEnd,
            LogicalEdge::BlockStart,
            LogicalEdge::BlockEnd,
        ] {
            let g = GeometryKind::Layout;
            let l = value(align_edge(&vl, &id("a"), &id("b"), edge, g, ol));
            let rr = value(align_edge(&vr, &id("a"), &id("b"), edge, g, or));
            assert!((l - rr).abs() < 1e-9, "{edge:?}");
        }
        for axis in [Axis::Inline, Axis::Block] {
            let l = value(distance(
                &vl,
                &id("a"),
                &id("b"),
                axis,
                GeometryKind::Layout,
                ol,
            ));
            let rr = value(distance(
                &vr,
                &id("a"),
                &id("b"),
                axis,
                GeometryKind::Layout,
                or,
            ));
            assert!((l - rr).abs() < 1e-9);
            for target in [CenterTarget::Box, CenterTarget::Ink] {
                let l = value(center(&vl, &id("c"), &id("box"), axis, target, ol));
                let rr = value(center(&vr, &id("c"), &id("box"), axis, target, or));
                assert!((l - rr).abs() < 1e-9, "{axis:?} {target:?}");
            }
        }
        let l = value(center(
            &vl,
            &id("c"),
            &id("box"),
            Axis::Block,
            CenterTarget::Baseline,
            ol,
        ));
        let rr = value(center(
            &vr,
            &id("c"),
            &id("box"),
            Axis::Block,
            CenterTarget::Baseline,
            or,
        ));
        assert!((l - rr).abs() < 1e-9);

        let cl = contains(
            &vl,
            &id("box"),
            GeometryKind::Layout,
            &id("d"),
            GeometryKind::Layout,
            ol,
        )
        .unwrap();
        let cr = contains(
            &vr,
            &id("box"),
            GeometryKind::Layout,
            &id("d"),
            GeometryKind::Layout,
            or,
        )
        .unwrap();
        let (cl, cr) = (*cl.known().unwrap(), *cr.known().unwrap());
        assert_eq!(cl.contained, cr.contained);
        for e in [
            LogicalEdge::InlineStart,
            LogicalEdge::InlineEnd,
            LogicalEdge::BlockStart,
            LogicalEdge::BlockEnd,
        ] {
            assert!((cl.insets.get(e) - cr.insets.get(e)).abs() < 1e-9);
        }
        let kl = clip(&vl, &id("d"), GeometryKind::Layout, ClipBounds::OwnClip, ol).unwrap();
        let kr = clip(&vr, &id("d"), GeometryKind::Layout, ClipBounds::OwnClip, or).unwrap();
        let (kl, kr) = (*kl.known().unwrap(), *kr.known().unwrap());
        for e in [
            LogicalEdge::InlineStart,
            LogicalEdge::InlineEnd,
            LogicalEdge::BlockStart,
            LogicalEdge::BlockEnd,
        ] {
            assert!((kl.overflow.get(e) - kr.overflow.get(e)).abs() < 1e-9);
        }
        assert!((kl.clipped_area - kr.clipped_area).abs() < 1e-9);
        let ol_ = overlap(
            &vl,
            &id("a"),
            GeometryKind::Layout,
            &id("b"),
            GeometryKind::Layout,
        )
        .unwrap();
        let or_ = overlap(
            &vr,
            &id("a"),
            GeometryKind::Layout,
            &id("b"),
            GeometryKind::Layout,
        )
        .unwrap();
        assert!((ol_.known().unwrap().area - or_.known().unwrap().area).abs() < 1e-9);
    }

    fn shift(r: &Rect, dx: f64, dy: f64) -> Rect {
        Rect {
            x0: r.x0 + dx,
            y0: r.y0 + dy,
            x1: r.x1 + dx,
            y1: r.y1 + dy,
        }
    }

    #[test]
    fn centring_names_its_target_and_the_three_targets_differ() {
        // A label whose layout box is perfectly centred in its button, but whose ink sits 6 px
        // to the right and whose baseline sits 3 px below the centre line.
        let mut label = spec("label", Some("button"), r(60.0, 30.0, 140.0, 70.0));
        label.ink = Some(Measured::Known(r(70.0, 36.0, 140.0, 62.0)));
        label.baseline = Some(63.0);
        let specs = [spec("button", None, r(50.0, 20.0, 150.0, 80.0)), label];
        let s = scene(Direction::Ltr, &specs);
        let view = SceneView::new(&s);
        let o = view.content_orientation(&id("button")).unwrap();
        let get = |target, axis| {
            center(&view, &id("label"), &id("button"), axis, target, o)
                .unwrap()
                .known()
                .copied()
                .unwrap()
        };
        let by_box = get(CenterTarget::Box, Axis::Inline);
        let by_ink = get(CenterTarget::Ink, Axis::Inline);
        assert_eq!(by_box.value.value, 0.0);
        assert_eq!(by_ink.value.value, 5.0);
        assert_eq!(by_ink.subject, Basis::Geometry(GeometryKind::Ink));
        assert_eq!(by_ink.reference, Basis::Geometry(GeometryKind::Layout));
        assert_eq!(get(CenterTarget::Ink, Axis::Block).value.value, -1.0);
        // Baseline at 63, container centre line at y = 50.
        let by_baseline = get(CenterTarget::Baseline, Axis::Block);
        assert_eq!(by_baseline.value.value, 13.0);
        assert_eq!(by_baseline.subject, Basis::Baseline);
        // A baseline has no meaning on the inline axis.
        let inline = center(
            &view,
            &id("label"),
            &id("button"),
            Axis::Inline,
            CenterTarget::Baseline,
            o,
        )
        .unwrap();
        assert_eq!(inline, Measured::unknown(UnknownReason::NotApplicable));
    }

    #[test]
    fn missing_geometry_is_an_explicit_unknown_never_a_zero() {
        let mut a = spec("a", None, r(0.0, 0.0, 10.0, 10.0));
        a.ink = Some(Measured::unknown(UnknownReason::FontFileUnavailable));
        let b = spec("b", None, r(20.0, 0.0, 30.0, 10.0)); // no ink at all
        let s = scene(Direction::Ltr, &[a, b]);
        let view = SceneView::new(&s);
        let o = view.orientation(Direction::Ltr).unwrap();
        // The adapter said why the ink is missing: that reason is kept.
        let m = align_edge(
            &view,
            &id("a"),
            &id("b"),
            LogicalEdge::InlineStart,
            GeometryKind::Ink,
            o,
        )
        .unwrap();
        assert_eq!(m, Measured::unknown(UnknownReason::FontFileUnavailable));
        // The adapter did not provide it: not computed.
        let m = distance(
            &view,
            &id("b"),
            &id("a"),
            Axis::Inline,
            GeometryKind::Ink,
            o,
        )
        .unwrap();
        assert_eq!(m, Measured::unknown(UnknownReason::NotComputed));
        let m = contains(
            &view,
            &id("a"),
            GeometryKind::Layout,
            &id("b"),
            GeometryKind::Visible,
            o,
        )
        .unwrap();
        assert_eq!(m, Measured::unknown(UnknownReason::NotComputed));
        assert_eq!(
            overlap(
                &view,
                &id("a"),
                GeometryKind::Ink,
                &id("b"),
                GeometryKind::Layout
            )
            .unwrap(),
            Measured::unknown(UnknownReason::FontFileUnavailable)
        );
        // Not clipped: no clip rectangle to measure against.
        assert_eq!(
            clip(
                &view,
                &id("a"),
                GeometryKind::Layout,
                ClipBounds::OwnClip,
                o
            )
            .unwrap(),
            Measured::unknown(UnknownReason::NotApplicable)
        );
        // A text element without measured lines.
        let m = center(
            &view,
            &id("a"),
            &id("b"),
            Axis::Block,
            CenterTarget::Baseline,
            o,
        )
        .unwrap();
        assert_eq!(m, Measured::unknown(UnknownReason::NotApplicable));
        // A reference to an element that does not exist is an error, not an unknown.
        assert!(matches!(
            distance(
                &view,
                &id("a"),
                &id("zzz"),
                Axis::Inline,
                GeometryKind::Layout,
                o
            ),
            Err(MeasureError::UnknownElement(_))
        ));
    }

    #[test]
    fn a_multi_line_block_has_no_single_baseline() {
        let mut t = spec("t", None, r(0.0, 0.0, 100.0, 60.0));
        t.baseline = Some(20.0);
        let mut s = scene(
            Direction::Ltr,
            &[t, spec("c", None, r(0.0, 0.0, 100.0, 60.0))],
        );
        let line = s.elements[0].text.as_ref().unwrap().lines[0].clone();
        s.elements[0].text.as_mut().unwrap().lines.push(line);
        let view = SceneView::new(&s);
        let o = view.orientation(Direction::Ltr).unwrap();
        let m = center(
            &view,
            &id("t"),
            &id("c"),
            Axis::Block,
            CenterTarget::Baseline,
            o,
        )
        .unwrap();
        assert_eq!(m, Measured::unknown(UnknownReason::NotApplicable));
    }

    #[test]
    fn overlap_and_clip_report_areas_with_their_unit() {
        let mut d = spec("d", None, r(0.0, 0.0, 100.0, 50.0));
        d.clip = Some(r(0.0, 0.0, 90.0, 50.0));
        let s = scene(
            Direction::Ltr,
            &[d, spec("e", None, r(80.0, 25.0, 140.0, 100.0))],
        );
        let view = SceneView::new(&s);
        let o = view.orientation(Direction::Ltr).unwrap();
        let ov = *overlap(
            &view,
            &id("d"),
            GeometryKind::Layout,
            &id("e"),
            GeometryKind::Layout,
        )
        .unwrap()
        .known()
        .unwrap();
        assert_eq!(
            (ov.width, ov.height, ov.area, ov.unit),
            (20.0, 25.0, 500.0, Unit::CssPx)
        );
        assert_eq!(ov.fraction_of_first, Some(500.0 / 5000.0));
        let k = *clip(
            &view,
            &id("d"),
            GeometryKind::Layout,
            ClipBounds::OwnClip,
            o,
        )
        .unwrap()
        .known()
        .unwrap();
        assert_eq!(k.overflow.inline_end, 10.0);
        assert_eq!(k.overflow.inline_start, 0.0);
        assert_eq!((k.clipped_area, k.subject_area), (500.0, 5000.0));
        assert_eq!(k.visible_fraction, Some(0.9));
        assert_eq!(k.bounds, ClipSource::OwnClip);
        // Against another element's box.
        let k = *clip(
            &view,
            &id("e"),
            GeometryKind::Layout,
            ClipBounds::Element {
                id: &id("d"),
                geometry: GeometryKind::Layout,
            },
            o,
        )
        .unwrap()
        .known()
        .unwrap();
        assert_eq!(k.overflow.inline_end, 40.0);
        assert_eq!(k.overflow.block_end, 50.0);
    }

    #[test]
    fn frames_with_a_y_flip_and_a_scale_give_the_same_values_as_the_root() {
        // The same two boxes, once in the root and once in a child frame that is y-up,
        // scaled by 2 and offset: all values come out in root units.
        let direct = scene(
            Direction::Ltr,
            &[
                spec("a", None, r(100.0, 100.0, 200.0, 140.0)),
                spec("b", None, r(120.0, 200.0, 180.0, 260.0)),
            ],
        );
        let mut framed = scene(
            Direction::Ltr,
            &[
                spec("a", None, r(50.0, 230.0, 100.0, 250.0)),
                spec("b", None, r(60.0, 170.0, 90.0, 200.0)),
            ],
        );
        // Child frame: root.x = 2·x, root.y = 600 - 2·y.
        framed.frames.push(Frame {
            id: "pdf".into(),
            parent: Some("page".into()),
            unit: Unit::Pt,
            y_axis: YAxis::Up,
            direction: None,
            transform: [2.0, 0.0, 0.0, -2.0, 0.0, 600.0],
            device_pixel_ratio: None,
            extent: None,
        });
        for e in &mut framed.elements {
            e.frame = "pdf".into();
        }
        for (s, expected_gap) in [(&direct, 60.0), (&framed, 60.0)] {
            let view = SceneView::new(s);
            let o = view.orientation(Direction::Ltr).unwrap();
            let g = value(distance(
                &view,
                &id("a"),
                &id("b"),
                Axis::Block,
                GeometryKind::Layout,
                o,
            ));
            assert!((g - expected_gap).abs() < 1e-9, "{g}");
            let off = value(align_edge(
                &view,
                &id("a"),
                &id("b"),
                LogicalEdge::InlineStart,
                GeometryKind::Layout,
                o,
            ));
            assert!((off - 20.0).abs() < 1e-9);
        }
    }

    #[test]
    fn a_rotated_frame_reads_as_unknown_not_as_a_wider_box() {
        let mut s = scene(
            Direction::Ltr,
            &[
                spec("a", None, r(0.0, 0.0, 10.0, 10.0)),
                spec("b", None, r(0.0, 0.0, 10.0, 10.0)),
            ],
        );
        s.frames.push(Frame {
            id: "tilt".into(),
            parent: Some("page".into()),
            unit: Unit::CssPx,
            y_axis: YAxis::Down,
            direction: None,
            transform: [0.8, 0.6, -0.6, 0.8, 0.0, 0.0],
            device_pixel_ratio: None,
            extent: None,
        });
        s.elements[1].frame = "tilt".into();
        let view = SceneView::new(&s);
        let o = view.orientation(Direction::Ltr).unwrap();
        assert_eq!(
            distance(
                &view,
                &id("a"),
                &id("b"),
                Axis::Inline,
                GeometryKind::Layout,
                o
            )
            .unwrap(),
            Measured::unknown(UnknownReason::NotApplicable)
        );
    }

    fn page_rect() -> impl Strategy<Value = Rect> {
        (0.0f64..600.0, 0.0f64..400.0, 1.0f64..200.0, 1.0f64..200.0)
            .prop_map(|(x, y, w, h)| r(x, y, x + w, y + h))
    }

    proptest! {
        /// RTL mirror, for random boxes: the mirrored scene (every rectangle reflected about the
        /// page, every direction flipped) gives the same value from every predicate.
        #[test]
        fn mirrored_scene_gives_the_same_logical_values(
            a in page_rect(), b in page_rect(), ink in page_rect(), clip_box in page_rect(),
        ) {
            let mut inked = spec("a", Some("p"), a);
            inked.ink = Some(Measured::Known(ink));
            inked.clip = Some(clip_box);
            let ltr_specs = [spec("p", None, r(0.0, 0.0, 800.0, 600.0)), inked, spec("b", Some("p"), b)];
            let rtl_specs = mirrored(&ltr_specs);
            let (ltr, rtl) = (scene(Direction::Ltr, &ltr_specs), scene(Direction::Rtl, &rtl_specs));
            let (vl, vr) = (SceneView::new(&ltr), SceneView::new(&rtl));
            let (ol, or) = (vl.content_orientation(&id("p")).unwrap(), vr.content_orientation(&id("p")).unwrap());
            prop_assert_eq!(ol.direction, Direction::Ltr);
            prop_assert_eq!(or.direction, Direction::Rtl);
            let near = |x: f64, y: f64| (x - y).abs() <= 1e-9 * (1.0 + x.abs());
            for edge in [LogicalEdge::InlineStart, LogicalEdge::InlineEnd, LogicalEdge::BlockStart, LogicalEdge::BlockEnd] {
                for g in [GeometryKind::Layout, GeometryKind::Ink] {
                    let l = align_edge(&vl, &id("a"), &id("p"), edge, g, ol).unwrap();
                    let rr = align_edge(&vr, &id("a"), &id("p"), edge, g, or).unwrap();
                    match (l, rr) {
                        (Measured::Known(l), Measured::Known(rr)) => prop_assert!(near(l.value.value, rr.value.value)),
                        (l, rr) => prop_assert_eq!(l, rr), // both unknown for the same reason
                    }
                }
            }
            for axis in [Axis::Inline, Axis::Block] {
                prop_assert!(near(
                    value(distance(&vl, &id("a"), &id("b"), axis, GeometryKind::Layout, ol)),
                    value(distance(&vr, &id("a"), &id("b"), axis, GeometryKind::Layout, or)),
                ));
                for target in [CenterTarget::Box, CenterTarget::Ink] {
                    prop_assert!(near(
                        value(center(&vl, &id("a"), &id("p"), axis, target, ol)),
                        value(center(&vr, &id("a"), &id("p"), axis, target, or)),
                    ));
                }
            }
            let (cl, cr) = (
                *contains(&vl, &id("p"), GeometryKind::Layout, &id("a"), GeometryKind::Ink, ol).unwrap().known().unwrap(),
                *contains(&vr, &id("p"), GeometryKind::Layout, &id("a"), GeometryKind::Ink, or).unwrap().known().unwrap(),
            );
            prop_assert_eq!(cl.contained, cr.contained);
            let (kl, kr) = (
                *clip(&vl, &id("a"), GeometryKind::Layout, ClipBounds::OwnClip, ol).unwrap().known().unwrap(),
                *clip(&vr, &id("a"), GeometryKind::Layout, ClipBounds::OwnClip, or).unwrap().known().unwrap(),
            );
            for e in [LogicalEdge::InlineStart, LogicalEdge::InlineEnd, LogicalEdge::BlockStart, LogicalEdge::BlockEnd] {
                prop_assert!(near(cl.insets.get(e), cr.insets.get(e)));
                prop_assert!(near(kl.overflow.get(e), kr.overflow.get(e)));
            }
            prop_assert!(near(kl.clipped_area, kr.clipped_area));
        }

        /// Uniform scaling of the whole scene (frames carry the scale): distances by k, areas by
        /// k², and the three centring targets keep their ratios to the container.
        #[test]
        fn scene_scaling_multiplies_by_k(k in 0.25f64..6.0, dx in -100.0f64..100.0) {
            let specs = |k: f64, dx: f64| {
                let sc = |q: Rect| Rect { x0: q.x0 * k + dx, y0: q.y0 * k, x1: q.x1 * k + dx, y1: q.y1 * k };
                let mut label = spec("label", Some("button"), sc(r(60.0, 30.0, 140.0, 70.0)));
                label.ink = Some(Measured::Known(sc(r(70.0, 36.0, 140.0, 62.0))));
                [spec("button", None, sc(r(50.0, 20.0, 150.0, 80.0))), label]
            };
            let (base, scaled) = (scene(Direction::Rtl, &specs(1.0, 0.0)), scene(Direction::Rtl, &specs(k, dx)));
            let (v1, v2) = (SceneView::new(&base), SceneView::new(&scaled));
            let o = v1.orientation(Direction::Rtl).unwrap();
            for axis in [Axis::Inline, Axis::Block] {
                for target in [CenterTarget::Box, CenterTarget::Ink] {
                    let a = value(center(&v1, &id("label"), &id("button"), axis, target, o));
                    let b = value(center(&v2, &id("label"), &id("button"), axis, target, o));
                    prop_assert!((a * k - b).abs() <= 1e-9 * (1.0 + b.abs()));
                }
            }
            let a = *overlap(&v1, &id("label"), GeometryKind::Layout, &id("button"), GeometryKind::Layout).unwrap().known().unwrap();
            let b = *overlap(&v2, &id("label"), GeometryKind::Layout, &id("button"), GeometryKind::Layout).unwrap().known().unwrap();
            prop_assert!((a.area * k * k - b.area).abs() <= 1e-9 * (1.0 + b.area));
            prop_assert_eq!(a.fraction_of_first.is_some(), b.fraction_of_first.is_some());
            prop_assert!((a.fraction_of_first.unwrap() - b.fraction_of_first.unwrap()).abs() < 1e-9);
        }
    }
}
