//! Text offsets with a declared unit (ADR-0006).
//!
//! A comparison of the engine with HarfBuzz once found 119 of 204 shaping "mismatches" that were
//! only cluster numbering: harfrust counts
//! UTF-8 bytes, uharfbuzz counts code points and the DOM counts UTF-16 code units. Every text
//! range therefore carries its unit, scenes use code points, and adapters convert at the border
//! with the functions below. A conversion that would land inside a character is an error, never
//! a silent rounding.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The unit a text offset counts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum OffsetUnit {
    /// Unicode scalar values. The canonical unit of a scene.
    Codepoint,
    /// UTF-16 code units, as counted by the DOM.
    Utf16,
    /// UTF-8 bytes, as counted by Rust strings and harfrust clusters.
    Utf8,
}

/// A half-open range `[start, end)` over a text, in an explicit unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TextRange {
    /// First offset included.
    pub start: u32,
    /// First offset excluded.
    pub end: u32,
    /// The unit both offsets count in. Mandatory: there is no implicit unit.
    pub unit: OffsetUnit,
}

/// Why an offset could not be converted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OffsetError {
    /// The offset is beyond the end of the text.
    OutOfBounds {
        /// The offset that was asked for.
        offset: usize,
        /// The length of the text in the source unit.
        length: usize,
    },
    /// The offset falls inside a character (inside a UTF-8 sequence or a surrogate pair).
    NotOnCharBoundary {
        /// The offending offset.
        offset: usize,
    },
}

impl std::fmt::Display for OffsetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OffsetError::OutOfBounds { offset, length } => {
                write!(f, "offset {offset} is beyond the text length {length}")
            }
            OffsetError::NotOnCharBoundary { offset } => {
                write!(f, "offset {offset} falls inside a character")
            }
        }
    }
}

impl std::error::Error for OffsetError {}

fn unit_len(c: char, unit: OffsetUnit) -> usize {
    match unit {
        OffsetUnit::Codepoint => 1,
        OffsetUnit::Utf16 => c.len_utf16(),
        OffsetUnit::Utf8 => c.len_utf8(),
    }
}

/// Length of `text` in `unit`.
pub fn text_len(text: &str, unit: OffsetUnit) -> usize {
    match unit {
        OffsetUnit::Codepoint => text.chars().count(),
        OffsetUnit::Utf16 => text.encode_utf16().count(),
        OffsetUnit::Utf8 => text.len(),
    }
}

/// Convert one offset of `text` from unit `from` to unit `to`.
///
/// The offset may equal the text length (the end position). An offset that falls inside a
/// character in the source unit is rejected.
pub fn convert_offset(
    text: &str,
    offset: usize,
    from: OffsetUnit,
    to: OffsetUnit,
) -> Result<usize, OffsetError> {
    if from == to {
        let length = text_len(text, from);
        if offset > length {
            return Err(OffsetError::OutOfBounds { offset, length });
        }
        if from == OffsetUnit::Utf8 && !text.is_char_boundary(offset) {
            return Err(OffsetError::NotOnCharBoundary { offset });
        }
        if from == OffsetUnit::Utf16 {
            // Walk to make sure the offset is not inside a surrogate pair.
            let mut pos = 0usize;
            for c in text.chars() {
                if pos == offset {
                    return Ok(offset);
                }
                pos += c.len_utf16();
                if pos > offset {
                    return Err(OffsetError::NotOnCharBoundary { offset });
                }
            }
        }
        return Ok(offset);
    }
    let mut src = 0usize;
    let mut dst = 0usize;
    for c in text.chars() {
        if src == offset {
            return Ok(dst);
        }
        src += unit_len(c, from);
        dst += unit_len(c, to);
        if src > offset {
            return Err(OffsetError::NotOnCharBoundary { offset });
        }
    }
    if src == offset {
        Ok(dst)
    } else {
        Err(OffsetError::OutOfBounds {
            offset,
            length: src,
        })
    }
}

impl TextRange {
    /// A code point range.
    pub fn codepoints(start: u32, end: u32) -> Self {
        TextRange {
            start,
            end,
            unit: OffsetUnit::Codepoint,
        }
    }

    /// The same range of `text` expressed in `unit`.
    pub fn to_unit(&self, text: &str, unit: OffsetUnit) -> Result<TextRange, OffsetError> {
        let start = convert_offset(text, self.start as usize, self.unit, unit)?;
        let end = convert_offset(text, self.end as usize, self.unit, unit)?;
        Ok(TextRange {
            start: start as u32,
            end: end as u32,
            unit,
        })
    }

    /// True when `start <= end <= text length` in the range's own unit, on character boundaries.
    pub fn is_valid_for(&self, text: &str) -> bool {
        self.start <= self.end
            && convert_offset(text, self.start as usize, self.unit, self.unit).is_ok()
            && convert_offset(text, self.end as usize, self.unit, self.unit).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // "ب" is 1 code point, 1 UTF-16 unit, 2 UTF-8 bytes; "😀" is 1, 2, 4; "é" (precomposed) 1, 1, 2.
    const MIXED: &str = "بِسْمِ 😀 é";

    #[test]
    fn lengths_in_each_unit() {
        assert_eq!(text_len("بسم", OffsetUnit::Codepoint), 3);
        assert_eq!(text_len("بسم", OffsetUnit::Utf16), 3);
        assert_eq!(text_len("بسم", OffsetUnit::Utf8), 6);
        assert_eq!(text_len("😀", OffsetUnit::Utf16), 2);
        assert_eq!(text_len("😀", OffsetUnit::Utf8), 4);
    }

    #[test]
    fn arabic_with_harakat_round_trips() {
        let n = text_len(MIXED, OffsetUnit::Codepoint);
        for cp in 0..=n {
            let u8o = convert_offset(MIXED, cp, OffsetUnit::Codepoint, OffsetUnit::Utf8).unwrap();
            let u16o = convert_offset(MIXED, cp, OffsetUnit::Codepoint, OffsetUnit::Utf16).unwrap();
            assert_eq!(
                convert_offset(MIXED, u8o, OffsetUnit::Utf8, OffsetUnit::Codepoint).unwrap(),
                cp
            );
            assert_eq!(
                convert_offset(MIXED, u16o, OffsetUnit::Utf16, OffsetUnit::Codepoint).unwrap(),
                cp
            );
        }
    }

    #[test]
    fn inside_a_character_is_an_error() {
        // Byte 1 is inside "ب".
        assert_eq!(
            convert_offset("بسم", 1, OffsetUnit::Utf8, OffsetUnit::Codepoint),
            Err(OffsetError::NotOnCharBoundary { offset: 1 })
        );
        // UTF-16 unit 1 is inside the surrogate pair of "😀".
        assert_eq!(
            convert_offset("😀", 1, OffsetUnit::Utf16, OffsetUnit::Codepoint),
            Err(OffsetError::NotOnCharBoundary { offset: 1 })
        );
        assert_eq!(
            convert_offset("😀", 1, OffsetUnit::Utf16, OffsetUnit::Utf16),
            Err(OffsetError::NotOnCharBoundary { offset: 1 })
        );
    }

    #[test]
    fn beyond_the_end_is_an_error() {
        assert!(matches!(
            convert_offset("بسم", 4, OffsetUnit::Codepoint, OffsetUnit::Utf8),
            Err(OffsetError::OutOfBounds { .. })
        ));
    }

    #[test]
    fn range_conversion_matches_d1_cluster_convention() {
        // harfrust reports clusters in UTF-8 bytes; the scene stores code points.
        let text = "الله";
        let r = TextRange {
            start: 2,
            end: 8,
            unit: OffsetUnit::Utf8,
        };
        assert_eq!(
            r.to_unit(text, OffsetUnit::Codepoint).unwrap(),
            TextRange::codepoints(1, 4)
        );
    }
}
