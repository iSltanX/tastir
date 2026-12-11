//! The Intent format (ADR-0016): what a designer or an agent declares before any design exists,
//! and what `plan` turns into a contract with a derivation for every value (ADR-0010).
//!
//! An intent states the medium, the space (breakpoints or page sizes), the scripts and languages,
//! the fonts, content samples by role, the declared choices (the scale's values or ratio, the
//! columns, the base unit, the harmonization target) and the constraints. It names the domain
//! profile it is planned under; the profile supplies default choices, roles and rules as data
//! ([`crate::profile`]).
//!
//! **Choice groups.** Each group of [`Choices`] (the type scale, the spacing, the rhythm, a grid,
//! the harmonization…) is taken **whole** from the first level that declares it: for a grid, the
//! intent's grid for that space entry, then the intent's default grid, then the profile's default
//! grid; for every other group, the intent's, then the profile's. Fields are never mixed across
//! levels, so a number is always read in the unit declared beside it. Every planned value records
//! where each of its inputs was declared ([`crate::contract::InputSource`]).
//!
//! **No defaults in code.** A value that neither the intent nor the profile declares is not
//! invented: `plan` reports it unplanned, with the missing inputs.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{Direction, Quantity, RoleId, Unit};
use crate::contract::{
    Dimension, HarmonizationTarget, ProfileRef, Rounding, ScaleDefinition, Selector,
};

/// Format tag of an intent document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum IntentFormat {
    /// Intent format, major version 0, minor version 1 (ADR-0016).
    #[serde(rename = "tastir.intent/0.1")]
    V0_1,
}

/// A design intent: the declared inputs of planning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Intent {
    /// Format tag.
    pub format: IntentFormat,
    /// Identifier. The planned contract takes it as its own id and refers to the intent by it.
    pub id: String,
    /// Human description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The domain profile the intent is planned under (ADR-0011).
    pub profile: ProfileRef,
    /// The medium the design will be built in.
    pub medium: Medium,
    /// The document's inline base direction. Planning works in logical coordinates, so the
    /// planned system does not depend on it: an intent and its mirror plan the same contract.
    pub direction: Direction,
    /// Where the design lives: breakpoints or page sizes.
    pub space: Space,
    /// The scripts the content is written in, primary first, with their languages.
    pub scripts: Vec<ScriptUse>,
    /// The fonts, each for one or more scripts.
    pub fonts: Vec<FontChoice>,
    /// The roles the design uses, with what the designer declares for each.
    #[serde(default)]
    pub roles: Vec<IntentRole>,
    /// Samples of the content, by role and language. Planning measures them (line estimates, the
    /// ink of the actual text); they are not placed anywhere.
    #[serde(default)]
    pub content: Vec<ContentSample>,
    /// Declared choices. Taste is an input, never a judgment of Tastir (charter §5.4, rule 9).
    #[serde(default)]
    pub choices: Choices,
    /// Constraints the planned system must satisfy. `plan` reports the feasibility of each.
    #[serde(default)]
    pub constraints: Vec<Constraint>,
    /// Sources the intent's choices or constraints cite (a brand book, a standard).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<ConventionSource>,
}

/// The medium a design is built in (and later measured from).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Medium {
    /// HTML and CSS, rendered by a browser.
    Html,
    /// SVG.
    Svg,
    /// PDF.
    Pdf,
}

/// The kind of space a design lives in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SpaceKind {
    /// Responsive inline sizes (viewport widths) of a screen design.
    Breakpoints,
    /// Fixed page or slide sizes.
    Pages,
}

/// The space of a design.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Space {
    /// Breakpoints or pages.
    pub kind: SpaceKind,
    /// The unit of every size in the entries (a length: `css-px`, `pt` or `mm`).
    pub unit: Unit,
    /// The breakpoints or page sizes. Each gets its own grid.
    pub entries: Vec<SpaceEntry>,
}

/// One breakpoint or page size. Sized either by a preset of the profile or by explicit sizes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpaceEntry {
    /// Identifier (kebab-case). It names the entry's grid in the planned contract.
    pub id: String,
    /// A size preset of the profile (`planning.sizes`), instead of explicit sizes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// Inline size of the viewport or page, in the space unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inline_size: Option<f64>,
    /// Block size of the page. Required for pages unless a preset gives it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_size: Option<f64>,
    /// Inline size of the content container the grid applies to, when it is narrower than the
    /// viewport or page. Absent: the grid applies to the whole inline size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container_inline_size: Option<f64>,
}

/// A script the content uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ScriptUse {
    /// ISO 15924 code (`Arab`, `Latn`).
    pub script: String,
    /// BCP 47 language tags written in it (`ar`, `fa`, `en`).
    pub languages: Vec<String>,
}

/// A font the design uses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FontChoice {
    /// Identifier (kebab-case). It names the font's family token (`font.family.<id>`).
    pub id: String,
    /// Family name, as CSS would name it.
    pub family: String,
    /// Fallback families, in order (`sans-serif`).
    #[serde(default)]
    pub fallback: Vec<String>,
    /// The scripts (ISO 15924) this font sets.
    pub scripts: Vec<String>,
    /// Path of the font file, relative to the intent document. The surface reads it; the core
    /// never reads files. Planning methods that measure ink need it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// SHA-256 of the font file (64 lowercase hex digits). When the file is read, it must match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// Variation location in user space (`fvar` values, as in `font-variation-settings`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variations: BTreeMap<String, f64>,
}

/// A role as the intent declares it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IntentRole {
    /// Identifier (kebab-case). The profile's rules apply to the profile roles of the same id.
    pub id: RoleId,
    /// The elements that will play this role. Without it the role is unbound, and the profile
    /// rules that apply to it are reported unplanned rather than guessed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub select: Option<Selector>,
    /// The step of the type scale this role is set at: `k` in `base · ratio^k` for a modular
    /// scale, the 0-based index into the values for an explicit one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_step: Option<i32>,
    /// A declared font size, used as is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<Dimension>,
    /// A declared line height, used as is (its safety is a feasibility question).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height: Option<Dimension>,
    /// Human description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A sample of the content of a role.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContentSample {
    /// The role it is a sample of.
    pub role: RoleId,
    /// Its language (BCP 47), one of the languages of `scripts`.
    pub lang: String,
    /// The text.
    pub text: String,
}

/// Declared choices, by group. The same shape serves the intent and the profile's defaults.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Choices {
    /// The type scale: its values or its ratio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_scale: Option<TypeScaleChoice>,
    /// The spacing scale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<SpacingChoice>,
    /// The vertical rhythm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rhythm: Option<RhythmChoice>,
    /// The base unit, from which spacing and rhythm can be planned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_unit: Option<BaseUnitChoice>,
    /// The grid for every space entry that has none of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<GridChoice>,
    /// Grids by space entry id. Intent only: a profile knows no space entries.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub grids: BTreeMap<String, GridChoice>,
    /// Size harmonization between two scripts. No default target before R3 (ADR-0010).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harmonization: Option<HarmonizationChoice>,
    /// How line heights are planned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height: Option<LineHeightChoice>,
}

/// The type scale choice. Complete when it has a unit and a definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TypeScaleChoice {
    /// Unit of the values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<Unit>,
    /// Explicit values, or a base, a ratio and the steps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<ScaleDefinition>,
    /// How rendered values are rounded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rounding: Option<Rounding>,
    /// Sources cited for this choice (ids of the document's `sources`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
}

/// The spacing scale choice: allowed spacings are `base · m`. Complete with all three fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpacingChoice {
    /// Unit of the base.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<Unit>,
    /// Base spacing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<f64>,
    /// Allowed multiples of the base.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multiples: Option<Vec<f64>>,
    /// Sources cited.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
}

/// The vertical rhythm choice. Complete with all three fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RhythmChoice {
    /// Unit of the lengths.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<Unit>,
    /// Rhythm step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    /// Block offset of the first rhythm line from the container's block-start edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<f64>,
    /// Sources cited.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
}

/// The base unit of the system.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BaseUnitChoice {
    /// The value.
    pub value: f64,
    /// Its unit.
    pub unit: Unit,
    /// Sources cited.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
}

/// A grid choice. Margins are logical. Complete with a unit, the columns, the column width, the
/// gutter and both margins; the container is the space entry's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GridChoice {
    /// Unit of the lengths below. Planning passes a grid through only in the space's unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<Unit>,
    /// Number of columns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<u32>,
    /// Column width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_width: Option<f64>,
    /// Gutter between columns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gutter: Option<f64>,
    /// Margin at the inline-start side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_inline_start: Option<f64>,
    /// Margin at the inline-end side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin_inline_end: Option<f64>,
    /// Sources cited.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
}

/// The harmonization choice. The target is the user's (no default before R3); the factor is
/// either declared or computed from the fonts' ink.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HarmonizationChoice {
    /// Primary script (ISO 15924).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_script: Option<String>,
    /// Secondary script (ISO 15924).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_script: Option<String>,
    /// The measured quantity the two scripts are matched on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<HarmonizationTarget>,
    /// A declared factor (secondary size per unit of primary size), used as is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub factor: Option<f64>,
    /// The texts the ink targets (`ink-height`, `ink-area`) measure (ADR-0024). Absent: each
    /// script's test corpora with the samples, as `corpus-and-samples` declares.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corpus: Option<HarmonizationCorpus>,
    /// Sources cited.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
}

/// The texts the ink targets of a harmonization measure (ADR-0024).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum HarmonizationCorpus {
    /// Each script's `corpus-ink/v1` test corpora, then the intent's samples in its languages.
    CorpusAndSamples,
    /// The intent's samples in each script's languages, alone: for a logo, a manuscript or a
    /// font drawn for a few words, whose letters the test corpora do not describe.
    Samples,
}

/// How safe line heights are planned: the declared clearance between the ink of two
/// consecutive lines (charter §7: "بهامش معلن").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LineHeightChoice {
    /// Clearance kept between the lowest ink of a line and the highest ink of the next.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance: Option<Quantity>,
    /// Sources cited.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
}

/// A constraint the planned system must satisfy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Constraint {
    /// Identifier. A profile constraint is replaced by an intent constraint of the same id.
    pub id: String,
    /// What it requires.
    pub kind: ConstraintKind,
    /// Sources cited (required in a profile).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    /// Human description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// The constraint types of version 0.1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ConstraintKind {
    /// The font size of each role is at least `min`.
    MinFontSize {
        /// The roles.
        roles: Vec<RoleId>,
        /// The minimum.
        min: Dimension,
    },
    /// Lines of each role's content hold between `min_chars` and `max_chars` characters.
    LineLength {
        /// The roles.
        roles: Vec<RoleId>,
        /// Fewest characters per line.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_chars: Option<u32>,
        /// Most characters per line.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_chars: Option<u32>,
    },
    /// Each content sample of the roles fits in `lines` lines at `inline_size`.
    MaxLines {
        /// The roles.
        roles: Vec<RoleId>,
        /// Most lines.
        lines: u32,
        /// The inline size the lines are set in.
        inline_size: Dimension,
    },
    /// The ink of two consecutive lines of each role never collides, marks included.
    NoInkCollision {
        /// The roles.
        roles: Vec<RoleId>,
    },
    /// The line height of each role is a whole multiple of the rhythm step.
    RhythmMultiple {
        /// The roles.
        roles: Vec<RoleId>,
    },
    /// Every grid length (container, columns, gutters, margins) is a whole number of its unit.
    IntegerGrid {},
}

impl ConstraintKind {
    /// The constraint type name as serialized.
    pub fn type_name(&self) -> &'static str {
        match self {
            ConstraintKind::MinFontSize { .. } => "min-font-size",
            ConstraintKind::LineLength { .. } => "line-length",
            ConstraintKind::MaxLines { .. } => "max-lines",
            ConstraintKind::NoInkCollision { .. } => "no-ink-collision",
            ConstraintKind::RhythmMultiple { .. } => "rhythm-multiple",
            ConstraintKind::IntegerGrid {} => "integer-grid",
        }
    }

    /// The roles the constraint is about (none for grid constraints).
    pub fn roles(&self) -> &[RoleId] {
        match self {
            ConstraintKind::MinFontSize { roles, .. }
            | ConstraintKind::LineLength { roles, .. }
            | ConstraintKind::MaxLines { roles, .. }
            | ConstraintKind::NoInkCollision { roles }
            | ConstraintKind::RhythmMultiple { roles } => roles,
            ConstraintKind::IntegerGrid {} => &[],
        }
    }
}

/// What kind of authority a convention source is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SourceKind {
    /// A published standard (W3C, ISO).
    Standard,
    /// A design system's published guidelines.
    Guideline,
    /// A reference work (a book).
    Reference,
    /// A measured result (one of Tastir's experiments).
    Research,
    /// A stated assumption, not yet tested: it says so, and names the test that will decide it.
    Assumption,
}

/// A source of a convention: where a default, a rule or a constraint comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConventionSource {
    /// Identifier, cited by `sources` lists.
    pub id: String,
    /// What kind of source.
    pub kind: SourceKind,
    /// Title.
    pub title: String,
    /// Where to read it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Section, page or criterion within it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locator: Option<String>,
    /// What it supports, and how far.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}
