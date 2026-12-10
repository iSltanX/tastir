//! The findings sample in `examples/` is the real output of `check` (P2.1), not a hand-written
//! illustration: this test recomputes it and fails if the file and the check disagree.
//!
//! Regenerate with
//! `tastir check examples/research/drift.scene.json examples/research/template.contract.json > examples/research/drift.findings.json`.

use tastir_core::check::check;
use tastir_core::contract::Contract;
use tastir_core::findings::DocumentRef;
use tastir_core::scene::Scene;
use tastir_core::typeset::sha256_hex;

const SCENE: &str = include_str!("../../../examples/research/drift.scene.json");
const CONTRACT: &str = include_str!("../../../examples/research/template.contract.json");
const FINDINGS: &str = include_str!("../../../examples/research/drift.findings.json");

fn reference(uri: &str, text: &str) -> DocumentRef {
    DocumentRef {
        uri: Some(uri.into()),
        sha256: Some(sha256_hex(text.as_bytes())),
    }
}

#[test]
fn drift_findings_sample_is_the_output_of_check() {
    let scene: Scene = serde_json::from_str(SCENE).unwrap();
    let contract: Contract = serde_json::from_str(CONTRACT).unwrap();
    let checked = check(&scene, &contract).unwrap();
    let doc = checked.to_document(
        reference("examples/research/drift.scene.json", SCENE),
        reference("examples/research/template.contract.json", CONTRACT),
    );
    assert_eq!(
        tastir_core::report::json(&doc),
        FINDINGS,
        "examples/research/drift.findings.json is stale: regenerate it with `tastir check` (see this file)"
    );
}

#[test]
fn the_sarif_log_of_drift_has_three_failures_located_at_their_anchors() {
    let scene: Scene = serde_json::from_str(SCENE).unwrap();
    let contract: Contract = serde_json::from_str(CONTRACT).unwrap();
    let checked = check(&scene, &contract).unwrap();
    let doc = checked.to_document(
        DocumentRef {
            uri: None,
            sha256: None,
        },
        DocumentRef {
            uri: None,
            sha256: None,
        },
    );
    let log = tastir_core::report::sarif(&doc, &scene, &contract, &checked.notes);
    assert_eq!(log["version"], "2.1.0");
    let results = log["runs"][0]["results"].as_array().unwrap();
    assert_eq!(results.len(), doc.findings.len());
    let fails: Vec<_> = results.iter().filter(|r| r["kind"] == "fail").collect();
    assert_eq!(fails.len(), 3);
    for r in &fails {
        assert_eq!(r["level"], "error");
        let loc = &r["locations"][0];
        assert_eq!(
            loc["physicalLocation"]["artifactLocation"]["uri"],
            "research/archive/visual-geometry/fixtures/drift.html"
        );
        let selector = loc["logicalLocations"][0]["fullyQualifiedName"]
            .as_str()
            .unwrap();
        assert!(selector.starts_with('#'), "{selector}");
        assert_eq!(
            r["ruleId"],
            contract.rules[r["ruleIndex"].as_u64().unwrap() as usize]
                .id
                .as_str()
        );
    }
    assert!(
        results
            .iter()
            .filter(|r| r["kind"] != "fail")
            .all(|r| r["level"] == "none")
    );
}

#[test]
fn the_annotated_svg_draws_the_violations_and_embeds_a_background() {
    let scene: Scene = serde_json::from_str(SCENE).unwrap();
    let contract: Contract = serde_json::from_str(CONTRACT).unwrap();
    let checked = check(&scene, &contract).unwrap();
    let svg = tastir_core::report::annotate_svg(&scene, &checked, None).unwrap();
    assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 720 440\""));
    assert_eq!(svg.matches("<g class=\"finding violation\"").count(), 3);
    assert!(svg.contains("grid.panels Δ 4 css-px"));
    assert!(svg.contains("class=\"expected\""));
    // A one-pixel PNG as background; bytes that are not a PNG are refused.
    let png: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0,
        0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89,
    ];
    let with_bg = tastir_core::report::annotate_svg(&scene, &checked, Some(png)).unwrap();
    assert!(with_bg.contains("href=\"data:image/png;base64,iVBORw0KGgo"));
    assert!(tastir_core::report::annotate_svg(&scene, &checked, Some(b"not a png")).is_err());
}

#[test]
fn an_unresolvable_selector_is_a_diagnostic_of_the_findings_document() {
    let scene: Scene = serde_json::from_str(SCENE).unwrap();
    let mut contract: serde_json::Value = serde_json::from_str(CONTRACT).unwrap();
    // `.class` is outside the selector subset the check resolves against the scene's anchors.
    contract["roles"][0]["select"] = serde_json::json!({"css": [".panel"]});
    let contract: Contract = serde_json::from_value(contract).unwrap();
    let doc = check(&scene, &contract).unwrap().to_document(
        DocumentRef {
            uri: None,
            sha256: None,
        },
        DocumentRef {
            uri: None,
            sha256: None,
        },
    );
    assert!(
        doc.diagnostics
            .iter()
            .any(|d| d.path.starts_with("/roles/0")),
        "{:?}",
        doc.diagnostics
    );
    let text = tastir_core::report::json(&doc);
    assert!(text.contains("\"diagnostics\""));
    // The document stays valid in its format.
    let read = tastir_core::Document::from_json(&text).unwrap();
    assert!(read.validate().is_empty(), "{:?}", read.validate());
}
