//! The texts the ink targets of a harmonization measure, and the glyphs a font lacks (ADR-0024):
//! `corpus` names the texts (each script's test corpora with the samples, or the samples alone);
//! glyph 0 (`.notdef`), a character the font has no glyph for, is left out of every planning
//! measure and its share of the advance is reported; and below half of the advance the ink
//! targets do not measure the font.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{MIN_COVERAGE, Text, ink_area, ink_span, shaped_runs};
use crate::contract::InputSource;
use crate::plan::{FontSet, PlanReport, UnplannedReason, plan};
use crate::typeset::metrics::{ARABIC_STACKING_CORPUS, LATIN_CORPUS};
use crate::typeset::{Font, sha256_hex};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn bytes(name: &str) -> Vec<u8> {
    std::fs::read(repo().join("conformance/fonts").join(name)).unwrap()
}

fn font(name: &str) -> Font {
    Font::from_bytes(bytes(name)).unwrap()
}

/// The example profile, whose id and first role the intents below use, so that no domain is
/// named here (`the_planning_code_names_no_domain`).
fn profile() -> Value {
    serde_json::from_str(
        &std::fs::read_to_string(repo().join("examples/profiles/ui.profile.json")).unwrap(),
    )
    .unwrap()
}

/// An intent of `scripts` (script, language, font file), one role at step 0 with `samples`
/// (language, text), and `choices` beside the type scale, the rhythm and the clearance.
fn intent(scripts: &[(&str, &str, &str)], samples: &[(&str, &str)], choices: Value) -> Value {
    let profile = profile();
    let role = profile["roles"][0]["id"].as_str().unwrap();
    let mut c = json!({
        "type_scale": {"unit": "css-px", "definition": {"method": "modular", "base": 100, "ratio": 1.2, "min_step": 0, "max_step": 0},
                       "rounding": {"step": 1, "mode": "nearest"}},
        "rhythm": {"unit": "css-px", "step": 4, "origin": 0},
        "line_height": {"clearance": {"value": 1, "unit": "css-px"}}
    });
    for (k, v) in choices.as_object().unwrap() {
        c[k] = v.clone();
    }
    json!({
        "format": "tastir.intent/0.1", "id": "t", "profile": {"id": profile["id"], "version": profile["version"]},
        "medium": "html", "direction": "rtl",
        "space": {"kind": "breakpoints", "unit": "css-px", "entries": [{"id": "page", "inline_size": 320}]},
        "scripts": scripts.iter().map(|(s, l, _)| json!({"script": s, "languages": [l]})).collect::<Vec<_>>(),
        "fonts": scripts.iter().enumerate().map(|(i, (s, _, f))| json!(
            {"id": format!("f{i}"), "family": format!("F{i}"), "scripts": [s], "file": f, "sha256": sha256_hex(&bytes(f))}
        )).collect::<Vec<_>>(),
        "roles": [{"id": role, "select": {"css": ["#mark"]}, "type_step": 0}],
        "content": samples.iter().map(|(l, t)| json!({"role": role, "lang": l, "text": t})).collect::<Vec<_>>(),
        "choices": c,
        "constraints": []
    })
}

fn run(intent: &Value) -> PlanReport {
    let mut fonts = FontSet::new();
    for f in intent["fonts"].as_array().unwrap() {
        fonts.insert(f["id"].as_str().unwrap(), font(f["file"].as_str().unwrap()));
    }
    plan(
        &serde_json::from_value(intent.clone()).unwrap(),
        &serde_json::from_value(profile()).unwrap(),
        &fonts,
        None,
    )
    .expect("plans")
}

/// `تسطير` in Arabic and `Tastir` in Latin, harmonized on `target` with Arabic primary, the
/// harmonization's other choices merged in.
fn harmonized(arabic: &str, latin: &str, target: &str, more: Value) -> PlanReport {
    let mut h = json!({"primary_script": "Arab", "secondary_script": "Latn", "target": target});
    for (k, v) in more.as_object().unwrap() {
        h[k] = v.clone();
    }
    run(&intent(
        &[("Arab", "ar", arabic), ("Latn", "en", latin)],
        &[("ar", "تسطير"), ("en", "Tastir")],
        json!({ "harmonization": h }),
    ))
}

fn texts<'a>(corpus: &[&'a str], sample: &'a str, script: &'a str, lang: &'a str) -> Vec<Text<'a>> {
    let mut v: Vec<Text<'a>> = corpus
        .iter()
        .map(|t| Text {
            text: t,
            script,
            lang: None,
        })
        .collect();
    v.push(Text {
        text: sample,
        script,
        lang: Some(lang),
    });
    v
}

fn per_advance(font: &Font, texts: &[Text<'_>]) -> f64 {
    let (area, advance) = ink_area(font, texts).unwrap();
    area / advance
}

fn derivation<'a>(r: &'a PlanReport, id: &str) -> &'a crate::contract::Derivation {
    r.contract
        .derivations
        .iter()
        .find(|d| d.id.as_str() == id)
        .unwrap_or_else(|| panic!("no derivation {id}"))
}

fn fact<'a>(r: &'a PlanReport, id: &str, name: &str) -> &'a crate::contract::Fact {
    derivation(r, id)
        .facts
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no fact {name} in {id}"))
}

const H: &str = "harmonization.harmonization";

/// `corpus` names the texts: absent or `corpus-and-samples`, each script's test corpora and the
/// samples; `samples`, the samples alone. Each measure is `ink_area` over those texts, bit for
/// bit, and the factor of the two names alone is far from the factor over the corpora.
#[test]
fn the_corpus_choice_names_the_texts_the_ink_targets_measure() {
    let (ar, la) = ("NotoSansArabic.ttf", "NotoSans-Regular.ttf");
    let (fa, fl) = (font(ar), font(la));
    let em = |f: &Font, v: f64| v / f64::from(f.units_per_em());

    let absent = harmonized(ar, la, "ink-area", json!({}));
    let declared = harmonized(ar, la, "ink-area", json!({"corpus": "corpus-and-samples"}));
    let samples = harmonized(ar, la, "ink-area", json!({"corpus": "samples"}));

    let with_corpus = (
        per_advance(&fa, &texts(ARABIC_STACKING_CORPUS, "تسطير", "Arab", "ar")),
        per_advance(&fl, &texts(LATIN_CORPUS, "Tastir", "Latn", "en")),
    );
    let alone = (
        per_advance(&fa, &texts(&[], "تسطير", "Arab", "ar")),
        per_advance(&fl, &texts(&[], "Tastir", "Latn", "en")),
    );
    for (r, (m_ar, m_la), label) in [
        (
            &absent,
            with_corpus,
            "ar-stacking and 1 sample(s) of the intent",
        ),
        (
            &declared,
            with_corpus,
            "ar-stacking and 1 sample(s) of the intent",
        ),
        (
            &samples,
            alone,
            "1 sample(s) of the intent alone (corpus: samples)",
        ),
    ] {
        let a = fact(r, H, "ink_area_per_advance.Arab");
        assert_eq!(a.value.to_bits(), m_ar.to_bits());
        assert!(a.source.ends_with(label), "{}", a.source);
        assert_eq!(
            fact(r, H, "ink_area_per_advance.Latn").value.to_bits(),
            m_la.to_bits()
        );
        assert_eq!(
            r.contract.system.harmonizations[0].factor.to_bits(),
            (em(&fa, m_ar) / em(&fl, m_la)).to_bits()
        );
    }
    // Declared, it is an input of the derivation; absent, it is not.
    assert!(!derivation(&absent, H).inputs.contains_key("corpus"));
    assert_eq!(derivation(&samples, H).inputs["corpus"], json!("samples"));
    assert_eq!(
        derivation(&samples, H).from["corpus"],
        InputSource::Intent("/choices/harmonization/corpus".into())
    );
    let (f_corpus, f_alone) = (
        absent.contract.system.harmonizations[0].factor,
        samples.contract.system.harmonizations[0].factor,
    );
    assert!(f_corpus / f_alone > 1.15, "{f_corpus} {f_alone}");
}

/// A character the font lacks is left out with its advance, and the plan says how much of the
/// advance the font sets. The Roboto Flex subset lacks 16 characters of the Latin corpus (17
/// glyphs, `é` twice), 13.29 % of its advance: `coverage.Latn` is 0.8671, and the measure is the
/// area over the advance of the glyphs it has.
#[test]
fn a_character_the_font_lacks_is_left_out_and_its_share_reported() {
    let la = "RobotoFlex.subset.ttf";
    let r = harmonized("NotoSansArabic.ttf", la, "ink-area", json!({}));
    let fl = font(la);
    let latin = texts(LATIN_CORPUS, "Tastir", "Latn", "en");

    let runs = shaped_runs(&fl, &latin);
    let total: i64 = runs.iter().map(|run| run.advance).sum();
    let notdef: Vec<_> = runs
        .iter()
        .flat_map(|run| &run.glyphs)
        .filter(|g| g.glyph_id == 0)
        .collect();
    assert_eq!(notdef.len(), 17);
    let missing: i64 = notdef.iter().map(|g| i64::from(g.x_advance)).sum();

    let (area, advance) = ink_area(&fl, &latin).unwrap();
    assert_eq!(
        advance,
        (total - missing) as f64,
        "glyph 0's advance left out"
    );
    assert_eq!(
        fact(&r, H, "ink_area_per_advance.Latn").value.to_bits(),
        (area / advance).to_bits()
    );
    let c = fact(&r, H, "coverage.Latn");
    assert_eq!(c.value, (total - missing) as f64 / total as f64);
    assert!((c.value - 0.86707).abs() < 5e-6, "{}", c.value);
    for named in ["§ U+00A7", "é U+00E9", "ẞ U+1E9E"] {
        assert!(c.source.contains(named), "{}", c.source);
    }
    assert!(c.value >= MIN_COVERAGE);
    // The Arabic font lacks nothing: no coverage fact for it.
    assert!(
        derivation(&r, H)
            .facts
            .iter()
            .all(|f| f.name != "coverage.Arab")
    );
    assert_eq!(r.contract.system.harmonizations.len(), 1);
}

/// Below half of the advance the ink targets do not measure the font: Noto Sans has no Arabic
/// letter, and declared for Arabic it sets only the spaces of the corpus and the sample (3.5 %).
/// Neither target is planned, and neither is the samples' measure, where it sets nothing.
#[test]
fn a_font_that_sets_less_than_half_is_not_measured() {
    let la = "NotoSans-Regular.ttf";
    for (target, more, hint) in [
        ("ink-area", json!({}), true),
        ("ink-height", json!({}), true),
        ("ink-area", json!({"corpus": "samples"}), false),
    ] {
        let r = harmonized(la, la, target, more);
        assert!(r.contract.system.harmonizations.is_empty(), "{target}");
        let u = r
            .unplanned
            .iter()
            .find(|u| u.id == "harmonization")
            .unwrap();
        assert_eq!(u.reason, UnplannedReason::InputMissing);
        assert_eq!(u.missing, [InputSource::Intent("/fonts/0/file".into())]);
        let detail = u.detail.as_str();
        assert!(detail.contains("less than the 0.5"), "{detail}");
        // Named in the text's order: the first letter of the first corpus text comes first, and
        // the sample's letters come as «تسطير» writes them.
        let named = if hint {
            "no glyph for م U+0645, "
        } else {
            "no glyph for ت U+062A, س U+0633, ط U+0637, ي U+064A, ر U+0631"
        };
        assert!(detail.contains(named), "{detail}");
        assert_eq!(detail.contains("`corpus: samples`"), hint, "{detail}");
    }
    // Nothing is left of the Arabic text once glyph 0 is out.
    let f = font(la);
    let arabic = texts(&[], "تسطير", "Arab", "ar");
    assert!(ink_area(&f, &arabic).is_none());
    assert!(ink_span(&f, &arabic).is_none());
}

/// `corpus: samples` with no sample in a language of one script: nothing to measure there.
#[test]
fn samples_alone_need_a_sample_in_each_script() {
    let r = run(&intent(
        &[
            ("Arab", "ar", "NotoSansArabic.ttf"),
            ("Latn", "en", "NotoSans-Regular.ttf"),
        ],
        &[("ar", "تسطير")],
        json!({"harmonization": {"primary_script": "Arab", "secondary_script": "Latn", "target": "ink-area", "corpus": "samples"}}),
    ));
    assert!(r.contract.system.harmonizations.is_empty());
    let u = r
        .unplanned
        .iter()
        .find(|u| u.id == "harmonization")
        .unwrap();
    assert_eq!(u.reason, UnplannedReason::InputMissing);
    assert_eq!(u.missing, [InputSource::Intent("/content".into())]);
}

/// The safe line height leaves glyph 0 out too. Greek has no test corpus, so a Greek role is
/// measured on its sample alone; set in Noto Sans Arabic, which has no Greek letter and draws
/// `.notdef` as a framed box, it has no ink but that box, and no line height is planned on it.
/// An Arabic sample with an emoji is measured on the glyphs the font has, and says so.
#[test]
fn the_safe_line_height_leaves_glyph_0_out_and_reports_it() {
    let lh = |r: &PlanReport| {
        let profile = profile();
        let role = profile["roles"][0]["id"].as_str().unwrap().to_owned();
        (
            format!("token.line-height.{role}"),
            r.contract
                .tokens
                .contains_key(&format!("line-height.{role}")),
        )
    };
    let greek = run(&intent(
        &[("Grek", "el", "NotoSansArabic.ttf")],
        &[("el", "Καλημέρα κόσμε")],
        json!({}),
    ));
    assert!(font("NotoSansArabic.ttf").nominal_glyph('Κ').is_none());
    let (_, planned) = lh(&greek);
    assert!(!planned, "no line height on .notdef boxes");
    // The font sets only the space (less than half of the advance): not measured, and why.
    let u = greek
        .unplanned
        .iter()
        .find(|u| u.id.starts_with("line-height."))
        .unwrap();
    assert_eq!(u.reason, UnplannedReason::InputMissing);
    assert_eq!(u.missing, [InputSource::Intent("/fonts/0/file".into())]);
    assert!(
        u.detail.contains("less than the 0.5 a line height needs") && u.detail.contains("Κ U+039A"),
        "{}",
        u.detail
    );

    let emoji = run(&intent(
        &[("Arab", "ar", "NotoSansArabic.ttf")],
        &[("ar", "تسطير 😀 تسطير")],
        json!({}),
    ));
    let (id, planned) = lh(&emoji);
    assert!(planned);
    // The corpus and the sample advance 57979 font units; the emoji's glyph 0 advances 600
    // (counted with uharfbuzz 0.51.7 and fontTools).
    let c = fact(&emoji, &id, "coverage.f0");
    assert_eq!(c.value, (57979.0 - 600.0) / 57979.0);
    assert!(c.source.contains("😀 U+1F600"), "{}", c.source);
}

/// The pen moves past glyph 0, so the glyphs after it keep their positions. In IBM Plex Sans
/// Arabic, «سس» joins and its two glyphs overlap where they join; with a mark the font lacks
/// between them (U+0897, transparent to joining), they keep the same joining forms, and glyph 0
/// (472 font units of advance) sets them apart: nothing overlaps, and the area is the sum of
/// their two outlines. Placed without that advance, they would overlap as in «سس».
#[test]
fn the_pen_moves_past_glyph_0() {
    let f = font("IBMPlexSansArabic-Regular.otf");
    let joined = texts(&[], "سس", "Arab", "ar");
    let apart = texts(&[], "س\u{0897}س", "Arab", "ar");
    let ids = |t: &[Text<'_>]| -> Vec<u32> {
        shaped_runs(&f, t)
            .iter()
            .flat_map(|r| r.glyphs.iter().map(|g| g.glyph_id))
            .filter(|&g| g != 0)
            .collect()
    };
    assert_eq!(ids(&joined), ids(&apart), "the same joining forms");
    let notdef: Vec<i32> = shaped_runs(&f, &apart)
        .iter()
        .flat_map(|r| r.glyphs.iter())
        .filter(|g| g.glyph_id == 0)
        .map(|g| g.x_advance)
        .collect();
    assert_eq!(notdef, [472]);
    let sum: f64 = ids(&joined)
        .iter()
        .map(|&g| match f.glyphs().path(g) {
            Ok(Some(p)) => crate::geom::moments::path_moments(&p).area.abs(),
            _ => 0.0,
        })
        .sum();
    assert!(
        ink_area(&f, &joined).unwrap().0 < sum - 1000.0,
        "joined, they overlap"
    );
    assert_eq!(
        ink_area(&f, &apart).unwrap().0,
        sum,
        "set apart, they do not"
    );
}

/// A script with no test corpus and no sample, its corpus not declared: nothing to measure, and
/// the reason does not speak of `corpus: samples`.
#[test]
fn a_script_with_no_corpus_and_no_sample_has_nothing_to_measure() {
    let r = run(&intent(
        &[
            ("Arab", "ar", "NotoSansArabic.ttf"),
            ("Grek", "el", "NotoSans-Regular.ttf"),
        ],
        &[("ar", "تسطير")],
        json!({"harmonization": {"primary_script": "Arab", "secondary_script": "Grek", "target": "ink-area"}}),
    ));
    let u = r
        .unplanned
        .iter()
        .find(|u| u.id == "harmonization")
        .unwrap();
    assert_eq!(u.missing, [InputSource::Intent("/content".into())]);
    assert!(u.detail.contains("has no test corpus"), "{}", u.detail);
    assert!(!u.detail.contains("corpus: samples"), "{}", u.detail);
}
