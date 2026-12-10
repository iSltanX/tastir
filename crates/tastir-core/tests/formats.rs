//! M0 acceptance tests for the formats (roadmap P0.1).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tastir_core::common::{Direction, LogicalEdge, Measured};
use tastir_core::logical::logical_position;
use tastir_core::scene::{Scene, YAxis};
use tastir_core::{Document, schema};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn examples() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in ["research", "mirror", "planned", "intent", "profiles"] {
        let mut v: Vec<PathBuf> = std::fs::read_dir(repo().join("examples").join(dir))
            .expect("examples dir")
            .map(|e| e.expect("entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        v.sort();
        out.extend(v);
    }
    assert!(
        out.len() >= 8,
        "expected the M0 samples, found {}",
        out.len()
    );
    out
}

fn schema_for(format: &str) -> Value {
    let name = match format {
        "tastir.scene/0.2" => "tastir.scene.v0.2.schema.json",
        "tastir.contract/0.3" => "tastir.contract.v0.3.schema.json",
        "tastir.contract/0.4" => "tastir.contract.v0.4.schema.json",
        "tastir.findings/0.2" => "tastir.findings.v0.2.schema.json",
        "tastir.intent/0.1" => "tastir.intent.v0.1.schema.json",
        "tastir.profile/0.1" => "tastir.profile.v0.1.schema.json",
        "tastir.plan/0.1" => "tastir.plan.v0.1.schema.json",
        other => panic!("unknown format {other}"),
    };
    serde_json::from_str(&std::fs::read_to_string(repo().join("schemas").join(name)).unwrap())
        .unwrap()
}

fn schema_errors(instance: &Value) -> Vec<String> {
    let format = instance["format"].as_str().expect("format");
    let validator = jsonschema::validator_for(&schema_for(format)).expect("schema compiles");
    validator
        .iter_errors(instance)
        .map(|e| format!("{} at {}", e, e.instance_path()))
        .collect()
}

#[test]
fn committed_schemas_match_the_types() {
    for (name, value) in schema::all() {
        let path = repo().join("schemas").join(name);
        let committed =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(
            committed,
            schema::to_file_text(&value),
            "{name} is stale: run `cargo run -p tastir-cli -- schema --out schemas`"
        );
    }
}

#[test]
fn every_example_passes_schema_and_semantic_validation() {
    for path in examples() {
        let text = std::fs::read_to_string(&path).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        let errors = schema_errors(&value);
        assert!(errors.is_empty(), "{}: {errors:#?}", path.display());
        let doc = Document::from_json(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let issues = doc.validate();
        assert!(issues.is_empty(), "{}: {issues:#?}", path.display());
    }
}

#[test]
fn documents_round_trip_without_loss() {
    for path in examples() {
        let text = std::fs::read_to_string(&path).unwrap();
        let original: Value = serde_json::from_str(&text).unwrap();
        let reserialized = match Document::from_json(&text).unwrap() {
            Document::Scene(s) => serde_json::to_value(s).unwrap(),
            Document::Contract(c) => serde_json::to_value(c).unwrap(),
            Document::Findings(f) => serde_json::to_value(f).unwrap(),
            Document::Intent(i) => serde_json::to_value(i).unwrap(),
            Document::Profile(p) => serde_json::to_value(p).unwrap(),
            Document::Plan(r) => serde_json::to_value(r).unwrap(),
        };
        // Nothing is lost: every field of the original comes back with the same value.
        // (Serialization may add defaults, such as `severity: error` or empty lists.)
        assert!(
            is_subset(&normalize(&original), &normalize(&reserialized)),
            "{} lost or changed a field",
            path.display()
        );
        // And reading the reserialized document gives the same typed document.
        let again = Document::from_json(&reserialized.to_string()).unwrap();
        assert_eq!(
            again,
            Document::from_json(&text).unwrap(),
            "{}",
            path.display()
        );
    }
}

fn is_subset(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => x
            .iter()
            .all(|(k, v)| y.get(k).is_some_and(|w| is_subset(v, w))),
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(v, w)| is_subset(v, w))
        }
        _ => a == b,
    }
}

/// Numbers compared as f64 (`16` and `16.0` are the same value).
fn normalize(v: &Value) -> Value {
    match v {
        Value::Number(n) => json!(n.as_f64().unwrap()),
        Value::Array(a) => Value::Array(a.iter().map(normalize).collect()),
        Value::Object(o) => {
            Value::Object(o.iter().map(|(k, v)| (k.clone(), normalize(v))).collect())
        }
        other => other.clone(),
    }
}

fn load_scene(rel: &str) -> Scene {
    match Document::from_json(&std::fs::read_to_string(repo().join(rel)).unwrap()).unwrap() {
        Document::Scene(s) => *s,
        _ => panic!("{rel} is not a scene"),
    }
}

#[test]
fn arabic_label_and_its_rtl_mirror_have_equal_logical_geometry() {
    let ltr = load_scene("examples/mirror/save-ltr.scene.json");
    let rtl = load_scene("examples/mirror/save-rtl.scene.json");
    let page = ltr.frames[0].extent.expect("page extent");
    assert_eq!(Some(page), rtl.frames[0].extent);
    let edges = [
        LogicalEdge::InlineStart,
        LogicalEdge::InlineEnd,
        LogicalEdge::BlockStart,
        LogicalEdge::BlockEnd,
    ];
    let mut compared = 0;
    for (a, b) in ltr.elements.iter().zip(&rtl.elements) {
        assert_eq!(a.id, b.id);
        let pairs = [
            (
                a.geometry.layout.map(|g| g.rect),
                b.geometry.layout.map(|g| g.rect),
            ),
            (
                a.geometry
                    .ink
                    .as_ref()
                    .and_then(Measured::known)
                    .map(|g| g.rect),
                b.geometry
                    .ink
                    .as_ref()
                    .and_then(Measured::known)
                    .map(|g| g.rect),
            ),
        ];
        for (ra, rb) in pairs {
            let (ra, rb) = (ra.expect("geometry"), rb.expect("geometry"));
            for edge in edges {
                let la = logical_position(&ra, edge, Direction::Ltr, &page, YAxis::Down);
                let lb = logical_position(&rb, edge, Direction::Rtl, &page, YAxis::Down);
                assert!((la - lb).abs() < 1e-9, "{} {edge:?}: {la} vs {lb}", a.id);
                compared += 1;
            }
        }
    }
    assert_eq!(compared, 16);
    // The label's shaping is the same in both, and its clusters count code points: «حفظ» is
    // three code points, shaped right to left, so the visual-order clusters are 2, 1, 0.
    let run = |s: &Scene| s.elements[1].text.as_ref().unwrap().runs[0].clone();
    let clusters: Vec<u32> = run(&ltr)
        .shaping
        .unwrap()
        .glyphs
        .iter()
        .map(|g| g.cluster)
        .collect();
    assert_eq!(clusters, vec![2, 1, 0]);
    assert_eq!(run(&ltr).shaping, run(&rtl).shaping);
}

fn mutate(rel: &str, f: impl FnOnce(&mut Value)) -> Value {
    let mut v: Value =
        serde_json::from_str(&std::fs::read_to_string(repo().join(rel)).unwrap()).unwrap();
    f(&mut v);
    v
}

fn semantic_codes(v: &Value) -> Vec<&'static str> {
    Document::from_json(&v.to_string())
        .expect("parses")
        .validate()
        .into_iter()
        .map(|i| i.code)
        .collect()
}

#[test]
fn schema_rejects_unknown_fields_and_wrong_enums() {
    let typo = mutate("examples/research/template.contract.json", |v| {
        v["rules"][0]["tolerence"] = json!(1);
    });
    assert!(!schema_errors(&typo).is_empty());
    assert!(Document::from_json(&typo.to_string()).is_err());

    let unknown_reason = mutate("examples/research/clean.scene.json", |v| {
        v["elements"][0]["geometry"]["ink"] = json!({"unknown": "because"});
    });
    assert!(!schema_errors(&unknown_reason).is_empty());

    // `adapter-perturbed` is a reason of the format; an invented one is not.
    let perturbed = mutate("examples/research/clean.scene.json", |v| {
        v["elements"][0]["geometry"]["ink"] = json!({"unknown": "adapter-perturbed"});
    });
    assert!(
        schema_errors(&perturbed).is_empty(),
        "{:?}",
        schema_errors(&perturbed)
    );

    let zero_is_not_unknown = mutate("examples/research/clean.scene.json", |v| {
        v["fonts"][0]["units_per_em"] = json!(null);
    });
    assert!(!schema_errors(&zero_is_not_unknown).is_empty());
}

#[test]
fn semantic_validation_catches_what_a_schema_cannot() {
    let utf16 = mutate("examples/mirror/save-ltr.scene.json", |v| {
        v["elements"][1]["text"]["runs"][0]["range"]["unit"] = json!("utf16");
    });
    assert!(semantic_codes(&utf16).contains(&"offset-unit-not-codepoint"));

    let no_direction = mutate("examples/research/clean.scene.json", |v| {
        v["frames"][0].as_object_mut().unwrap().remove("direction");
    });
    assert!(semantic_codes(&no_direction).contains(&"root-direction-missing"));

    let beyond = mutate("examples/mirror/save-ltr.scene.json", |v| {
        v["elements"][1]["text"]["runs"][0]["range"]["end"] = json!(4);
    });
    assert!(semantic_codes(&beyond).contains(&"range-out-of-bounds"));

    let dangling = mutate("examples/research/template.contract.json", |v| {
        v["rules"][0]["applies_to"] = json!(["no-such-role"]);
    });
    assert!(semantic_codes(&dangling).contains(&"dangling-ref"));

    let planned_without_derivation = mutate("examples/planned/bilingual.contract.json", |v| {
        v["system"]["scales"][0]["provenance"] = json!({"origin": "planned"});
    });
    assert!(semantic_codes(&planned_without_derivation).contains(&"planned-without-derivation"));

    let no_tolerance = mutate("examples/research/template.contract.json", |v| {
        v["rules"][0].as_object_mut().unwrap().remove("tolerance");
    });
    assert!(semantic_codes(&no_tolerance).contains(&"tolerance-missing"));

    let bad_summary = mutate("examples/research/drift.findings.json", |v| {
        v["summary"]["violation"] = json!(2);
    });
    assert!(semantic_codes(&bad_summary).contains(&"summary-mismatch"));

    let ratio_offset = mutate("examples/buttons/labels.contract.json", |v| {
        v["rules"][2]["kind"]["offset"] = json!({"value": 0.5, "unit": "ratio"});
    });
    assert!(semantic_codes(&ratio_offset).contains(&"offset-ill-formed"));

    // Contract 0.3: a box is always centred in itself.
    let self_box = mutate("examples/buttons/labels.contract.json", |v| {
        v["rules"][0]["kind"]["container"] = json!("self");
    });
    assert!(semantic_codes(&self_box).contains(&"center-self-box"));
    let self_ink = mutate("examples/buttons/labels.contract.json", |v| {
        v["rules"][1]["kind"]["container"] = json!("self");
    });
    assert!(
        semantic_codes(&self_ink).is_empty(),
        "{:?}",
        semantic_codes(&self_ink)
    );

    let bad_grid = mutate("examples/planned/bilingual.contract.json", |v| {
        v["system"]["grids"][0]["column_width"] = json!(72);
    });
    assert!(semantic_codes(&bad_grid).contains(&"grid-does-not-add-up"));
}

#[test]
fn drift_findings_name_the_three_injected_defects() {
    let f = match Document::from_json(
        &std::fs::read_to_string(repo().join("examples/research/drift.findings.json")).unwrap(),
    )
    .unwrap()
    {
        Document::Findings(f) => f,
        _ => panic!(),
    };
    // The sample is the output of `check` (P2.1): every member has a finding; the violations are
    // the three injected defects.
    let named: Vec<(&str, &str)> = f
        .findings
        .iter()
        .filter(|x| x.outcome.status() == "violation")
        .map(|x| (x.rule.as_str(), x.elements[0].as_str()))
        .collect();
    assert_eq!(
        named,
        vec![
            ("grid.panels", "panel-1"),
            ("grid.masthead", "title"),
            ("type.sizes", "label-2")
        ]
    );
}
