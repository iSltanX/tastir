//! The typographic system: the type scale, the font size and line height of each role, and the
//! harmonization between scripts.
//!
//! **Phase PP.2 implements the pending methods here** ([`TYPE_SCALE_ROLE_SIZE`],
//! [`LINE_HEIGHT_SAFE`], [`HARMONIZATION_INK`]), from the fonts in `Ctx::fonts` and the content
//! samples, recording the measured facts in each derivation. Until then a value is planned only
//! when it is declared in full, and passes through.

use crate::common::{SystemId, Unit};
use crate::contract::{
    Dimension, Harmonization, LuteaTokenExtension, Scale, Token, TokenExtensions, TokenType,
    TokenUnit, TokenValue,
};
use crate::intent::IntentRole;

use super::out::{Input, Out};
use super::resolve::{self, Ctx};
use super::{
    HARMONIZATION_ID, HARMONIZATION_INK, LINE_HEIGHT_SAFE, PASSTHROUGH, TYPE_SCALE_ID,
    TYPE_SCALE_ROLE_SIZE, TargetKind, UnplannedReason, font_size_token, line_height_token,
};

pub(super) fn plan(ctx: &Ctx<'_>, out: &mut Out) {
    type_scale(ctx, out);
    for (i, role) in ctx.intent.roles.iter().enumerate() {
        role_tokens(i, role, out);
    }
    harmonization(ctx, out);
}

/// A dimension token with its provenance.
pub(super) fn dimension_token(value: Dimension, provenance: crate::common::Provenance) -> Token {
    Token {
        token_type: TokenType::Dimension,
        value: TokenValue::Dimension(value),
        description: None,
        extensions: Some(TokenExtensions {
            lutea: Some(LuteaTokenExtension { provenance }),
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

fn role_tokens(i: usize, role: &IntentRole, out: &mut Out) {
    let p = format!("/roles/{i}");
    let size = font_size_token(role.id.as_str());
    if let Some(d) = role.font_size {
        let provenance = out.derive(
            format!("token.{size}"),
            PASSTHROUGH,
            vec![Input::new(
                "value",
                d,
                crate::contract::InputSource::Intent(format!("{p}/font_size")),
            )],
        );
        out.tokens.insert(size, dimension_token(d, provenance));
    } else if role.type_step.is_some() {
        out.unplanned(
            TargetKind::Token,
            size,
            UnplannedReason::MethodPending,
            Some(TYPE_SCALE_ROLE_SIZE),
            Vec::new(),
            "the role is set at a step of the type scale; the size at that step (rounded with awareness of the other steps and of `opsz`) is computed by a method this version does not implement",
        );
    }
    let lh = line_height_token(role.id.as_str());
    if let Some(d) = role.line_height {
        let provenance = out.derive(
            format!("token.{lh}"),
            PASSTHROUGH,
            vec![Input::new(
                "value",
                d,
                crate::contract::InputSource::Intent(format!("{p}/line_height")),
            )],
        );
        out.tokens.insert(lh, dimension_token(d, provenance));
    } else if role.font_size.is_some() || role.type_step.is_some() {
        out.unplanned(
            TargetKind::Token,
            lh,
            UnplannedReason::MethodPending,
            Some(LINE_HEIGHT_SAFE),
            Vec::new(),
            "no line height is declared for this text role; the least line height whose ink never collides is computed from the fonts and the samples by a method this version does not implement",
        );
    }
}

fn harmonization(ctx: &Ctx<'_>, out: &mut Out) {
    let Some((g, level)) = resolve::group(ctx, "harmonization", |c| c.harmonization.as_ref())
    else {
        return;
    };
    match (&g.primary_script, &g.secondary_script, g.target) {
        (Some(primary), Some(secondary), Some(target)) => match g.factor {
            Some(factor) => {
                let provenance = out.derive(
                    format!("harmonization.{HARMONIZATION_ID}"),
                    PASSTHROUGH,
                    vec![
                        Input::new(
                            "primary_script",
                            primary,
                            level.field("primary_script"),
                        ),
                        Input::new(
                            "secondary_script",
                            secondary,
                            level.field("secondary_script"),
                        ),
                        Input::new("target", target, level.field("target")),
                        Input::new("factor", factor, level.field("factor")),
                    ],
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
            None => out.unplanned(
                TargetKind::Harmonization,
                HARMONIZATION_ID,
                UnplannedReason::MethodPending,
                Some(HARMONIZATION_INK),
                Vec::new(),
                "the factor that matches the declared ink measure of the two scripts is computed from the fonts by a method this version does not implement",
            ),
        },
        _ => {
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
        }
    }
}
