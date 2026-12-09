//! Metrics measured from the glyphs themselves, never from the declared tables, each with a
//! named method; and the ink statistics of a script over a corpus, which planning needs
//! (charter §7: the safe line height comes from the corpus ink, stacked marks included).
//!
//! All values are in font units, y up, baseline at 0, at the font instance's variation location.

use crate::common::Measured;
use crate::scene::{Band, MeasuredMetrics};

use super::font::Font;
use super::ink::{run_ink, union};
use super::segment::segment;
use super::shape::{RunProps, shape};

/// Method of `x_height`: the top of the ink (`y1`) of the glyph the `cmap` maps U+0078 `x` to,
/// unshaped, at the instance location. Absent when the font does not map `x`.
pub const X_HEIGHT_METHOD: &str = "x-height/v1: ink top of the cmap glyph of U+0078 'x'";

/// Method of `cap_height`: the top of the ink of the glyph the `cmap` maps U+0048 `H` to.
pub const CAP_HEIGHT_METHOD: &str = "cap-height/v1: ink top of the cmap glyph of U+0048 'H'";

/// Method of `arabic_body`, the "teeth" band of the Arabic letter body: shape
/// U+0640 U+0633 U+0640 (tatweel, seen, tatweel: the medial seen, whose three teeth have neither
/// dots, ascender nor descender) with the font, script and direction guessed; the band is
/// `[y0, y1]` of the union of the ink of the glyphs in the seen's cluster (code point 1).
/// Absent when the font does not map U+0633.
pub const ARABIC_BODY_METHOD: &str = "arabic-body/v1: ink band of the medial seen, the glyphs of \
     cluster 1 when shaping U+0640 U+0633 U+0640";

/// Method of `ink_ascent` and `ink_descent`: each corpus text is itemised (UAX #9 and the script
/// property) and each run shaped with the font; the ascent is the highest `y1` and the descent
/// the lowest `y0` of the ink of every glyph, at its shaped position, marks included.
pub const CORPUS_INK_METHOD: &str = "corpus-ink/v1: highest and lowest analytic ink over every \
     shaped glyph of every corpus text, marks included";

/// Arabic texts that stack marks: shadda with a short vowel, the three tanween, marks over the tall
/// letters (alef, lam, kaf, tah), hamza above and below, madda, superscript alef, and the deepest
/// descenders (meem, ain, jeem, yeh). Used for the safe line height of Arabic text.
pub const ARABIC_STACKING_CORPUS: &[&str] = &[
    "مُصَمِّمٌ وَمُطَوِّرٌ",
    "بِسْمِ اللَّهِ الرَّحْمَٰنِ الرَّحِيمِ",
    "كِتَابًا جَمِيلًا",
    "أُمٌّ وَإِبِلٌ وَآبَاءٌ",
    "لِلَّهِ الْأَمْرُ",
    "طُلَّابٌ كُتَّابٌ",
    "مَعَهُمْ جِيَمٌ يُعِينُ",
    "ظِلٌّ ضَلَّ غُصْنٌ",
    "إِنَّ الْعِلْمَ نُورٌ",
    "شَدَّ وَمَدَّ وَعَدَّ",
];

/// Persian texts with the letters Arabic lacks (پ چ ژ گ) and the Persian forms of kaf and yeh
/// (ک ی), with harakat where Persian writes them.
pub const PERSIAN_CORPUS: &[&str] = &[
    "پژوهش چگونه گفت",
    "گُلِ پَژمُرده در کوچه",
    "کتابِ یِکی از دوستان",
    "چِرا ژاله پیش گرگ نرفت",
    "خانه‌ای در کنار دریا",
];

/// Urdu texts with the letters of Urdu (ٹ ڈ ڑ ں ھ ے ۀ, plus ک ی) in Naskh: there is no Nastaliq
/// font in the corpus, so Nastaliq's vertical extent is not measured here.
pub const URDU_CORPUS: &[&str] = &[
    "یہ ایک کتاب ہے",
    "ٹوپی ڈالی اور گاڑی چلی",
    "میں نے کہا کہ وہ ٹھیک ہیں",
    "بچّے گھر میں کھیلتے ہیں",
    "ۀ ے ں ھ ڑ ڈ ٹ",
];

/// Latin texts with the extremes of Latin: capitals with stacked accents, descenders, digits.
pub const LATIN_CORPUS: &[&str] = &[
    "The quick brown fox jumps over the lazy dog",
    "ÅÉÎÕÜ Ǻǻ Ḗḗ ẞ",
    "gjpqy (brackets) [{|}]",
    "Ægir façade naïve résumé",
    "0123456789 %&@ ¶§",
];

/// An extreme of the ink over a corpus, with where it was reached.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extreme {
    /// The value, in font units.
    pub value: f64,
    /// Index of the corpus text.
    pub text: usize,
    /// Cluster (code point offset in that text) of the glyph that reached it.
    pub cluster: u32,
    /// The glyph that reached it.
    pub glyph_id: u32,
    /// Whether that glyph is a mark (GDEF), when known.
    pub is_mark: Option<bool>,
}

/// Ink statistics of a script for one font instance over a corpus.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptInkStats {
    /// Highest ink, marks included ([`CORPUS_INK_METHOD`]). `None` for a corpus with no ink.
    pub ink_ascent: Option<Extreme>,
    /// Lowest ink, marks included (negative below the baseline).
    pub ink_descent: Option<Extreme>,
    /// The Arabic letter body ([`ARABIC_BODY_METHOD`]), when the font maps U+0633.
    pub arabic_body: Option<Band>,
    /// The x-height ([`X_HEIGHT_METHOD`]), when the font maps `x`.
    pub x_height: Option<f64>,
    /// The cap height ([`CAP_HEIGHT_METHOD`]), when the font maps `H`.
    pub cap_height: Option<f64>,
    /// Number of corpus texts measured.
    pub texts: usize,
    /// Number of shaped glyphs measured.
    pub glyphs: usize,
}

fn ink_top(font: &Font, c: char) -> Option<f64> {
    let g = font.nominal_glyph(c)?;
    font.glyph_ink(g).ink().map(|r| r.y1)
}

/// The x-height per [`X_HEIGHT_METHOD`].
pub fn x_height(font: &Font) -> Option<f64> {
    ink_top(font, 'x')
}

/// The cap height per [`CAP_HEIGHT_METHOD`].
pub fn cap_height(font: &Font) -> Option<f64> {
    ink_top(font, 'H')
}

/// The Arabic letter body per [`ARABIC_BODY_METHOD`].
pub fn arabic_body(font: &Font) -> Option<Band> {
    font.nominal_glyph('\u{0633}')?;
    let shaped = shape(
        font,
        "\u{0640}\u{0633}\u{0640}",
        crate::text::TextRange::codepoints(0, 3),
        &RunProps::default(),
    )
    .ok()?;
    let seen: Vec<_> = shaped
        .glyphs
        .iter()
        .filter(|g| g.cluster == 1)
        .cloned()
        .collect();
    // Each glyph is measured at its own origin plus its offsets; the pen does not matter for a
    // vertical band.
    let mut band = None;
    for g in &seen {
        let one = run_ink(font, std::slice::from_ref(g));
        band = union(band, one.ink);
    }
    band.map(|r| Band {
        bottom: r.y0,
        top: r.y1,
    })
}

/// Ink statistics of `corpus` set in `font` (see [`ScriptInkStats`]). Each text is itemised with
/// its own base direction (first strong character) and each run shaped with its resolved script
/// and direction.
pub fn script_ink_stats(font: &Font, corpus: &[&str]) -> ScriptInkStats {
    let lookup = font.glyphs();
    let mut ascent: Option<Extreme> = None;
    let mut descent: Option<Extreme> = None;
    let mut glyphs = 0usize;
    for (t, text) in corpus.iter().enumerate() {
        for seg in segment(text, None) {
            let props = RunProps {
                direction: Some(seg.direction),
                script: Some(seg.script.clone()),
                language: None,
            };
            let Ok(run) = shape(font, text, seg.range, &props) else {
                continue;
            };
            for g in &run.glyphs {
                glyphs += 1;
                let Some(ink) = lookup.ink(g.glyph_id).ink() else {
                    continue;
                };
                let dy = f64::from(g.y_offset);
                let top = ink.y1 + dy;
                let bottom = ink.y0 + dy;
                let at = |value| Extreme {
                    value,
                    text: t,
                    cluster: g.cluster,
                    glyph_id: g.glyph_id,
                    is_mark: g.is_mark,
                };
                if ascent.is_none_or(|a| top > a.value) {
                    ascent = Some(at(top));
                }
                if descent.is_none_or(|d| bottom < d.value) {
                    descent = Some(at(bottom));
                }
            }
        }
    }
    ScriptInkStats {
        ink_ascent: ascent,
        ink_descent: descent,
        arabic_body: arabic_body(font),
        x_height: x_height(font),
        cap_height: cap_height(font),
        texts: corpus.len(),
        glyphs,
    }
}

/// The [`MeasuredMetrics`] of a font instance. With a corpus, `ink_ascent` and `ink_descent` are
/// measured over it ([`script_ink_stats`]); without one they are left out.
pub fn measured_metrics(font: &Font, corpus: Option<&[&str]>) -> MeasuredMetrics {
    let stats = corpus.map(|c| script_ink_stats(font, c));
    MeasuredMetrics {
        x_height: x_height(font).map(Measured::Known),
        cap_height: cap_height(font).map(Measured::Known),
        arabic_body: arabic_body(font).map(Measured::Known),
        ink_ascent: stats
            .as_ref()
            .and_then(|s| s.ink_ascent)
            .map(|e| Measured::Known(e.value)),
        ink_descent: stats
            .as_ref()
            .and_then(|s| s.ink_descent)
            .map(|e| Measured::Known(e.value)),
    }
}
