//! The harmonized size (ADR-0017 §8), found missing by the MP gate demo: `plan` writes the size of
//! the harmonization's secondary script as a token of each role, with its derivation; the
//! `min-font-size` constraint holds it to the same minimum; and a size rule judges the runs of the
//! secondary script against the harmonized values, the text of inner elements included.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tastir_core::Document;
use tastir_core::check::check;
use tastir_core::contract::{Contract, InputSource, RuleKind, TokenValue};
use tastir_core::plan::{
    Feasibility, FeasibilityReason, FontSet, HARMONIZED_SIZE, MIN_FONT_SIZE_HARMONIZED, PlanReport,
    TargetKind, UnplannedReason, harmonized_size_token, plan,
};
use tastir_core::scene::Scene;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_json(rel: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(repo().join(rel)).unwrap()).unwrap()
}

/// Plan an example-like intent, its fonts read relative to `examples/intent`.
fn run(intent: &Value, profile: &Value) -> PlanReport {
    let mut fonts = FontSet::new();
    for f in intent["fonts"].as_array().unwrap() {
        if let Some(file) = f["file"].as_str() {
            let bytes = std::fs::read(repo().join("examples/intent").join(file)).unwrap();
            fonts.insert(
                f["id"].as_str().unwrap(),
                tastir_core::typeset::Font::from_bytes(bytes).unwrap(),
            );
        }
    }
    plan(
        &serde_json::from_value(intent.clone()).unwrap(),
        &serde_json::from_value(profile.clone()).unwrap(),
        &fonts,
        None,
    )
    .expect("plans")
}

fn dimension(r: &PlanReport, path: &str) -> Option<(f64, String)> {
    match &r.contract.tokens.get(path)?.value {
        TokenValue::Dimension(d) => Some((
            d.value,
            serde_json::to_value(d.unit)
                .unwrap()
                .as_str()
                .unwrap()
                .to_owned(),
        )),
        _ => None,
    }
}

fn items<'a>(
    r: &'a PlanReport,
    constraint: &str,
    method: &str,
) -> Vec<(&'a str, Feasibility, Option<FeasibilityReason>)> {
    r.feasibility
        .iter()
        .filter(|f| f.constraint == constraint && f.method == method)
        .map(|f| (f.subject.as_deref().unwrap(), f.status, f.reason))
        .collect()
}

#[test]
fn the_harmonized_size_is_the_role_size_times_the_factor_with_its_derivation() {
    let intent = read_json("examples/intent/ui-bilingual.intent.json");
    let profile = read_json("examples/profiles/ui.profile.json");
    let r = run(&intent, &profile);
    let factor = r.contract.system.harmonizations[0].factor;
    for role in ["body", "label", "heading"] {
        let (size, unit) = dimension(&r, &format!("font.size.{role}")).unwrap();
        let (h, h_unit) = dimension(&r, &harmonized_size_token(role)).unwrap();
        // Bit for bit the product the line heights are measured at, and not rounded.
        assert_eq!(h.to_bits(), (size * factor).to_bits(), "{role}");
        assert_eq!(h_unit, unit);
        let d = r
            .contract
            .derivations
            .iter()
            .find(|d| d.id.as_str() == format!("token.{}", harmonized_size_token(role)))
            .unwrap();
        assert_eq!(d.method, HARMONIZED_SIZE);
        assert_eq!(d.inputs["factor"], json!(factor));
        assert_eq!(
            d.from["factor"],
            InputSource::Derivation(tastir_core::common::DerivationId(
                "harmonization.harmonization".into()
            ))
        );
        // The body's size is declared in the intent, the others come from their scale step.
        let expected = if role == "body" {
            InputSource::Intent("/roles/0/font_size".into())
        } else {
            InputSource::Derivation(tastir_core::common::DerivationId(format!(
                "token.font.size.{role}"
            )))
        };
        assert_eq!(d.from["font_size"], expected, "{role}");
    }
    // The size rule names the harmonized sizes and the inner elements (a profile rule, bound).
    let rule = r
        .contract
        .rules
        .iter()
        .find(|x| x.id.as_str() == "text.size")
        .unwrap();
    assert!(matches!(
        &rule.kind,
        RuleKind::SizeInTokens { harmonized: Some(h), descendants: true, .. } if h.tokens.len() == 3
    ));
    // At the x-height factor of IBM Plex (0.583), the Latin text of the 16 px body and of the
    // 13 px labels is under the declared 12 px; the roles' own sizes are not (PP.3 §6.2).
    assert_eq!(
        items(&r, "text.min-size", MIN_FONT_SIZE_HARMONIZED),
        [
            (
                "body",
                Feasibility::Infeasible,
                Some(FeasibilityReason::BelowMinimum)
            ),
            (
                "label",
                Feasibility::Infeasible,
                Some(FeasibilityReason::BelowMinimum)
            ),
            ("heading", Feasibility::Feasible, None),
        ]
    );
    assert!(
        items(&r, "text.min-size", "min-font-size.declared/1")
            .iter()
            .all(|(_, s, _)| *s == Feasibility::Feasible)
    );
}

#[test]
fn without_a_harmonization_there_is_no_harmonized_size_and_the_rule_says_why() {
    let mut intent = read_json("examples/intent/ui-bilingual.intent.json");
    intent["choices"]
        .as_object_mut()
        .unwrap()
        .remove("harmonization");
    let profile = read_json("examples/profiles/ui.profile.json");
    let r = run(&intent, &profile);
    assert!(
        r.contract
            .tokens
            .keys()
            .all(|k| !k.starts_with("font.harmonized-size."))
    );
    assert!(items(&r, "text.min-size", MIN_FONT_SIZE_HARMONIZED).is_empty());
    let rule = r
        .contract
        .rules
        .iter()
        .find(|x| x.id.as_str() == "text.size")
        .unwrap();
    assert!(matches!(
        &rule.kind,
        RuleKind::SizeInTokens {
            harmonized: None,
            descendants: true,
            ..
        }
    ));
    let d = r
        .contract
        .derivations
        .iter()
        .find(|d| d.id.as_str() == "rule.text.size")
        .unwrap();
    assert!(d.note.as_deref().unwrap().contains("no harmonization"));
    assert!(tastir_core::validate::contract(&r.contract).is_empty());
}

#[test]
fn a_harmonization_not_planned_leaves_its_sizes_unplanned_and_their_minimum_undecided() {
    let mut intent = read_json("examples/intent/ui-bilingual.intent.json");
    intent["choices"]["harmonization"]
        .as_object_mut()
        .unwrap()
        .remove("target");
    let profile = read_json("examples/profiles/ui.profile.json");
    let r = run(&intent, &profile);
    for role in ["body", "label", "heading"] {
        let path = harmonized_size_token(role);
        assert!(
            r.unplanned.iter().any(|u| u.kind == TargetKind::Token
                && u.id == path
                && u.reason == UnplannedReason::DependsOnUnplanned),
            "{path}"
        );
    }
    assert!(
        items(&r, "text.min-size", MIN_FONT_SIZE_HARMONIZED)
            .iter()
            .all(|(_, s, reason)| *s == Feasibility::Abstain
                && *reason == Some(FeasibilityReason::NotPlanned))
    );
}

fn harmonized_case(lang: &str) -> (Scene, Contract) {
    let scene: Scene = serde_json::from_value(read_json(&format!(
        "conformance/documents/harmonized-{lang}.scene.json"
    )))
    .unwrap();
    let contract: Contract = serde_json::from_value(read_json(&format!(
        "conformance/documents/harmonized-{lang}.contract.json"
    )))
    .unwrap();
    (scene, contract)
}

fn statuses(scene: &Scene, contract: &Contract, rule: &str) -> Vec<(String, &'static str)> {
    check(scene, contract)
        .unwrap()
        .findings
        .iter()
        .filter(|f| f.rule.as_str() == rule)
        .map(|f| (f.elements[0].to_string(), f.outcome.status()))
        .collect()
}

#[test]
fn check_judges_the_secondary_script_against_the_harmonized_sizes() {
    for lang in ["ar", "la"] {
        let (scene, contract) = harmonized_case(lang);
        let got = statuses(&scene, &contract, "type.harmonized");
        let want = [
            ("title", "pass"),
            ("title-bad", "violation"),
            ("lead", "pass"),
            ("note", "pass"),
            ("note-scale", "violation"),
            ("primary-small", "violation"),
            ("empty", "abstain"),
        ];
        assert_eq!(got, want.map(|(e, s)| (e.to_owned(), s)).to_vec(), "{lang}");
        // Without a harmonization in the contract no run is in a secondary script, and without
        // `descendants` only the member's own runs count: the rule then judges as the same rule
        // without either field (the 0.3 semantics).
        let mut plain = contract.clone();
        plain.system.harmonizations.clear();
        if let RuleKind::SizeInTokens { descendants, .. } = &mut plain.rules[0].kind {
            *descendants = false;
        }
        assert_eq!(
            statuses(&scene, &plain, "type.harmonized"),
            statuses(&scene, &contract, "type.plain"),
            "{lang}"
        );
        // The inner element alone: the child of `title` is set at a harmonized size, not a step.
        let mut no_harmonization = contract.clone();
        no_harmonization.system.harmonizations.clear();
        assert_eq!(
            statuses(&scene, &no_harmonization, "type.harmonized")[0],
            ("title".to_owned(), "violation"),
            "{lang}"
        );
    }
}

#[test]
fn the_new_fields_are_0_4_and_font_size_only() {
    let base = read_json("conformance/documents/harmonized-ar.contract.json");
    assert!(
        Document::from_json(&base.to_string())
            .unwrap()
            .validate()
            .is_empty()
    );
    let codes = |v: &Value| -> Vec<&'static str> {
        Document::from_json(&v.to_string())
            .unwrap()
            .validate()
            .into_iter()
            .map(|i| i.code)
            .collect()
    };
    let mut v0_3 = base.clone();
    v0_3["format"] = json!("tastir.contract/0.3");
    assert_eq!(
        codes(&v0_3)
            .iter()
            .filter(|c| **c == "field-not-in-version")
            .count(),
        2
    );
    let mut line_height = base.clone();
    line_height["rules"][0]["kind"]["property"] = json!("line-height");
    assert!(codes(&line_height).contains(&"font-size-only"));
    let mut dangling = base;
    dangling["rules"][0]["kind"]["harmonized"]["tokens"][0] = json!("font.harmonized-size.none");
    assert!(codes(&dangling).contains(&"dangling-ref"));
}

#[test]
fn a_harmonized_size_not_planned_leaves_out_its_value_not_the_rule() {
    // A role without a size has no harmonized size; the size rule stays, without that value.
    let mut intent = read_json("examples/intent/ui-bilingual.intent.json");
    let label = intent["roles"]
        .as_array()
        .unwrap()
        .iter()
        .position(|r| r["id"] == "label")
        .unwrap();
    let role = intent["roles"][label].as_object_mut().unwrap();
    role.remove("type_step");
    role.remove("font_size");
    let profile = read_json("examples/profiles/ui.profile.json");
    let r = run(&intent, &profile);
    let rule = r
        .contract
        .rules
        .iter()
        .find(|x| x.id.as_str() == "text.size")
        .expect("the size rule is bound");
    let RuleKind::SizeInTokens {
        harmonized: Some(h),
        ..
    } = &rule.kind
    else {
        panic!("harmonized values kept")
    };
    assert_eq!(
        h.tokens,
        ["font.harmonized-size.body", "font.harmonized-size.heading"]
    );
    let d = r
        .contract
        .derivations
        .iter()
        .find(|d| d.id.as_str() == "rule.text.size")
        .unwrap();
    assert!(
        d.note
            .as_deref()
            .unwrap()
            .contains("`font.harmonized-size.label`")
    );
    assert!(tastir_core::validate::contract(&r.contract).is_empty());
}
