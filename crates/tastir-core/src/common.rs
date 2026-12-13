//! Types shared by the three formats: identifiers, units, rectangles, explicit unknowns,
//! named geometries, logical directions and value provenance.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl $name {
            /// The identifier as a string slice.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl From<&str> for $name {
            fn from(s: &str) -> Self {
                Self(s.to_owned())
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

id_type!(
    /// Stable identifier of a scene element, unique within its scene.
    ElementId
);
id_type!(
    /// Identifier of a coordinate frame, unique within its scene.
    FrameId
);
id_type!(
    /// Identifier of a font face, unique within its scene.
    FontId
);
id_type!(
    /// Stable identifier of a contract rule. Findings refer to rules by this id.
    RuleId
);
id_type!(
    /// Identifier of a role (a named group of elements that play the same part).
    RoleId
);
id_type!(
    /// Identifier of a system primitive (scale, grid, rhythm, spacing scale, harmonization).
    SystemId
);
id_type!(
    /// Identifier of a derivation: the recorded reasoning behind a planned value.
    DerivationId
);

/// Unit of a length or coordinate. Every number in a Tastir document is in a declared unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Unit {
    /// CSS reference pixel (1/96 in).
    CssPx,
    /// Device pixel: CSS px multiplied by the frame's device pixel ratio.
    DevicePx,
    /// PostScript point (1/72 in), as in PDF.
    Pt,
    /// Millimetre.
    Mm,
    /// Font design unit of the font in context (see `units_per_em`).
    FontUnit,
    /// Dimensionless ratio.
    Ratio,
}

/// A number with its unit.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Quantity {
    /// The value.
    pub value: f64,
    /// Its unit.
    pub unit: Unit,
}

/// An axis-aligned rectangle given by its extremes, in the unit and orientation of its frame.
/// Invariant (checked by validation): `x0 <= x1` and `y0 <= y1`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rect {
    /// Smallest x.
    pub x0: f64,
    /// Smallest y.
    pub y0: f64,
    /// Largest x.
    pub x1: f64,
    /// Largest y.
    pub y1: f64,
}

impl Rect {
    /// Width (`x1 - x0`).
    pub fn width(&self) -> f64 {
        self.x1 - self.x0
    }
    /// Height (`y1 - y0`).
    pub fn height(&self) -> f64 {
        self.y1 - self.y0
    }
    /// True when the extremes are ordered and finite.
    pub fn is_well_formed(&self) -> bool {
        [self.x0, self.y0, self.x1, self.y1]
            .iter()
            .all(|v| v.is_finite())
            && self.x0 <= self.x1
            && self.y0 <= self.y1
    }
}

/// A point in the unit and orientation of its frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Point {
    /// x coordinate.
    pub x: f64,
    /// y coordinate.
    pub y: f64,
}

/// The slack a comparison with a tolerance absorbs, per unit of the larger number compared (and
/// at least of 1): the binary representation of decimal numbers (`16.1 − 16` is
/// `0.10000000000000142`), not a design tolerance. The slack the planning methods compare with.
const REPRESENTATION_SLACK: f64 = 1e-9;

/// True when `measured` is within `tolerance` of `expected`: `|measured − expected| <= tolerance`,
/// a difference that only the binary representation of the two numbers puts past the tolerance
/// counted as on it. Without it a value exactly on the declared limit passes or fails by which way
/// its decimals happen to round (16.1 against 16 ± 0.1 would fail, 15.9 would pass). Every verdict
/// against a declared tolerance goes through here. A number that is not finite is within nothing.
pub fn within_tolerance(measured: f64, expected: f64, tolerance: f64) -> bool {
    let slack = REPRESENTATION_SLACK * measured.abs().max(expected.abs()).max(1.0);
    slack.is_finite() && (measured - expected).abs() <= tolerance + slack
}

/// Why a value is not known. The unknown is an explicit value, never a zero or a missing field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum UnknownReason {
    /// The producer did not compute this value (for example, an adapter that does not shape text).
    NotComputed,
    /// The font file could not be obtained, so analytic ink cannot be computed.
    FontFileUnavailable,
    /// The font has no outline for a glyph that was drawn.
    GlyphOutlineMissing,
    /// The adapter or medium cannot express this value.
    UnsupportedByAdapter,
    /// The value does not apply to this element (for example, ink of an empty box).
    NotApplicable,
    /// The adapter's own measuring disturbed the document (a baseline marker changed the
    /// layout), so the value was not taken: a number read from a disturbed layout is not a
    /// measurement of the document.
    AdapterPerturbed,
}

/// The explicit marker of an unknown value: `{"unknown": "<reason>"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Unknown {
    /// Why the value is unknown.
    pub unknown: UnknownReason,
}

/// A value that is either known or explicitly unknown with a reason.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Measured<T> {
    /// The value is known.
    Known(T),
    /// The value is unknown, with the reason.
    Unknown(Unknown),
}

impl<T> Measured<T> {
    /// The known value, if any.
    pub fn known(&self) -> Option<&T> {
        match self {
            Measured::Known(v) => Some(v),
            Measured::Unknown(_) => None,
        }
    }
    /// An explicit unknown with the given reason.
    pub fn unknown(reason: UnknownReason) -> Self {
        Measured::Unknown(Unknown { unknown: reason })
    }
}

/// The named geometries of an element (ADR-0005). A comparison never mixes two of them implicitly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum GeometryKind {
    /// The box computed by the layout engine.
    Layout,
    /// Analytic outline bounds after shaping.
    Ink,
    /// Bounds of all outline control points (what font extents report); diagnostic only.
    Control,
    /// Presence after compositing (Porter–Duff weight); on demand.
    Visible,
}

/// Where a geometry came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum GeometrySource {
    /// Reported by the adapter (DOM, SVG tree, PDF content stream).
    Adapter,
    /// Computed analytically by the core from font outlines or paths.
    CoreAnalytic,
    /// Measured on a raster rendering.
    Raster,
    /// An estimate with a declared fallback (for example, system font file not resolved).
    Estimated,
}

/// Inline base direction of a run or block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    /// Left to right.
    Ltr,
    /// Right to left.
    Rtl,
}

/// Logical axis. Version 0 supports horizontal writing (`horizontal-tb`) only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Axis {
    /// The direction text advances in.
    Inline,
    /// The direction lines stack in.
    Block,
}

/// Logical edge of a box (ADR-0006). Contracts and findings use logical edges only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum LogicalEdge {
    /// Where a line starts: left in LTR, right in RTL.
    InlineStart,
    /// Where a line ends: right in LTR, left in RTL.
    InlineEnd,
    /// Where the first line is: top in horizontal writing.
    BlockStart,
    /// Where the last line is: bottom in horizontal writing.
    BlockEnd,
}

/// Where a contract value came from (ADR-0002, ADR-0010).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Origin {
    /// Written by the designer. The default when no provenance is given.
    #[default]
    Declared,
    /// Computed by `plan` from a declared intent and adopted by the designer.
    Planned,
    /// Suggested by `propose`. Never checked until adopted.
    Proposed,
}

/// Provenance of a contract value: its origin and, for planned values, its derivation.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    /// Who or what produced the value.
    pub origin: Origin,
    /// The derivation that justifies a planned value. Required when `origin` is `planned`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub derivation: Option<DerivationId>,
}

impl Provenance {
    /// True for the default provenance (declared, without derivation).
    pub fn is_default(&self) -> bool {
        *self == Provenance::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A deviation equal to the tolerance as written is within it on both sides and at every
    /// magnitude, whichever way binary64 rounds it; anything a design could mean is still past it.
    #[test]
    fn a_deviation_equal_to_its_tolerance_is_within_it() {
        for tenths in 1..=9 {
            let tol = f64::from(tenths) / 10.0;
            for base in [0.0, 1.0, 16.0, 333.0, 1280.0, 100_000.0] {
                assert!(within_tolerance(base + tol, base, tol), "{base} + {tol}");
                assert!(within_tolerance(base - tol, base, tol), "{base} - {tol}");
                assert!(!within_tolerance(base + tol + 0.001, base, tol));
                assert!(!within_tolerance(base - tol - 0.001, base, tol));
            }
        }
        // Repeated multiplication (a modular scale) against the decimal a page declares.
        assert_ne!(10.0 * 1.2 * 1.2, 14.4);
        assert!(within_tolerance(14.4, 10.0 * 1.2 * 1.2, 0.0));
        assert!(!within_tolerance(14.41, 10.0 * 1.2 * 1.2, 0.0));
    }

    #[test]
    fn a_number_that_is_not_finite_is_within_nothing() {
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(!within_tolerance(v, 0.0, 1.0));
            assert!(!within_tolerance(0.0, v, 1.0));
            assert!(!within_tolerance(v, v, 1.0));
        }
    }
}
