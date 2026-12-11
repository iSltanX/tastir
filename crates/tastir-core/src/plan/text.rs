//! Text measures for the typographic methods of phase PP.2 (ADR-0017): which font and size each
//! script of a role is set in, the ink of lines over a corpus, the shaped advance of a text, its
//! characters, its break opportunities, and the greedy line count that estimates its lines.
//!
//! Everything here is a measure of the fonts the surface loaded ([`super::FontSet`]) on texts the
//! intent declares (its samples) or that a method names (the `corpus-ink/v1` corpora): nothing is
//! read from a font's declared metrics, and nothing is guessed when a font is absent.

use std::collections::{BTreeMap, BTreeSet};

use unicode_general_category::{GeneralCategory, get_general_category};

use crate::common::Unit;
use crate::contract::{Fact, InputSource};
use crate::intent::Medium;
use crate::text::TextRange;
use crate::typeset::metrics::{ARABIC_STACKING_CORPUS, LATIN_CORPUS, PERSIAN_CORPUS, URDU_CORPUS};
use crate::typeset::{Font, RunProps, ShapedRun, segment, segment_line, shape};

use super::resolve::Ctx;

/// The break opportunities of the line estimates: after every maximal run of U+0020 SPACE and
/// after U+200B ZERO WIDTH SPACE, nowhere else. A subset of UAX #14 that is exact for the
/// Arabic, Persian, Urdu and Latin running text of the corpus (no hyphenation, no breaks inside a
/// word); what it leaves out (breaks after a hyphen or a dash, before an ideograph) is part of the
/// declared error of [`super::LINE_COUNT`].
pub const BREAK_RULE: &str = "line-break/subset-1: after each run of U+0020 and after U+200B";

/// How the characters of a line are counted: code points, less those of General Category Mn
/// (non-spacing marks, the harakat among them), Me and Cf (format controls such as ZWNJ and the
/// bidi marks). Spaces count, as in Bringhurst's and WCAG's characters per line.
pub const CHAR_RULE: &str =
    "chars/v1: code points not of General Category Mn, Me, Cf or Cc (Unicode 16.0)";

/// Paragraph separators (bidi class B): a text is measured paragraph by paragraph, each one a
/// line or more of its own; the separators themselves are neither characters nor advance.
pub(super) fn is_paragraph_separator(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{1C}' | '\u{1D}' | '\u{1E}' | '\u{85}' | '\u{2029}'
    )
}

/// The paragraphs of a text, as code point ranges without their separators; empty ones left out.
pub(super) fn paragraphs(text: &str) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let mut start = 0u32;
    let mut n = 0u32;
    for c in text.chars() {
        if is_paragraph_separator(c) {
            if n > start {
                out.push((start, n));
            }
            start = n + 1;
        }
        n += 1;
    }
    if n > start {
        out.push((start, n));
    }
    out
}

/// One face of a role's setting: an intent font, loaded (at the optical size of its runs when it
/// has an `opsz` axis the intent does not set), and the size of the runs set in it.
pub(super) struct Face<'a> {
    /// The font's id in the intent.
    pub id: &'a str,
    /// The loaded font, at its location.
    pub font: Font,
    /// The font size of its runs, in the unit of the role's size.
    pub size: f64,
}

/// How a role's text is set: for each script, the face and the size. A run takes the face of its
/// own script, or else the face of the script of the text it belongs to.
pub(super) struct Setting<'a> {
    pub faces: BTreeMap<String, Face<'a>>,
}

/// A text to measure: the text, the script it is written in (its base), and its language.
#[derive(Clone, Copy)]
pub(super) struct Text<'a> {
    pub text: &'a str,
    pub script: &'a str,
    pub lang: Option<&'a str>,
}

/// The script an intent writes a language in.
pub(super) fn script_of_lang<'a>(ctx: &'a Ctx<'_>, lang: &str) -> Option<&'a str> {
    ctx.intent
        .scripts
        .iter()
        .find(|s| s.languages.iter().any(|l| l == lang))
        .map(|s| s.script.as_str())
}

/// The most code points (Unicode scalar values) a content sample holds for planning to measure
/// it: [`super::MAX_SAMPLE_CHARS`]. Code points, not [`CHAR_RULE`] characters, so that the limit
/// bounds the work whatever the marks and controls in the text.
pub(super) fn sample_chars(text: &str) -> usize {
    text.chars().count()
}

/// A content sample longer than [`super::MAX_SAMPLE_CHARS`]: planning does not measure it, and
/// every method that would abstains with [`super::FeasibilityReason::SampleTooLong`] (or leaves
/// its value unplanned with [`super::UnplannedReason::SampleTooLong`]), naming it. A sample is an
/// example of a role's text, not the text itself; the limit keeps a call bounded in time (the
/// greedy line count grows with the square of a sample's length).
#[derive(Debug, Clone)]
pub(super) struct TooLong {
    /// Its index in the intent's `content`.
    pub index: usize,
    /// Its length in code points.
    pub chars: usize,
}

impl TooLong {
    /// Where the sample is declared.
    pub fn source(&self) -> InputSource {
        InputSource::Intent(format!("/content/{}/text", self.index))
    }

    /// The explanation, the same words on every method.
    pub fn detail(&self) -> String {
        format!(
            "the content sample /content/{}/text holds {} code points, over the limit of {} a sample may hold to be measured; it was not measured (shorten it, or split it into samples)",
            self.index,
            self.chars,
            super::MAX_SAMPLE_CHARS
        )
    }
}

/// The first sample among `indices` (of the intent's `content`) that is over the limit.
pub(super) fn first_too_long(
    ctx: &Ctx<'_>,
    indices: impl IntoIterator<Item = usize>,
) -> Option<TooLong> {
    indices.into_iter().find_map(|k| {
        let chars = sample_chars(&ctx.intent.content[k].text);
        (chars > super::MAX_SAMPLE_CHARS).then_some(TooLong { index: k, chars })
    })
}

/// The samples of a role, with their index in the intent's `content`, or the first of them that
/// is too long to measure.
pub(super) fn samples<'a>(ctx: &'a Ctx<'_>, role: &str) -> Result<Vec<(usize, Text<'a>)>, TooLong> {
    let all = any_samples(ctx, role);
    match first_too_long(ctx, all.iter().map(|(k, _)| *k)) {
        Some(t) => Err(t),
        None => Ok(all),
    }
}

/// The samples of a role whatever their length: for what reads their scripts, not their ink.
fn any_samples<'a>(ctx: &'a Ctx<'_>, role: &str) -> Vec<(usize, Text<'a>)> {
    ctx.intent
        .content
        .iter()
        .enumerate()
        .filter(|(_, c)| c.role.as_str() == role)
        .filter_map(|(k, c)| {
            script_of_lang(ctx, &c.lang).map(|script| {
                (
                    k,
                    Text {
                        text: &c.text,
                        script,
                        lang: Some(&c.lang),
                    },
                )
            })
        })
        .collect()
}

/// The scripts a role's text is written in: the scripts of its samples' languages and the
/// declared scripts that runs of its samples resolve to, in the intent's order; every declared
/// script when the role has no sample.
pub(super) fn role_scripts(ctx: &Ctx<'_>, role: &str) -> Vec<String> {
    // Itemising a text is linear in its length, so a sample over the limit still tells its
    // scripts; the methods that measure it abstain on their own.
    let samples = any_samples(ctx, role);
    let declared: Vec<&str> = ctx
        .intent
        .scripts
        .iter()
        .map(|s| s.script.as_str())
        .collect();
    if samples.is_empty() {
        return declared.iter().map(|s| (*s).to_owned()).collect();
    }
    let mut used = BTreeSet::new();
    for (_, t) in &samples {
        used.insert(t.script.to_owned());
        for seg in segment(t.text, None) {
            if declared.contains(&seg.script.as_str()) {
                used.insert(seg.script);
            }
        }
    }
    declared
        .iter()
        .filter(|s| used.contains(**s))
        .map(|s| (*s).to_owned())
        .collect()
}

/// The first intent font that sets `script`, with its index.
pub(super) fn font_for_script<'a>(
    ctx: &'a Ctx<'_>,
    script: &str,
) -> Option<(usize, &'a crate::intent::FontChoice)> {
    ctx.intent
        .fonts
        .iter()
        .enumerate()
        .find(|(_, f)| f.scripts.iter().any(|s| s == script))
}

/// The optical size a variable font takes for runs of `size` (in `unit`): the font size in CSS px
/// for HTML and SVG (CSS Fonts 4, `font-optical-sizing: auto`), in points for PDF (the OpenType
/// `opsz` axis is in points), clamped to the axis. `None` when the font has no `opsz` axis or the
/// size does not convert.
pub(super) fn optical_size(font: &Font, medium: Medium, size: f64, unit: Unit) -> Option<f64> {
    let axis = font.axes().into_iter().find(|a| a.tag == "opsz")?;
    let to = match medium {
        Medium::Html | Medium::Svg => Unit::CssPx,
        Medium::Pdf => Unit::Pt,
    };
    let v = super::convert(size, unit, to)?;
    Some(v.max(axis.min).min(axis.max))
}

/// The unit an optical size is in, for a medium.
pub(super) fn optical_unit(medium: Medium) -> Unit {
    match medium {
        Medium::Html | Medium::Svg => Unit::CssPx,
        Medium::Pdf => Unit::Pt,
    }
}

/// The setting of `scripts` at `size` (in `unit`), each script's size multiplied by its factor in
/// `factors` (the harmonization's secondary script), with the `opsz` facts of the variable fonts
/// it instanced. Err: where the missing fonts would be declared (a script no font sets, or a font
/// whose file was not loaded).
pub(super) fn setting<'a>(
    ctx: &'a Ctx<'_>,
    scripts: &[String],
    size: f64,
    unit: Unit,
    factors: &BTreeMap<String, f64>,
) -> Result<(Setting<'a>, Vec<Fact>), Vec<InputSource>> {
    let mut faces = BTreeMap::new();
    let mut facts = Vec::new();
    let mut missing = Vec::new();
    for s in scripts {
        match font_for_script(ctx, s) {
            None => missing.push(InputSource::Intent("/fonts".into())),
            Some((i, f)) => match ctx.fonts.get(&f.id) {
                None => missing.push(InputSource::Intent(format!("/fonts/{i}/file"))),
                Some(font) => {
                    let size = size * factors.get(s).copied().unwrap_or(1.0);
                    let mut font = font.clone();
                    if !f.variations.contains_key("opsz")
                        && let Some(opsz) = optical_size(&font, ctx.intent.medium, size, unit)
                    {
                        let mut at = f.variations.clone();
                        at.insert("opsz".into(), opsz);
                        if let Ok(instance) = font.with_variations(&at) {
                            facts.push(Fact {
                                name: format!("opsz.{}", f.id),
                                value: opsz,
                                unit: optical_unit(ctx.intent.medium),
                                source: format!(
                                    "sha256:{}; the font size of its runs, clamped to the fvar opsz axis (CSS Fonts 4 font-optical-sizing: auto; OpenType opsz for PDF)",
                                    font.sha256()
                                ),
                            });
                            font = instance;
                        }
                    }
                    faces.insert(
                        s.clone(),
                        Face {
                            id: &f.id,
                            font,
                            size,
                        },
                    );
                }
            },
        }
    }
    missing.dedup();
    if missing.is_empty() {
        // One fact per font, even when two scripts share it.
        facts.dedup_by(|a, b| a.name == b.name);
        Ok((Setting { faces }, facts))
    } else {
        Err(missing)
    }
}

impl<'a> Setting<'a> {
    /// The script whose face sets a run, and that face.
    fn face(&self, run_script: &str, base: &str) -> Option<(&str, &Face<'a>)> {
        self.faces
            .get_key_value(run_script)
            .or_else(|| self.faces.get_key_value(base))
            .map(|(k, f)| (k.as_str(), f))
    }
}

/// The `corpus-ink/v1` corpora of a script (`typeset::metrics`), by name: the Arabic stacking
/// corpus for `Arab`, with the Persian and the Urdu corpora when the intent writes Persian or Urdu
/// in it; the Latin corpus for `Latn`. Other scripts have none in this version: their line
/// heights are measured on the samples alone.
pub(super) fn corpora(ctx: &Ctx<'_>, script: &str) -> Vec<(&'static str, &'static [&'static str])> {
    let langs: BTreeSet<&str> = ctx
        .intent
        .scripts
        .iter()
        .filter(|s| s.script == script)
        .flat_map(|s| s.languages.iter().map(String::as_str))
        .collect();
    match script {
        "Arab" => {
            let mut v: Vec<(&'static str, &'static [&'static str])> =
                vec![("ar-stacking", ARABIC_STACKING_CORPUS)];
            if langs.contains("fa") {
                v.push(("fa", PERSIAN_CORPUS));
            }
            if langs.contains("ur") {
                v.push(("ur", URDU_CORPUS));
            }
            v
        }
        "Latn" => vec![("la", LATIN_CORPUS)],
        _ => Vec::new(),
    }
}

/// What a font lacks of the texts it is measured on (ADR-0024): the glyphs the shaper gives
/// glyph 0 (`.notdef`) because the font has no glyph for their characters. A planning measure
/// leaves them out (a browser draws those characters in another font, never as `.notdef`), and
/// says so.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Coverage {
    /// Summed advance of every shaped glyph, in font units.
    pub advance: i64,
    /// Summed advance of the glyphs shaped as glyph 0, in font units.
    pub missing_advance: i64,
    /// The characters shaped as glyph 0, each once, in order of first appearance.
    pub missing: Vec<char>,
}

/// The most characters a coverage fact names; the rest are counted.
const MISSING_NAMED: usize = 16;

impl Coverage {
    /// Adds a run shaped from `text` in `font`. The character of a glyph 0 is the one of its
    /// cluster that the font's `cmap` lacks (a base it has may share the cluster of a mark it
    /// lacks), else the cluster's first; they are taken in the text's order, not the visual one.
    pub fn add(&mut self, font: &Font, text: &str, run: &ShapedRun) {
        self.advance += run.advance;
        if run.glyphs.iter().all(|g| g.glyph_id != 0) {
            return;
        }
        let chars: Vec<char> = text.chars().collect();
        let mut starts: Vec<u32> = run.glyphs.iter().map(|g| g.cluster).collect();
        starts.sort_unstable();
        starts.dedup();
        let mut notdef: Vec<&crate::scene::ShapedGlyph> =
            run.glyphs.iter().filter(|g| g.glyph_id == 0).collect();
        notdef.sort_by_key(|g| g.cluster);
        for g in notdef {
            self.missing_advance += i64::from(g.x_advance);
            let start = g.cluster as usize;
            let end = starts
                .iter()
                .find(|&&c| c > g.cluster)
                .map_or(run.range.end as usize, |&c| c as usize)
                .min(chars.len());
            let cluster = chars.get(start..end).unwrap_or(&[]);
            let lacking: Vec<char> = cluster
                .iter()
                .copied()
                .filter(|&c| font.nominal_glyph(c).is_none())
                .collect();
            let named = if lacking.is_empty() {
                cluster.first().copied().into_iter().collect()
            } else {
                lacking
            };
            for c in named {
                if !self.missing.contains(&c) {
                    self.missing.push(c);
                }
            }
        }
    }

    /// Nothing was shaped as glyph 0.
    pub fn is_complete(&self) -> bool {
        self.missing.is_empty() && self.missing_advance == 0
    }

    /// The share of the advance the font sets itself: 1 when it lacks nothing, 0 when nothing
    /// was shaped.
    pub fn ratio(&self) -> f64 {
        if self.missing_advance == 0 {
            1.0
        } else if self.advance <= 0 {
            0.0
        } else {
            (self.advance - self.missing_advance) as f64 / self.advance as f64
        }
    }

    /// The characters the font lacks, as a fact's source says them: each with its code point,
    /// at most [`MISSING_NAMED`] of them, then how many more.
    pub fn describe(&self) -> String {
        let mut s: Vec<String> = self
            .missing
            .iter()
            .take(MISSING_NAMED)
            .map(|c| format!("{c} U+{:04X}", u32::from(*c)))
            .collect();
        if self.missing.len() > MISSING_NAMED {
            s.push(format!("and {} more", self.missing.len() - MISSING_NAMED));
        }
        s.join(", ")
    }
}

/// The ink of lines over texts: the highest and the lowest ink of every shaped glyph, marks
/// included, each glyph measured in the face of its run at that face's size. Glyph 0
/// (`.notdef`) is left out (ADR-0024), and counted in `coverage`.
pub(super) struct Ink {
    /// Highest ink above the baseline, in the unit of the role's size (`None`: nothing inked).
    pub ascent: Option<f64>,
    /// Lowest ink, as a depth below the baseline (positive when the ink goes below it).
    pub descent: Option<f64>,
    /// Per face (font id): the highest and the lowest ink, in font units, and its units per em.
    pub per_face: BTreeMap<String, (f64, f64, u16)>,
    /// Per face (font id): what it lacks of the texts.
    pub coverage: BTreeMap<String, Coverage>,
}

fn max(a: Option<f64>, b: f64) -> Option<f64> {
    Some(a.map_or(b, |a| a.max(b)))
}

/// The ink of `texts` set in `setting` (each text itemised with its own base direction, each run
/// shaped in its face with its script, direction and the text's language).
pub(super) fn ink(setting: &Setting<'_>, texts: &[Text<'_>]) -> Ink {
    let mut out = Ink {
        ascent: None,
        descent: None,
        per_face: BTreeMap::new(),
        coverage: BTreeMap::new(),
    };
    let lookups: BTreeMap<&str, _> = setting
        .faces
        .iter()
        .map(|(script, f)| (script.as_str(), f.font.glyphs()))
        .collect();
    for t in texts {
        for seg in segment(t.text, None) {
            let Some((key, face)) = setting.face(&seg.script, t.script) else {
                continue;
            };
            let props = RunProps {
                direction: Some(seg.direction),
                script: Some(seg.script.clone()),
                language: t.lang.map(str::to_owned),
            };
            let Ok(run) = shape(&face.font, t.text, seg.range, &props) else {
                continue;
            };
            let upem = face.font.units_per_em();
            let s = face.size / f64::from(upem);
            let lookup = &lookups[key];
            out.coverage
                .entry(face.id.to_owned())
                .or_default()
                .add(&face.font, t.text, &run);
            for g in &run.glyphs {
                if g.glyph_id == 0 {
                    continue;
                }
                let Some(r) = lookup.ink(g.glyph_id).ink() else {
                    continue;
                };
                let dy = f64::from(g.y_offset);
                let (top, bottom) = (r.y1 + dy, r.y0 + dy);
                let e = out
                    .per_face
                    .entry(face.id.to_owned())
                    .or_insert((top, bottom, upem));
                e.0 = e.0.max(top);
                e.1 = e.1.min(bottom);
                out.ascent = max(out.ascent, top * s);
                out.descent = max(out.descent, -bottom * s);
            }
        }
    }
    out
}

/// The shaped advance of `range` of `t.text`, set as one line in `setting`, in the unit of the
/// role's size.
pub(super) fn advance(setting: &Setting<'_>, t: &Text<'_>, range: TextRange) -> f64 {
    let Ok(runs) = segment_line(t.text, range, None) else {
        return 0.0;
    };
    let mut total = 0.0;
    for seg in runs {
        let Some((_, face)) = setting.face(&seg.script, t.script) else {
            continue;
        };
        let props = RunProps {
            direction: Some(seg.direction),
            script: Some(seg.script.clone()),
            language: t.lang.map(str::to_owned),
        };
        if let Ok(run) = shape(&face.font, t.text, seg.range, &props) {
            total += run.advance as f64 * face.size / f64::from(face.font.units_per_em());
        }
    }
    total
}

/// The shaped advance of a whole text, paragraph by paragraph (each one set as a line).
pub(super) fn text_advance(setting: &Setting<'_>, t: &Text<'_>) -> f64 {
    paragraphs(t.text)
        .into_iter()
        .map(|(a, b)| advance(setting, t, TextRange::codepoints(a, b)))
        .sum()
}

/// Characters of a text per [`CHAR_RULE`].
pub(super) fn chars(text: &str) -> usize {
    text.chars()
        .filter(|c| {
            !matches!(
                get_general_category(*c),
                GeneralCategory::NonspacingMark
                    | GeneralCategory::EnclosingMark
                    | GeneralCategory::Format
                    | GeneralCategory::Control
            )
        })
        .count()
}

fn is_break_space(c: char) -> bool {
    c == ' ' || c == '\u{200B}'
}

/// The break positions of the code points `[start, end)` of a text per [`BREAK_RULE`], ascending,
/// `end` last.
fn breaks(chars: &[char], start: usize, end: usize) -> Vec<u32> {
    let mut out = Vec::new();
    for i in start..end {
        let next_is_space = i + 1 < end && chars[i + 1] == ' ';
        if is_break_space(chars[i]) && !(chars[i] == ' ' && next_is_space) && i + 1 < end {
            out.push((i + 1) as u32);
        }
    }
    out.push(end as u32);
    out
}

/// True when two numbers that should be equal differ only by the binary representation of
/// decimal values (the slack of `feasibility`).
pub(super) fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

/// The lines of a text set in `setting` at the inline size `width` (the unit of the role's
/// size): greedy filling at the break opportunities of [`BREAK_RULE`], a line holding every word
/// whose end, trailing spaces left out, still fits; a word wider than the line takes a line of
/// its own. An estimate: the declared error of [`super::LINE_COUNT`] covers what it does not
/// model (UAX #14 in full, the browser's own breaking and justification).
/// A paragraph separator starts a new line, as a forced break does.
pub(super) fn line_count(setting: &Setting<'_>, t: &Text<'_>, width: f64) -> u32 {
    let cs: Vec<char> = t.text.chars().collect();
    paragraphs(t.text)
        .into_iter()
        .map(|(a, b)| paragraph_lines(setting, t, &cs, a, b, width))
        .sum()
}

fn paragraph_lines(
    setting: &Setting<'_>,
    t: &Text<'_>,
    cs: &[char],
    first: u32,
    n: u32,
    width: f64,
) -> u32 {
    let br = breaks(cs, first as usize, n as usize);
    let mut start = first;
    // Leading spaces draw nothing at the start of a paragraph (white-space: normal).
    while start < n && is_break_space(cs[start as usize]) {
        start += 1;
    }
    let mut lines = 0;
    while start < n {
        let mut end = None;
        for &b in br.iter().filter(|b| **b > start) {
            let mut e = b;
            while e > start && is_break_space(cs[(e - 1) as usize]) {
                e -= 1;
            }
            let w = advance(setting, t, TextRange::codepoints(start, e));
            if w <= width || same(w, width) {
                end = Some(b);
            } else {
                break;
            }
        }
        let b = end.unwrap_or_else(|| *br.iter().find(|b| **b > start).expect("the end breaks"));
        lines += 1;
        start = b;
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breaks_follow_space_runs_and_zwsp() {
        let cs: Vec<char> = "ab  cd\u{200B}ef g".chars().collect();
        assert_eq!(breaks(&cs, 0, cs.len()), vec![4, 7, 10, 11]);
        assert_eq!(breaks(&cs, 7, 9), vec![9]);
        assert_eq!(breaks(&[], 0, 0), vec![0]);
        assert_eq!(
            paragraphs("ab\ncd\r\n\u{2029}e"),
            vec![(0, 2), (3, 5), (8, 9)]
        );
    }

    #[test]
    fn coverage_ratio_is_the_share_of_the_advance_the_font_sets() {
        let c = |advance, missing_advance, missing: &[char]| Coverage {
            advance,
            missing_advance,
            missing: missing.to_vec(),
        };
        assert_eq!(c(0, 0, &[]).ratio(), 1.0);
        assert!(c(0, 0, &[]).is_complete());
        assert_eq!(c(1000, 500, &['x']).ratio(), 0.5);
        assert_eq!(c(1000, 1000, &['x']).ratio(), 0.0);
        assert_eq!(c(0, 600, &['x']).ratio(), 0.0);
        // A glyph 0 with no advance: nothing of the advance is missing, but it is not complete.
        assert_eq!(c(1000, 0, &['x']).ratio(), 1.0);
        assert!(!c(1000, 0, &['x']).is_complete());
        let many: Vec<char> = ('a'..='t').collect();
        assert!(
            c(1000, 20, &many)
                .describe()
                .ends_with("p U+0070, and 4 more")
        );
    }

    /// The character of a glyph 0 is the one the font lacks, not the base it shares a cluster
    /// with, and they come in the text's order, though an Arabic run's glyphs are in visual order.
    #[test]
    fn coverage_names_the_characters_the_font_lacks_in_the_text_order() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../conformance/fonts/NotoSansArabic.ttf");
        let font = Font::from_bytes(std::fs::read(path).unwrap()).unwrap();
        let text = "ب\u{0897}ت\u{10EFC}";
        assert!(
            font.nominal_glyph('\u{0897}').is_none() && font.nominal_glyph('\u{10EFC}').is_none()
        );
        let mut c = Coverage::default();
        for seg in segment(text, None) {
            let props = RunProps {
                direction: Some(seg.direction),
                script: Some(seg.script.clone()),
                language: None,
            };
            c.add(&font, text, &shape(&font, text, seg.range, &props).unwrap());
        }
        assert_eq!(c.missing, ['\u{0897}', '\u{10EFC}']);
        assert!(c.missing_advance > 0 && c.ratio() < 1.0);
    }

    #[test]
    fn characters_leave_marks_and_controls_out() {
        // Shadda and fatha are Mn, ZWNJ is Cf; the space counts.
        assert_eq!(chars("شَدَّ و"), 4);
        assert_eq!(chars("خانه\u{200C}ای"), 6);
        assert_eq!(chars("q\u{0301} x"), 3);
    }
}
