//! The committed plan reports (`examples/planned/*.plan.json`) are what `tastir plan` writes for
//! the example intents, byte for byte: regenerated here, through the same surface function the
//! command line calls, with the fonts read beside the intent and their fingerprints checked.
//! Regenerate with `tastir plan examples/intent/<name>.intent.json --profile
//! examples/profiles/<profile>.profile.json --out examples/planned/<name>.plan.json`, run from
//! the repository root.

use std::path::{Path, PathBuf};

use tastir_surface::check::Source;
use tastir_surface::plan::{load_fonts, plan, read_intent, render, render_contract};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn regenerate(name: &str) -> tastir_core::plan::PlanReport {
    let intent_rel = format!("examples/intent/{name}.intent.json");
    let intent_text = std::fs::read_to_string(repo().join(&intent_rel)).unwrap();
    let intent = read_intent(&intent_rel, &intent_text).unwrap();
    let profile_rel = format!("examples/profiles/{}.profile.json", intent.profile.id);
    let profile_text = std::fs::read_to_string(repo().join(&profile_rel)).unwrap();
    let base = repo().join("examples/intent");
    let (fonts, notes) = load_fonts(&intent, |f| {
        std::fs::read(base.join(f)).map_err(|e| e.to_string())
    })
    .unwrap();
    assert!(notes.is_empty(), "{name}: every example font has a file");
    assert_eq!(fonts.ids().count(), intent.fonts.len());
    plan(
        Source {
            label: &intent_rel,
            uri: Some(&intent_rel),
            text: &intent_text,
        },
        Source {
            label: &profile_rel,
            uri: Some(&profile_rel),
            text: &profile_text,
        },
        &fonts,
        true,
    )
    .unwrap()
}

#[test]
fn committed_plan_reports_are_what_plan_writes() {
    for name in [
        "ui-bilingual",
        "slides-bilingual",
        "editorial-bilingual",
        "slides-infeasible",
    ] {
        let report = regenerate(name);
        let committed =
            std::fs::read_to_string(repo().join(format!("examples/planned/{name}.plan.json")))
                .unwrap();
        assert_eq!(
            render(&report),
            committed,
            "examples/planned/{name}.plan.json is stale"
        );
    }
    let committed =
        std::fs::read_to_string(repo().join("examples/planned/ui-bilingual.contract.json"))
            .unwrap();
    assert_eq!(render_contract(&regenerate("ui-bilingual")), committed);
}

#[test]
fn the_contract_binds_the_intent_by_the_sha256_of_its_bytes() {
    let rel = "examples/intent/ui-bilingual.intent.json";
    let report = regenerate("ui-bilingual");
    let bytes = std::fs::read(repo().join(rel)).unwrap();
    let digest = tastir_core::typeset::sha256_hex(&bytes);
    let intent = report.contract.intent.as_ref().unwrap();
    assert_eq!(intent.sha256.as_deref(), Some(digest.as_str()));
    // The same bytes as the report's own record of the intent.
    assert_eq!(report.intent.sha256.as_deref(), Some(digest.as_str()));

    // Without the original bytes (an intent handed over as an object), no digest.
    let text = std::fs::read_to_string(repo().join(rel)).unwrap();
    let reserialized = serde_json::to_string(&read_intent(rel, &text).unwrap()).unwrap();
    let profile_rel = "examples/profiles/ui.profile.json";
    let profile_text = std::fs::read_to_string(repo().join(profile_rel)).unwrap();
    let report = plan(
        Source {
            label: "intent",
            uri: None,
            text: &reserialized,
        },
        Source {
            label: profile_rel,
            uri: Some(profile_rel),
            text: &profile_text,
        },
        &tastir_core::plan::FontSet::new(),
        false,
    )
    .unwrap();
    assert_eq!(report.contract.intent.unwrap().sha256, None);
}

#[test]
fn a_font_that_is_not_the_declared_one_is_refused() {
    let rel = "examples/intent/ui-bilingual.intent.json";
    let text = std::fs::read_to_string(repo().join(rel)).unwrap();
    let mut intent = read_intent(rel, &text).unwrap();
    intent.fonts[0].file = intent.fonts[1].file.clone();
    let base = repo().join("examples/intent");
    let err = load_fonts(&intent, |f| {
        std::fs::read(base.join(f)).map_err(|e| e.to_string())
    })
    .err()
    .unwrap();
    assert!(err.contains("SHA-256"), "{err}");
}
