//! Itemisation: cutting a text into runs of one script, one direction and one bidi level.
//!
//! - **Bidi** is UAX #9 (unicode-bidi): paragraph levels, explicit embeddings, weak and neutral
//!   resolution, and rule L1 per line (trailing whitespace and separators go back to the
//!   paragraph level). The visual order of runs is rule L2, applied to whole runs.
//! - **Script** is the Unicode `Script` property (unicode-script), with one named resolution
//!   rule for characters that have none of their own ([`SCRIPT_RESOLUTION`]).
//!
//! Every range is in code points from the start of the whole text (ADR-0006).

use std::ops::Range;

use unicode_bidi::{BidiClass, BidiInfo, Level, bidi_class};
use unicode_script::{Script, UnicodeScript};

use crate::common::Direction;
use crate::text::TextRange;

/// The named rule that gives a script to characters whose `Script` property is `Common`
/// (spaces, punctuation, European digits), `Inherited` (combining marks such as the harakat) or
/// `Unknown`: they take the script of the nearest preceding character that has a real script, or,
/// when none precedes them in the text, of the nearest following one; a text with no real script
/// at all is `Zyyy`. Paired brackets get no special treatment in this version.
pub const SCRIPT_RESOLUTION: &str = "script-resolution/v1: Common, Inherited and Unknown take the \
     preceding real script, else the following one, else Zyyy";

/// One run: a maximal range with a single resolved script and bidi level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// The range, in code points from the start of the text.
    pub range: TextRange,
    /// ISO 15924 code of the resolved script (`Arab`, `Latn`, `Zyyy`…).
    pub script: String,
    /// Direction of the run: right-to-left when the bidi level is odd.
    pub direction: Direction,
    /// UAX #9 embedding level, after rule L1 for the line.
    pub bidi_level: u8,
}

/// The resolved script of every character of `text` (one entry per code point), per
/// [`SCRIPT_RESOLUTION`].
pub fn resolved_scripts(text: &str) -> Vec<Script> {
    let raw: Vec<Script> = text.chars().map(|c| c.script()).collect();
    let real = |s: Script| !matches!(s, Script::Common | Script::Inherited | Script::Unknown);
    let mut out = raw.clone();
    let mut last: Option<Script> = None;
    for (i, s) in raw.iter().enumerate() {
        if real(*s) {
            last = Some(*s);
        } else if let Some(l) = last {
            out[i] = l;
        }
    }
    // Leading characters without a preceding real script take the first real one.
    if let Some(first) = raw.iter().copied().find(|s| real(*s)) {
        for (i, s) in raw.iter().enumerate() {
            if real(*s) {
                break;
            }
            out[i] = first;
        }
    } else {
        out.iter_mut().for_each(|s| *s = Script::Common);
    }
    out
}

/// Base direction of the paragraphs: given, or from the first strong character (rules P2–P3).
fn para_level(base: Option<Direction>) -> Option<Level> {
    base.map(|d| match d {
        Direction::Ltr => Level::ltr(),
        Direction::Rtl => Level::rtl(),
    })
}

/// Byte offset of each code point, plus the text length at the end.
fn byte_offsets(text: &str) -> Vec<usize> {
    let mut v: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    v.push(text.len());
    v
}

/// Why a text could not be segmented.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SegmentError {
    /// The line range is not in code points, is reversed, or goes past the end of the text.
    BadRange(TextRange),
    /// The line range holds text of more than one paragraph (a paragraph separator such as
    /// `\n` inside it): a line belongs to one paragraph, and rule L2 orders runs within one.
    CrossesParagraph(TextRange),
}

impl std::fmt::Display for SegmentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SegmentError::BadRange(r) => write!(
                f,
                "line range {}..{} ({:?}) is not a valid code point range of the text",
                r.start, r.end, r.unit
            ),
            SegmentError::CrossesParagraph(r) => write!(
                f,
                "line range {}..{} holds text of more than one paragraph",
                r.start, r.end
            ),
        }
    }
}

impl std::error::Error for SegmentError {}

/// The runs of one line of `text`, in logical order.
///
/// `line` is the line's code point range within `text`; bidi is resolved over the paragraphs of
/// the whole text (so context across lines counts), and rule L1 is applied to this line. `base`
/// is the paragraph direction; `None` takes it from the first strong character (P2–P3), LTR
/// when there is none. A paragraph separator at the end of the line (`\n`, `\r\n`, U+2029)
/// draws nothing and is left out of the runs; a line whose text spans two paragraphs is an
/// error. Scripts are resolved within the paragraph ([`SCRIPT_RESOLUTION`]).
pub fn segment_line(
    text: &str,
    line: TextRange,
    base: Option<Direction>,
) -> Result<Vec<Segment>, SegmentError> {
    let offsets = byte_offsets(text);
    let n = offsets.len() - 1;
    if line.unit != crate::text::OffsetUnit::Codepoint
        || line.start > line.end
        || line.end as usize > n
    {
        return Err(SegmentError::BadRange(line));
    }
    if line.start == line.end {
        return Ok(Vec::new());
    }
    let info = BidiInfo::new(text, para_level(base));
    let (cp0, cp1) = (line.start as usize, line.end as usize);
    let mut runs: Vec<Segment> = Vec::new();
    let mut paragraphs_with_text = 0;
    for para in &info.paragraphs {
        let lo = offsets[cp0].max(para.range.start);
        let hi = offsets[cp1].min(para.range.end);
        if lo >= hi {
            continue;
        }
        let para_cp = offsets.partition_point(|&b| b < para.range.start);
        let start_cp = offsets.partition_point(|&b| b < lo);
        let mut end_cp = offsets.partition_point(|&b| b < hi);
        let chars: Vec<char> = text[lo..hi].chars().collect();
        // Paragraph separators (bidi class B) end a paragraph and draw nothing.
        let mut k = chars.len();
        while k > 0 && bidi_class(chars[k - 1]) == BidiClass::B {
            k -= 1;
            end_cp -= 1;
        }
        if start_cp == end_cp {
            continue;
        }
        paragraphs_with_text += 1;
        if paragraphs_with_text > 1 {
            return Err(SegmentError::CrossesParagraph(line));
        }
        let scripts = resolved_scripts(&text[para.range.clone()]);
        let levels = info.reordered_levels(para, lo..hi);
        let mut current: Option<(usize, Script, u8)> = None; // (start cp, script, level)
        for cp in start_cp..end_cp {
            let level = levels[offsets[cp]].number();
            let script = scripts[cp - para_cp];
            match current {
                Some((_, s, l)) if s == script && l == level => {}
                _ => {
                    if let Some((s0, s, l)) = current {
                        runs.push(make_segment(s0..cp, s, l));
                    }
                    current = Some((cp, script, level));
                }
            }
        }
        if let Some((s0, s, l)) = current {
            runs.push(make_segment(s0..end_cp, s, l));
        }
    }
    Ok(runs)
}

/// The runs of the whole text, each paragraph taken as one line (see [`segment_line`]).
pub fn segment(text: &str, base: Option<Direction>) -> Vec<Segment> {
    let offsets = byte_offsets(text);
    let info = BidiInfo::new(text, para_level(base));
    let mut runs = Vec::new();
    for para in &info.paragraphs {
        let a = offsets.partition_point(|&b| b < para.range.start) as u32;
        let b = offsets.partition_point(|&b| b < para.range.end) as u32;
        // One paragraph as a line cannot fail: its range is valid and within one paragraph.
        runs.extend(segment_line(text, TextRange::codepoints(a, b), base).unwrap_or_default());
    }
    runs
}

fn make_segment(range: Range<usize>, script: Script, level: u8) -> Segment {
    Segment {
        range: TextRange::codepoints(range.start as u32, range.end as u32),
        script: script.short_name().to_owned(),
        direction: if level % 2 == 1 {
            Direction::Rtl
        } else {
            Direction::Ltr
        },
        bidi_level: level,
    }
}

/// Visual order of runs on a line (UAX #9 rule L2 applied to whole runs): indices into `runs`,
/// left to right. From the highest level down to the lowest odd level, every maximal sequence of
/// runs at that level or higher is reversed.
pub fn visual_order(runs: &[Segment]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..runs.len()).collect();
    let Some(max) = runs.iter().map(|r| r.bidi_level).max() else {
        return order;
    };
    let min_odd = runs
        .iter()
        .map(|r| r.bidi_level)
        .filter(|l| l % 2 == 1)
        .min();
    let Some(min_odd) = min_odd else {
        return order;
    };
    let mut level = max;
    while level >= min_odd {
        let mut i = 0;
        while i < order.len() {
            if runs[order[i]].bidi_level >= level {
                let start = i;
                while i < order.len() && runs[order[i]].bidi_level >= level {
                    i += 1;
                }
                order[start..i].reverse();
            } else {
                i += 1;
            }
        }
        if level == 0 {
            break;
        }
        level -= 1;
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(runs: &[Segment]) -> Vec<(u32, u32, &str, Direction, u8)> {
        runs.iter()
            .map(|r| {
                (
                    r.range.start,
                    r.range.end,
                    r.script.as_str(),
                    r.direction,
                    r.bidi_level,
                )
            })
            .collect()
    }

    #[test]
    fn arabic_paragraph_with_an_embedded_latin_word() {
        // "مرحبا Lutea يا عالم": the Latin word is an LTR run at level 2 inside an RTL paragraph.
        let text = "مرحبا Lutea يا عالم";
        let runs = segment(text, None);
        // The space after "Lutea" sits between L and R in an RTL paragraph: bidi rule N2 gives it
        // level 1, and the script rule gives it the preceding real script, Latin. So it is a run of
        // its own, as in HarfBuzz-based itemisers (Pango, Chromium).
        assert_eq!(
            summary(&runs),
            vec![
                (0, 6, "Arab", Direction::Rtl, 1),
                (6, 11, "Latn", Direction::Ltr, 2),
                (11, 12, "Latn", Direction::Rtl, 1),
                (12, 19, "Arab", Direction::Rtl, 1),
            ]
        );
        // Visual order: the RTL paragraph puts the last logical run on the left.
        assert_eq!(visual_order(&runs), vec![3, 2, 1, 0]);
    }
    #[test]
    fn latin_paragraph_with_an_embedded_arabic_phrase() {
        let text = "Save حفظ الملف now";
        let runs = segment(text, None);
        let s: Vec<_> = runs
            .iter()
            .map(|r| (r.script.as_str(), r.direction, r.bidi_level))
            .collect();
        assert_eq!(
            s,
            vec![
                ("Latn", Direction::Ltr, 0),
                ("Arab", Direction::Rtl, 1),
                ("Arab", Direction::Ltr, 0),
                ("Latn", Direction::Ltr, 0),
            ]
        );
        // The Arabic phrase is "حفظ الملف" (5..14), the space after it is LTR at level 0.
        assert_eq!((runs[1].range.start, runs[1].range.end), (5, 14));
        assert_eq!(visual_order(&runs), vec![0, 1, 2, 3]);
    }

    #[test]
    fn forced_rtl_base_direction() {
        let runs = segment("abc", Some(Direction::Rtl));
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].bidi_level, 2);
        assert_eq!(runs[0].direction, Direction::Ltr);
    }

    #[test]
    fn harakat_inherit_the_script_of_their_base() {
        // Every haraka is Script=Inherited; the run stays one Arabic run.
        let runs = segment("بِسْمِ اللَّهِ", None);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].script, "Arab");
    }

    #[test]
    fn ranges_count_code_points_with_an_astral_character() {
        // U+1F600 is one code point (4 UTF-8 bytes, 2 UTF-16 units).
        let text = "ب😀ب x";
        let runs = segment(text, None);
        assert_eq!(runs[0].range.start, 0);
        let total: u32 = runs.iter().map(|r| r.range.end - r.range.start).sum();
        assert_eq!(total, 5);
        assert_eq!(runs.last().unwrap().range.end, 5);
    }

    #[test]
    fn paragraphs_do_not_leak_into_each_other() {
        // The separator is left out, and each paragraph resolves its own scripts: " 123 abc" is
        // Latin, not Arabic carried over from the previous paragraph.
        let text = "مرحبا\n 123 abc";
        let runs = segment(text, None);
        assert!(
            runs.iter()
                .all(|r| !(r.range.start..r.range.end).contains(&5))
        );
        assert!(
            runs.iter()
                .filter(|r| r.range.start >= 6)
                .all(|r| r.script == "Latn")
        );
        // A line with a trailing separator is one paragraph; one spanning two is an error.
        assert_eq!(
            segment_line(text, TextRange::codepoints(0, 6), None)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            segment_line("أ\nب", TextRange::codepoints(0, 3), None),
            Err(SegmentError::CrossesParagraph(TextRange::codepoints(0, 3)))
        );
    }

    #[test]
    fn reversed_or_out_of_bounds_line_is_an_error() {
        assert!(segment_line("abc", TextRange::codepoints(2, 1), None).is_err());
        assert!(segment_line("abc", TextRange::codepoints(0, 4), None).is_err());
    }

    #[test]
    fn rule_l2_on_nested_levels() {
        let mk = |l: u8| Segment {
            range: TextRange::codepoints(0, 1),
            script: "Zyyy".into(),
            direction: if l % 2 == 1 {
                Direction::Rtl
            } else {
                Direction::Ltr
            },
            bidi_level: l,
        };
        // Levels 1 2 2 1 in an RTL paragraph: [3, 1, 2, 0].
        let runs = vec![mk(1), mk(2), mk(2), mk(1)];
        assert_eq!(visual_order(&runs), vec![3, 1, 2, 0]);
    }
}
