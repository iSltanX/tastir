//! Acceptance tests of phase PP.3 (roadmap MP, ADR-0018): the grid solved in whole numbers, and
//! the rhythm and the spacing scale taken from the base unit.
//!
//! - every solved grid is in whole numbers and fills its container, or the plan says why not;
//! - with a base unit and no rhythm or spacing declared, both come from it, and the line heights
//!   are rounded up to that rhythm (no cycle);
//! - the property tests: a mirror (RTL and LTR) plans the same contract, and an intent scaled by
//!   a whole factor plans the same system scaled by it.
//!
//! The Arabic intent is the first subject of every test; the Latin script is added where the
//! system depends on it.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tastir_core::Document;
use tastir_core::contract::{Contract, Grid, InputSource, TokenValue};
use tastir_core::intent::Intent;
use tastir_core::plan::{
    Feasibility, FeasibilityItem, FeasibilityReason, FontSet, GRID_SOLVE, PlanReport,
    RHYTHM_FROM_BASE, SPACING_FROM_BASE, UnplannedReason, audit, plan,
};
use tastir_core::profile::Profile;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn profile() -> Profile {
    // A profile with no choices of its own, so every value comes from the intent.
    serde_json::from_value(json!({
        "format": "tastir.profile/0.1",
        "id": "bare",
        "version": "0",
        "sources": [{"id": "a", "kind": "assumption", "title": "test"}],
        "roles": [{"id": "body"}, {"id": "heading"}],
        "rules": [],
        "planning": {}
    }))
    .unwrap()
}

/// A bilingual intent (Arabic first) with a base unit, no rhythm, no spacing, and a grid per
/// breakpoint that leaves one part out.
fn intent() -> Value {
    json!({
        "format": "tastir.intent/0.1",
        "id": "geometry",
        "profile": {"id": "bare", "version": "0"},
        "medium": "html",
        "direction": "rtl",
        "space": {"kind": "breakpoints", "unit": "css-px", "entries": [
            {"id": "compact", "inline_size": 360},
            {"id": "wide", "inline_size": 1280, "container_inline_size": 1200}
        ]},
        "scripts": [
            {"script": "Arab", "languages": ["ar"]},
            {"script": "Latn", "languages": ["en"]}
        ],
        "fonts": [
            {"id": "arabic", "family": "IBM Plex Sans Arabic", "scripts": ["Arab"],
             "file": "IBMPlexSansArabic-Regular.otf"},
            {"id": "latin", "family": "IBM Plex Sans", "scripts": ["Latn"],
             "file": "IBMPlexSans-Regular.otf"}
        ],
        "roles": [
            {"id": "body", "select": {"css": ["#body"]}, "type_step": 0},
            {"id": "heading", "select": {"css": ["#heading"]}, "type_step": 2}
        ],
        "content": [
            {"role": "body", "lang": "ar", "text": "إنَّ العلمَ نورٌ، والكتابةَ أداتُه؛ فإذا تراكبت الحركاتُ وجبَ أن يتّسعَ ما بين السطرين."},
            {"role": "body", "lang": "en", "text": "When marks stack above the tall letters, the space between two lines must grow."},
            {"role": "heading", "lang": "ar", "text": "الحبرُ قبلَ الصندوق"}
        ],
        "choices": {
            "type_scale": {"unit": "css-px",
                "definition": {"method": "modular", "base": 16, "ratio": 1.25, "min_step": -1, "max_step": 3},
                "rounding": {"step": 1, "mode": "nearest"}},
            "base_unit": {"value": 4, "unit": "css-px"},
            "grids": {
                "compact": {"unit": "css-px", "columns": 4, "gutter": 16,
                            "margin_inline_start": 24, "margin_inline_end": 16},
                "wide": {"unit": "css-px", "columns": 12, "column_width": 70, "gutter": 24,
                         "margin_inline_start": 48}
            },
            "line_height": {"clearance": {"value": 1, "unit": "css-px"}}
        },
        "constraints": [
            {"id": "grid.whole", "kind": {"type": "integer-grid"}},
            {"id": "text.rhythm", "kind": {"type": "rhythm-multiple", "roles": ["body", "heading"]}},
            {"id": "text.apart", "kind": {"type": "no-ink-collision", "roles": ["body", "heading"]}}
        ]
    })
}

fn fonts(intent: &Intent) -> FontSet {
    let mut set = FontSet::new();
    for f in &intent.fonts {
        if let Some(file) = &f.file {
            let bytes = std::fs::read(repo().join("conformance/fonts").join(file)).unwrap();
            set.insert(
                &f.id,
                tastir_core::typeset::Font::from_bytes(bytes).unwrap(),
            );
        }
    }
    set
}

fn run(v: &Value) -> PlanReport {
    let i: Intent = serde_json::from_value(v.clone()).unwrap();
    let r = plan(&i, &profile(), &fonts(&i), None).expect("plans");
    assert!(audit(&r.contract).is_empty(), "{:?}", audit(&r.contract));
    r
}

fn grid<'a>(r: &'a PlanReport, id: &str) -> &'a Grid {
    r.contract
        .system
        .grids
        .iter()
        .find(|g| g.id.as_str() == id)
        .unwrap_or_else(|| panic!("no grid {id}: {:?}", r.unplanned))
}

fn item<'a>(r: &'a PlanReport, constraint: &str, subject: Option<&str>) -> &'a FeasibilityItem {
    r.feasibility
        .iter()
        .find(|f| f.constraint == constraint && f.subject.as_deref() == subject)
        .unwrap_or_else(|| panic!("no item {constraint} {subject:?}: {:?}", r.feasibility))
}

fn method<'a>(r: &'a PlanReport, id: &str) -> &'a str {
    &r.contract
        .derivations
        .iter()
        .find(|d| d.id.as_str() == id)
        .unwrap_or_else(|| panic!("no derivation {id}"))
        .method
}

fn token(r: &PlanReport, path: &str) -> f64 {
    match &r.contract.tokens[path].value {
        TokenValue::Dimension(d) => d.value,
        other => panic!("{path}: {other:?}"),
    }
}

/// Every grid is in whole numbers and fills its container exactly.
fn assert_whole_and_full(c: &Contract) {
    for g in &c.system.grids {
        let lengths = [
            g.container_inline_size,
            g.column_width,
            g.gutter,
            g.margin_inline_start,
            g.margin_inline_end,
        ];
        assert!(
            lengths.iter().all(|v| v.fract() == 0.0 && *v >= 0.0),
            "{g:?}"
        );
        let total = g.margin_inline_start
            + g.margin_inline_end
            + f64::from(g.columns) * g.column_width
            + f64::from(g.columns - 1) * g.gutter;
        assert_eq!(total, g.container_inline_size, "{g:?}");
    }
}

#[test]
fn a_grid_declared_in_part_is_solved_in_whole_numbers() {
    let r = run(&intent());
    assert!(r.unplanned.is_empty(), "{:?}", r.unplanned);
    assert_whole_and_full(&r.contract);
    // 360 − 24 − 16 − 3×16 = 272 over 4 columns.
    assert_eq!(grid(&r, "compact").column_width, 68.0);
    // 1200 − 48 − 12×70 − 11×24 = 48, the margin left out.
    assert_eq!(grid(&r, "wide").margin_inline_end, 48.0);
    for id in ["compact", "wide"] {
        assert_eq!(method(&r, &format!("grid.{id}")), GRID_SOLVE);
        let solved = item(&r, &format!("grid.{id}"), Some(id));
        assert_eq!(solved.status, Feasibility::Feasible);
        assert_eq!(solved.method, GRID_SOLVE);
        assert_eq!(
            item(&r, "grid.whole", Some(id)).status,
            Feasibility::Feasible
        );
    }
    // The derivation points to the declared parts, and not to the one it solved.
    let d = r
        .contract
        .derivations
        .iter()
        .find(|d| d.id.as_str() == "grid.compact")
        .unwrap();
    assert!(!d.inputs.contains_key("column_width"));
    assert_eq!(
        d.from["columns"],
        InputSource::Intent("/choices/grids/compact/columns".into())
    );
}

#[test]
fn every_part_can_be_the_one_left_out() {
    let full = json!({"unit": "css-px", "columns": 12, "column_width": 70, "gutter": 24,
                      "margin_inline_start": 48, "margin_inline_end": 48});
    for part in [
        "columns",
        "column_width",
        "gutter",
        "margin_inline_start",
        "margin_inline_end",
    ] {
        let mut v = intent();
        let mut g = full.clone();
        g.as_object_mut().unwrap().remove(part);
        v["choices"]["grids"]["wide"] = g;
        let r = run(&v);
        let g = grid(&r, "wide");
        assert_eq!(
            (
                g.columns,
                g.column_width,
                g.gutter,
                g.margin_inline_start,
                g.margin_inline_end
            ),
            (12, 70.0, 24.0, 48.0, 48.0),
            "leaving out {part}"
        );
        assert_whole_and_full(&r.contract);
    }
}

#[test]
fn a_grid_with_no_whole_solution_says_why_and_fails_the_integer_constraint() {
    let mut v = intent();
    // 360 − 24 − 16 − 2×16 = 288 over 3 columns is whole; 5 columns is not (256 / 5).
    v["choices"]["grids"]["compact"] = json!({"unit": "css-px", "columns": 5, "gutter": 16,
        "margin_inline_start": 24, "margin_inline_end": 16});
    let r = run(&v);
    let implicit = item(&r, "grid.compact", Some("compact"));
    assert_eq!(implicit.status, Feasibility::Infeasible);
    assert_eq!(implicit.reason, Some(FeasibilityReason::NotAnInteger));
    assert_eq!(implicit.method, GRID_SOLVE);
    assert_eq!(implicit.value.unwrap().value, 256.0 / 5.0);
    let whole = item(&r, "grid.whole", Some("compact"));
    assert_eq!(whole.status, Feasibility::Infeasible);
    assert_eq!(whole.reason, Some(FeasibilityReason::NotAnInteger));
    let u = r.unplanned.iter().find(|u| u.id == "compact").unwrap();
    assert_eq!(u.reason, UnplannedReason::Infeasible);
    assert!(
        r.contract
            .system
            .grids
            .iter()
            .all(|g| g.id.as_str() != "compact")
    );
    // The other breakpoint is solved all the same.
    assert_eq!(
        item(&r, "grid.whole", Some("wide")).status,
        Feasibility::Feasible
    );

    // Parts that do not fit are a different failure: the integer constraint is not decided by it.
    let mut v = intent();
    v["choices"]["grids"]["compact"] = json!({"unit": "css-px", "columns": 12, "gutter": 40,
        "margin_inline_start": 24, "margin_inline_end": 16});
    let r = run(&v);
    assert_eq!(
        item(&r, "grid.compact", Some("compact")).reason,
        Some(FeasibilityReason::BelowMinimum)
    );
    let whole = item(&r, "grid.whole", Some("compact"));
    assert_eq!(whole.status, Feasibility::Abstain);
    assert_eq!(whole.reason, Some(FeasibilityReason::NotPlanned));
}

#[test]
fn two_parts_left_out_are_listed_not_invented() {
    let mut v = intent();
    v["choices"]["grids"]["compact"] = json!({"unit": "css-px", "columns": 4, "gutter": 16});
    let r = run(&v);
    let u = r.unplanned.iter().find(|u| u.id == "compact").unwrap();
    assert_eq!(u.reason, UnplannedReason::InputMissing);
    assert_eq!(u.method.as_deref(), Some(GRID_SOLVE));
    assert_eq!(
        u.missing,
        ["column_width", "margin_inline_start", "margin_inline_end"]
            .map(|f| InputSource::Intent(format!("/choices/grids/compact/{f}")))
    );
    assert!(r.feasibility.iter().all(|f| f.constraint != "grid.compact"));
    assert_eq!(
        item(&r, "grid.whole", Some("compact")).status,
        Feasibility::Abstain
    );
}

#[test]
fn the_rhythm_and_the_spacing_come_from_the_base_unit_when_not_declared() {
    let r = run(&intent());
    let rhythm = &r.contract.system.rhythms[0];
    assert_eq!((rhythm.step, rhythm.origin), (4.0, 0.0));
    assert_eq!(method(&r, "rhythm.rhythm"), RHYTHM_FROM_BASE);
    let spacing = &r.contract.system.spacing[0];
    assert_eq!(spacing.base, 4.0);
    assert_eq!(method(&r, "spacing.space"), SPACING_FROM_BASE);
    // Every whole multiple of 4 px up to the widest container, 1200 px.
    assert_eq!(spacing.multiples.len(), 300);
    assert!(
        spacing
            .multiples
            .iter()
            .enumerate()
            .all(|(k, m)| *m == (k + 1) as f64)
    );
    // The line heights are whole steps of that rhythm, safe ones, and the rhythm read none.
    for role in ["body", "heading"] {
        let lh = token(&r, &format!("line-height.{role}"));
        assert_eq!(lh % 4.0, 0.0, "{role}: {lh}");
        assert_eq!(
            item(&r, "text.rhythm", Some(role)).status,
            Feasibility::Feasible
        );
        assert_eq!(
            item(&r, "text.apart", Some(role)).status,
            Feasibility::Feasible
        );
    }
    let d = r
        .contract
        .derivations
        .iter()
        .find(|d| d.id.as_str() == "rhythm.rhythm")
        .unwrap();
    assert_eq!(
        d.inputs.keys().map(String::as_str).collect::<Vec<_>>(),
        ["unit", "value"]
    );
}

#[test]
fn a_declared_group_wins_and_a_partial_one_is_not_completed() {
    let mut v = intent();
    v["choices"]["rhythm"] = json!({"unit": "css-px", "step": 8, "origin": 0});
    v["choices"]["spacing"] = json!({"unit": "css-px", "base": 8, "multiples": [1, 2]});
    let r = run(&v);
    assert_eq!(r.contract.system.rhythms[0].step, 8.0);
    assert_eq!(r.contract.system.spacing[0].multiples, [1.0, 2.0]);
    assert_eq!(method(&r, "rhythm.rhythm"), "declared.passthrough/1");

    let mut v = intent();
    v["choices"]["rhythm"] = json!({"unit": "css-px", "origin": 0});
    v["choices"]["spacing"] = json!({"unit": "css-px", "multiples": [1, 2]});
    let r = run(&v);
    assert!(r.contract.system.rhythms.is_empty() && r.contract.system.spacing.is_empty());
    for (id, field) in [("rhythm", "rhythm/step"), ("space", "spacing/base")] {
        let u = r.unplanned.iter().find(|u| u.id == id).unwrap();
        assert_eq!(u.reason, UnplannedReason::InputMissing);
        assert_eq!(
            u.missing,
            [InputSource::Intent(format!("/choices/{field}"))]
        );
    }
    let it = item(&r, "text.rhythm", Some("body"));
    assert_eq!(it.reason, Some(FeasibilityReason::NotPlanned));
}

#[test]
fn a_base_unit_that_cannot_make_a_scale_says_so() {
    for (value, reason) in [
        (1500, FeasibilityReason::AboveMaximum),
        (0, FeasibilityReason::BelowMinimum),
    ] {
        let mut v = intent();
        // 0 stands for a value far too small (validation refuses zero itself).
        v["choices"]["base_unit"]["value"] = if value == 0 {
            json!(0.001)
        } else {
            json!(value)
        };
        let r = run(&v);
        let it = item(&r, "spacing.space", None);
        assert_eq!(it.status, Feasibility::Infeasible);
        assert_eq!(it.reason, Some(reason));
        assert!(r.contract.system.spacing.is_empty());
        assert_eq!(
            r.unplanned.iter().find(|u| u.id == "space").unwrap().reason,
            UnplannedReason::Infeasible
        );
    }
}

#[test]
fn a_mirror_plans_the_same_geometry() {
    let rtl = run(&intent());
    let mut v = intent();
    v["direction"] = json!("ltr");
    let ltr = run(&v);
    assert_eq!(rtl.contract, ltr.contract);
    assert_eq!(rtl.feasibility, ltr.feasibility);
}

/// Every length of the intent multiplied by `k`.
fn scaled(k: f64) -> Value {
    let mut v = intent();
    let times = |x: &mut Value| *x = json!(x.as_f64().unwrap() * k);
    for e in v["space"]["entries"].as_array_mut().unwrap() {
        for key in ["inline_size", "container_inline_size"] {
            if e.get(key).is_some() {
                times(&mut e[key]);
            }
        }
    }
    let c = &mut v["choices"];
    times(&mut c["type_scale"]["definition"]["base"]);
    times(&mut c["type_scale"]["rounding"]["step"]);
    times(&mut c["base_unit"]["value"]);
    times(&mut c["line_height"]["clearance"]["value"]);
    for g in c["grids"].as_object_mut().unwrap().values_mut() {
        for key in [
            "column_width",
            "gutter",
            "margin_inline_start",
            "margin_inline_end",
        ] {
            if g.get(key).is_some() {
                times(&mut g[key]);
            }
        }
    }
    v
}

#[test]
fn a_scaled_intent_plans_the_same_system_scaled() {
    let one = run(&intent());
    for k in [2.0, 3.0] {
        let big = run(&scaled(k));
        assert_whole_and_full(&big.contract);
        for (a, b) in one
            .contract
            .system
            .grids
            .iter()
            .zip(&big.contract.system.grids)
        {
            assert_eq!(a.columns, b.columns);
            for (x, y) in [
                (a.container_inline_size, b.container_inline_size),
                (a.column_width, b.column_width),
                (a.gutter, b.gutter),
                (a.margin_inline_start, b.margin_inline_start),
                (a.margin_inline_end, b.margin_inline_end),
            ] {
                assert_eq!(x * k, y);
            }
        }
        assert_eq!(
            one.contract.system.rhythms[0].step * k,
            big.contract.system.rhythms[0].step
        );
        assert_eq!(
            one.contract.system.spacing[0].multiples,
            big.contract.system.spacing[0].multiples
        );
        assert_eq!(
            one.contract.system.spacing[0].base * k,
            big.contract.system.spacing[0].base
        );
        for path in [
            "font.size.body",
            "font.size.heading",
            "line-height.body",
            "line-height.heading",
        ] {
            assert_eq!(token(&one, path) * k, token(&big, path), "{path} × {k}");
        }
        let verdicts = |r: &PlanReport| {
            r.feasibility
                .iter()
                .map(|f| (f.constraint.clone(), f.subject.clone(), f.status))
                .collect::<Vec<_>>()
        };
        assert_eq!(verdicts(&one), verdicts(&big));
    }
}

/// Values validation accepts but whose arithmetic overflows binary64 must not become `null` in
/// the report: a report is always a document that reads back.
#[test]
fn extreme_inputs_still_give_a_report_that_reads_back() {
    // A base unit so small that the line height is more rhythm steps than a number holds.
    let mut tiny = intent();
    tiny["choices"]["base_unit"]["value"] = json!(1e-320);
    // A container so large that converting it to points overflows.
    let mut huge = intent();
    huge["space"]["entries"][1] = json!({"id": "wide", "inline_size": 1e308});
    huge["choices"]["base_unit"] = json!({"value": 3, "unit": "pt"});
    // A grid declared in full whose sum overflows.
    let mut wide = intent();
    wide["choices"]["grids"]["compact"] = json!({"unit": "css-px", "columns": 4,
        "column_width": 1e308, "gutter": 16, "margin_inline_start": 24, "margin_inline_end": 16});
    for (name, v) in [("tiny", &tiny), ("huge", &huge), ("wide", &wide)] {
        let r = run(v);
        let text = serde_json::to_string(&r).unwrap();
        let doc = Document::from_json(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(doc.validate().is_empty(), "{name}: {:?}", doc.validate());
    }
    // What could not be computed is said, not written as a number.
    let r = run(&tiny);
    for role in ["body", "heading"] {
        let path = format!("line-height.{role}");
        assert!(!r.contract.tokens.contains_key(&path));
        let u = r.unplanned.iter().find(|u| u.id == path).unwrap();
        assert_eq!(u.reason, UnplannedReason::Infeasible);
    }
    let r = run(&huge);
    let u = r.unplanned.iter().find(|u| u.id == "space").unwrap();
    assert_eq!(u.reason, UnplannedReason::UnitMismatch);
    let r = run(&wide);
    let it = item(&r, "grid.compact", Some("compact"));
    assert_eq!(it.reason, Some(FeasibilityReason::DoesNotAddUp));
    assert_eq!(it.value, None);
}

/// The plan report of every test intent is a valid document.
#[test]
fn the_reports_validate() {
    let mut unsolved = intent();
    unsolved["choices"]["grids"]["compact"]["gutter"] = json!(17);
    for v in [intent(), unsolved, scaled(2.0)] {
        let text = serde_json::to_string(&run(&v)).unwrap();
        let doc = Document::from_json(&text).expect("reads");
        assert!(doc.validate().is_empty(), "{:?}", doc.validate());
    }
}
