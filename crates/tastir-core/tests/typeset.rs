//! P1.1 acceptance tests for the typesetting engine, Arabic first (roadmap §M1).
//!
//! Fonts come from `conformance/fonts` (SIL OFL 1.1). The tests read them; the engine itself
//! only ever receives bytes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tastir_core::common::{Direction, FontId, Measured, Point, Rect};
use tastir_core::scene::{FontFile, Scene};
use tastir_core::text::TextRange;
use tastir_core::typeset::metrics::{
    ARABIC_STACKING_CORPUS, LATIN_CORPUS, PERSIAN_CORPUS, URDU_CORPUS, arabic_body,
};
use tastir_core::typeset::{
    Font, GlyphInk, LineRequest, cluster_inks, font_face, run_ink, script_ink_stats, shape_text,
    typeset_line,
};
use tastir_core::{Document, validate};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn font(name: &str) -> Font {
    let bytes = std::fs::read(repo().join("conformance/fonts").join(name)).expect("font file");
    Font::from_bytes(bytes).expect("font loads")
}

fn plex_ar() -> Font {
    font("IBMPlexSansArabic-Regular.otf")
}

fn noto_ar() -> Font {
    font("NotoSansArabic.ttf")
}

fn whole(text: &str) -> TextRange {
    TextRange::codepoints(0, text.chars().count() as u32)
}

fn line<'a>(text: &'a str, size: f64, origin: Point) -> LineRequest<'a> {
    LineRequest {
        text,
        line: whole(text),
        base_direction: None,
        language: None,
        font_size: size,
        origin,
    }
}

// ---------------------------------------------------------------- loading

#[test]
fn fingerprint_units_per_em_and_axes() {
    let f = noto_ar();
    // The SHA-256 recorded in conformance/fonts/README.md.
    assert_eq!(
        f.sha256(),
        "930b71f4cb4ae3eebe1efccbd5eecda5dd0c7de642af3f62c838bbdeac7afc18"
    );
    assert_eq!(f.units_per_em(), 1000);
    let tags: Vec<_> = f.axes().iter().map(|a| a.tag.clone()).collect();
    assert_eq!(tags, vec!["wght", "wdth"]);
    assert!(plex_ar().axes().is_empty());
    assert_eq!(f.family_name().as_deref(), Some("Noto Sans Arabic"));
}

#[test]
fn variation_location_is_in_user_space_and_changes_the_ink() {
    let regular = noto_ar();
    let bold = regular
        .with_variations(&BTreeMap::from([("wght".to_owned(), 700.0)]))
        .unwrap();
    let a = run_ink(&regular, &shape_text(&regular, "ميزان").unwrap().glyphs);
    let b = run_ink(&bold, &shape_text(&bold, "ميزان").unwrap().glyphs);
    // Bolder strokes: wider ink and a longer advance.
    assert!(b.ink.unwrap().width() > a.ink.unwrap().width());
    assert_eq!(bold.variations().get("wght"), Some(&700.0));
    // An axis the font does not have is an error, not a silent default.
    assert!(
        regular
            .with_variations(&BTreeMap::from([("opsz".to_owned(), 12.0)]))
            .is_err()
    );
    assert!(
        plex_ar()
            .with_variations(&BTreeMap::from([("wght".to_owned(), 700.0)]))
            .is_err()
    );
}

#[test]
fn out_of_range_locations_are_clamped_and_weight_follows_the_location() {
    let f = noto_ar();
    let at = |v: f64| {
        f.with_variations(&BTreeMap::from([("wght".to_owned(), v)]))
            .unwrap()
    };
    let ink = |font: &Font| run_ink(font, &shape_text(font, "ميزان").unwrap().glyphs).ink;
    assert_eq!(
        ink(&at(2000.0)),
        ink(&at(900.0)),
        "wght 2000 is wght 900, the axis maximum"
    );
    assert_eq!(f.weight_and_style(), (400.0, "normal"));
    assert_eq!(at(700.0).weight_and_style(), (700.0, "normal"));
}

#[test]
fn a_glyph_without_outline_makes_the_ink_unknown_not_smaller() {
    let f = noto_ar();
    let mut glyphs = shape_text(&f, "ب").unwrap().glyphs;
    let mut ghost = glyphs[0].clone();
    ghost.glyph_id = 60_000; // beyond the font: no outline can be read
    glyphs.push(ghost);
    let s = run_ink(&f, &glyphs);
    assert!(s.outlines_missing);
    assert_eq!(f.glyph_ink(60_000), GlyphInk::Missing);
}

#[test]
fn not_a_font_is_an_error() {
    assert!(Font::from_bytes(b"not a font".to_vec()).is_err());
}

// ---------------------------------------------------------------- marks apart from bases

#[test]
fn harakat_are_marks_and_their_ink_sits_above_the_letter_body() {
    let f = noto_ar();
    // Fatha, damma and tanween over letters without ascenders: the marks are above the body.
    let text = "سَمَرٌ";
    let run = shape_text(&f, text).unwrap();
    // GDEF classes exactly the three harakat as marks, and every letter as a non-mark.
    let marks = run
        .glyphs
        .iter()
        .filter(|g| g.is_mark == Some(true))
        .count();
    let bases = run
        .glyphs
        .iter()
        .filter(|g| g.is_mark == Some(false))
        .count();
    assert_eq!(marks, 3, "fatha, fatha and dammatan");
    assert_eq!(bases, 3, "seen, meem and reh");
    let ink = run_ink(&f, &run.glyphs);
    assert!(ink.marks_classified);
    let (base, marks) = (ink.base_ink.unwrap(), ink.marks_ink.unwrap());
    let body = arabic_body(&f).unwrap();
    assert!(
        marks.y0 > body.top,
        "marks bottom {} above the body top {}",
        marks.y0,
        body.top
    );
    assert!(marks.y1 > base.y1, "the marks are the highest ink");
    // The union of bases and marks is the whole ink.
    let all = ink.ink.unwrap();
    assert_eq!(all.y1, marks.y1);
    assert_eq!(all.y0, base.y0.min(marks.y0));
}

#[test]
fn kasra_sits_below_the_baseline() {
    let f = plex_ar();
    let ink = run_ink(&f, &shape_text(&f, "بِ").unwrap().glyphs);
    let marks = ink.marks_ink.unwrap();
    assert!(marks.y1 < 0.0, "kasra top {} below the baseline", marks.y1);
    assert!(ink.base_ink.unwrap().y0 > marks.y1);
}

#[test]
fn stacked_marks_raise_the_corpus_ascent() {
    // Shadda with a vowel over lam: the stacked marks reach higher than any bare letter.
    let f = noto_ar();
    let bare = script_ink_stats(&f, &["الله", "لا إله"]);
    let stacked = script_ink_stats(&f, ARABIC_STACKING_CORPUS);
    let (a, b) = (bare.ink_ascent.unwrap(), stacked.ink_ascent.unwrap());
    assert!(b.value > a.value, "stacked {} > bare {}", b.value, a.value);
    assert_eq!(
        b.is_mark,
        Some(true),
        "the highest ink of the corpus is a mark"
    );
    assert!(stacked.ink_descent.unwrap().value < 0.0);
    assert!(stacked.arabic_body.is_some());
}

#[test]
fn cluster_ink_keeps_a_letter_and_its_marks_together() {
    let f = noto_ar();
    let text = "بَّ";
    let run = shape_text(&f, text).unwrap();
    let clusters = cluster_inks(&f, &run.glyphs);
    assert_eq!(clusters.len(), 1, "beh, shadda and fatha form one cluster");
    assert_eq!(clusters[0].cluster, 0);
    assert!(clusters[0].ink.marks_ink.is_some() && clusters[0].ink.base_ink.is_some());
}

// ---------------------------------------------------------------- runs and bidi

#[test]
fn rtl_runs_in_mixed_text_are_placed_right_to_left() {
    let f = noto_ar();
    let text = "مرحبا Lutea يا عالم";
    let l = typeset_line(&f, &line(text, 20.0, Point { x: 100.0, y: 50.0 })).unwrap();
    let summary: Vec<_> = l
        .runs
        .iter()
        .map(|r| {
            (
                r.segment.script.as_str(),
                r.segment.direction,
                r.segment.bidi_level,
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            ("Arab", Direction::Rtl, 1),
            ("Latn", Direction::Ltr, 2),
            ("Latn", Direction::Rtl, 1),
            ("Arab", Direction::Rtl, 1),
        ]
    );
    assert_eq!(l.visual_order, vec![3, 2, 1, 0]);
    // The last logical run starts the line on the left; the first logical run ends it.
    assert_eq!(l.runs[3].origin.x, 100.0);
    let x = |i: usize| l.runs[i].ink.unwrap();
    assert!(x(3).x1 <= x(1).x0, "«يا عالم» left of «Lutea»");
    assert!(x(1).x1 <= x(0).x0, "«Lutea» left of «مرحبا»");
    // The Arabic run's glyphs are in visual order: clusters decrease left to right.
    let clusters: Vec<u32> = l.runs[0].shaped.glyphs.iter().map(|g| g.cluster).collect();
    assert!(clusters.windows(2).all(|w| w[0] >= w[1]), "{clusters:?}");
    assert_eq!(*clusters.last().unwrap(), 0);
    // The Latin run inside keeps LTR order, with clusters counted from the text start.
    let latin: Vec<u32> = l.runs[1].shaped.glyphs.iter().map(|g| g.cluster).collect();
    assert_eq!(latin, vec![6, 7, 8, 9, 10]);
    // The line advance is the sum of the runs' advances.
    let sum: i64 = l.runs.iter().map(|r| r.shaped.advance).sum();
    assert!((l.advance - sum as f64 * 20.0 / 1000.0).abs() < 1e-9);
}

#[test]
fn clusters_count_code_points_with_an_astral_character() {
    // U+1F600 is 4 UTF-8 bytes: harfrust reports byte clusters 0, 2, 6; the scene wants 0, 1, 2.
    let f = noto_ar();
    let run = shape_text(&f, "ب😀ب").unwrap();
    let mut clusters: Vec<u32> = run.glyphs.iter().map(|g| g.cluster).collect();
    clusters.sort_unstable();
    clusters.dedup();
    assert_eq!(clusters, vec![0, 1, 2]);
    // In a longer text, through the line API, with clusters relative to the whole text.
    let text = "حرف 😀 خارج";
    let l = typeset_line(&f, &line(text, 16.0, Point { x: 0.0, y: 0.0 })).unwrap();
    let mut all: Vec<u32> = l
        .runs
        .iter()
        .flat_map(|r| r.shaped.glyphs.iter().map(|g| g.cluster))
        .collect();
    all.sort_unstable();
    all.dedup();
    assert_eq!(
        all,
        (0..10).collect::<Vec<u32>>(),
        "one cluster per code point"
    );
    let covered: u32 = l
        .runs
        .iter()
        .map(|r| r.segment.range.end - r.segment.range.start)
        .sum();
    assert_eq!(covered, 10);
}

// ---------------------------------------------------------------- control is not ink

#[test]
fn control_box_is_kept_apart_from_ink() {
    // Plex Arabic hah (glyph 561, U+062D): an off-curve point lies 3.62 units above the outline.
    let f = plex_ar();
    let GlyphInk::Bounds { ink, control } = f.glyph_ink(561) else {
        panic!("glyph 561 has an outline")
    };
    assert!(
        (control.y1 - ink.y1 - 3.62).abs() < 0.01,
        "{control:?} vs {ink:?}"
    );
    assert!(control.x0 <= ink.x0 && control.y0 <= ink.y0 && control.x1 >= ink.x1);
    // Through shaping, the run keeps both, and they differ.
    let run = shape_text(&f, "ح").unwrap();
    assert_eq!(run.glyphs[0].glyph_id, 561);
    let s = run_ink(&f, &run.glyphs);
    assert_ne!(s.ink, s.control);
    assert!(s.control.unwrap().y1 > s.ink.unwrap().y1);
    // And the per-glyph ink in the scene form is the ink, not the control box.
    assert_eq!(run.glyphs[0].ink, Some(Measured::Known(ink)));
    // In CSS px the line's control box stays apart as well.
    let l = typeset_line(&f, &line("ح", 100.0, Point { x: 0.0, y: 100.0 })).unwrap();
    assert!(l.control.unwrap().y0 < l.ink.unwrap().y0);
}

// ---------------------------------------------------------------- CSS px

#[test]
fn ink_in_css_px_follows_the_d2_prediction() {
    // conformance/cases/ink-prediction/ip-plex_ar-20-14.json: «إضافة», 20 px, origin (1455.515625, 173).
    let f = plex_ar();
    let l = typeset_line(
        &f,
        &line(
            "إضافة",
            20.0,
            Point {
                x: 1455.515625,
                y: 173.0,
            },
        ),
    )
    .unwrap();
    let got = l.ink.unwrap();
    // Measured on the Chromium raster (tolerance 0.75 px in the suite).
    let raster = Rect {
        x0: 1455.75,
        y0: 157.5,
        x1: 1501.0,
        y1: 178.25,
    };
    for (a, b) in [
        (got.x0, raster.x0),
        (got.y0, raster.y0),
        (got.x1, raster.x1),
        (got.y1, raster.y1),
    ] {
        assert!((a - b).abs() <= 0.75, "{got:?} vs {raster:?}");
    }
}

// ---------------------------------------------------------------- scene output

#[test]
fn a_typeset_line_is_a_valid_scene_text_run() {
    let f = noto_ar();
    let text = "بِسْمِ اللَّهِ Lutea";
    let origin = Point { x: 10.0, y: 40.0 };
    let l = typeset_line(&f, &line(text, 24.0, origin)).unwrap();
    let face = font_face(
        &f,
        FontId::from("noto-ar"),
        FontFile::Web {
            uri: "conformance/fonts/NotoSansArabic.ttf".into(),
        },
        Some("Noto Sans Arabic".into()),
        Some(ARABIC_STACKING_CORPUS),
    );
    let metrics = face.measured_metrics.clone().unwrap();
    assert!(metrics.arabic_body.is_some() && metrics.ink_ascent.is_some());
    let runs: Vec<_> = l
        .runs
        .iter()
        .map(|r| {
            serde_json::to_value(r.to_scene(FontId::from("noto-ar"), 24.0, Some(0), None)).unwrap()
        })
        .collect();
    let ink = l.ink.unwrap();
    let scene = json!({
        "format": "tastir.scene/0.2",
        "source": {"media": "html"},
        "adapter": {"name": "crates/tastir-core/tests/typeset.rs", "version": "P1.1"},
        "root_frame": "page",
        "frames": [{"id": "page", "unit": "css-px", "y_axis": "down", "direction": "rtl",
                    "transform": [1, 0, 0, 1, 0, 0], "extent": {"x0": 0, "y0": 0, "x1": 400, "y1": 100}}],
        "fonts": [serde_json::to_value(&face).unwrap()],
        "elements": [{
            "id": "label", "kind": "text", "anchor": {"kind": "none"}, "frame": "page",
            "paint_order": 0, "direction": "rtl",
            "geometry": {
                "ink": serde_json::to_value(l.ink_geometry()).unwrap(),
                "control": serde_json::to_value(l.control_geometry()).unwrap()
            },
            "text": {
                "content": text,
                "lines": [{"range": {"start": 0, "end": text.chars().count(), "unit": "codepoint"},
                           "layout": {"x0": origin.x, "y0": ink.y0.min(0.0), "x1": origin.x + l.advance, "y1": ink.y1},
                           "baseline": origin.y}],
                "runs": runs
            }
        }]
    });
    let doc = Document::from_json(&scene.to_string()).expect("the scene reads");
    let issues: Vec<validate::Issue> = doc.validate();
    assert!(issues.is_empty(), "{issues:?}");
    let Document::Scene(s) = doc else {
        panic!("a scene")
    };
    let s: &Scene = &s;
    let run = &s.elements[0].text.as_ref().unwrap().runs[0];
    assert_eq!(run.script, "Arab");
    assert!(matches!(run.marks_ink, Some(Measured::Known(_))));
}

// ---------------------------------------------------------------- the corpora have one source

#[test]
fn the_ink_corpora_are_the_conformance_corpora() {
    let corpus: Value = serde_json::from_str(
        &std::fs::read_to_string(repo().join("conformance/corpus/typeset.json")).unwrap(),
    )
    .unwrap();
    let get = |name: &str| -> Vec<String> {
        corpus["ink_corpora"][name]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t.as_str().unwrap().to_owned())
            .collect()
    };
    let own = |c: &[&str]| -> Vec<String> { c.iter().map(|s| (*s).to_owned()).collect() };
    assert_eq!(get("ar-stacking"), own(ARABIC_STACKING_CORPUS));
    assert_eq!(get("fa"), own(PERSIAN_CORPUS));
    assert_eq!(get("ur"), own(URDU_CORPUS));
    assert_eq!(get("la"), own(LATIN_CORPUS));
}

// ---------------------------------------------------------------- the hand-written case schema

#[test]
fn every_conformance_case_matches_the_case_schema() {
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(repo().join("conformance/case.schema.json")).unwrap(),
    )
    .unwrap();
    let validator = jsonschema::validator_for(&schema).expect("the case schema compiles");
    let mut n = 0;
    for kind in std::fs::read_dir(repo().join("conformance/cases")).unwrap() {
        for case in std::fs::read_dir(kind.unwrap().path()).unwrap() {
            let path = case.unwrap().path();
            let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let errors: Vec<String> = validator.iter_errors(&v).map(|e| e.to_string()).collect();
            assert!(errors.is_empty(), "{}: {errors:?}", path.display());
            n += 1;
        }
    }
    assert!(n >= 746, "found {n} cases");
}
