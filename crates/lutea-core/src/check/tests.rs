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
