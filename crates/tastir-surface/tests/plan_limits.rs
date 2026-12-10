//! The declared limit on the length of an intent's content samples (MR, PR.1): a sample over
//! `MAX_SAMPLE_CHARS` code points is not measured, and every method that would measure it
//! abstains with `sample-too-long` (or leaves its value unplanned for that reason), naming the
//! sample, instead of taking a time that grows with the square of its length. Before the limit, a
//! label sample of 4000 words under `max-lines` took tens of seconds.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;
use tastir_core::plan::{MAX_SAMPLE_CHARS, PlanReport, UnplannedReason};
use tastir_surface::check::Source;
use tastir_surface::plan::{load_fonts, plan, read_intent};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Plan the example intent `name` with the text of content sample `k` replaced by `text`.
fn plan_with(name: &str, k: usize, text: &str) -> (PlanReport, Duration) {
    let rel = format!("examples/intent/{name}.intent.json");
    let mut doc: Value =
        serde_json::from_str(&std::fs::read_to_string(repo().join(&rel)).unwrap()).unwrap();
    doc["content"][k]["text"] = Value::String(text.to_owned());
    let intent_text = serde_json::to_string_pretty(&doc).unwrap();
    let intent = read_intent(&rel, &intent_text).unwrap();
    let profile_rel = format!("examples/profiles/{}.profile.json", intent.profile.id);
    let profile_text = std::fs::read_to_string(repo().join(&profile_rel)).unwrap();
    let base = repo().join("examples/intent");
    let (fonts, _) = load_fonts(&intent, |f| {
        std::fs::read(base.join(f)).map_err(|e| e.to_string())
    })
    .unwrap();
    let t0 = Instant::now();
    let report = plan(
        Source {
            label: &rel,
            uri: None,
            text: &intent_text,
        },
        Source {
            label: &profile_rel,
            uri: None,
            text: &profile_text,
        },
        &fonts,
        true,
    )
    .unwrap();
    (report, t0.elapsed())
}

/// `words` repeated to `chars` code points exactly (whole words and spaces, cut at the end).
fn long_text(words: &str, chars: usize) -> String {
    let mut s = String::new();
    while s.chars().count() < chars {
        s.push_str(words);
        s.push(' ');
    }
    let mut out: String = s.chars().take(chars - 1).collect();
    out.push('x');
    out
}

/// A feasibility item as every surface prints it.
fn feasibility(r: &PlanReport, constraint: &str, subject: &str) -> Value {
    serde_json::to_value(r).unwrap()["feasibility"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["constraint"] == constraint && f["subject"] == subject)
        .cloned()
        .unwrap_or_else(|| panic!("no feasibility item {constraint} on {subject}"))
}

const AR: &str = "يُخَطِّطُ النِّظامَ الطِّباعِيَّ قَبْلَ التَّصْمِيمِ فَلا تَتَصادَمُ الحَرَكاتُ";
const EN: &str = "Lutea plans the typographic system before the design";

/// The label role of `ui-bilingual` is under `max-lines` and has no declared line height: one long
/// label sample makes the line count abstain and leaves the label's line height unplanned, both
/// naming the sample, in Arabic (sample 2) and in Latin (sample 4).
#[test]
fn a_sample_over_the_limit_is_an_abstention_that_names_it() {
    for (k, words) in [(2usize, AR), (4, EN)] {
        let text = long_text(words, MAX_SAMPLE_CHARS + 904);
        assert_eq!(text.chars().count(), MAX_SAMPLE_CHARS + 904);
        let (report, took) = plan_with("ui-bilingual", k, &text);
        assert!(
            took < Duration::from_secs(10),
            "sample {k}: planning took {took:?}"
        );
        let item = feasibility(&report, "label.one-line", "label");
        assert_eq!(item["status"], "abstain", "sample {k}: {item}");
        assert_eq!(item["reason"], "sample-too-long", "sample {k}: {item}");
        let detail = item["detail"].as_str().unwrap();
        assert!(
            detail.contains(&format!("/content/{k}/text"))
                && detail.contains(&MAX_SAMPLE_CHARS.to_string()),
            "{detail}"
        );
        let lh = report
            .unplanned
            .iter()
            .find(|u| u.id == "line-height.label")
            .unwrap_or_else(|| panic!("sample {k}: the label's line height is not unplanned"));
        assert_eq!(lh.reason, UnplannedReason::SampleTooLong);
        assert_eq!(
            serde_json::to_value(&lh.missing).unwrap(),
            serde_json::json!([{"intent": format!("/content/{k}/text")}])
        );
        // The other roles are planned as before: the limit concerns the sample's own role.
        assert!(
            report.contract.tokens.contains_key("line-height.heading"),
            "sample {k}"
        );
    }
}

/// At the limit exactly, the sample is measured.
#[test]
fn a_sample_at_the_limit_is_measured() {
    for (k, words) in [(2usize, AR), (4, EN)] {
        let text = long_text(words, MAX_SAMPLE_CHARS);
        assert_eq!(text.chars().count(), MAX_SAMPLE_CHARS);
        let (report, _) = plan_with("ui-bilingual", k, &text);
        let item = feasibility(&report, "label.one-line", "label");
        assert_ne!(item["reason"], "sample-too-long", "sample {k}: {item}");
        assert!(
            report
                .unplanned
                .iter()
                .all(|u| u.reason != UnplannedReason::SampleTooLong),
            "sample {k}"
        );
    }
}

/// The ink-area harmonization of `editorial-bilingual` measures every sample in its two scripts:
/// one over the limit, Arabic (sample 0) or Latin (sample 2), leaves the factor unplanned.
#[test]
fn a_long_sample_leaves_a_measured_harmonization_unplanned() {
    for (k, words) in [(0usize, AR), (2, EN)] {
        let (report, _) = plan_with(
            "editorial-bilingual",
            k,
            &long_text(words, MAX_SAMPLE_CHARS + 1),
        );
        let h = report
            .unplanned
            .iter()
            .find(|u| u.id == "harmonization")
            .unwrap_or_else(|| panic!("sample {k}: the harmonization is planned"));
        assert_eq!(h.reason, UnplannedReason::SampleTooLong);
        assert!(
            h.detail.contains(&format!("/content/{k}/text")),
            "{}",
            h.detail
        );
        assert!(report.contract.system.harmonizations.is_empty());
    }
}
