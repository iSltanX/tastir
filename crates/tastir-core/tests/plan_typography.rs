//! Acceptance tests of phase PP.2 (roadmap MP, ADR-0017): the typographic methods, each checked
//! against a computation of its own made from the core's public measures, not from the method.
//!
//! - a role's size at its step is a value `check` accepts, and rounding that merges two steps is
//!   reported, not planned;
//! - the safe line height clears the highest and the deepest ink of the script's corpus with the
//!   declared clearance, is the least whole number of rhythm steps that does, and is not planned
//!   without a declared clearance; a declared line height below it is infeasible;
//! - the harmonization factor matches the declared measure, and there is none without a target;
//! - a variable font's `opsz` follows the planned size;
//! - the line estimates fill greedily, and decide `max-lines` and `line-length`.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tastir_core::contract::{InputSource, TokenValue};
use tastir_core::intent::Intent;
use tastir_core::plan::{
    Feasibility, FeasibilityItem, FeasibilityReason, FontSet, PlanReport, UnplannedReason, plan,
};
use tastir_core::profile::Profile;
use tastir_core::typeset::metrics::{
    ARABIC_STACKING_CORPUS, arabic_body, script_ink_stats, x_height,
};
use tastir_core::typeset::{Font, sha256_hex};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_json(rel: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(repo().join(rel)).unwrap()).unwrap()
}

fn font(name: &str) -> Font {
    Font::from_bytes(std::fs::read(repo().join("conformance/fonts").join(name)).unwrap()).unwrap()
}

fn profile() -> Profile {
    serde_json::from_value(read_json("examples/profiles/ui.profile.json")).unwrap()
}

/// A one-font intent of `script` with a body at step 0 of a 16 px scale, `samples` as its content,
/// and the choices merged over the defaults.
fn intent(file: &str, script: &str, lang: &str, samples: &[&str], choices: Value) -> Value {
    let bytes = std::fs::read(repo().join("conformance/fonts").join(file)).unwrap();
    let mut c = json!({
        "type_scale": {"unit": "css-px", "definition": {"method": "modular", "base": 16, "ratio": 1.25, "min_step": -2, "max_step": 4},
                       "rounding": {"step": 1, "mode": "nearest"}},
        "rhythm": {"unit": "css-px", "step": 4, "origin": 0},
        "line_height": {"clearance": {"value": 1, "unit": "css-px"}}
    });
    for (k, v) in choices.as_object().unwrap() {
        if v.is_null() {
            c.as_object_mut().unwrap().remove(k);
        } else {
            c[k] = v.clone();
        }
    }
    json!({
        "format": "tastir.intent/0.1", "id": "t", "profile": {"id": "ui", "version": "0"}, "medium": "html",
        "direction": "rtl",
        "space": {"kind": "breakpoints", "unit": "css-px", "entries": [{"id": "page", "inline_size": 320}]},
        "scripts": [{"script": script, "languages": [lang]}],
        "fonts": [{"id": "text", "family": "T", "scripts": [script], "file": file, "sha256": sha256_hex(&bytes)}],
        "roles": [{"id": "body", "select": {"css": ["#body"]}, "type_step": 0}],
        "content": samples.iter().map(|t| json!({"role": "body", "lang": lang, "text": t})).collect::<Vec<_>>(),
        "choices": c,
        "constraints": []
    })
}

fn run(intent: &Value) -> PlanReport {
    let i: Intent = serde_json::from_value(intent.clone()).unwrap();
    let mut fonts = FontSet::new();
    for f in &i.fonts {
        let mut font = font(f.file.as_deref().unwrap());
        if !f.variations.is_empty() {
            font = font.with_variations(&f.variations).unwrap();
        }
        fonts.insert(f.id.clone(), font);
    }
    plan(&i, &profile(), &fonts, None).expect("plans")
}

fn size(r: &PlanReport, path: &str) -> Option<f64> {
    match r.contract.tokens.get(path).map(|t| &t.value) {
        Some(TokenValue::Dimension(d)) => Some(d.value),
        _ => None,
    }
}

fn item<'a>(r: &'a PlanReport, constraint: &str, subject: &str) -> &'a FeasibilityItem {
    r.feasibility
        .iter()
        .find(|f| f.constraint == constraint && f.subject.as_deref() == Some(subject))
        .unwrap_or_else(|| panic!("no item {constraint} on {subject}"))
}

const AR: &str = "IBMPlexSansArabic-Regular.otf";
const SAMPLE: &str = "يُخطِّط النظامَ الطباعيَّ قبل التصميم، فلا تتصادمُ الحركاتُ بين سطرين.";

#[test]
fn a_role_size_is_the_value_check_computes_at_its_step() {
    for (base, ratio, rounding) in [
        (16.0, 1.2, json!({"step": 1, "mode": "nearest"})),
        (14.0, 1.333, json!({"step": 0.5, "mode": "floor"})),
        (10.5, 1.25, json!({"step": 0.25, "mode": "ceil"})),
    ] {
        let definition = json!({"method": "modular", "base": base, "ratio": ratio, "min_step": -2, "max_step": 4});
        let mut i = intent(
            AR,
            "Arab",
            "ar",
            &[SAMPLE],
            json!({"type_scale": {"unit": "css-px", "definition": definition, "rounding": rounding}}),
        );
        let mut roles: Vec<Value> = (-2..=4)
            .map(|k| json!({"id": format!("s{}", k + 2), "type_step": k}))
            .collect();
        roles.push(json!({"id": "body", "type_step": 0}));
        i["roles"] = json!(roles);
        let r = run(&i);
        let checked = tastir_core::check::values::scale_values(
            &serde_json::from_value(definition).unwrap(),
            Some(&serde_json::from_value(rounding).unwrap()),
        );
        for (k, v) in checked.iter().enumerate() {
            match size(&r, &format!("font.size.s{k}")) {
                Some(s) => assert_eq!(s, *v, "step {}", k as i32 - 2),
                // Not planned only when rounding merged it with a step beside it.
                None => assert!(
                    checked.get(k + 1) == Some(v) || (k > 0 && checked[k - 1] == *v),
                    "step {} was not planned",
                    k as i32 - 2
                ),
            }
        }
        let d = r
            .contract
            .derivations
            .iter()
            .find(|d| d.id.as_str() == "token.font.size.s3")
            .unwrap();
        assert_eq!(d.method, "type-scale.role-size/1");
        assert_eq!(
            d.from["type_step"],
            InputSource::Intent("/roles/3/type_step".into())
        );
    }
}

#[test]
fn rounding_that_merges_two_steps_is_reported_and_not_planned() {
    // 12 · 1.05 = 12.6 and 12 · 1.05² = 13.23 both round to 13.
    let mut i = intent(
        AR,
        "Arab",
        "ar",
        &[SAMPLE],
        json!({"type_scale": {"unit": "css-px", "definition": {"method": "modular", "base": 12, "ratio": 1.05, "min_step": -2, "max_step": 3},
                              "rounding": {"step": 1, "mode": "nearest"}}}),
    );
    i["roles"] = json!([
        {"id": "body", "type_step": 0}, {"id": "note", "type_step": 2},
        {"id": "big", "type_step": 9}, {"id": "tiny", "type_step": -3}
    ]);
    let r = run(&i);
    assert_eq!(size(&r, "font.size.body"), Some(12.0));
    let note = item(&r, "scale.type", "note");
    assert_eq!(note.status, Feasibility::Infeasible);
    assert_eq!(note.reason, Some(FeasibilityReason::NotDistinct));
    assert_eq!(note.value.unwrap().value, 13.0);
    assert_eq!(
        item(&r, "scale.type", "big").reason,
        Some(FeasibilityReason::AboveMaximum)
    );
    assert_eq!(
        item(&r, "scale.type", "tiny").reason,
        Some(FeasibilityReason::BelowMinimum)
    );
    for role in ["note", "big", "tiny"] {
        let u = r
            .unplanned
            .iter()
            .find(|u| u.id == format!("font.size.{role}"))
            .unwrap();
        assert_eq!(u.reason, UnplannedReason::Infeasible);
        assert!(size(&r, &format!("font.size.{role}")).is_none());
    }
    assert!(tastir_core::validate::plan(&r).is_empty());
}

#[test]
fn the_safe_line_height_clears_the_corpus_ink_by_the_clearance_in_rhythm_steps() {
    let i = intent(AR, "Arab", "ar", &[SAMPLE], json!({}));
    let r = run(&i);
    let lh = size(&r, "line-height.body").unwrap();
    // Independently: the ink of the stacking corpus and the sample, in Plex Arabic at 16 px.
    let f = font(AR);
    let mut texts: Vec<&str> = ARABIC_STACKING_CORPUS.to_vec();
    texts.push(SAMPLE);
    let stats = script_ink_stats(&f, &texts);
    let em = 16.0 / f64::from(f.units_per_em());
    let least = (stats.ink_ascent.unwrap().value - stats.ink_descent.unwrap().value) * em + 1.0;
    assert!(lh >= least, "{lh} < {least}");
    assert!(
        lh - 4.0 < least,
        "{lh} is not the least multiple of 4 above {least}"
    );
    assert_eq!(lh % 4.0, 0.0);
    let d = r
        .contract
        .derivations
        .iter()
        .find(|d| d.id.as_str() == "token.line-height.body")
        .unwrap();
    assert_eq!(d.method, "line-height.ink-collision-free/1");
    let fact = |n: &str| d.facts.iter().find(|x| x.name == n).unwrap().value;
    assert_eq!(fact("ink_ascent.text"), stats.ink_ascent.unwrap().value);
    assert_eq!(fact("ink_descent.text"), stats.ink_descent.unwrap().value);
    assert_eq!(
        d.from["rhythm"],
        InputSource::Derivation(tastir_core::common::DerivationId("rhythm.rhythm".into()))
    );
    // Without a rhythm the line height is the least itself.
    let r = run(&intent(
        AR,
        "Arab",
        "ar",
        &[SAMPLE],
        json!({"rhythm": null}),
    ));
    let exact = size(&r, "line-height.body").unwrap();
    assert!((exact - least).abs() < 1e-9, "{exact} vs {least}");
    // The constraint is decided against the same least value.
    let mut i = intent(AR, "Arab", "ar", &[SAMPLE], json!({}));
    i["constraints"] =
        json!([{"id": "c", "kind": {"type": "no-ink-collision", "roles": ["body"]}}]);
    let r = run(&i);
    let c = item(&r, "c", "body");
    assert_eq!(c.status, Feasibility::Feasible);
    assert!((c.limit.unwrap().value - least).abs() < 1e-9);
}

#[test]
fn no_clearance_no_planned_line_height_and_a_declared_one_below_the_safe_one_is_infeasible() {
    let r = run(&intent(
        AR,
        "Arab",
        "ar",
        &[SAMPLE],
        json!({"line_height": null}),
    ));
    let u = r
        .unplanned
        .iter()
        .find(|u| u.id == "line-height.body")
        .unwrap();
    assert_eq!(u.reason, UnplannedReason::InputMissing);
    assert_eq!(
        u.missing,
        [InputSource::Intent("/choices/line_height/clearance".into())]
    );
    // The editorial example declares 15 pt for Amiri at 10.5 pt: the ink of two lines collides.
    let i = read_json("examples/intent/editorial-bilingual.intent.json");
    let mut fonts = FontSet::new();
    for f in i["fonts"].as_array().unwrap() {
        let p = repo()
            .join("examples/intent")
            .join(f["file"].as_str().unwrap());
        fonts.insert(
            f["id"].as_str().unwrap(),
            Font::from_bytes(std::fs::read(p).unwrap()).unwrap(),
        );
    }
    let r = plan(
        &serde_json::from_value(i).unwrap(),
        &serde_json::from_value(read_json("examples/profiles/editorial.profile.json")).unwrap(),
        &fonts,
        None,
    )
    .unwrap();
    let c = item(&r, "body.no-collision", "body");
    assert_eq!(c.status, Feasibility::Infeasible);
    assert_eq!(c.reason, Some(FeasibilityReason::BelowMinimum));
    assert_eq!(c.value.unwrap().value, 15.0);
    assert!(c.limit.unwrap().value > 20.0);
}

#[test]
fn the_harmonization_matches_the_declared_measure_and_has_no_default_target() {
    let ui = read_json("examples/intent/ui-bilingual.intent.json");
    let load = |i: &Value| {
        let mut fonts = FontSet::new();
        for f in i["fonts"].as_array().unwrap() {
            let p = repo()
                .join("examples/intent")
                .join(f["file"].as_str().unwrap());
            fonts.insert(
                f["id"].as_str().unwrap(),
                Font::from_bytes(std::fs::read(p).unwrap()).unwrap(),
            );
        }
        fonts
    };
    let r = plan(
        &serde_json::from_value(ui.clone()).unwrap(),
        &profile(),
        &load(&ui),
        None,
    )
    .unwrap();
    let h = &r.contract.system.harmonizations[0];
    let (ar, la) = (
        font("IBMPlexSansArabic-Regular.otf"),
        font("IBMPlexSans-Regular.otf"),
    );
    let body = arabic_body(&ar).unwrap();
    let expected = ((body.top - body.bottom) / f64::from(ar.units_per_em()))
        / (x_height(&la).unwrap() / f64::from(la.units_per_em()));
    assert!(
        (h.factor - expected).abs() < 1e-12,
        "{} vs {expected}",
        h.factor
    );
    // Without a target nothing is matched, and nothing is recommended.
    let mut none = ui.clone();
    none["choices"]["harmonization"]
        .as_object_mut()
        .unwrap()
        .remove("target");
    let r = plan(
        &serde_json::from_value(none.clone()).unwrap(),
        &profile(),
        &load(&none),
        None,
    )
    .unwrap();
    assert!(r.contract.system.harmonizations.is_empty());
    let u = r
        .unplanned
        .iter()
        .find(|u| u.id == "harmonization")
        .unwrap();
    assert_eq!(u.reason, UnplannedReason::InputMissing);
    assert_eq!(
        u.missing,
        [InputSource::Intent("/choices/harmonization/target".into())]
    );
}

#[test]
fn a_variable_font_takes_the_optical_size_of_the_planned_size() {
    let mut i = intent(
        "RobotoFlex.subset.ttf",
        "Latn",
        "en",
        &["Measure what the eye sees."],
        json!({}),
    );
    i["roles"] = json!([{"id": "body", "type_step": 0}, {"id": "title", "type_step": 3}]);
    let r = run(&i);
    let opsz = |id: &str| {
        r.contract
            .derivations
            .iter()
            .find(|d| d.id.as_str() == id)
            .unwrap()
            .facts
            .iter()
            .find(|f| f.name == "opsz.text")
            .map(|f| f.value)
    };
    assert_eq!(opsz("token.font.size.body"), Some(16.0));
    assert_eq!(size(&r, "font.size.title"), Some(31.0));
    assert_eq!(opsz("token.font.size.title"), Some(31.0));
    assert_eq!(opsz("token.line-height.title"), Some(31.0));
    // A font without the axis has no such fact.
    let r = run(&intent(AR, "Arab", "ar", &[SAMPLE], json!({})));
    assert!(
        r.contract
            .derivations
            .iter()
            .all(|d| d.facts.iter().all(|f| !f.name.starts_with("opsz.")))
    );
}

#[test]
fn line_estimates_fill_greedily_and_decide_max_lines_and_line_length() {
    let words = "Lutea measures ink and plans the line height of a script from its corpus";
    let lines = |width: f64, max: u32| {
        let mut i = intent("IBMPlexSans-Regular.otf", "Latn", "en", &[words], json!({}));
        i["constraints"] = json!([{"id": "c", "kind": {"type": "max-lines", "roles": ["body"], "lines": max,
                                                     "inline_size": {"value": width, "unit": "px"}}}]);
        let r = run(&i);
        let c = item(&r, "c", "body").clone();
        (c.value.unwrap().value as u32, c)
    };
    // Wide enough for the whole sentence: one line. Narrower than any word: a line per word.
    assert_eq!(lines(4000.0, 1).0, 1);
    assert_eq!(lines(1.0, 20).0, words.split(' ').count() as u32);
    // Monotone in the width.
    let counts: Vec<u32> = [80.0, 120.0, 160.0, 240.0, 320.0, 640.0]
        .iter()
        .map(|w| lines(*w, 99).0)
        .collect();
    assert!(counts.windows(2).all(|w| w[0] >= w[1]), "{counts:?}");
    let (n, c) = lines(160.0, 1);
    assert!(n > 1);
    assert_eq!(c.status, Feasibility::Infeasible);
    assert_eq!(c.reason, Some(FeasibilityReason::AboveMaximum));
    // line-length: the narrowest measure that holds 45 characters, against the space's 320 px.
    let mut i = intent("IBMPlexSans-Regular.otf", "Latn", "en", &[words], json!({}));
    i["constraints"] = json!([{"id": "body.line-length", "kind": {"type": "line-length", "roles": ["body"], "min_chars": 45, "max_chars": 75}}]);
    let r = run(&i);
    let c = item(&r, "body.line-length", "body");
    let f = font("IBMPlexSans-Regular.otf");
    let adv = tastir_core::typeset::shape_text(&f, words).unwrap().advance as f64 * 16.0
        / f64::from(f.units_per_em());
    let per_char = adv / words.chars().count() as f64;
    assert!((c.limit.unwrap().value - 45.0 * per_char).abs() < 1e-9);
    assert_eq!(c.value.unwrap().value, 320.0);
    assert_eq!(
        c.status,
        if 320.0 >= 45.0 * per_char {
            Feasibility::Feasible
        } else {
            Feasibility::Infeasible
        }
    );
}

#[test]
fn nothing_measured_is_not_a_line_height_and_a_size_must_be_positive_and_finite() {
    // A script with no corpus in this version and a role with no sample: no ink, no line height.
    let mut i = intent("IBMPlexSans-Regular.otf", "Grek", "el", &[], json!({}));
    i["fonts"][0]["scripts"] = json!(["Grek"]);
    let r = run(&i);
    let u = r
        .unplanned
        .iter()
        .find(|u| u.id == "line-height.body")
        .unwrap();
    assert_eq!(u.reason, UnplannedReason::InputMissing);
    assert_eq!(u.missing, [InputSource::Intent("/content".into())]);
    assert!(size(&r, "line-height.body").is_none());
    // 16 · 1e200² overflows to infinity, and 16 / 1e200² rounds to 0: neither is a size.
    let mut i = intent(
        AR,
        "Arab",
        "ar",
        &[SAMPLE],
        json!({"type_scale": {"unit": "css-px", "definition": {"method": "modular", "base": 16, "ratio": 1e200, "min_step": -2, "max_step": 2},
                              "rounding": {"step": 1, "mode": "nearest"}}}),
    );
    i["roles"] = json!([{"id": "body", "type_step": 0}, {"id": "huge", "type_step": 2}, {"id": "nil", "type_step": -2}]);
    let r = run(&i);
    assert_eq!(
        item(&r, "scale.type", "huge").reason,
        Some(FeasibilityReason::AboveMaximum)
    );
    assert_eq!(
        item(&r, "scale.type", "nil").reason,
        Some(FeasibilityReason::BelowMinimum)
    );
    assert!(size(&r, "font.size.huge").is_none() && size(&r, "font.size.nil").is_none());
    assert!(tastir_core::validate::plan(&r).is_empty());
}
