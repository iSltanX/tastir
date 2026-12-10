//! The `outline-moments` cases of the conformance suite, run against the core.
//!
//! A conformance runner for Rust (speaking the JSON Lines protocol of `conformance/run.py`) is
//! built by another phase; until it is wired, this test reads every
//! `conformance/cases/outline-moments/*.json`, runs the core on its input and compares the output
//! with the expected values by the tolerance each case declares. The expected values come from the
//! Python oracle (fontTools `MomentsPen`), which shares no code with the core.

use std::fs;
use std::path::{Path, PathBuf};

use kurbo::Shape;
use serde_json::Value;
use tastir_core::geom::segments::{outline_moments_output, path_from_json};

fn cases_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/cases/outline-moments")
}

fn load_cases() -> Vec<Value> {
    let mut files: Vec<PathBuf> = fs::read_dir(cases_dir())
        .expect("conformance/cases/outline-moments exists")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    files
        .iter()
        .map(|p| serde_json::from_str(&fs::read_to_string(p).unwrap()).expect("a JSON case"))
        .collect()
}

/// Differences between an expected and an actual JSON value: numbers within `tol`, null equal to
/// null only, arrays element by element. `worst` keeps the largest numeric difference seen.
fn differences(
    path: &str,
    expected: &Value,
    actual: &Value,
    tol: f64,
    worst: &mut f64,
    out: &mut Vec<String>,
) {
    match (expected, actual) {
        (Value::Null, Value::Null) => {}
        (Value::Number(e), Value::Number(a)) => {
            let (e, a) = (e.as_f64().unwrap(), a.as_f64().unwrap());
            *worst = worst.max((e - a).abs());
            if (e - a).abs() > tol {
                out.push(format!(
                    "{path}: expected {e}, got {a}, difference {:.3e} > {tol:e}",
                    (e - a).abs()
                ));
            }
        }
        (Value::Array(e), Value::Array(a)) if e.len() == a.len() => {
            for (i, (e, a)) in e.iter().zip(a).enumerate() {
                differences(&format!("{path}[{i}]"), e, a, tol, worst, out);
            }
        }
        _ => out.push(format!("{path}: expected {expected}, got {actual}")),
    }
}

#[test]
fn the_core_reproduces_every_outline_moments_case_within_its_declared_tolerance() {
    let cases = load_cases();
    assert!(cases.len() >= 40, "only {} cases found", cases.len());
    let (mut failures, mut worst) = (Vec::new(), 0.0f64);
    for case in &cases {
        let id = case["id"].as_str().unwrap();
        assert_eq!(case["kind"], "outline-moments", "{id}");
        let output = outline_moments_output(&case["input"]).unwrap_or_else(|e| panic!("{id}: {e}"));
        for (field, expected) in case["expected"].as_object().unwrap() {
            let tol = &case["tolerance"][field];
            assert!(
                tol["value"].is_number()
                    && tol["unit"].is_string()
                    && tol["reason"].as_str().is_some_and(|r| !r.is_empty()),
                "{id}: {field} has no complete tolerance"
            );
            let mut diffs = Vec::new();
            differences(
                field,
                expected,
                &output[field],
                tol["value"].as_f64().unwrap(),
                &mut worst,
                &mut diffs,
            );
            failures.extend(diffs.into_iter().map(|d| format!("{id}: {d}")));
        }
    }
    println!(
        "{} cases, worst difference from the oracle {worst:.3e}",
        cases.len()
    );
    assert!(
        failures.is_empty(),
        "{} differences:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn the_cases_cover_arabic_at_least_as_much_as_latin() {
    let cases = load_cases();
    let count = |script: &str| {
        cases
            .iter()
            .filter(|c| c["scripts"].as_array().unwrap().iter().any(|s| s == script))
            .count()
    };
    assert!(
        count("Arab") >= count("Latn"),
        "{} Arabic cases, {} Latin",
        count("Arab"),
        count("Latn")
    );
    // Zero-area paths and holes are in the suite, not only letters.
    assert!(cases.iter().any(|c| c["expected"]["centroid"].is_null()));
    assert!(
        cases
            .iter()
            .any(|c| c["expected"]["area"].as_f64().unwrap() < 0.0)
    );
}

/// The ink box that fontTools measured for the text and the exact bounding box kurbo finds on the
/// same path agree: the box centres used below are not an artefact of either.
#[test]
fn ink_boxes_agree_between_fonttools_and_kurbo() {
    let mut checked = 0;
    for case in load_cases() {
        let Some(ink) = case["annotations"]["ink_box_em"].as_array() else {
            continue;
        };
        let upem = case["input"]["units_per_em"].as_f64().unwrap();
        let b = path_from_json(&case["input"]["path"])
            .unwrap()
            .bounding_box();
        for (got, want) in [b.x0, b.y0, b.x1, b.y1].iter().zip(ink) {
            assert!(
                (got / upem - want.as_f64().unwrap()).abs() < 1e-9,
                "{}",
                case["id"]
            );
        }
        checked += 1;
    }
    assert!(checked >= 30);
}

/// Evidence B: the centre of mass of an Arabic word is not the centre of its box. The research
/// found 3.7 to 4.2 px for «ميزان» at 32 px; here it is measured by the core on the same word in
/// the two Arabic fonts of the suite (the Latin words are printed too, for contrast). The size of the gap is a measurement, not an acceptance
/// threshold: the test only requires it to be visibly non-zero (more than 1 px at 32 px), and
/// prints the values (run with `--nocapture`).
#[test]
fn the_centre_of_mass_of_an_arabic_word_is_not_the_centre_of_its_box() {
    const PX: f64 = 32.0;
    let mut gaps = Vec::new();
    for case in load_cases() {
        let id = case["id"].as_str().unwrap().to_owned();
        if !id.contains("-word-") {
            continue;
        }
        let upem = case["input"]["units_per_em"].as_f64().unwrap();
        let b = path_from_json(&case["input"]["path"])
            .unwrap()
            .bounding_box();
        let out = outline_moments_output(&case["input"]).unwrap();
        let (cx, cy) = (
            out["centroid"][0].as_f64().unwrap(),
            out["centroid"][1].as_f64().unwrap(),
        );
        let (dx, dy) = (
            (cx - (b.x0 + b.x1) / 2.0 / upem) * PX,
            (cy - (b.y0 + b.y1) / 2.0 / upem) * PX,
        );
        println!(
            "{id}: centroid minus box centre at {PX} px: dx {dx:+.2} px, dy {dy:+.2} px, distance {:.2} px",
            dx.hypot(dy)
        );
        gaps.push((id, dx.hypot(dy)));
    }
    for font in ["plex_ar", "noto_ar"] {
        let (_, gap) = gaps
            .iter()
            .find(|(id, _)| id == &format!("om-{font}-word-mizan"))
            .expect("the mizan case");
        assert!(*gap > 1.0, "{font}: gap {gap:.3} px");
    }
}
