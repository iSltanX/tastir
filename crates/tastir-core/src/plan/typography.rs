//! The typographic system: the type scale, the font size and line height of each role, and the
//! harmonization between scripts (ADR-0017).
//!
//! - [`TYPE_SCALE_ROLE_SIZE`]: a role set at a step of the type scale takes the scale's value at
//!   that step, computed and rounded exactly as `check` computes the scale (repeated
//!   multiplication from step 0, then the scale's declared rounding), so the size is one `check`
//!   accepts. The rounding is aware of the other steps: a step that rounds to the size of the step
//!   beside it is not planned, and the implicit item [`TYPE_SCALE_CONSTRAINT`] says why
//!   (`not-distinct`). A variable font with an `opsz` axis is recorded at the optical size the
//!   role's size gives it.
//! - [`LINE_HEIGHT_SAFE`]: the least line height at which no two lines of the role's text can
//!   collide, whatever words they hold: the highest ink above the baseline plus the deepest ink
//!   below it, over every glyph of the `corpus-ink/v1` corpora of the role's scripts and of its
//!   samples, each run in the font and at the size of its script (the harmonized size for the
//!   secondary script), plus the declared clearance; then rounded up to a whole number of rhythm
//!   steps when a rhythm is planned.
//! - [`HARMONIZATION_INK`]: the factor (secondary size per unit of primary size) that gives the
//!   two scripts the same value of the declared ink measure. The target is the user's: there is
//!   no default, and the factor is not a recommendation.
//! - [`HARMONIZED_SIZE`] (ADR-0017 §8): when a harmonization is planned, each role that has a
//!   size gets the size of the secondary script as its own token, [`harmonized_size_token`]: the
//!   role's size times the factor, the very number the line heights and the estimates are measured
//!   at. Not rounded: the scale's rounding is declared for its steps, and this is not one; a page
//!   that rounds it by hand stays within the size rule's tolerance.

use std::collections::BTreeMap;

use crate::common::{DerivationId, SystemId, Unit};
use crate::contract::{
    Dimension, Fact, Harmonization, HarmonizationTarget, InputSource, Rounding, RoundingMode,
    Scale, ScaleDefinition, TastirTokenExtension, Token, TokenExtensions, TokenType, TokenUnit,
    TokenValue,
};
use crate::intent::{HarmonizationCorpus, IntentRole};
use crate::typeset::metrics::{ARABIC_BODY_METHOD, X_HEIGHT_METHOD, arabic_body, x_height};

use super::out::{Input, Out};
use super::resolve::{self, Ctx};
use super::text::{self, Text};
use super::{
    Feasibility, FeasibilityItem, FeasibilityReason, HARMONIZATION_ID, HARMONIZATION_INK,
    HARMONIZED_SIZE, LINE_HEIGHT_SAFE, PASSTHROUGH, RHYTHM_ID, TYPE_SCALE_CONSTRAINT,
    TYPE_SCALE_ID, TYPE_SCALE_ROLE_SIZE, TargetKind, UnplannedReason, font_size_token,
    harmonized_size_token, line_height_token,
};
use crate::common::Quantity;

/// The sizes: the type scale, each role's font size, and the harmonization.
pub(super) fn sizes(ctx: &Ctx<'_>, out: &mut Out) {
    type_scale(ctx, out);
    // The harmonization first: it measures the fonts at one em, and the optical sizes of a role's
    // secondary script follow its harmonized size.
    harmonization(ctx, out);
    for (i, role) in ctx.intent.roles.iter().enumerate() {
        role_size(ctx, i, role, out);
    }
    for (i, role) in ctx.intent.roles.iter().enumerate() {
        harmonized_size(ctx, i, role, out);
    }
}

/// The line heights, after the rhythm is planned.
pub(super) fn line_heights(ctx: &Ctx<'_>, out: &mut Out) {
    for (i, role) in ctx.intent.roles.iter().enumerate() {
        role_line_height(ctx, i, role, out);
    }
}

/// A dimension token with its provenance.
pub(super) fn dimension_token(value: Dimension, provenance: crate::common::Provenance) -> Token {
    Token {
        token_type: TokenType::Dimension,
        value: TokenValue::Dimension(value),
        description: None,
        extensions: Some(TokenExtensions {
            tastir: Some(TastirTokenExtension { provenance }),
            other: Default::default(),
        }),
    }
}

/// The contract unit of a token unit, when there is one (`rem` has none: it needs a root size).
pub(super) fn token_unit(unit: TokenUnit) -> Option<Unit> {
    match unit {
        TokenUnit::Px => Some(Unit::CssPx),
        TokenUnit::Pt => Some(Unit::Pt),
        TokenUnit::Mm => Some(Unit::Mm),
        TokenUnit::Rem => None,
    }
}

/// The token unit of a contract unit, for the lengths a token can hold.
pub(super) fn unit_token(unit: Unit) -> Option<TokenUnit> {
    match unit {
        Unit::CssPx => Some(TokenUnit::Px),
        Unit::Pt => Some(TokenUnit::Pt),
        Unit::Mm => Some(TokenUnit::Mm),
        _ => None,
    }
}

/// The values of a scale after its rounding, as `check` computes them (repeated multiplication
/// from step 0, no `pow`, so every build gives the same bits), with the step of each value. The
/// same arithmetic as `check::values::scale_values`, written again here because planning does not
/// import `check`; a test keeps the two equal.
pub(crate) fn scale_steps(
    definition: &ScaleDefinition,
    rounding: Option<&Rounding>,
) -> Vec<(i32, f64, f64)> {
    let raw: Vec<(i32, f64)> = match definition {
        ScaleDefinition::Explicit { values } => values
            .iter()
            .enumerate()
            .map(|(k, v)| (k as i32, *v))
            .collect(),
        ScaleDefinition::Modular {
            base,
            ratio,
            min_step,
            max_step,
        } => {
            // One pass each way from step 0, each step from the one before it.
            let mut out = Vec::new();
            let mut v = *base;
            for k in (*min_step..0).rev() {
                v /= ratio;
                if k <= *max_step {
                    out.push((k, v));
                }
            }
            out.reverse();
            let mut v = *base;
            for k in 0..=*max_step {
                if k > 0 {
                    v *= ratio;
                }
                if k >= *min_step {
                    out.push((k, v));
                }
            }
            out
        }
    };
    raw.into_iter()
        .map(|(k, v)| {
            let r = match rounding {
                Some(r) if r.step > 0.0 => {
                    let q = v / r.step;
                    let n = match r.mode {
                        RoundingMode::Nearest => (q + 0.5).floor(),
                        RoundingMode::Floor => q.floor(),
                        RoundingMode::Ceil => q.ceil(),
                    };
                    n * r.step
                }
                _ => v,
            };
            (k, v, r)
        })
        .collect()
}

fn type_scale(ctx: &Ctx<'_>, out: &mut Out) {
    let Some((g, level)) = resolve::group(ctx, "type_scale", |c| c.type_scale.as_ref()) else {
        return;
    };
    match (g.unit, &g.definition) {
        (Some(unit), Some(definition)) => {
            let mut inputs = vec![
                Input::new("unit", unit, level.field("unit")),
                Input::new("definition", definition, level.field("definition")),
            ];
            if let Some(r) = &g.rounding {
                inputs.push(Input::new("rounding", r, level.field("rounding")));
            }
            let provenance = out.derive(format!("scale.{TYPE_SCALE_ID}"), PASSTHROUGH, inputs);
            out.system.scales.push(Scale {
                id: SystemId(TYPE_SCALE_ID.into()),
                unit,
                definition: definition.clone(),
                rounding: g.rounding,
                provenance,
            });
        }
        _ => {
            let mut missing = Vec::new();
            if g.unit.is_none() {
                missing.push(level.field("unit"));
            }
            if g.definition.is_none() {
                missing.push(level.field("definition"));
            }
            out.unplanned(
                TargetKind::Scale,
                TYPE_SCALE_ID,
                UnplannedReason::InputMissing,
                None,
                missing,
                "a type scale needs a unit and a definition: explicit values, or a base, a ratio and the steps",
            );
        }
    }
}

/// An item of the implicit feasibility of the type scale.
fn scale_item(
    out: &mut Out,
    role: &str,
    reason: FeasibilityReason,
    values: (Option<Quantity>, Option<Quantity>),
    detail: String,
) {
    out.feasibility.push(FeasibilityItem {
        constraint: TYPE_SCALE_CONSTRAINT.to_owned(),
        subject: Some(role.to_owned()),
        status: Feasibility::Infeasible,
        reason: Some(reason),
        method: TYPE_SCALE_ROLE_SIZE.to_owned(),
        about: InputSource::Derivation(DerivationId(format!("scale.{TYPE_SCALE_ID}"))),
        value: values.0,
        limit: values.1,
        detail,
    });
}

/// Where a scale was declared, when it was not planned: in `unplanned`, or nowhere.
fn scale_absence(out: &Out) -> (UnplannedReason, Vec<InputSource>) {
    if out
        .unplanned
        .iter()
        .any(|u| u.kind == TargetKind::Scale && u.id == TYPE_SCALE_ID)
    {
        (UnplannedReason::DependsOnUnplanned, Vec::new())
    } else {
        (
            UnplannedReason::InputMissing,
            vec![InputSource::Intent("/choices/type_scale".into())],
        )
    }
}

fn role_size(ctx: &Ctx<'_>, i: usize, role: &IntentRole, out: &mut Out) {
    let p = format!("/roles/{i}");
    let size = font_size_token(role.id.as_str());
    if let Some(d) = role.font_size {
        let provenance = out.derive(
            format!("token.{size}"),
            PASSTHROUGH,
            vec![Input::new(
                "value",
                d,
                InputSource::Intent(format!("{p}/font_size")),
            )],
        );
        out.tokens.insert(size, dimension_token(d, provenance));
        return;
    }
    let Some(step) = role.type_step else {
        return;
    };
    let Some(scale) = out
        .system
        .scales
        .iter()
        .find(|s| s.id.as_str() == TYPE_SCALE_ID)
        .cloned()
    else {
        let (reason, missing) = scale_absence(out);
        out.unplanned(
            TargetKind::Token,
            size,
            reason,
            None,
            missing,
            "the role is set at a step of the type scale, and no type scale was planned",
        );
        return;
    };
    let Some(unit) = unit_token(scale.unit) else {
        out.unplanned(
            TargetKind::Token,
            size,
            UnplannedReason::UnitMismatch,
            None,
            Vec::new(),
            "the type scale is not in a length a font size token holds (px, pt or mm)",
        );
        return;
    };
    let steps = scale_steps(&scale.definition, scale.rounding.as_ref());
    let q = |v: f64| {
        Some(Quantity {
            value: v,
            unit: Unit::Ratio,
        })
    };
    let first = steps.first().map(|s| s.0);
    let last = steps.last().map(|s| s.0);
    let Some(at) = steps.iter().position(|s| s.0 == step) else {
        let (reason, limit, side) = match (first, last) {
            (Some(f), _) if step < f => (FeasibilityReason::BelowMinimum, f, "first"),
            (_, Some(l)) => (FeasibilityReason::AboveMaximum, l, "last"),
            _ => (FeasibilityReason::AboveMaximum, 0, "last"),
        };
        scale_item(
            out,
            role.id.as_str(),
            reason,
            (q(f64::from(step)), q(f64::from(limit))),
            format!("step {step} is outside the type scale, whose {side} step is {limit}"),
        );
        out.unplanned(
            TargetKind::Token,
            size,
            UnplannedReason::Infeasible,
            None,
            Vec::new(),
            format!("step {step} is not a step of the type scale"),
        );
        return;
    };
    let (_, raw, value) = steps[at];
    if !(value.is_finite() && value > 0.0) {
        scale_item(
            out,
            role.id.as_str(),
            if value.is_finite() {
                FeasibilityReason::BelowMinimum
            } else {
                FeasibilityReason::AboveMaximum
            },
            (
                value.is_finite().then_some(Quantity {
                    value,
                    unit: scale.unit,
                }),
                None,
            ),
            format!("step {step} of the type scale is {value}, not a positive size"),
        );
        out.unplanned(
            TargetKind::Token,
            size,
            UnplannedReason::Infeasible,
            None,
            Vec::new(),
            format!("step {step} of the type scale is not a positive finite size"),
        );
        return;
    }
    let neighbour = [at.checked_sub(1), Some(at + 1)]
        .into_iter()
        .flatten()
        .filter_map(|j| steps.get(j))
        .find(|s| text::same(s.2, value));
    let length = |v: f64| {
        Some(Quantity {
            value: v,
            unit: scale.unit,
        })
    };
    if let Some(&(k, _, v)) = neighbour {
        scale_item(
            out,
            role.id.as_str(),
            FeasibilityReason::NotDistinct,
            (length(value), length(v)),
            format!(
                "after rounding, step {step} and step {k} of the type scale are both {value} {}: the hierarchy has one size for two levels",
                super::unit_name(scale.unit)
            ),
        );
        out.unplanned(
            TargetKind::Token,
            size,
            UnplannedReason::Infeasible,
            None,
            Vec::new(),
            format!("rounding makes step {step} the same size as step {k}"),
        );
        return;
    }
    let provenance = out.derive(
        format!("token.{size}"),
        TYPE_SCALE_ROLE_SIZE,
        vec![
            Input::new(
                "type_step",
                step,
                InputSource::Intent(format!("{p}/type_step")),
            ),
            Input::new(
                "scale",
                TYPE_SCALE_ID,
                InputSource::Derivation(DerivationId(format!("scale.{TYPE_SCALE_ID}"))),
            ),
        ],
    );
    // The optical size each variable font of the role takes at this size.
    let scripts = text::role_scripts(ctx, role.id.as_str());
    let factors = factors(ctx, out, &scripts).map(|f| f.0).unwrap_or_default();
    let facts = match text::setting(ctx, &scripts, value, scale.unit, &factors) {
        Ok((_, facts)) => facts,
        Err(_) => Vec::new(),
    };
    let rounding = match scale.rounding {
        Some(r) if r.step > 0.0 => format!("rounded to {value}"),
        _ => "not rounded (the scale declares no rounding)".to_owned(),
    };
    out.annotate(
        &provenance,
        facts,
        Some(format!(
            "step {step} of the type scale is {raw} {u} before rounding, {rounding}; the steps beside it stay distinct",
            u = super::unit_name(scale.unit)
        )),
    );
    out.tokens
        .insert(size, dimension_token(Dimension { value, unit }, provenance));
}

/// A role's size for the harmonization's secondary script (see the module documentation). Every
/// role that has a size gets one when a harmonization is planned, whatever scripts its samples
/// write: which text goes where is composition, which planning does not know.
fn harmonized_size(ctx: &Ctx<'_>, i: usize, role: &IntentRole, out: &mut Out) {
    if role.font_size.is_none() && role.type_step.is_none() {
        return;
    }
    let path = harmonized_size_token(role.id.as_str());
    let Some(h) = out.system.harmonizations.first().cloned() else {
        if resolve::group(ctx, "harmonization", |c| c.harmonization.as_ref()).is_some() {
            out.unplanned(
                TargetKind::Token,
                path,
                UnplannedReason::DependsOnUnplanned,
                None,
                Vec::new(),
                "the harmonization is declared and was not planned (`unplanned` says why)",
            );
        }
        return;
    };
    let Some((size, size_from)) = role_size_of(out, i, role) else {
        out.unplanned(
            TargetKind::Token,
            path,
            UnplannedReason::DependsOnUnplanned,
            None,
            Vec::new(),
            "the role's font size was not planned",
        );
        return;
    };
    // The same product `text::setting` sets the secondary script at, bit for bit.
    let value = size.value * h.factor;
    if !(value.is_finite() && value > 0.0) {
        out.unplanned(
            TargetKind::Token,
            path,
            UnplannedReason::Infeasible,
            None,
            Vec::new(),
            format!(
                "{} times the factor {} is not a positive finite size",
                size.value, h.factor
            ),
        );
        return;
    }
    let from = InputSource::Derivation(DerivationId(format!("harmonization.{HARMONIZATION_ID}")));
    let provenance = out.derive(
        format!("token.{path}"),
        HARMONIZED_SIZE,
        vec![
            Input::new("font_size", size, size_from),
            Input::new("factor", h.factor, from.clone()),
            Input::new("secondary_script", &h.secondary_script, from),
        ],
    );
    let unit = serde_json::to_value(size.unit)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default();
    out.annotate(
        &provenance,
        Vec::new(),
        Some(format!(
            "the size of `{}` text in the role: {} {unit} × {} = {value} {unit}; not rounded, because the type scale's rounding is declared for its steps and this size is not one",
            h.secondary_script, size.value, h.factor
        )),
    );
    out.tokens.insert(
        path,
        dimension_token(
            Dimension {
                value,
                unit: size.unit,
            },
            provenance,
        ),
    );
}

/// Why a safe line height could not be measured: the reason of the unplanned entry and of the
/// abstention, with what is missing.
pub(super) struct NoMinimum {
    pub unplanned: UnplannedReason,
    pub abstain: FeasibilityReason,
    pub missing: Vec<InputSource>,
    pub detail: String,
}

/// The least line height of a role whose ink never collides, before rounding to the rhythm.
pub(super) struct SafeMinimum {
    /// The minimum, in `unit`.
    pub value: f64,
    /// The unit of the role's size.
    pub unit: Unit,
    /// Its inputs: the size, the clearance, the harmonization, the samples.
    pub inputs: Vec<Input>,
    /// What was measured: the ink of each face, its units per em, the optical sizes.
    pub facts: Vec<Fact>,
    /// The highest ink and the deepest ink, in `unit`, and the clearance.
    pub ascent: f64,
    pub descent: f64,
    pub clearance: f64,
}

fn no_minimum(
    unplanned: UnplannedReason,
    abstain: FeasibilityReason,
    missing: Vec<InputSource>,
    detail: impl Into<String>,
) -> NoMinimum {
    NoMinimum {
        unplanned,
        abstain,
        missing,
        detail: detail.into(),
    }
}

/// The size of a role as planned (declared or from its step), with the source of that input.
pub(super) fn role_size_of(
    out: &Out,
    i: usize,
    role: &IntentRole,
) -> Option<(Dimension, InputSource)> {
    let path = font_size_token(role.id.as_str());
    let t = out.tokens.get(&path)?;
    let TokenValue::Dimension(d) = t.value else {
        return None;
    };
    let from = if role.font_size.is_some() {
        InputSource::Intent(format!("/roles/{i}/font_size"))
    } else {
        InputSource::Derivation(DerivationId(format!("token.{path}")))
    };
    Some((d, from))
}

/// The harmonization factors that apply to `scripts`: the secondary script's factor, when a
/// harmonization is planned and the role writes that script. Err when one is declared for a
/// script of the role but was not planned.
pub(super) fn factors(
    ctx: &Ctx<'_>,
    out: &Out,
    scripts: &[String],
) -> Result<(BTreeMap<String, f64>, Option<Input>), NoMinimum> {
    let mut factors = BTreeMap::new();
    if let Some(h) = out.system.harmonizations.first() {
        if scripts.contains(&h.secondary_script) {
            factors.insert(h.secondary_script.clone(), h.factor);
            return Ok((
                factors,
                Some(Input::new(
                    "harmonization",
                    HARMONIZATION_ID,
                    InputSource::Derivation(DerivationId(format!(
                        "harmonization.{HARMONIZATION_ID}"
                    ))),
                )),
            ));
        }
        return Ok((factors, None));
    }
    let declared = resolve::group(ctx, "harmonization", |c| c.harmonization.as_ref());
    if let Some((g, _)) = declared
        && g.secondary_script
            .as_ref()
            .is_some_and(|s| scripts.contains(s))
    {
        return Err(no_minimum(
            UnplannedReason::DependsOnUnplanned,
            FeasibilityReason::NotPlanned,
            Vec::new(),
            "the role writes the harmonization's secondary script, and the harmonization was not planned (`unplanned` says why)",
        ));
    }
    Ok((factors, None))
}

/// The safe minimum line height of a role (see the module documentation).
pub(super) fn safe_minimum(
    ctx: &Ctx<'_>,
    out: &Out,
    i: usize,
    role: &IntentRole,
) -> Result<SafeMinimum, NoMinimum> {
    let Some((size, size_from)) = role_size_of(out, i, role) else {
        return Err(no_minimum(
            UnplannedReason::DependsOnUnplanned,
            FeasibilityReason::NotPlanned,
            Vec::new(),
            "the role's font size was not planned",
        ));
    };
    let Some(unit) = token_unit(size.unit) else {
        return Err(no_minimum(
            UnplannedReason::UnitMismatch,
            FeasibilityReason::UnitNotConvertible,
            Vec::new(),
            "the role's size is in `rem`, which needs a root font size to compare with the ink",
        ));
    };
    let Some((g, level)) = resolve::group(ctx, "line_height", |c| c.line_height.as_ref()) else {
        return Err(no_minimum(
            UnplannedReason::InputMissing,
            FeasibilityReason::InputMissing,
            vec![InputSource::Intent("/choices/line_height/clearance".into())],
            "the clearance between the ink of two lines is declared nowhere; it is a choice, and no default is assumed",
        ));
    };
    let Some(clearance) = g.clearance else {
        return Err(no_minimum(
            UnplannedReason::InputMissing,
            FeasibilityReason::InputMissing,
            vec![level.field("clearance")],
            "the line height group declares no clearance",
        ));
    };
    let Some(clear) = super::convert(clearance.value, clearance.unit, unit) else {
        return Err(no_minimum(
            UnplannedReason::UnitMismatch,
            FeasibilityReason::UnitNotConvertible,
            Vec::new(),
            "the clearance is not in a length that converts to the role's size unit",
        ));
    };
    let scripts = text::role_scripts(ctx, role.id.as_str());
    let (factors, harmonization) = factors(ctx, out, &scripts)?;
    let (setting, mut facts) = text::setting(ctx, &scripts, size.value, unit, &factors)
        .map_err(|missing| {
            no_minimum(
                UnplannedReason::InputMissing,
                FeasibilityReason::InputMissing,
                missing,
                "the ink is measured in the fonts of the role's scripts, and one of them was not loaded",
            )
        })?;
    let samples = text::samples(ctx, role.id.as_str()).map_err(|too_long| {
        no_minimum(
            UnplannedReason::SampleTooLong,
            FeasibilityReason::SampleTooLong,
            vec![too_long.source()],
            too_long.detail(),
        )
    })?;
    let mut texts: Vec<Text<'_>> = Vec::new();
    let mut corpus_names = Vec::new();
    for s in &scripts {
        for (name, corpus) in text::corpora(ctx, s) {
            corpus_names.push(name);
            texts.extend(corpus.iter().map(|t| Text {
                text: t,
                script: s,
                lang: None,
            }));
        }
    }
    texts.extend(samples.iter().map(|(_, t)| *t));
    let ink = text::ink(&setting, &texts);
    // A face that sets less than [`MIN_COVERAGE`] of the role's texts: most of them would be drawn
    // in a font whose ink is not measured (ADR-0024).
    for face in setting.faces.values() {
        if let Some(c) = ink
            .coverage
            .get(face.id)
            .filter(|c| c.ratio() < MIN_COVERAGE)
        {
            let i = ctx
                .intent
                .fonts
                .iter()
                .position(|f| f.id == face.id)
                .unwrap_or_default();
            return Err(no_minimum(
                UnplannedReason::InputMissing,
                FeasibilityReason::InputMissing,
                vec![InputSource::Intent(format!("/fonts/{i}/file"))],
                format!(
                    "the font `{}` has glyphs for {} of the advance of the role's texts, less than the {MIN_COVERAGE} a line height needs; it has no glyph for {}, which a browser draws in another font whose ink is not measured (declare that font for the script)",
                    face.id,
                    c.ratio(),
                    c.describe()
                ),
            ));
        }
    }
    let (Some(ascent), Some(descent)) = (ink.ascent, ink.descent) else {
        return Err(no_minimum(
            UnplannedReason::InputMissing,
            FeasibilityReason::InputMissing,
            vec![InputSource::Intent("/content".into())],
            "no ink was measured: the role's scripts have no corpus and the role no sample, or nothing could be shaped; a line height is not guessed",
        ));
    };
    let (ascent, descent) = (ascent.max(0.0), descent.max(0.0));
    let source = |sha: &str| {
        format!(
            "sha256:{sha}; corpus-ink/v1 over {} and {} sample(s) of the role",
            if corpus_names.is_empty() {
                "no corpus".to_owned()
            } else {
                corpus_names.join(", ")
            },
            samples.len()
        )
    };
    for face in setting.faces.values() {
        if let Some((top, bottom, upem)) = ink.per_face.get(face.id) {
            let sha = face.font.sha256();
            let name = face.id;
            if facts.iter().any(|f| f.name == format!("ink_ascent.{name}")) {
                continue;
            }
            facts.push(Fact {
                name: format!("ink_ascent.{name}"),
                value: *top,
                unit: Unit::FontUnit,
                source: source(sha),
            });
            facts.push(Fact {
                name: format!("ink_descent.{name}"),
                value: *bottom,
                unit: Unit::FontUnit,
                source: source(sha),
            });
            facts.push(Fact {
                name: format!("units_per_em.{name}"),
                value: f64::from(*upem),
                unit: Unit::FontUnit,
                source: format!("sha256:{sha}; head.unitsPerEm"),
            });
            if let Some(c) = ink.coverage.get(face.id).filter(|c| !c.is_complete()) {
                facts.push(coverage_fact(format!("coverage.{name}"), sha, c));
            }
        }
    }
    let mut inputs = vec![
        Input::new("font_size", size, size_from),
        Input::new("clearance", clearance, level.field("clearance")),
    ];
    inputs.extend(harmonization);
    for (k, t) in &samples {
        inputs.push(Input::new(
            format!("sample.{k}"),
            t.text,
            InputSource::Intent(format!("/content/{k}/text")),
        ));
    }
    Ok(SafeMinimum {
        value: ascent + descent + clear,
        unit,
        inputs,
        facts,
        ascent,
        descent,
        clearance: clear,
    })
}

fn role_line_height(ctx: &Ctx<'_>, i: usize, role: &IntentRole, out: &mut Out) {
    let lh = line_height_token(role.id.as_str());
    if let Some(d) = role.line_height {
        let provenance = out.derive(
            format!("token.{lh}"),
            PASSTHROUGH,
            vec![Input::new(
                "value",
                d,
                InputSource::Intent(format!("/roles/{i}/line_height")),
            )],
        );
        out.tokens.insert(lh, dimension_token(d, provenance));
        return;
    }
    if role.font_size.is_none() && role.type_step.is_none() {
        return;
    }
    let safe = match safe_minimum(ctx, out, i, role) {
        Ok(s) => s,
        Err(e) => {
            out.unplanned(
                TargetKind::Token,
                lh,
                e.unplanned,
                None,
                e.missing,
                e.detail,
            );
            return;
        }
    };
    let u = super::unit_name(safe.unit);
    let mut inputs = safe.inputs;
    // Rounded up to a whole number of rhythm steps, in the rhythm's unit, when there is one.
    let rhythm = out
        .system
        .rhythms
        .iter()
        .find(|r| r.id.as_str() == RHYTHM_ID)
        .filter(|r| r.step > 0.0 && unit_token(r.unit).is_some())
        .cloned();
    let (value, unit, note) = match rhythm
        .and_then(|r| super::convert(safe.value, safe.unit, r.unit).map(|m| (r, m)))
    {
        Some((r, m)) => {
            let n = (m / r.step).round();
            let steps = if text::same(m, n * r.step) {
                n
            } else {
                (m / r.step).ceil()
            }
            .max(1.0);
            // A step far smaller than the line height: the count of steps overflows, and a
            // number that is not finite would be written as `null`.
            if !(steps * r.step).is_finite() {
                out.unplanned(
                    TargetKind::Token,
                    lh,
                    UnplannedReason::Infeasible,
                    None,
                    Vec::new(),
                    format!(
                        "{} {u} is more steps of the rhythm ({} {}) than a number holds",
                        safe.value,
                        r.step,
                        super::unit_name(r.unit)
                    ),
                );
                return;
            }
            inputs.push(Input::new(
                "rhythm",
                RHYTHM_ID,
                InputSource::Derivation(DerivationId(format!("rhythm.{RHYTHM_ID}"))),
            ));
            (
                steps * r.step,
                r.unit,
                format!(
                    "ink {} {u} above the baseline + {} {u} below + clearance {} {u} = {} {u}, rounded up to {steps} rhythm steps of {} {}",
                    safe.ascent,
                    safe.descent,
                    safe.clearance,
                    safe.value,
                    r.step,
                    super::unit_name(r.unit)
                ),
            )
        }
        None => (
            safe.value,
            safe.unit,
            format!(
                "ink {} {u} above the baseline + {} {u} below + clearance {} {u}; no rhythm in a length unit is planned, so it is not rounded",
                safe.ascent, safe.descent, safe.clearance
            ),
        ),
    };
    let provenance = out.derive(format!("token.{lh}"), LINE_HEIGHT_SAFE, inputs);
    out.annotate(&provenance, safe.facts, Some(note));
    out.tokens.insert(
        lh,
        dimension_token(
            Dimension {
                value,
                unit: unit_token(unit).expect("a length unit"),
            },
            provenance,
        ),
    );
}

/// The least share of the measured advance a font must set itself for an ink measure of planning
/// to measure it (ADR-0024): the ink targets of a harmonization, and a role's safe line height.
/// Below it, the glyphs it lacks (left out of the measure, and drawn by a browser in another
/// font) would be most of what was asked, and the measure would describe the few letters it has,
/// not the texts. Measured coverages fall far from it on either side: text fonts at 0.87 and
/// above, fonts drawn for a logo at 0.28 and below.
pub const MIN_COVERAGE: f64 = 0.5;

/// Why an ink target was not measured in a script's font, beyond lacking what it needs.
struct Unmeasured {
    missing: Vec<InputSource>,
    detail: String,
}

/// A coverage fact (ADR-0024): the share of the measured advance the font sets itself, with the
/// characters it lacks.
fn coverage_fact(name: String, sha: &str, c: &text::Coverage) -> Fact {
    Fact {
        name,
        value: c.ratio(),
        unit: Unit::Ratio,
        source: format!(
            "sha256:{sha}; the share of the measured advance the font sets itself; it has no glyph for {}, shaped as glyph 0 (.notdef) and left out of the measure (ADR-0024)",
            c.describe()
        ),
    }
}

/// The ink measure of a script in a font for a target, in font units, with the facts it rests
/// on. `Ok(None)` when the font lacks what the measure needs; `Err` when the ink targets have no
/// text to measure, or the font sets too little of it ([`MIN_COVERAGE`]).
fn ink_measure(
    ctx: &Ctx<'_>,
    script: &str,
    (font_index, font): (usize, &crate::typeset::Font),
    target: HarmonizationTarget,
    corpus: HarmonizationCorpus,
) -> Result<Option<(f64, Vec<Fact>)>, Unmeasured> {
    let sha = font.sha256();
    let fact = |name: &str, value: f64, source: String| Fact {
        name: format!("{name}.{script}"),
        value,
        unit: Unit::FontUnit,
        source,
    };
    let upem = fact(
        "units_per_em",
        f64::from(font.units_per_em()),
        format!("sha256:{sha}; head.unitsPerEm"),
    );
    let measured = match target {
        HarmonizationTarget::XHeightToArabicBody => match script {
            "Latn" => {
                let Some(x) = x_height(font) else {
                    return Ok(None);
                };
                Some((
                    x,
                    vec![
                        fact("x_height", x, format!("sha256:{sha}; {X_HEIGHT_METHOD}")),
                        upem,
                    ],
                ))
            }
            "Arab" => {
                let Some(b) = arabic_body(font) else {
                    return Ok(None);
                };
                let h = b.top - b.bottom;
                Some((
                    h,
                    vec![
                        fact(
                            "arabic_body",
                            h,
                            format!("sha256:{sha}; {ARABIC_BODY_METHOD} (top − bottom)"),
                        ),
                        upem,
                    ],
                ))
            }
            _ => None,
        },
        HarmonizationTarget::InkHeight | HarmonizationTarget::InkArea => {
            // The texts `corpus` names (the script's corpora and every sample of the intent in its
            // languages, or the samples alone), in this font at one em, glyph 0 left out.
            let texts = harmonization_texts(ctx, script, corpus);
            if texts.is_empty() {
                return Err(Unmeasured {
                    missing: vec![InputSource::Intent("/content".into())],
                    detail: if corpus == HarmonizationCorpus::Samples {
                        format!(
                            "`corpus: samples` measures the samples alone, and the intent has no sample in a language of `{script}`"
                        )
                    } else {
                        format!(
                            "`{script}` has no test corpus in this version, and the intent has no sample in a language of it: nothing to measure"
                        )
                    },
                });
            }
            let c = coverage(font, &texts);
            if c.ratio() < MIN_COVERAGE {
                return Err(Unmeasured {
                    missing: vec![InputSource::Intent(format!("/fonts/{font_index}/file"))],
                    detail: format!(
                        "the font of `{script}` has glyphs for {} of the advance of {}, less than the {MIN_COVERAGE} a measure needs; it has no glyph for {}{}",
                        c.ratio(),
                        texts_label(ctx, script, corpus),
                        c.describe(),
                        if corpus == HarmonizationCorpus::Samples {
                            ""
                        } else {
                            "; `corpus: samples` measures the samples alone"
                        }
                    ),
                });
            }
            let covered =
                (!c.is_complete()).then(|| coverage_fact(format!("coverage.{script}"), sha, &c));
            if target == HarmonizationTarget::InkHeight {
                let Some((top, bottom)) = ink_span(font, &texts) else {
                    return Ok(None);
                };
                let source = format!(
                    "sha256:{sha}; corpus-ink/v1 over {}",
                    texts_label(ctx, script, corpus)
                );
                Some((
                    top - bottom,
                    vec![
                        fact("ink_ascent", top, source.clone()),
                        fact("ink_descent", bottom, source),
                        upem,
                    ]
                    .into_iter()
                    .chain(covered)
                    .collect(),
                ))
            } else {
                let Some((area, advance)) = ink_area(font, &texts) else {
                    return Ok(None);
                };
                let m = area / advance;
                Some((
                    m,
                    vec![fact(
                        "ink_area_per_advance",
                        m,
                        format!(
                            "sha256:{sha}; {INK_AREA_METHOD} (the area a nonzero fill paints of every shaped run, overlaps counted once, over the summed advance; the overlaps measured within {INK_AREA_TOLERANCE_PER_EM} em) over {}",
                            texts_label(ctx, script, corpus)
                        ),
                    ),
                    upem]
                    .into_iter()
                    .chain(covered)
                    .collect(),
                ))
            }
        }
    };
    Ok(measured.map(|(m, mut facts)| {
        facts.dedup_by(|a, b| a.name == b.name);
        (m, facts)
    }))
}

/// The texts of a script's ink measure: its corpora (unless `corpus` is `samples`), then the
/// intent's samples in its languages.
fn harmonization_texts<'a>(
    ctx: &'a Ctx<'_>,
    script: &'a str,
    corpus: HarmonizationCorpus,
) -> Vec<Text<'a>> {
    let mut texts: Vec<Text<'a>> = Vec::new();
    if corpus == HarmonizationCorpus::CorpusAndSamples {
        for (_, corpus) in text::corpora(ctx, script) {
            texts.extend(corpus.iter().map(|t| Text {
                text: t,
                script,
                lang: None,
            }));
        }
    }
    for c in &ctx.intent.content {
        if text::script_of_lang(ctx, &c.lang) == Some(script) {
            texts.push(Text {
                text: &c.text,
                script,
                lang: Some(&c.lang),
            });
        }
    }
    texts
}

fn texts_label(ctx: &Ctx<'_>, script: &str, corpus: HarmonizationCorpus) -> String {
    let names: Vec<&str> = text::corpora(ctx, script).iter().map(|c| c.0).collect();
    let samples = ctx
        .intent
        .content
        .iter()
        .filter(|c| text::script_of_lang(ctx, &c.lang) == Some(script))
        .count();
    if corpus == HarmonizationCorpus::Samples {
        return format!("{samples} sample(s) of the intent alone (corpus: samples)");
    }
    format!(
        "{} and {samples} sample(s) of the intent",
        if names.is_empty() {
            "no corpus".to_owned()
        } else {
            names.join(", ")
        }
    )
}

/// Every run of the texts, shaped in `font` (each text itemised, each run with its script,
/// direction and the text's language).
fn shaped_runs(font: &crate::typeset::Font, texts: &[Text<'_>]) -> Vec<crate::typeset::ShapedRun> {
    let mut runs = Vec::new();
    for t in texts {
        for seg in crate::typeset::segment(t.text, None) {
            let props = crate::typeset::RunProps {
                direction: Some(seg.direction),
                script: Some(seg.script.clone()),
                language: t.lang.map(str::to_owned),
            };
            if let Ok(run) = crate::typeset::shape(font, t.text, seg.range, &props) {
                runs.push(run);
            }
        }
    }
    runs
}

/// The highest and lowest ink over the texts in `font`, in font units, glyph 0 (`.notdef`) left
/// out (ADR-0024).
fn ink_span(font: &crate::typeset::Font, texts: &[Text<'_>]) -> Option<(f64, f64)> {
    let lookup = font.glyphs();
    let mut span: Option<(f64, f64)> = None;
    for run in shaped_runs(font, texts) {
        for g in run.glyphs.iter().filter(|g| g.glyph_id != 0) {
            if let Some(r) = lookup.ink(g.glyph_id).ink() {
                let dy = f64::from(g.y_offset);
                let (t, b) = (r.y1 + dy, r.y0 + dy);
                span = Some(span.map_or((t, b), |(st, sb)| (st.max(t), sb.min(b))));
            }
        }
    }
    span
}

/// Method of the `ink-area` measure (ADR-0024, which replaces `ink-area/v1` of ADR-0017 §3).
pub const INK_AREA_METHOD: &str = "ink-area/v2";

/// The tolerance of the flattening that measures the ink `ink-area/v2` would count more than
/// once, per unit of the em (ADR-0024): 0.01 font units in a font of 1000 units per em.
pub const INK_AREA_TOLERANCE_PER_EM: f64 = 1e-5;

/// A glyph's outline in font units, its exact signed area and its control box.
struct Outline {
    path: kurbo::BezPath,
    area: f64,
    control: kurbo::Rect,
}

fn outline(lookup: &crate::typeset::font::Glyphs<'_>, glyph_id: u32) -> Option<Outline> {
    let path = lookup.path(glyph_id).ok()??;
    let mut control: Option<kurbo::Rect> = None;
    let mut add = |p: kurbo::Point| {
        control = Some(control.map_or(kurbo::Rect::from_points(p, p), |r| r.union_pt(p)));
    };
    for el in path.elements() {
        match *el {
            kurbo::PathEl::MoveTo(p) | kurbo::PathEl::LineTo(p) => add(p),
            kurbo::PathEl::QuadTo(a, p) => {
                add(a);
                add(p);
            }
            kurbo::PathEl::CurveTo(a, b, p) => {
                add(a);
                add(b);
                add(p);
            }
            kurbo::PathEl::ClosePath => {}
        }
    }
    let control = control?;
    let area = crate::geom::moments::path_moments(&path).area;
    Some(Outline {
        path,
        area,
        control,
    })
}

/// The ink clusters of a run: glyphs whose control boxes, at their positions, overlap (with a
/// positive area), joined transitively. Their outlines can overlap only within a cluster, since
/// every outline lies in its control box. A cluster id per glyph, numbered in the order of the
/// clusters' first glyphs.
fn ink_clusters(boxes: &[kurbo::Rect]) -> Vec<usize> {
    let n = boxes.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| boxes[a].x0.total_cmp(&boxes[b].x0).then(a.cmp(&b)));
    let mut active: Vec<usize> = Vec::new();
    for &i in &order {
        let b = boxes[i];
        active.retain(|&j| boxes[j].x1 > b.x0);
        for &j in &active {
            let a = boxes[j];
            if a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1 {
                let (ri, rj) = (root(&mut parent, i), root(&mut parent, j));
                if ri != rj {
                    parent[ri.max(rj)] = ri.min(rj);
                }
            }
        }
        active.push(i);
    }
    let mut id = vec![usize::MAX; n];
    let mut ids = Vec::with_capacity(n);
    let mut next = 0;
    for i in 0..n {
        let r = root(&mut parent, i);
        if id[r] == usize::MAX {
            id[r] = next;
            next += 1;
        }
        ids.push(id[r]);
    }
    ids
}

/// `ink-area/v2` (ADR-0024): the area a nonzero fill paints of every shaped run over the texts,
/// overlaps counted once, and their summed advance, in font units. Glyph 0 (`.notdef`), a
/// character the font has no glyph for, is left out of both.
///
/// Each run's glyphs are placed at their pen positions and offsets, and grouped into ink
/// clusters. A cluster paints its outlines' exact signed area, oriented, less the ink counted
/// more than once ([`crate::geom::coverage`]), measured on the outlines flattened within
/// [`INK_AREA_TOLERANCE_PER_EM`] of the em. The areas are summed glyph by glyph in run order, and
/// each cluster's excess is subtracted after its run, so a text whose ink never overlaps measures
/// exactly what `ink-area/v1` measured. A cluster is flattened at its first glyph's origin, and
/// its excess is reused for every cluster of the same glyphs at the same relative positions.
fn ink_area(font: &crate::typeset::Font, texts: &[Text<'_>]) -> Option<(f64, f64)> {
    use std::collections::HashMap;
    let lookup = font.glyphs();
    let tolerance = f64::from(font.units_per_em()) * INK_AREA_TOLERANCE_PER_EM;
    let mut outlines: HashMap<u32, Option<Outline>> = HashMap::new();
    let mut excesses: HashMap<Vec<(u32, i64, i64)>, f64> = HashMap::new();
    let (mut area, mut advance) = (0.0, 0.0);
    for run in shaped_runs(font, texts) {
        // Glyph 0 (`.notdef`) is left out, its advance with it (ADR-0024); the pen still moves
        // past it, so the glyphs after it keep their positions.
        let missing: i64 = run
            .glyphs
            .iter()
            .filter(|g| g.glyph_id == 0)
            .map(|g| i64::from(g.x_advance))
            .sum();
        advance += (run.advance - missing) as f64;
        // The glyphs that have an outline, at their positions (font units, integers).
        let mut placed: Vec<(u32, i64, i64)> = Vec::new();
        let mut pen: i64 = 0;
        for g in &run.glyphs {
            if g.glyph_id == 0 {
                pen += i64::from(g.x_advance);
                continue;
            }
            let o = outlines
                .entry(g.glyph_id)
                .or_insert_with(|| outline(&lookup, g.glyph_id));
            if o.is_some() {
                placed.push((
                    g.glyph_id,
                    pen + i64::from(g.x_offset),
                    i64::from(g.y_offset),
                ));
            }
            pen += i64::from(g.x_advance);
        }
        let get = |g: u32| outlines[&g].as_ref().expect("placed glyphs have outlines");
        let boxes: Vec<kurbo::Rect> = placed
            .iter()
            .map(|&(g, x, y)| get(g).control + kurbo::Vec2::new(x as f64, y as f64))
            .collect();
        let cluster = ink_clusters(&boxes);
        let count = cluster.iter().max().map_or(0, |m| m + 1);
        let mut signed = vec![0.0; count];
        for (&(g, _, _), &c) in placed.iter().zip(&cluster) {
            signed[c] += get(g).area;
        }
        let orientation: Vec<i32> = signed
            .iter()
            .map(|&a| if a >= 0.0 { 1 } else { -1 })
            .collect();
        for (&(g, _, _), &c) in placed.iter().zip(&cluster) {
            area += f64::from(orientation[c]) * get(g).area;
        }
        let mut members: Vec<Vec<(u32, i64, i64)>> = vec![Vec::new(); count];
        for (&p, &c) in placed.iter().zip(&cluster) {
            members[c].push(p);
        }
        for (c, glyphs) in members.into_iter().enumerate() {
            let (_, x0, y0) = glyphs[0];
            let key: Vec<(u32, i64, i64)> = glyphs
                .iter()
                .map(|&(g, x, y)| (g, x - x0, y - y0))
                .collect();
            if let Some(e) = excesses.get(&key) {
                area -= e;
                continue;
            }
            let mut edges = Vec::new();
            for &(g, x, y) in &key {
                crate::geom::coverage::flatten(
                    &get(g).path,
                    x as f64,
                    y as f64,
                    tolerance,
                    &mut edges,
                );
            }
            let e = crate::geom::coverage::excess(&edges, orientation[c]);
            area -= e;
            excesses.insert(key, e);
        }
    }
    (advance > 0.0 && area > 0.0).then_some((area, advance))
}

/// What `font` lacks of the texts: the glyphs it shapes as glyph 0, their advance and their
/// characters (ADR-0024).
fn coverage(font: &crate::typeset::Font, texts: &[Text<'_>]) -> text::Coverage {
    let mut c = text::Coverage::default();
    for t in texts {
        for run in shaped_runs(font, std::slice::from_ref(t)) {
            c.add(font, t.text, &run);
        }
    }
    c
}

fn harmonization(ctx: &Ctx<'_>, out: &mut Out) {
    let Some((g, level)) = resolve::group(ctx, "harmonization", |c| c.harmonization.as_ref())
    else {
        return;
    };
    let (Some(primary), Some(secondary), Some(target)) =
        (&g.primary_script, &g.secondary_script, g.target)
    else {
        let mut missing = Vec::new();
        for (name, absent) in [
            ("primary_script", g.primary_script.is_none()),
            ("secondary_script", g.secondary_script.is_none()),
            ("target", g.target.is_none()),
        ] {
            if absent {
                missing.push(level.field(name));
            }
        }
        out.unplanned(
            TargetKind::Harmonization,
            HARMONIZATION_ID,
            UnplannedReason::InputMissing,
            None,
            missing,
            "a harmonization names its two scripts and its target; the target is the user's choice, and no default is assumed",
        );
        return;
    };
    let mut inputs = vec![
        Input::new("primary_script", primary, level.field("primary_script")),
        Input::new(
            "secondary_script",
            secondary,
            level.field("secondary_script"),
        ),
        Input::new("target", target, level.field("target")),
    ];
    if let Some(factor) = g.factor {
        inputs.push(Input::new("factor", factor, level.field("factor")));
        let provenance = out.derive(
            format!("harmonization.{HARMONIZATION_ID}"),
            PASSTHROUGH,
            inputs,
        );
        out.system.harmonizations.push(Harmonization {
            id: SystemId(HARMONIZATION_ID.into()),
            primary_script: primary.clone(),
            secondary_script: secondary.clone(),
            target,
            factor,
            provenance,
        });
        return;
    }
    // The fonts of the two scripts, loaded.
    let mut measured = Vec::new();
    let mut missing = Vec::new();
    for script in [primary, secondary] {
        match text::font_for_script(ctx, script) {
            None => missing.push(InputSource::Intent("/fonts".into())),
            Some((i, f)) => match ctx.fonts.get(&f.id) {
                None => missing.push(InputSource::Intent(format!("/fonts/{i}/file"))),
                Some(font) => measured.push((script, i, font)),
            },
        }
    }
    if !missing.is_empty() {
        out.unplanned(
            TargetKind::Harmonization,
            HARMONIZATION_ID,
            UnplannedReason::InputMissing,
            None,
            missing,
            "the factor is measured in the fonts of the two scripts, and one of them was not loaded",
        );
        return;
    }
    // The ink targets measure the intent's samples in the two scripts' languages: one over the
    // limit is not measured, and the factor is not planned.
    if matches!(
        target,
        HarmonizationTarget::InkHeight | HarmonizationTarget::InkArea
    ) && let Some(too_long) = text::first_too_long(
        ctx,
        ctx.intent
            .content
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                matches!(text::script_of_lang(ctx, &c.lang), Some(s) if s == primary || s == secondary)
            })
            .map(|(k, _)| k),
    ) {
        out.unplanned(
            TargetKind::Harmonization,
            HARMONIZATION_ID,
            UnplannedReason::SampleTooLong,
            None,
            vec![too_long.source()],
            too_long.detail(),
        );
        return;
    }
    // The texts the ink targets measure (ADR-0024): declared, or the corpora with the samples.
    let corpus = g.corpus.unwrap_or(HarmonizationCorpus::CorpusAndSamples);
    if let Some(c) = g.corpus
        && target != HarmonizationTarget::XHeightToArabicBody
    {
        inputs.push(Input::new("corpus", c, level.field("corpus")));
    }
    let mut values = Vec::new();
    let mut facts = Vec::new();
    for (script, i, font) in &measured {
        match ink_measure(ctx, script, (*i, *font), target, corpus) {
            Ok(Some((m, f))) if m > 0.0 => {
                values.push(m / f64::from(font.units_per_em()));
                facts.extend(f);
            }
            Err(u) => {
                out.unplanned(
                    TargetKind::Harmonization,
                    HARMONIZATION_ID,
                    UnplannedReason::InputMissing,
                    None,
                    u.missing,
                    u.detail,
                );
                return;
            }
            Ok(_) => {
                out.unplanned(
                    TargetKind::Harmonization,
                    HARMONIZATION_ID,
                    UnplannedReason::InputMissing,
                    None,
                    vec![if target == HarmonizationTarget::XHeightToArabicBody
                        && !matches!(script.as_str(), "Arab" | "Latn")
                    {
                        level.field("target")
                    } else {
                        InputSource::Intent(format!("/fonts/{i}/file"))
                    }],
                    format!(
                        "the font of `{script}` has nothing to measure for this target (x-height-to-arabic-body matches the x-height of a Latin font with the letter body of an Arabic font)"
                    ),
                );
                return;
            }
        }
    }
    let factor = values[0] / values[1];
    for c in ctx.intent.content.iter().enumerate().filter(|(_, c)| {
        target != HarmonizationTarget::XHeightToArabicBody
            && matches!(text::script_of_lang(ctx, &c.lang), Some(s) if s == primary || s == secondary)
    }) {
        let (k, c) = c;
        inputs.push(Input::new(
            format!("sample.{k}"),
            &c.text,
            InputSource::Intent(format!("/content/{k}/text")),
        ));
    }
    let provenance = out.derive(
        format!("harmonization.{HARMONIZATION_ID}"),
        HARMONIZATION_INK,
        inputs,
    );
    out.annotate(
        &provenance,
        facts,
        Some(format!(
            "the {secondary} size that gives the declared measure the value it has in {primary}: {} em against {} em at one em; the target is the user's choice and the factor is not a recommendation (R3)",
            values[0], values[1]
        )),
    );
    out.system.harmonizations.push(Harmonization {
        id: SystemId(HARMONIZATION_ID.into()),
        primary_script: primary.clone(),
        secondary_script: secondary.clone(),
        target,
        factor,
        provenance,
    });
}

#[cfg(test)]
#[path = "typography_harmonization_tests.rs"]
mod harmonization_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{PathEl, Shape};

    fn conformance_font(name: &str) -> crate::typeset::Font {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../conformance/fonts")
            .join(name);
        crate::typeset::Font::from_bytes(std::fs::read(path).unwrap()).unwrap()
    }

    fn texts<'a>(text: &'a str, script: &'a str) -> [Text<'a>; 1] {
        [Text {
            text,
            script,
            lang: None,
        }]
    }

    /// `ink-area/v1` summed the absolute outline area of each glyph, so where two contours of one
    /// glyph overlap it counted the overlap twice. Roboto Flex draws `+` as two rectangles that
    /// cross: `v2` paints their crossing once, the ink a reader sees.
    #[test]
    fn ink_area_counts_the_overlap_of_a_glyphs_contours_once() {
        let font = conformance_font("RobotoFlex.subset.ttf");
        let texts = texts("+", "Latn");
        let (area, advance) = ink_area(&font, &texts).expect("measured");
        assert!(advance > 0.0);

        // The glyph's two contours, each an axis-aligned rectangle (its area is its box's).
        let id = shaped_runs(&font, &texts)[0].glyphs[0].glyph_id;
        let path = font.glyphs().path(id).unwrap().unwrap();
        let mut contours: Vec<kurbo::BezPath> = Vec::new();
        for el in path.elements() {
            if let PathEl::MoveTo(_) = el {
                contours.push(kurbo::BezPath::new());
            }
            contours.last_mut().unwrap().push(*el);
        }
        assert_eq!(contours.len(), 2);
        let boxes: Vec<kurbo::Rect> = contours.iter().map(|c| c.bounding_box()).collect();
        for (c, b) in contours.iter().zip(&boxes) {
            let a = crate::geom::moments::path_moments(c).area;
            assert!((a.abs() - b.area()).abs() < 1e-9, "a rectangle");
        }
        let (bar, stem) = (boxes[0].area(), boxes[1].area());
        let crossing = boxes[0].intersect(boxes[1]).area();
        assert_eq!((bar + stem, crossing), (324_200.0, 29_520.0));
        // Straight edges flatten exactly: the crossing is subtracted exactly once.
        assert_eq!(area, bar + stem - crossing);
        assert_eq!(area, 294_680.0);
    }

    /// Where no ink overlaps, `v2` is `v1` to the bit: the same areas summed in the same order.
    #[test]
    fn without_overlaps_ink_area_is_the_sum_of_the_outline_areas() {
        let font = conformance_font("IBMPlexSans-Regular.otf");
        let texts = texts("The quick brown fox jumps over the lazy dog", "Latn");
        let lookup = font.glyphs();
        let mut v1 = 0.0;
        for run in shaped_runs(&font, &texts) {
            for g in &run.glyphs {
                if let Ok(Some(path)) = lookup.path(g.glyph_id) {
                    v1 += crate::geom::moments::path_moments(&path).area.abs();
                }
            }
        }
        assert_eq!(ink_area(&font, &texts).unwrap().0, v1);
    }

    /// Arabic letters overlap their neighbours where they join, even in a font none of whose
    /// glyphs has overlapping contours (IBM Plex Sans Arabic). «تسطير» shapes into four glyphs whose
    /// outline areas sum to 421245.85 font units; the union of the four, computed on the curves by
    /// Skia's path operations (skia-pathops 0.8.0.post2, shaped by uharfbuzz 0.51.7), is
    /// 417285.85: the joins overlap by 3960.
    #[test]
    fn arabic_joins_are_counted_once() {
        let font = conformance_font("IBMPlexSansArabic-Regular.otf");
        let texts = texts("تسطير", "Arab");
        let lookup = font.glyphs();
        let mut v1 = 0.0;
        for run in shaped_runs(&font, &texts) {
            for g in &run.glyphs {
                if let Ok(Some(path)) = lookup.path(g.glyph_id) {
                    v1 += crate::geom::moments::path_moments(&path).area.abs();
                }
            }
        }
        assert!((v1 - 421_245.85).abs() < 1e-6, "{v1}");
        let (area, _) = ink_area(&font, &texts).unwrap();
        assert!(area < v1, "{area} {v1}");
        assert!(
            (area - PATHOPS_TASTIR_PLEX_AR).abs() <= 1e-6 * area,
            "{area}"
        );
    }

    const PATHOPS_TASTIR_PLEX_AR: f64 = 417_285.850_000_000_2;
}
