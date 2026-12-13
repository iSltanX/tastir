use super::*;
use crate::contract::{Exception, Role, Selector, Tolerance};
use crate::logical::mirror_inline;

fn scene(name: &str) -> Scene {
    let text = match name {
        "clean" => include_str!("../../../../examples/research/clean.scene.json"),
        "drift" => include_str!("../../../../examples/research/drift.scene.json"),
        "alternate" => include_str!("../../../../examples/research/alternate.scene.json"),
        _ => unreachable!(),
    };
    serde_json::from_str(text).unwrap()
}

fn template() -> Contract {
    serde_json::from_str(include_str!(
        "../../../../examples/research/template.contract.json"
    ))
    .unwrap()
}

/// The RTL mirror of a single-frame scene: every rectangle reflected about the root extent.
fn mirror(s: &Scene) -> Scene {
    let mut m = s.clone();
    let ext = m.frames[0].extent.unwrap();
    m.frames[0].direction = Some(Direction::Rtl);
    for e in &mut m.elements {
        if let Some(l) = &mut e.geometry.layout {
            l.rect = mirror_inline(&l.rect, &ext);
        }
        if let Some(Measured::Known(g)) = &mut e.geometry.ink {
            g.rect = mirror_inline(&g.rect, &ext);
        }
        if let Some(c) = &mut e.clip {
            *c = mirror_inline(c, &ext);
        }
        if let Some(t) = &mut e.text {
            for l in &mut t.lines {
                l.layout = mirror_inline(&l.layout, &ext);
            }
        }
    }
    m
}

fn statuses(c: &Checked) -> Vec<(String, String, &'static str)> {
    c.findings
        .iter()
        .map(|f| {
            (
                f.rule.to_string(),
                f.elements[0].to_string(),
                f.outcome.status(),
            )
        })
        .collect()
}

fn violations(c: &Checked) -> Vec<(String, String)> {
    statuses(c)
        .into_iter()
        .filter(|(_, _, s)| *s == "violation")
        .map(|(r, e, _)| (r, e))
        .collect()
}

#[test]
fn drift_names_the_three_injected_defects_by_the_contract() {
    let got = check(&scene("drift"), &template()).unwrap();
    assert_eq!(
        violations(&got),
        vec![
            ("grid.panels".into(), "panel-1".into()),
            ("grid.masthead".into(), "title".into()),
            ("type.sizes".into(), "label-2".into()),
        ]
    );
    assert!(got.notes.is_empty(), "{:?}", got.notes);
    // panel-1 sits 4 px past the 208 line; the label is 18 px, halfway between 16 and 20, and the
    // other labels use 16.
    let delta = |rule: &str| {
        got.findings
            .iter()
            .find(|f| f.rule.as_str() == rule && f.outcome.status() == "violation")
            .map(|f| match &f.outcome {
                Outcome::Violation { delta, .. } => delta.value,
                _ => unreachable!(),
            })
            .unwrap()
    };
    assert_eq!(delta("grid.panels"), 4.0);
    assert_eq!(delta("grid.masthead"), 8.0);
    assert_eq!(delta("type.sizes"), 2.0);
}

#[test]
fn clean_and_alternate_have_no_violation_and_mirrors_agree() {
    for name in ["clean", "alternate", "drift"] {
        let s = scene(name);
        let ltr = check(&s, &template()).unwrap();
        let rtl = check(&mirror(&s), &template()).unwrap();
        assert_eq!(statuses(&ltr), statuses(&rtl), "{name}: the mirror differs");
        assert!(
            ltr.findings == rtl.findings,
            "{name}: the mirror's values differ"
        );
        if name != "drift" {
            assert!(
                violations(&ltr).is_empty(),
                "{name}: {:?}",
                violations(&ltr)
            );
        }
    }
}

#[test]
fn an_exception_abstains_with_its_reason_and_a_proposed_rule_is_not_checked() {
    let mut c = template();
    c.exceptions.push(Exception {
        rule: "grid.panels".into(),
        select: Selector {
            elements: vec!["panel-1".into()],
            css: vec![],
        },
        reason: "intended offset".into(),
    });
    c.rules[2].provenance.origin = Origin::Proposed;
    let got = check(&scene("drift"), &c).unwrap();
    let p1 = got
        .findings
        .iter()
        .find(|f| f.rule.as_str() == "grid.panels" && f.elements[0].as_str() == "panel-1")
        .unwrap();
    assert_eq!(
        p1.outcome,
        Outcome::Abstain {
            reason: AbstainReason::ExceptedByContract,
            detail: Some("intended offset".into())
        }
    );
    assert!(
        got.findings
            .iter()
            .filter(|f| f.rule.as_str() == "type.sizes")
            .all(|f| matches!(
                f.outcome,
                Outcome::Abstain {
                    reason: AbstainReason::NotAdopted,
                    ..
                }
            ))
    );
    assert_eq!(
        violations(&got),
        vec![("grid.masthead".into(), "title".into())]
    );
}

#[test]
fn css_roles_resolve_against_anchors_and_unresolved_selectors_are_noted() {
    let mut c = template();
    c.roles[0].select = Selector {
        elements: vec![],
        css: vec![
            "#panel-0, #panel-1".into(),
            "#panel-2".into(),
            "div.panel".into(),
        ],
    };
    let got = check(&scene("drift"), &c).unwrap();
    let panels: Vec<_> = got
        .findings
        .iter()
        .filter(|f| f.rule.as_str() == "grid.panels")
        .map(|f| (f.elements[0].to_string(), f.outcome.status()))
        .collect();
    assert_eq!(
        panels,
        vec![
            ("panel-0".to_owned(), "pass"),
            ("panel-1".to_owned(), "violation"),
            ("panel-2".to_owned(), "pass")
        ]
    );
    assert_eq!(got.notes.len(), 1);
    assert_eq!(got.notes[0].code, "selector-unresolvable");
}

#[test]
fn missing_geometry_abstains_instead_of_reading_zero() {
    let mut s = scene("clean");
    let i = s
        .elements
        .iter()
        .position(|e| e.id.as_str() == "panel-2")
        .unwrap();
    s.elements[i].geometry.layout = None;
    let got = check(&s, &template()).unwrap();
    let f = got
        .findings
        .iter()
        .find(|f| f.rule.as_str() == "grid.panels" && f.elements[0].as_str() == "panel-2")
        .unwrap();
    assert!(matches!(
        f.outcome,
        Outcome::Abstain {
            reason: AbstainReason::GeometryUnknown,
            ..
        }
    ));
}

#[test]
fn a_shared_edge_names_the_outlier_and_a_two_way_split_abstains() {
    // The masthead shares one inline-start edge; drift moves the title by 8 px.
    let mut c = template();
    c.rules = vec![Rule {
        id: "masthead.shared".into(),
        applies_to: vec!["masthead".into()],
        kind: RuleKind::AlignEdge {
            edge: LogicalEdge::InlineStart,
            geometry: GeometryKind::Layout,
            target: AlignTarget::Shared,
        },
        tolerance: Some(Tolerance {
            value: 0.5,
            unit: Unit::CssPx,
            reason: "test".into(),
        }),
        severity: Default::default(),
        description: None,
        provenance: Default::default(),
    }];
    c.roles.push(Role {
        id: "pair".into(),
        select: Selector {
            elements: vec!["running".into(), "title".into()],
            css: vec![],
        },
        description: None,
    });
    let got = check(&scene("drift"), &c).unwrap();
    assert_eq!(
        violations(&got),
        vec![("masthead.shared".into(), "title".into())]
    );
    let ltr = statuses(&got);
    let rtl = statuses(&check(&mirror(&scene("drift")), &c).unwrap());
    assert_eq!(ltr, rtl);
    // Two members that disagree: no majority, so both abstain.
    c.rules[0].applies_to = vec!["pair".into()];
    let got = check(&scene("drift"), &c).unwrap();
    assert!(got.findings.iter().all(|f| matches!(
        f.outcome,
        Outcome::Abstain {
            reason: AbstainReason::InsufficientMembers,
            ..
        }
    )));
}

/// Three stacked boxes 16 px apart under a `spacing` rule on their ink, whose allowed gap is
/// 16 px. `ink` and `layout` say what is known of the one in the middle.
fn stack(
    direction: Direction,
    ink: Option<Measured<Rect>>,
    layout: bool,
) -> Vec<(Vec<String>, Outcome)> {
    use crate::common::GeometrySource;
    use crate::scene::{Element, ElementKind, Geometries, Geometry, SourceAnchor};
    let rect = |y: f64| Rect {
        x0: 40.0,
        y0: y,
        x1: 140.0,
        y1: y + 40.0,
    };
    let given = |rect: Rect, source| Geometry { rect, source };
    let element = |i: u32, id: &str| {
        let r = rect(f64::from(i) * 56.0);
        Element {
            id: id.into(),
            kind: ElementKind::Box,
            anchor: SourceAnchor::None,
            frame: "page".into(),
            parent: None,
            paint_order: i,
            tag: None,
            direction,
            clip: None,
            paint: None,
            geometry: Geometries {
                layout: Some(given(r, GeometrySource::Adapter)),
                ink: Some(Measured::Known(given(r, GeometrySource::CoreAnalytic))),
                control: None,
                visible: None,
            },
            text: None,
            computed: Default::default(),
        }
    };
    let mut s = scene("clean");
    s.frames[0].direction = Some(direction);
    s.elements = vec![element(0, "a"), element(1, "b"), element(2, "c")];
    if let Some(ink) = ink {
        s.elements[1].geometry.ink = Some(match ink {
            Measured::Known(r) => Measured::Known(given(r, GeometrySource::CoreAnalytic)),
            Measured::Unknown(u) => Measured::Unknown(u),
        });
    }
    if !layout {
        s.elements[1].geometry.layout = None;
    }
    let mut c = template();
    c.system.spacing = vec![crate::contract::SpacingScale {
        id: "gap".into(),
        unit: Unit::CssPx,
        base: 16.0,
        multiples: vec![1.0],
        provenance: Default::default(),
    }];
    c.roles = vec![Role {
        id: "stack".into(),
        select: Selector {
            elements: vec!["c".into(), "a".into(), "b".into()],
            css: vec![],
        },
        description: None,
    }];
    c.rules = vec![Rule {
        id: "stack.gap".into(),
        applies_to: vec!["stack".into()],
        kind: RuleKind::Spacing {
            axis: Axis::Block,
            geometry: GeometryKind::Ink,
            allowed: crate::contract::AllowedValues {
                tokens: vec![],
                scales: vec!["gap".into()],
            },
        },
        tolerance: Some(Tolerance {
            value: 0.5,
            unit: Unit::CssPx,
            reason: "test".into(),
        }),
        severity: Default::default(),
        description: None,
        provenance: Default::default(),
    }];
    check(&s, &c)
        .unwrap()
        .findings
        .into_iter()
        .map(|f| {
            (
                f.elements.iter().map(ToString::to_string).collect(),
                f.outcome,
            )
        })
        .collect()
}

/// A member whose geometry is unknown still stands between its neighbours. It used to be dropped,
/// so the two around it were judged as consecutive and the gap across it violated.
#[test]
fn an_unknown_member_does_not_join_its_neighbours_into_a_pair() {
    let reason = |o: &Outcome| match o {
        Outcome::Abstain { reason, .. } => Some(*reason),
        _ => None,
    };
    let pair = |a: &str, b: &str| vec![a.to_owned(), b.to_owned()];
    for direction in [Direction::Ltr, Direction::Rtl] {
        // Everything known: two gaps of 16 px.
        let got = stack(direction, None, true);
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|(_, o)| o.status() == "pass"), "{got:?}");

        // The ink of `b` is unknown: its layout box places it, and both its pairs abstain.
        let unknown = Measured::unknown(UnknownReason::FontFileUnavailable);
        let got = stack(direction, Some(unknown.clone()), true);
        let named: Vec<_> = got.iter().map(|(e, _)| e.clone()).collect();
        assert_eq!(named, [pair("b", "a"), pair("c", "b")]);
        for (_, o) in &got {
            assert_eq!(reason(o), Some(AbstainReason::FontFileUnavailable), "{o:?}");
        }

        // Nothing places `b`: it may stand anywhere, so no pair is known to be consecutive.
        let got = stack(direction, Some(unknown), false);
        let named: Vec<_> = got.iter().map(|(e, _)| e.clone()).collect();
        assert_eq!(named, [vec!["b".to_owned()], pair("c", "a")]);
        assert_eq!(reason(&got[0].1), Some(AbstainReason::FontFileUnavailable));
        assert_eq!(reason(&got[1].1), Some(AbstainReason::GeometryUnknown));
    }
}

/// A measured value that is the declared limit as written passes on both sides of the expected
/// one: 16.1 − 16 is 0.10000000000000142 in binary64, and 16 − 15.9 is 0.09999999999999964.
#[test]
fn a_deviation_equal_to_the_declared_tolerance_passes_on_both_sides() {
    let status = |size: f64, tolerance: f64| {
        let mut s = scene("clean");
        let id = s.elements[0].id.clone();
        for r in &mut s.elements[0].text.as_mut().unwrap().runs {
            r.font_size = size;
        }
        let mut c = template();
        c.roles.push(Role {
            id: "one".into(),
            select: Selector {
                elements: vec![id],
                css: vec![],
            },
            description: None,
        });
        c.system.scales.push(crate::contract::Scale {
            id: "modular".into(),
            unit: Unit::CssPx,
            definition: crate::contract::ScaleDefinition::Modular {
                base: 10.0,
                ratio: 1.2,
                min_step: 0,
                max_step: 2,
            },
            rounding: None,
            provenance: Default::default(),
        });
        c.rules = vec![Rule {
            id: "size".into(),
            applies_to: vec!["one".into()],
            kind: RuleKind::SizeInTokens {
                property: TypeProperty::FontSize,
                allowed: crate::contract::AllowedValues {
                    tokens: vec![],
                    scales: vec!["modular".into()],
                },
                harmonized: None,
                descendants: false,
            },
            tolerance: Some(Tolerance {
                value: tolerance,
                unit: Unit::CssPx,
                reason: "test".into(),
            }),
            severity: Default::default(),
            description: None,
            provenance: Default::default(),
        }];
        check(&s, &c).unwrap().findings[0].outcome.status()
    };
    // The scale computes 14.399999999999999 for the 14.4 a page declares.
    assert_eq!(status(14.4, 0.0), "pass");
    for (size, want) in [(12.1, "pass"), (11.9, "pass"), (12.11, "violation")] {
        assert_eq!(status(size, 0.1), want, "{size}");
    }
}
