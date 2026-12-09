//! Shaping with harfrust, clusters converted from UTF-8 bytes to code points (ADR-0006).

use std::str::FromStr;

use harfrust::{Buffer, Language, Script, ShapeOptions, ShaperFont, Tag};

use crate::common::{Direction, Measured, UnknownReason};
use crate::scene::{GlyphUnit, ShapedGlyph, Shaping};
use crate::text::{OffsetUnit, TextRange};

use super::font::{Font, GlyphInk};

/// The shaper and its version, as recorded in [`Shaping::shaper`].
pub const SHAPER: &str = "harfrust 0.16.2";

/// Segment properties for shaping a run. Unset fields are guessed by the shaper from the text
/// (HarfBuzz `guess_segment_properties`: the first real script, its natural direction).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunProps {
    /// Direction of the run.
    pub direction: Option<Direction>,
    /// ISO 15924 script code (`Arab`, `Latn`…). `Zyyy` and unknown codes are left to the shaper.
    pub script: Option<String>,
    /// BCP 47 language tag (`ar`, `fa`, `ur`…), which selects `locl` forms.
    pub language: Option<String>,
}

/// The result of shaping one run.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapedRun {
    /// The range that was shaped, in code points from the start of the text.
    pub range: TextRange,
    /// The direction the shaper used.
    pub direction: Direction,
    /// Glyphs in visual order (left to right), clusters in code points from the start of the
    /// whole text, quantities in font units. `is_mark` comes from GDEF, `ink` is relative to the
    /// glyph's own origin (add the pen position and the offsets to place it).
    pub glyphs: Vec<ShapedGlyph>,
    /// Sum of the horizontal advances, in font units.
    pub advance: i64,
}

impl ShapedRun {
    /// The scene form of the shaping (font units, code point clusters).
    pub fn to_scene(&self) -> Shaping {
        Shaping {
            unit: GlyphUnit::FontUnit,
            cluster_unit: OffsetUnit::Codepoint,
            shaper: SHAPER.to_owned(),
            glyphs: self.glyphs.clone(),
        }
    }
}

/// Why a run could not be shaped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShapeError {
    /// The range is not a code point range of the text.
    BadRange(TextRange),
    /// The shaper failed (for example, it ran over its operation budget).
    Shaper(String),
}

impl std::fmt::Display for ShapeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShapeError::BadRange(r) => write!(
                f,
                "range {}..{} ({:?}) is not a code point range of the text",
                r.start, r.end, r.unit
            ),
            ShapeError::Shaper(m) => write!(f, "shaping failed: {m}"),
        }
    }
}

impl std::error::Error for ShapeError {}

fn byte_range(text: &str, range: TextRange) -> Option<(usize, usize)> {
    if range.unit != OffsetUnit::Codepoint || range.start > range.end {
        return None;
    }
    let mut offsets = text.char_indices().map(|(i, _)| i).chain([text.len()]);
    let start = offsets.nth(range.start as usize)?;
    let end = if range.end == range.start {
        start
    } else {
        offsets.nth((range.end - range.start - 1) as usize)?
    };
    Some((start, end))
}

/// Shape the code point `range` of `text` with `font`.
///
/// The text around the range is given to the shaper as context (so joining and contextual forms
/// see their neighbours), and clusters are reported in code points from the start of `text`.
/// With `props` left at its default, the shaper guesses script and direction from the range
/// itself; that is the D1 configuration that the `measure-text` conformance cases pin.
pub fn shape(
    font: &Font,
    text: &str,
    range: TextRange,
    props: &RunProps,
) -> Result<ShapedRun, ShapeError> {
    let (b0, b1) = byte_range(text, range).ok_or(ShapeError::BadRange(range))?;
    let sub = &text[b0..b1];
    let mut buffer = Buffer::new();
    buffer.push_str(sub);
    buffer.set_pre_context(&text[..b0]);
    buffer.set_post_context(&text[b1..]);
    if let Some(d) = props.direction {
        buffer.set_direction(match d {
            Direction::Ltr => harfrust::Direction::LeftToRight,
            Direction::Rtl => harfrust::Direction::RightToLeft,
        });
    }
    let script = props.script.as_deref().filter(|s| *s != "Zyyy");
    if let Some(bytes) = script.and_then(|s| <[u8; 4]>::try_from(s.as_bytes()).ok()) {
        buffer.set_script(Script::from_iso15924_tag(Tag::new(&bytes)));
    }
    if let Some(l) = props.language.as_deref() {
        buffer.set_language(Language::from_str(l).ok());
    }
    buffer.guess_segment_properties();
    let direction = if buffer.direction() == harfrust::Direction::RightToLeft {
        Direction::Rtl
    } else {
        Direction::Ltr
    };
    let shaper = ShaperFont::new(font.shaper());
    harfrust::shape(&shaper, &mut buffer, ShapeOptions::new())
        .map_err(|e| ShapeError::Shaper(format!("{e:?}")))?;

    // UTF-8 byte offset within `sub` -> code point offset within `text`.
    let mut cp_at = vec![0u32; sub.len() + 1];
    let mut count = 0u32;
    for (k, (i, _)) in sub.char_indices().enumerate() {
        cp_at[i] = k as u32;
        count = k as u32 + 1;
    }
    cp_at[sub.len()] = count;
    let cp_of_byte = |byte: u32| -> u32 { range.start + cp_at[byte as usize] };
    let glyphs_info = font.glyphs();
    let mut advance: i64 = 0;
    let glyphs = buffer
        .glyph_infos()
        .iter()
        .zip(buffer.glyph_positions())
        .map(|(info, pos)| {
            advance += i64::from(pos.x_advance);
            let ink = match glyphs_info.ink(info.glyph_id) {
                GlyphInk::Bounds { ink, .. } => Measured::Known(ink),
                GlyphInk::Empty => Measured::unknown(UnknownReason::NotApplicable),
                GlyphInk::Missing => Measured::unknown(UnknownReason::GlyphOutlineMissing),
            };
            ShapedGlyph {
                glyph_id: info.glyph_id,
                cluster: cp_of_byte(info.cluster),
                x_advance: pos.x_advance,
                y_advance: pos.y_advance,
                x_offset: pos.x_offset,
                y_offset: pos.y_offset,
                is_mark: glyphs_info.is_mark(info.glyph_id),
                ink: Some(ink),
            }
        })
        .collect();
    Ok(ShapedRun {
        range,
        direction,
        glyphs,
        advance,
    })
}

/// Shape a whole text as one buffer, script and direction guessed (the D1 configuration).
pub fn shape_text(font: &Font, text: &str) -> Result<ShapedRun, ShapeError> {
    let n = text.chars().count() as u32;
    shape(
        font,
        text,
        TextRange::codepoints(0, n),
        &RunProps::default(),
    )
}
