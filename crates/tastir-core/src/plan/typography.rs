//! The typographic system: the type scale, the font size and line height of each role, and the
//! harmonization between scripts (phase PP.2, ADR-0017).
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
//!   no default, and the factor is not a recommendation (charter ف-10, R3).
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
use crate::intent::IntentRole;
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
        } => (*min_step..=*max_step)
            .map(|k| {
                let mut v = *base;
                if k >= 0 {
                    for _ in 0..k {
                        v *= ratio;
                    }
                } else {
                    for _ in 0..(-k) {
                        v /= ratio;
                    }
                }
                (k, v)
            })
            .collect(),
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

/// The ink measure of a script in a font for a target, in font units, with the facts it rests
/// on. `None` when the font lacks what the measure needs.
fn ink_measure(
    ctx: &Ctx<'_>,
    script: &str,
    font: &crate::typeset::Font,
    target: HarmonizationTarget,
) -> Option<(f64, Vec<Fact>)> {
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
    match target {
        HarmonizationTarget::XHeightToArabicBody => match script {
            "Latn" => {
                let x = x_height(font)?;
                Some((
                    x,
                    vec![fact("x_height", x, format!("sha256:{sha}; {X_HEIGHT_METHOD}")), upem],
                ))
            }
            "Arab" => {
                let b = arabic_body(font)?;
                let h = b.top - b.bottom;
                Some((
                    h,
                    vec![
                        fact("arabic_body", h, format!("sha256:{sha}; {ARABIC_BODY_METHOD} (top − bottom)")),
                        upem,
                    ],
                ))
            }
            _ => None,
        },
        HarmonizationTarget::InkHeight | HarmonizationTarget::InkArea => {
            // The script's corpora and every sample of the intent in its languages, in this font
            // at one em.
            let texts = harmonization_texts(ctx, script);
            if target == HarmonizationTarget::InkHeight {
                let (top, bottom) = ink_span(font, &texts)?;
                let source = format!(
                    "sha256:{sha}; corpus-ink/v1 over {}",
                    texts_label(ctx, script)
                );
                Some((
                    top - bottom,
                    vec![
                        fact("ink_ascent", top, source.clone()),
                        fact("ink_descent", bottom, source),
                        upem,
                    ],
                ))
            } else {
                let (area, advance) = ink_area(font, &texts)?;
                let m = area / advance;
                Some((
                    m,
                    vec![fact(
                        "ink_area_per_advance",
                        m,
                        format!(
                            "sha256:{sha}; ink-area/v1 (the absolute outline area of every shaped glyph over the summed advance) over {}",
                            texts_label(ctx, script)
                        ),
                    ),
                    upem],
                ))
            }
        }
    }
    .map(|(m, mut facts)| {
        facts.dedup_by(|a, b| a.name == b.name);
        (m, facts)
    })
}

/// The texts of a script's ink measure: its corpora, then the intent's samples in its languages.
fn harmonization_texts<'a>(ctx: &'a Ctx<'_>, script: &'a str) -> Vec<Text<'a>> {
    let mut texts: Vec<Text<'a>> = Vec::new();
    for (_, corpus) in text::corpora(ctx, script) {
        texts.extend(corpus.iter().map(|t| Text {
            text: t,
            script,
            lang: None,
        }));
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

fn texts_label(ctx: &Ctx<'_>, script: &str) -> String {
    let names: Vec<&str> = text::corpora(ctx, script).iter().map(|c| c.0).collect();
    let samples = ctx
        .intent
        .content
        .iter()
        .filter(|c| text::script_of_lang(ctx, &c.lang) == Some(script))
        .count();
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

/// The highest and lowest ink over the texts in `font`, in font units.
fn ink_span(font: &crate::typeset::Font, texts: &[Text<'_>]) -> Option<(f64, f64)> {
    let lookup = font.glyphs();
    let mut span: Option<(f64, f64)> = None;
    for run in shaped_runs(font, texts) {
        for g in &run.glyphs {
            if let Some(r) = lookup.ink(g.glyph_id).ink() {
                let dy = f64::from(g.y_offset);
                let (t, b) = (r.y1 + dy, r.y0 + dy);
                span = Some(span.map_or((t, b), |(st, sb)| (st.max(t), sb.min(b))));
            }
        }
    }
    span
}

/// The summed absolute outline area of every shaped glyph over the texts, and their summed
/// advance, in font units.
fn ink_area(font: &crate::typeset::Font, texts: &[Text<'_>]) -> Option<(f64, f64)> {
    let lookup = font.glyphs();
    let (mut area, mut advance) = (0.0, 0.0);
    for run in shaped_runs(font, texts) {
        advance += run.advance as f64;
        for g in &run.glyphs {
            if let Ok(Some(path)) = lookup.path(g.glyph_id) {
                area += crate::geom::moments::path_moments(&path).area.abs();
            }
        }
    }
    (advance > 0.0 && area > 0.0).then_some((area, advance))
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
    let mut values = Vec::new();
    let mut facts = Vec::new();
    for (script, i, font) in &measured {
        match ink_measure(ctx, script, font, target) {
            Some((m, f)) if m > 0.0 => {
                values.push(m / f64::from(font.units_per_em()));
                facts.extend(f);
            }
            _ => {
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
