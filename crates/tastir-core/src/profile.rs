//! The Profile format (ADR-0011, ADR-0016): a design domain as data. Its roles, its rules with
//! their tolerances and the reasons for them, its planning settings (size presets, default
//! choices, default constraints) and the sources of its conventions.
//!
//! The core holds no code named after a domain: `plan` reads any profile the same way. A profile
//! reaches the check only through the contract it is planned into (its rules, bound to the
//! intent's roles, with a derivation each); `check` never reads a profile.
//!
//! Every convention a profile encodes cites its source: each rule, size preset, default choice
//! group and default constraint names at least one entry of `sources`. A default with no outside
//! authority cites a source of kind `assumption`, which says so.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{RoleId, RuleId, Unit};
use crate::contract::{RuleKind, Severity, Tolerance};
use crate::intent::{Choices, Constraint, ConventionSource};

/// Format tag of a profile document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum ProfileFormat {
    /// Profile format, major version 0, minor version 1 (ADR-0016).
    #[serde(rename = "tastir.profile/0.1")]
    V0_1,
}

/// A domain profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// Format tag.
    pub format: ProfileFormat,
    /// Identifier (`ui`, `slides`, `editorial`). Intents and contracts refer to it with `version`.
    pub id: String,
    /// Version of the profile's content.
    pub version: String,
    /// Human description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The sources of the conventions below.
    pub sources: Vec<ConventionSource>,
    /// The roles of the domain.
    #[serde(default)]
    pub roles: Vec<ProfileRole>,
    /// The rules of the domain, applied to the roles an intent binds.
    #[serde(default)]
    pub rules: Vec<ProfileRule>,
    /// Planning settings.
    #[serde(default)]
    pub planning: Planning,
}

/// A role of the domain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileRole {
    /// Identifier (kebab-case).
    pub id: RoleId,
    /// What plays this role.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Sources cited.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
}

/// A rule of the domain: a contract rule without provenance, with the sources it rests on. It
/// may name the primitives `plan` produces: the scales `type` and `space`, the tokens
/// `font.size.<role>` and `line-height.<role>`, and the token `font.harmonized-size.<role>` (the
/// size of the harmonization's secondary script, since ADR-0017 §8; named in a size rule's
/// `harmonized` values, which `plan` leaves out of the contract when it plans no harmonization).
/// Validation refuses any other token (`validate::planning`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileRule {
    /// Stable identifier, kept in the planned contract.
    pub id: RuleId,
    /// The profile roles it applies to.
    pub applies_to: Vec<RoleId>,
    /// What it requires (one of the contract's rule types).
    pub kind: RuleKind,
    /// Accepted deviation, with its unit and reason. Required for measured rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<Tolerance>,
    /// Severity.
    #[serde(default)]
    pub severity: Severity,
    /// Human description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Sources cited (at least one).
    pub sources: Vec<String>,
}

/// Planning settings of a domain.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Planning {
    /// Standard sizes an intent's space entry can name as its `preset`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sizes: Vec<SizePreset>,
    /// Default choices, used for any group the intent does not declare. Each present group cites
    /// its sources. `grids` stays empty: a profile knows no space entries.
    #[serde(default)]
    pub choices: Choices,
    /// Default constraints. An intent constraint of the same id replaces one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<Constraint>,
}

/// A standard size of the domain (a slide format, a paper size).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SizePreset {
    /// Identifier, named by a space entry's `preset`.
    pub id: String,
    /// Unit of the sizes.
    pub unit: Unit,
    /// Inline size.
    pub inline_size: f64,
    /// Block size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_size: Option<f64>,
    /// Human description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Sources cited (at least one).
    pub sources: Vec<String>,
}
