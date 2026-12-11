//! `plan`: from a declared intent and a domain profile to a contract whose every value has a
//! derivation, with the feasibility of each constraint and the list of what was not planned
//! (ADR-0010, ADR-0016).
//!
//! Planning computes the **system**, never the composition: scales, grids, rhythm, spacing,
//! harmonization, line heights and lengths. It places no element, chooses no image or colour and
//! sets no final text. It does not import `check` or `propose`.
//!
//! # What this version plans
//!
//! A value declared in full, in the intent or the profile, passes through unchanged with the
//! method [`PASSTHROUGH`], each input pointing to where it was declared; profile rules are bound
//! to the roles the intent binds with [`RULE_BINDING`]. The typographic methods (ADR-0017) compute the
//! typographic system from the fonts the surface loaded ([`FontSet`]) and the content samples:
//! a role's size from its step of the type scale, its safe line height from the ink of the
//! script's corpus, the harmonization factor from a named ink measure, and the estimates that
//! decide `line-length` and `max-lines`. The geometric methods (ADR-0018) compute the geometric system: a
//! grid declared in part is solved in whole numbers, and the rhythm and the spacing scale come
//! from the base unit when they are not declared. What cannot be computed is reported in
//! [`PlanReport::unplanned`] with its reason, and nothing is invented.
//!
//! | method | computes | stage | defined in |
//! |---|---|---|---|
//! | [`TYPE_SCALE_ROLE_SIZE`] | a role's font size from its scale step, rounded as `check` rounds the scale, the steps kept distinct, with the `opsz` each variable font takes | `typography` | ADR-0017 |
//! | [`LINE_HEIGHT_SAFE`] | the least line height whose ink never collides over the script's corpus and the samples, with the declared clearance, snapped up to the rhythm | `typography` | ADR-0017 |
//! | [`HARMONIZATION_INK`] | the secondary script's size factor that matches the declared ink measure | `typography` | ADR-0017 |
//! | [`HARMONIZED_SIZE`] | each role's size for the secondary script: its size times the factor, not rounded | `typography` | ADR-0017 §8 |
//! | [`LINE_LENGTH`] | the measures that hold the declared characters per line, from the shaped advance of the samples | `feasibility` | ADR-0017 |
//! | [`LINE_COUNT`] | lines of each sample at an inline size, by greedy filling, with a declared error | `feasibility` | ADR-0017 |
//! | [`GRID_SOLVE`] | the part a grid leaves out (columns, column width, gutter or a margin), in whole numbers, for each space entry | `geometry` | ADR-0018 |
//! | [`RHYTHM_FROM_BASE`] | the vertical rhythm from the base unit alone | `geometry` | ADR-0018 |
//! | [`SPACING_FROM_BASE`] | the spacing scale: every whole multiple of the base unit that fits the widest container | `geometry` | ADR-0018 |
//!
//! The names of what `plan` produces are fixed, so that a profile's rules can name them: the type
//! scale [`TYPE_SCALE_ID`], the spacing scale [`SPACING_ID`], the rhythm [`RHYTHM_ID`], the
//! harmonization [`HARMONIZATION_ID`], one grid per space entry named by the entry's id, and the
//! tokens [`font_size_token`], [`harmonized_size_token`], [`line_height_token`] and
//! [`font_family_token`].

mod audit;
mod bind;
mod feasibility;
mod geometry;
mod out;
mod resolve;
mod text;
mod typography;

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use audit::audit;

use crate::common::{Origin, Quantity};
use crate::contract::{Contract, ContractFormat, InputSource, IntentRef, ProfileRef};
use crate::findings::{DocumentRef, EngineInfo};
use crate::intent::Intent;
use crate::profile::Profile;
use crate::typeset::Font;
use crate::validate::Issue;

/// The method of a value that is a declared input, unchanged.
pub const PASSTHROUGH: &str = "declared.passthrough/1";
/// The method of a contract rule that is a profile rule, unchanged, bound to the intent's roles.
/// One exception (ADR-0017 §8): a size rule's `harmonized` values are left out when the contract
/// plans no harmonization, and the derivation's note says so.
pub const RULE_BINDING: &str = "profile.rule-binding/1";
/// A role's font size from its type scale step (PP.2).
pub const TYPE_SCALE_ROLE_SIZE: &str = "type-scale.role-size/1";
/// The safe line height from the corpus ink (PP.2).
pub const LINE_HEIGHT_SAFE: &str = "line-height.ink-collision-free/1";
/// The harmonization factor from the fonts' ink (PP.2).
pub const HARMONIZATION_INK: &str = "harmonization.ink-match/1";
/// A role's size for the harmonization's secondary script: the role's size times the factor, not
/// rounded (ADR-0017 §8).
pub const HARMONIZED_SIZE: &str = "harmonization.secondary-size/1";
/// Characters per line from the shaped samples (PP.2).
pub const LINE_LENGTH: &str = "line-length.estimate/1";
/// Lines of a sample at an inline size (PP.2).
pub const LINE_COUNT: &str = "line-count.estimate/1";
/// The most code points a content sample of an intent may hold for planning to measure it. Over
/// it, every method that would measure the sample (a role's safe line height, the harmonization
/// over the samples, the line length and line count estimates) abstains with
/// [`FeasibilityReason::SampleTooLong`] or leaves its value unplanned with
/// [`UnplannedReason::SampleTooLong`], and names the sample: a declared limit with a named reason,
/// never a slow or hanging call. 4096 code points are some 600 words, several paragraphs; the
/// greedy line count, which grows with the square of a sample's length, stays under a second.
/// Declared in `docs/formats/README.md` (the intent) and decided in ADR-0020.
pub const MAX_SAMPLE_CHARS: usize = 4096;
/// An integer grid for a space entry (PP.3).
pub const GRID_SOLVE: &str = "grid.integer-solve/1";
/// The vertical rhythm from the base unit (PP.3).
pub const RHYTHM_FROM_BASE: &str = "rhythm.from-base-unit/1";
/// The spacing scale from the base unit (PP.3).
pub const SPACING_FROM_BASE: &str = "spacing.from-base-unit/1";
/// Feasibility: declared font sizes against a minimum.
pub const MIN_FONT_SIZE_DECLARED: &str = "min-font-size.declared/1";
/// Feasibility: a role's harmonized size (the secondary script's) against the same minimum
/// (ADR-0017 §8).
pub const MIN_FONT_SIZE_HARMONIZED: &str = "min-font-size.harmonized/1";
/// Feasibility: declared line heights against the rhythm step.
pub const RHYTHM_MULTIPLE_DECLARED: &str = "rhythm-multiple.declared/1";
/// Feasibility: the lengths of a planned grid are whole numbers.
pub const INTEGER_GRID_DECLARED: &str = "integer-grid.declared/1";
/// Feasibility: a declared grid's margins, columns and gutters add up to its container.
pub const GRID_ADDS_UP: &str = "grid.adds-up/1";
/// The id of the implicit feasibility item of the type scale: each role's step is in the scale,
/// and its rounded size is distinct from the steps beside it (ADR-0017).
pub const TYPE_SCALE_CONSTRAINT: &str = "scale.type";

pub use text::{BREAK_RULE, CHAR_RULE};

/// Id of the planned type scale.
pub const TYPE_SCALE_ID: &str = "type";
/// Id of the planned spacing scale.
pub const SPACING_ID: &str = "space";
/// Id of the planned vertical rhythm.
pub const RHYTHM_ID: &str = "rhythm";
/// Id of the planned harmonization.
pub const HARMONIZATION_ID: &str = "harmonization";
/// Ids a space entry cannot take, because a planned primitive has them.
pub const RESERVED_SYSTEM_IDS: &[&str] = &[TYPE_SCALE_ID, SPACING_ID, RHYTHM_ID, HARMONIZATION_ID];

/// The font size token of a role.
pub fn font_size_token(role: &str) -> String {
    format!("font.size.{role}")
}

/// The token of a role's size for the harmonization's secondary script (ADR-0017 §8). Its own
/// group, `font.harmonized-size`, so that no path is both a token and a group (`font.size.body`
/// is a token).
pub fn harmonized_size_token(role: &str) -> String {
    format!("font.harmonized-size.{role}")
}

/// The line height token of a role.
pub fn line_height_token(role: &str) -> String {
    format!("line-height.{role}")
}

/// The font family token of a font.
pub fn font_family_token(font: &str) -> String {
    format!("font.family.{font}")
}

/// Format tag of a plan report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum PlanFormat {
    /// Plan report format, major version 0, minor version 1 (ADR-0016).
    #[serde(rename = "tastir.plan/0.1")]
    V0_1,
}

/// What `plan` returns: the planned contract, the feasibility of the constraints, and what it
/// did not plan, each with its reason.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanReport {
    /// Format tag.
    pub format: PlanFormat,
    /// The intent planned.
    pub intent: DocumentRef,
    /// The profile it was planned under.
    pub profile: DocumentRef,
    /// The program that planned.
    pub engine: EngineInfo,
    /// The planned contract (format 0.4): every value `planned`, with a derivation whose every
    /// input says where it was declared.
    pub contract: Contract,
    /// The feasibility of each constraint (and of each declared grid), per subject.
    #[serde(default)]
    pub feasibility: Vec<FeasibilityItem>,
    /// What was asked for, or needed by a profile rule, and not planned, with the reason.
    #[serde(default)]
    pub unplanned: Vec<Unplanned>,
    /// Counts. Must agree with the lists and the contract (checked by validation).
    pub summary: PlanSummary,
}

/// The feasibility of a constraint on one subject, in three states, like a finding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FeasibilityItem {
    /// The constraint's id (`grid.<entry>` for the implicit consistency of a declared grid).
    pub constraint: String,
    /// What it was decided for: a role, or a space entry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// The verdict.
    pub status: Feasibility,
    /// Why, for `infeasible` and `abstain`. Absent for `feasible`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<FeasibilityReason>,
    /// The method that decided it, or that will (for `method-pending`).
    pub method: String,
    /// Where the constraint was declared.
    pub about: InputSource,
    /// The value compared, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Quantity>,
    /// The limit it was compared with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<Quantity>,
    /// Human explanation.
    pub detail: String,
}

/// The verdict of a feasibility item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Feasibility {
    /// The planned system satisfies the constraint.
    Feasible,
    /// It cannot: the declared inputs contradict the constraint. The intent says so, and why.
    Infeasible,
    /// Not decided, with a reason: a method this version lacks, a missing input, a unit that
    /// cannot be converted. Never a silent pass.
    Abstain,
}

/// Why a feasibility item is not `feasible`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FeasibilityReason {
    /// Infeasible: a value is below the declared minimum.
    BelowMinimum,
    /// Infeasible: a length is not a whole multiple of the rhythm step.
    NotAMultiple,
    /// Infeasible: a grid length is not a whole number.
    NotAnInteger,
    /// Infeasible: margins, columns and gutters do not add up to the container.
    DoesNotAddUp,
    /// Infeasible: a value is above the declared maximum (an estimated line count above
    /// `max-lines`, a scale step above the scale's last). Added by PP.2 (ADR-0017).
    AboveMaximum,
    /// Infeasible: rounding makes a step of the scale equal to the step beside it, so two levels
    /// of the hierarchy get one size. Added by PP.2 (ADR-0017).
    NotDistinct,
    /// Abstain: deciding needs a method this version does not implement (named in `method`).
    MethodPending,
    /// Abstain: an input the decision needs is declared nowhere.
    InputMissing,
    /// Abstain: the value the decision concerns was not planned (`unplanned` says why).
    NotPlanned,
    /// Abstain: the values are in units that cannot be compared without an assumption (`rem`),
    /// or that this version does not convert.
    UnitNotConvertible,
    /// Abstain: a content sample the decision measures holds more than [`MAX_SAMPLE_CHARS`] code
    /// points, and was not measured. Added by MR (PR.1, ADR-0020).
    SampleTooLong,
}

impl FeasibilityReason {
    /// True for the reasons of an `infeasible` verdict, false for those of `abstain`.
    pub fn is_infeasible(self) -> bool {
        matches!(
            self,
            FeasibilityReason::BelowMinimum
                | FeasibilityReason::NotAMultiple
                | FeasibilityReason::NotAnInteger
                | FeasibilityReason::DoesNotAddUp
                | FeasibilityReason::AboveMaximum
                | FeasibilityReason::NotDistinct
        )
    }
}

/// Something `plan` did not put in the contract, and why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Unplanned {
    /// What kind of value.
    pub kind: TargetKind,
    /// Its id in the contract (the token path, the primitive id, the rule id).
    pub id: String,
    /// Why it was not planned.
    pub reason: UnplannedReason,
    /// The method that will plan it (for `method-pending`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    /// Inputs that are missing, at the place they would be declared.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<InputSource>,
    /// Human explanation.
    pub detail: String,
}

/// Kinds of planned values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum TargetKind {
    /// A design token.
    Token,
    /// A type scale.
    Scale,
    /// A spacing scale.
    Spacing,
    /// A vertical rhythm.
    Rhythm,
    /// A grid.
    Grid,
    /// A harmonization.
    Harmonization,
    /// A rule.
    Rule,
}

/// Why a value was not planned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum UnplannedReason {
    /// It needs a computation this version does not implement (named in `method`).
    MethodPending,
    /// An input it needs is declared nowhere (listed in `missing`).
    InputMissing,
    /// It refers to a value that was not planned.
    DependsOnUnplanned,
    /// Its declared lengths are not in the unit the plan needs; converting is a computation.
    UnitMismatch,
    /// Its declared inputs contradict each other (the feasibility list says how).
    Infeasible,
    /// A content sample it is measured on holds more than [`MAX_SAMPLE_CHARS`] code points, and
    /// was not measured (named in `missing`). Added by MR (PR.1, ADR-0020).
    SampleTooLong,
}

/// Counts of a plan report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanSummary {
    /// Values in the contract (tokens, system primitives, rules).
    pub planned: u32,
    /// Entries of `unplanned`.
    pub unplanned: u32,
    /// Feasibility items by verdict.
    pub feasible: u32,
    /// Feasibility items by verdict.
    pub infeasible: u32,
    /// Feasibility items by verdict.
    pub abstain: u32,
}

impl PlanReport {
    /// The summary the lists and the contract imply.
    pub fn computed_summary(&self) -> PlanSummary {
        let count = |s: Feasibility| self.feasibility.iter().filter(|f| f.status == s).count();
        PlanSummary {
            planned: audit::planned_values(&self.contract) as u32,
            unplanned: self.unplanned.len() as u32,
            feasible: count(Feasibility::Feasible) as u32,
            infeasible: count(Feasibility::Infeasible) as u32,
            abstain: count(Feasibility::Abstain) as u32,
        }
    }
}

/// Fonts loaded by the surface, by the intent's font id. Methods that measure ink (PP.2) read
/// them; a font that is absent makes those methods abstain, it is never guessed.
#[derive(Debug, Clone, Default)]
pub struct FontSet {
    fonts: BTreeMap<String, Font>,
}

impl FontSet {
    /// An empty set.
    pub fn new() -> Self {
        FontSet::default()
    }

    /// Add the font of the intent's font `id`.
    pub fn insert(&mut self, id: impl Into<String>, font: Font) {
        self.fonts.insert(id.into(), font);
    }

    /// The font of the intent's font `id`, if it was loaded.
    pub fn get(&self, id: &str) -> Option<&Font> {
        self.fonts.get(id)
    }

    /// Ids of the loaded fonts.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.fonts.keys().map(String::as_str)
    }
}

/// Why `plan` refused.
#[derive(Debug, Clone, PartialEq)]
pub enum PlanError {
    /// The intent or the profile is not valid (each issue with its document: `intent` or
    /// `profile`), or they do not fit together (a preset the profile lacks).
    Invalid(Vec<(&'static str, Issue)>),
    /// The intent names another profile than the one given.
    ProfileMismatch {
        /// What the intent names.
        intent: ProfileRef,
        /// What was given.
        given: ProfileRef,
    },
    /// The planned contract failed its own validation: a defect of `plan`, reported, not hidden.
    Internal(Vec<Issue>),
}

impl std::fmt::Display for PlanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlanError::Invalid(issues) => {
                write!(f, "the intent or profile is not valid:")?;
                for (doc, i) in issues {
                    write!(f, "\n  {doc}: {i}")?;
                }
                Ok(())
            }
            PlanError::ProfileMismatch { intent, given } => write!(
                f,
                "the intent is planned under profile `{}@{}`, but `{}@{}` was given",
                intent.id, intent.version, given.id, given.version
            ),
            PlanError::Internal(issues) => {
                write!(f, "internal error: the planned contract is not valid:")?;
                for i in issues {
                    write!(f, "\n  {i}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for PlanError {}

/// Plan a contract from an intent under a profile, with the fonts the surface loaded.
///
/// Deterministic: the same documents give the same report, byte for byte once serialized, on
/// every surface. The documents in the report's `intent` and `profile` references are left for
/// the surface to fill (it knows where they were read from). `intent_sha256` is the SHA-256 of the
/// exact bytes the intent was read from, which the contract's `intent` reference records: the
/// caller gives it, or `None` when it holds no original bytes (an intent handed over as an
/// already-parsed object). It is never computed here from a re-serialization.
pub fn plan(
    intent: &Intent,
    profile: &Profile,
    fonts: &FontSet,
    intent_sha256: Option<&str>,
) -> Result<PlanReport, PlanError> {
    let mut problems: Vec<(&'static str, Issue)> = Vec::new();
    problems.extend(
        crate::validate::intent(intent)
            .into_iter()
            .map(|i| ("intent", i)),
    );
    problems.extend(
        crate::validate::profile(profile)
            .into_iter()
            .map(|i| ("profile", i)),
    );
    if !problems.is_empty() {
        return Err(PlanError::Invalid(problems));
    }
    let given = ProfileRef {
        id: profile.id.clone(),
        version: profile.version.clone(),
    };
    if intent.profile != given {
        return Err(PlanError::ProfileMismatch {
            intent: intent.profile.clone(),
            given,
        });
    }
    let entries = resolve::space(intent, profile).map_err(PlanError::Invalid)?;
    let ctx = resolve::Ctx {
        intent,
        profile,
        fonts,
        entries,
    };

    let mut out = out::Out::default();
    bind::fonts(&ctx, &mut out);
    // Sizes and the harmonization first, then the geometry (the rhythm), then the line heights,
    // which are snapped to the rhythm and measure each script at its harmonized size.
    typography::sizes(&ctx, &mut out);
    geometry::plan(&ctx, &mut out);
    typography::line_heights(&ctx, &mut out);
    bind::roles_and_rules(&ctx, &mut out);
    feasibility::evaluate(&ctx, &mut out);

    let contract = Contract {
        format: ContractFormat::V0_4,
        id: Some(intent.id.clone()),
        description: intent.description.clone(),
        profile: Some(given),
        intent: Some(IntentRef {
            id: intent.id.clone(),
            sha256: intent_sha256.map(str::to_owned),
        }),
        tokens: out.tokens,
        system: out.system,
        roles: out.roles,
        rules: out.rules,
        exceptions: Vec::new(),
        derivations: out.derivations,
    };
    let mut issues = crate::validate::contract(&contract);
    issues.extend(audit(&contract));
    if !issues.is_empty() {
        return Err(PlanError::Internal(issues));
    }
    let mut report = PlanReport {
        format: PlanFormat::V0_1,
        intent: DocumentRef {
            uri: None,
            sha256: None,
        },
        profile: DocumentRef {
            uri: None,
            sha256: None,
        },
        engine: EngineInfo {
            name: "tastir".into(),
            version: env!("CARGO_PKG_VERSION").into(),
        },
        contract,
        feasibility: out.feasibility,
        unplanned: out.unplanned,
        summary: PlanSummary::default(),
    };
    report.summary = report.computed_summary();
    Ok(report)
}

/// Inches per unit, for the units that convert without an assumption (CSS Values 4: 1in = 96px
/// = 72pt = 25.4mm).
pub(crate) fn per_inch(unit: crate::common::Unit) -> Option<f64> {
    use crate::common::Unit;
    match unit {
        Unit::CssPx => Some(96.0),
        Unit::Pt => Some(72.0),
        Unit::Mm => Some(25.4),
        _ => None,
    }
}

/// `value` in `from`, expressed in `to`; the same unit returns the value untouched. `None` when
/// one of them is not a length that converts without an assumption.
pub(crate) fn convert(
    value: f64,
    from: crate::common::Unit,
    to: crate::common::Unit,
) -> Option<f64> {
    if from == to {
        return Some(value);
    }
    Some(value * per_inch(to)? / per_inch(from)?)
}

/// A unit as the formats write it (`css-px`), for human messages.
pub(crate) fn unit_name(u: crate::common::Unit) -> String {
    serde_json::to_value(u)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// True when the provenance is `planned` (what [`audit`] requires of every value).
fn is_planned(origin: Origin) -> bool {
    origin == Origin::Planned
}
