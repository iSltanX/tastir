//! The Findings format: the verdict of each rule on each element, in three states (ADR-0002).
//! Exported to SARIF 2.1.0 later; this is the internal format.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::common::{Axis, ElementId, GeometryKind, LogicalEdge, Quantity, RuleId, Unit};

/// Format tag of a findings document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum FindingsFormat {
    /// Findings format, major version 0, minor version 2 (ADR-0013).
    #[serde(rename = "tastir.findings/0.2")]
    V0_2,
}

/// The findings of checking one scene against one contract.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Findings {
    /// Format tag.
    pub format: FindingsFormat,
    /// The scene checked.
    pub scene: DocumentRef,
    /// The contract it was checked against.
    pub contract: DocumentRef,
    /// The program that produced the findings.
    pub engine: EngineInfo,
    /// The findings.
    pub findings: Vec<Finding>,
    /// Counts by status. Must agree with `findings` (checked by validation).
    pub summary: Summary,
    /// What the check could not do and says rather than hides: a selector it cannot resolve, a
    /// rule without members, a value it cannot use. Not findings: they name no element.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<Diagnostic>,
}

/// Something the check reports about the contract rather than about an element.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Diagnostic {
    /// Stable code (for example `selector-unresolvable`).
    pub code: String,
    /// Where in the contract, as a JSON pointer (for example `/roles/2/select/css/0`).
    pub path: String,
    /// Human message.
    pub message: String,
}

/// Reference to a document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DocumentRef {
    /// Where it was read from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uri: Option<String>,
    /// SHA-256 of its bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// The program that produced the findings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EngineInfo {
    /// Name.
    pub name: String,
    /// Version.
    pub version: String,
}

/// Counts by status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Summary {
    /// Violations.
    pub violation: u32,
    /// Passes.
    pub pass: u32,
    /// Abstentions.
    pub abstain: u32,
}

/// One finding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    /// The rule.
    pub rule: RuleId,
    /// The rule's type (as in the contract), for readers without the contract.
    pub rule_type: String,
    /// The elements concerned.
    pub elements: Vec<ElementId>,
    /// The geometry the measurement used.
    pub geometry: GeometryKind,
    /// The axis, for axis-bound rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<Axis>,
    /// The edge, for edge-bound rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<LogicalEdge>,
    /// The verdict.
    pub outcome: Outcome,
    /// Evidence supporting the verdict.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<Evidence>,
}

/// What a finding expected.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Expected {
    /// One value.
    Value {
        /// The value.
        value: f64,
        /// Its unit.
        unit: Unit,
    },
    /// Any of these values.
    OneOf {
        /// The values.
        values: Vec<f64>,
        /// Their unit.
        unit: Unit,
    },
}

/// Why a rule abstained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AbstainReason {
    /// The geometry the rule needs is unknown for an element.
    GeometryUnknown,
    /// The font file is unavailable, so ink cannot be computed.
    FontFileUnavailable,
    /// Too few members to judge (for example, a shared edge with one member).
    InsufficientMembers,
    /// The contract excepts these elements from the rule.
    ExceptedByContract,
    /// The rule's value is proposed, not adopted, so it is not checked.
    NotAdopted,
    /// The selector matched nothing.
    NoMatch,
    /// The rule does not apply to this element (a block edge for a column grid, no containing
    /// block of the size the grid is drawn for, a baseline for a block of several lines).
    NotApplicable,
    /// A value the rule needs cannot be expressed in the scene's unit (a tolerance in `rem`, a
    /// ratio without the size it is a ratio of).
    UnitNotConvertible,
}

/// The verdict of a finding: violation, pass or abstain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "status", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Outcome {
    /// The measurement deviates from the expectation beyond the tolerance.
    Violation {
        /// What was measured.
        measured: Quantity,
        /// What was expected.
        expected: Expected,
        /// Signed deviation from the nearest expected value.
        delta: Quantity,
        /// The tolerance applied.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tolerance: Option<Quantity>,
    },
    /// The measurement meets the expectation within the tolerance.
    Pass {
        /// What was measured.
        measured: Quantity,
        /// What was expected.
        expected: Expected,
        /// The tolerance applied.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tolerance: Option<Quantity>,
    },
    /// No verdict: the evidence is insufficient or the rule does not apply.
    Abstain {
        /// Why.
        reason: AbstainReason,
        /// Detail.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
}

impl Outcome {
    /// The status name as serialized.
    pub fn status(&self) -> &'static str {
        match self {
            Outcome::Violation { .. } => "violation",
            Outcome::Pass { .. } => "pass",
            Outcome::Abstain { .. } => "abstain",
        }
    }
}

/// A piece of evidence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    /// Kind (for example `peers`, `measurement`, `exception`).
    pub kind: String,
    /// Human description.
    pub description: String,
    /// Structured data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

impl Findings {
    /// Recompute the summary from the findings.
    pub fn computed_summary(&self) -> Summary {
        let mut s = Summary::default();
        for f in &self.findings {
            match f.outcome {
                Outcome::Violation { .. } => s.violation += 1,
                Outcome::Pass { .. } => s.pass += 1,
                Outcome::Abstain { .. } => s.abstain += 1,
            }
        }
        s
    }
}
