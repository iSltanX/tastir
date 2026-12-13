//! The Contract format: what the designer declares (ADR-0002), with the system primitives that
//! planning produces (ADR-0010) and the provenance of every value.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{
    Axis, DerivationId, ElementId, GeometryKind, LogicalEdge, Provenance, RoleId, RuleId, SystemId,
    Unit,
};

/// The furthest a step of a modular scale may be from its base, either way. Every step is computed
/// and compared with every measurement, so a range without a bound is a document of a few bytes
/// that never finishes checking. Far above any type scale; `validate` refuses past it
/// (`over-limit`), on contracts, intents and profiles alike.
pub const MOST_STEPS: i32 = 4096;

/// The most columns a grid may have, for the same reason: every column line is computed. The
/// planner solves no grid past it either.
pub const MOST_COLUMNS: u32 = 4096;

/// Format tag of a contract document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum ContractFormat {
    /// Contract format, major version 0, minor version 3 (ADR-0015).
    #[serde(rename = "tastir.contract/0.3")]
    V0_3,
    /// Contract format 0.4 (ADR-0016): adds the intent a contract was planned from and, in each
    /// derivation, where every input was declared. A 0.3 document reads unchanged.
    #[serde(rename = "tastir.contract/0.4")]
    V0_4,
}

impl ContractFormat {
    /// The format tag as written.
    pub fn tag(self) -> &'static str {
        match self {
            ContractFormat::V0_3 => "tastir.contract/0.3",
            ContractFormat::V0_4 => "tastir.contract/0.4",
        }
    }
}

/// A design contract.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Contract {
    /// Format tag.
    pub format: ContractFormat,
    /// Identifier of the contract (for example the template it governs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Human description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The domain profile the contract builds on (ADR-0011).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<ProfileRef>,
    /// The intent the contract was planned from (0.4, ADR-0016). The `intent` sources of its
    /// derivations point into that document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intent: Option<IntentRef>,
    /// Design tokens, keyed by their dotted path (`font.size.body`). DTCG 2025.10 token objects.
    #[serde(default)]
    pub tokens: BTreeMap<String, Token>,
    /// System primitives: scales, grids, rhythms, spacing scales, harmonizations.
    #[serde(default)]
    pub system: System,
    /// Roles: named groups of elements.
    #[serde(default)]
    pub roles: Vec<Role>,
    /// Rules. No finding is ever produced without a rule here.
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// Declared exceptions to rules.
    #[serde(default)]
    pub exceptions: Vec<Exception>,
    /// Derivations that justify planned values.
    #[serde(default)]
    pub derivations: Vec<Derivation>,
}

/// Reference to a domain profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileRef {
    /// Profile identifier (for example `ui`, `editorial`, `slides`).
    pub id: String,
    /// Profile version.
    pub version: String,
}

/// Reference to the intent a contract was planned from (0.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IntentRef {
    /// The intent's `id`.
    pub id: String,
    /// The SHA-256 of the exact bytes of the intent document the contract was planned from, as
    /// 64 lowercase hex digits: it binds the `intent` sources of the derivations to one version
    /// of that document. Absent when the planner had no original bytes (an intent handed over as
    /// an already-parsed object), never computed from a re-serialization.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// DTCG token types supported in version 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum TokenType {
    /// A length.
    Dimension,
    /// A plain number (ratios, unitless line heights).
    Number,
    /// One or more font family names.
    FontFamily,
    /// A font weight.
    FontWeight,
}

/// Units allowed in a dimension token. `px` and `rem` are DTCG; `pt` and `mm` are a Tastir
/// extension for print, converted on DTCG export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum TokenUnit {
    /// CSS pixel.
    Px,
    /// Root em.
    Rem,
    /// Point (Tastir extension).
    Pt,
    /// Millimetre (Tastir extension).
    Mm,
}

/// A dimension value `{value, unit}` (DTCG 2025.10).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Dimension {
    /// The number.
    pub value: f64,
    /// Its unit.
    pub unit: TokenUnit,
}

/// The value of a token. Must agree with the token's `$type` (checked by validation).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum TokenValue {
    /// For `dimension`.
    Dimension(Dimension),
    /// For `number` and `fontWeight`.
    Number(f64),
    /// For `fontFamily` (one family).
    Family(String),
    /// For `fontFamily` (a stack).
    Families(Vec<String>),
}

/// A DTCG token.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Token {
    /// DTCG `$type`.
    #[serde(rename = "$type")]
    pub token_type: TokenType,
    /// DTCG `$value`.
    #[serde(rename = "$value")]
    pub value: TokenValue,
    /// DTCG `$description`.
    #[serde(
        rename = "$description",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub description: Option<String>,
    /// DTCG `$extensions`. Tastir keeps provenance under `org.tastir`.
    #[serde(
        rename = "$extensions",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub extensions: Option<TokenExtensions>,
}

impl Token {
    /// Provenance of the token (declared when not stated).
    pub fn provenance(&self) -> Provenance {
        self.extensions
            .as_ref()
            .and_then(|e| e.tastir.as_ref())
            .map(|l| l.provenance.clone())
            .unwrap_or_default()
    }
}

/// DTCG `$extensions` of a token.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
pub struct TokenExtensions {
    /// Tastir's extension.
    #[serde(
        rename = "org.tastir",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub tastir: Option<TastirTokenExtension>,
    /// Other vendors' extensions, kept verbatim.
    #[serde(flatten)]
    pub other: BTreeMap<String, serde_json::Value>,
}

/// Tastir's data on a token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TastirTokenExtension {
    /// Provenance of the token value.
    pub provenance: Provenance,
}

/// System primitives carried by the contract.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct System {
    /// Type and size scales.
    #[serde(default)]
    pub scales: Vec<Scale>,
    /// Layout grids.
    #[serde(default)]
    pub grids: Vec<Grid>,
    /// Vertical rhythms (baseline grids).
    #[serde(default)]
    pub rhythms: Vec<Rhythm>,
    /// Spacing scales.
    #[serde(default)]
    pub spacing: Vec<SpacingScale>,
    /// Harmonizations between scripts.
    #[serde(default)]
    pub harmonizations: Vec<Harmonization>,
}

/// How a scale's values are defined.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "method", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ScaleDefinition {
    /// An explicit list of values.
    Explicit {
        /// The values, ascending.
        values: Vec<f64>,
    },
    /// `base · ratio^k` for every integer `k` in `[min_step, max_step]`.
    Modular {
        /// Value at step 0.
        base: f64,
        /// Ratio between consecutive steps (> 1).
        ratio: f64,
        /// Lowest step.
        min_step: i32,
        /// Highest step.
        max_step: i32,
    },
}

/// How scale values are rounded when rendered (X1: real systems round to whole pixels).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rounding {
    /// Rounding step (for example 1 for whole pixels, 0.5 for half pixels).
    pub step: f64,
    /// Rounding mode.
    pub mode: RoundingMode,
}

/// Rounding mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RoundingMode {
    /// To the nearest multiple of the step.
    Nearest,
    /// Down.
    Floor,
    /// Up.
    Ceil,
}

/// A scale of sizes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scale {
    /// Identifier.
    pub id: SystemId,
    /// Unit of the values.
    pub unit: Unit,
    /// Definition.
    pub definition: ScaleDefinition,
    /// Rounding applied to the values, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rounding: Option<Rounding>,
    /// Provenance (declared when absent).
    #[serde(default, skip_serializing_if = "Provenance::is_default")]
    pub provenance: Provenance,
}

/// A layout grid for one container size or breakpoint. Margins are logical.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Grid {
    /// Identifier.
    pub id: SystemId,
    /// Unit of every length below.
    pub unit: Unit,
    /// Inline size of the container the grid applies to.
    pub container_inline_size: f64,
    /// Number of columns.
    pub columns: u32,
    /// Column width.
    pub column_width: f64,
    /// Gutter between columns.
    pub gutter: f64,
    /// Margin at the inline-start side.
    pub margin_inline_start: f64,
    /// Margin at the inline-end side.
    pub margin_inline_end: f64,
    /// Provenance (declared when absent).
    #[serde(default, skip_serializing_if = "Provenance::is_default")]
    pub provenance: Provenance,
}

/// A vertical rhythm: block positions snap to multiples of `step` from `origin`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rhythm {
    /// Identifier.
    pub id: SystemId,
    /// Unit of the lengths.
    pub unit: Unit,
    /// Rhythm step (the baseline unit).
    pub step: f64,
    /// Block offset of the first rhythm line from the container's block-start edge.
    pub origin: f64,
    /// Provenance (declared when absent).
    #[serde(default, skip_serializing_if = "Provenance::is_default")]
    pub provenance: Provenance,
}

/// A spacing scale: allowed spacings are `base · m` for each multiple `m`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpacingScale {
    /// Identifier.
    pub id: SystemId,
    /// Unit of the base.
    pub unit: Unit,
    /// Base spacing unit.
    pub base: f64,
    /// Allowed multiples of the base.
    pub multiples: Vec<f64>,
    /// Provenance (declared when absent).
    #[serde(default, skip_serializing_if = "Provenance::is_default")]
    pub provenance: Provenance,
}

/// The measured quantity two scripts are matched on (ADR-0010). No default before R3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum HarmonizationTarget {
    /// Latin x-height against the Arabic letter-body band.
    XHeightToArabicBody,
    /// Total ink height over a corpus.
    InkHeight,
    /// Ink area over a corpus.
    InkArea,
}

/// Size harmonization between a primary and a secondary script.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Harmonization {
    /// Identifier.
    pub id: SystemId,
    /// Primary script (ISO 15924).
    pub primary_script: String,
    /// Secondary script (ISO 15924).
    pub secondary_script: String,
    /// What is matched.
    pub target: HarmonizationTarget,
    /// Secondary font size per unit of primary font size that achieves the match.
    pub factor: f64,
    /// Provenance (declared when absent).
    #[serde(default, skip_serializing_if = "Provenance::is_default")]
    pub provenance: Provenance,
}

/// Which elements a role covers. The union of all listed selectors; at least one must be given.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Selector {
    /// Explicit element ids.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elements: Vec<ElementId>,
    /// CSS selectors (resolved by the HTML adapter into element ids).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub css: Vec<String>,
}

impl Selector {
    /// True when nothing is selected.
    pub fn is_empty(&self) -> bool {
        self.elements.is_empty() && self.css.is_empty()
    }
}

/// A role: elements that play the same part (peers).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Role {
    /// Identifier.
    pub id: RoleId,
    /// Members.
    pub select: Selector,
    /// Human description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A tolerance, with its unit and the reason it has this value. No magic numbers in code.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tolerance {
    /// Largest accepted deviation.
    pub value: f64,
    /// Its unit.
    pub unit: Unit,
    /// Why this value.
    pub reason: String,
}

/// Severity of a violation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Severity {
    /// A defect.
    #[default]
    Error,
    /// Worth a look.
    Warning,
    /// Reported for review only (rules that did not pass the validity gate).
    Review,
}

/// What an alignment is measured against.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum AlignTarget {
    /// All members share one coordinate on the edge.
    Shared,
    /// Each member's edge sits on a column line of a grid.
    Grid {
        /// The grid.
        grid: SystemId,
        /// Which column lines count.
        lines: GridLines,
    },
}

/// Column lines of a grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum GridLines {
    /// Inline-start lines of columns.
    ColumnStart,
    /// Inline-end lines of columns.
    ColumnEnd,
}

/// The object a centring rule centres by (ADR-0005). No default for Arabic before R1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum CenterTarget {
    /// The layout box.
    Box,
    /// The analytic ink.
    Ink,
    /// The baseline of a single-line text element, on the block axis: the baseline sits on the
    /// container's centre line, shifted by the rule's declared `offset`.
    Baseline,
}

/// What a centring rule centres the member in (contract 0.3, ADR-0015).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum CenterContainer {
    /// The member's parent element's layout box (or the root frame's extent without a parent).
    #[default]
    Parent,
    /// The member's own layout box: its own text (`ink` or `baseline`) centred in its own box, the
    /// commonest pattern of buttons, badges and chips whose label is direct text. Not with `box`,
    /// which is always centred in itself.
    #[serde(rename = "self")]
    OwnBox,
}

impl CenterContainer {
    /// True for the default, which is not written.
    pub fn is_parent(&self) -> bool {
        *self == CenterContainer::Parent
    }
}

/// Typographic properties a size rule can govern.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum TypeProperty {
    /// Font size.
    FontSize,
    /// Line height.
    LineHeight,
}

/// A set of allowed values: tokens, or the values of a scale.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AllowedValues {
    /// Token paths whose values are allowed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tokens: Vec<String>,
    /// Scales whose values are allowed: type scales (`system.scales`) or spacing scales
    /// (`system.spacing`, whose values are `base · m`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scales: Vec<SystemId>,
}

/// The rule types of version 0 (the six rules of P2.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum RuleKind {
    /// Members of the role align on a logical edge.
    AlignEdge {
        /// The edge.
        edge: LogicalEdge,
        /// The geometry measured.
        geometry: GeometryKind,
        /// What they align to.
        target: AlignTarget,
    },
    /// A typographic property takes only allowed values.
    SizeInTokens {
        /// The property.
        property: TypeProperty,
        /// The allowed values.
        allowed: AllowedValues,
        /// `font-size` only, contract 0.4: the values allowed for the text runs in the secondary
        /// script of a harmonization of the contract (`system.harmonizations`). Those runs are
        /// judged against these, every other run against `allowed`. Absent: every run is judged
        /// against `allowed`, as in 0.3 (ADR-0017 §8).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        harmonized: Option<AllowedValues>,
        /// `font-size` only, contract 0.4: the text of the member's descendant elements in the
        /// scene is judged with the member's own, so that a run set in an inner element (a Latin
        /// line in a `<span>` of an Arabic heading) is not left unchecked. Absent: false, the
        /// member's own text only, as in 0.3 (ADR-0017 §8).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        descendants: bool,
    },
    /// Consecutive members of the role are separated by a declared spacing.
    Spacing {
        /// Axis along which the gap is measured.
        axis: Axis,
        /// The geometry measured.
        geometry: GeometryKind,
        /// The allowed gaps.
        allowed: AllowedValues,
    },
    /// Members are centred in their parent along an axis, by a named target.
    Center {
        /// Axis.
        axis: Axis,
        /// What is centred.
        target: CenterTarget,
        /// Declared offset of the target from the container's centre line, along the axis and
        /// toward its end (`inline-end` or `block-end`). Absent means 0: the target sits on the
        /// centre line. For `baseline` this is where the design puts the baseline relative to
        /// the centre line (a baseline below the centre of a button is a positive block offset).
        /// The measured value compared with the tolerance is `measured − offset`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        offset: Option<crate::common::Quantity>,
        /// What the member is centred in: its parent (default) or its own box (`self`, 0.3).
        #[serde(default, skip_serializing_if = "CenterContainer::is_parent")]
        container: CenterContainer,
    },
    /// Members' geometry stays inside their parent's layout box and is not clipped.
    NoOverflow {
        /// The geometry that must stay inside.
        geometry: GeometryKind,
    },
    /// Members are set in one of the declared fonts.
    FontIdentity {
        /// Allowed family names.
        #[serde(default)]
        families: Vec<String>,
        /// Allowed font fingerprints (SHA-256), when the exact files matter.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sha256: Vec<String>,
    },
}

impl RuleKind {
    /// The rule type name as serialized.
    pub fn type_name(&self) -> &'static str {
        match self {
            RuleKind::AlignEdge { .. } => "align-edge",
            RuleKind::SizeInTokens { .. } => "size-in-tokens",
            RuleKind::Spacing { .. } => "spacing",
            RuleKind::Center { .. } => "center",
            RuleKind::NoOverflow { .. } => "no-overflow",
            RuleKind::FontIdentity { .. } => "font-identity",
        }
    }
}

/// A rule of the contract.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// Stable identifier.
    pub id: RuleId,
    /// The roles it applies to.
    pub applies_to: Vec<RoleId>,
    /// What it requires.
    pub kind: RuleKind,
    /// Accepted deviation. Required for measured rules; absent for exact ones (font identity).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<Tolerance>,
    /// Severity.
    #[serde(default)]
    pub severity: Severity,
    /// Human description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Provenance (declared when absent).
    #[serde(default, skip_serializing_if = "Provenance::is_default")]
    pub provenance: Provenance,
}

/// A declared exception: the rule does not apply to these elements, for this reason.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Exception {
    /// The rule.
    pub rule: RuleId,
    /// The elements excepted.
    pub select: Selector,
    /// Why.
    pub reason: String,
}

/// A measured or declared fact a derivation relies on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    /// Name of the fact (for example `ink_descent.marks`).
    pub name: String,
    /// The value.
    pub value: f64,
    /// Its unit.
    pub unit: Unit,
    /// Where it comes from (font fingerprint, corpus, measurement run).
    pub source: String,
}

/// The recorded reasoning behind planned values: inputs, facts and a named method.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Derivation {
    /// Identifier.
    pub id: DerivationId,
    /// Named method (for example `line-height.ink-collision-free/1`).
    pub method: String,
    /// Declared inputs (the designer's choices), verbatim.
    #[serde(default)]
    pub inputs: BTreeMap<String, serde_json::Value>,
    /// Facts used.
    #[serde(default)]
    pub facts: Vec<Fact>,
    /// Human explanation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Where each input was declared (0.4, ADR-0016), keyed by input name: in the intent, in the
    /// profile, or as the output of another derivation. A taste choice thus shows whether the user
    /// or the domain profile made it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub from: BTreeMap<String, InputSource>,
}

/// Where a derivation input (or anything else a plan reports on) was declared (0.4).
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum InputSource {
    /// A JSON pointer into the intent the contract was planned from (`/choices/type_scale/ratio`).
    Intent(String),
    /// A JSON pointer into the domain profile the contract builds on.
    Profile(String),
    /// The value planned by another derivation of the same contract.
    Derivation(DerivationId),
}
