//! Feasibility: each constraint of the profile and the intent, per role or space entry, in three
//! states. A constraint that compares declared values is decided here; one that needs a measure
//! of the fonts or a solver abstains with `method-pending`, naming the method that will decide it
//! (PP.2 for the typographic ones, PP.3 for the grid). An intent is never declared feasible by
//! silence.

use crate::common::{Quantity, Unit};
use crate::contract::{Dimension, InputSource};
use crate::intent::{Constraint, ConstraintKind};

use super::out::Out;
use super::resolve::{self, Ctx};
use super::typography::token_unit;
use super::{
    Feasibility, FeasibilityItem, FeasibilityReason, INTEGER_GRID_DECLARED, LINE_COUNT,
    LINE_HEIGHT_SAFE, LINE_LENGTH, MIN_FONT_SIZE_DECLARED, RHYTHM_ID, RHYTHM_MULTIPLE_DECLARED,
    TYPE_SCALE_ROLE_SIZE, TargetKind, UnplannedReason,
};

/// The constraints in force: the profile's, each replaced by the intent's of the same id, then
/// the intent's own, with where each was declared.
fn constraints<'a>(ctx: &'a Ctx<'_>) -> Vec<(&'a Constraint, InputSource)> {
    let intent_index = |id: &str| ctx.intent.constraints.iter().position(|c| c.id == id);
    let mut out: Vec<(&Constraint, InputSource)> = Vec::new();
    for (j, c) in ctx.profile.planning.constraints.iter().enumerate() {
        match intent_index(&c.id) {
            Some(i) => out.push((
                &ctx.intent.constraints[i],
                InputSource::Intent(format!("/constraints/{i}")),
            )),
            None => out.push((
                c,
                InputSource::Profile(format!("/planning/constraints/{j}")),
            )),
        }
    }
    for (i, c) in ctx.intent.constraints.iter().enumerate() {
        if !ctx
            .profile
            .planning
            .constraints
            .iter()
            .any(|p| p.id == c.id)
        {
            out.push((c, InputSource::Intent(format!("/constraints/{i}"))));
        }
    }
    out
}

struct Item<'a> {
    constraint: &'a str,
    about: &'a InputSource,
}

impl Item<'_> {
    fn push(
        &self,
        out: &mut Out,
        subject: Option<&str>,
        verdict: Result<(), FeasibilityReason>,
        method: &str,
        values: (Option<Quantity>, Option<Quantity>),
        detail: impl Into<String>,
    ) {
        let (status, reason) = match verdict {
            Ok(()) => (Feasibility::Feasible, None),
            Err(r) if r.is_infeasible() => (Feasibility::Infeasible, Some(r)),
            Err(r) => (Feasibility::Abstain, Some(r)),
        };
        out.feasibility.push(FeasibilityItem {
            constraint: self.constraint.to_owned(),
            subject: subject.map(str::to_owned),
            status,
            reason,
            method: method.to_owned(),
            about: self.about.clone(),
            value: values.0,
            limit: values.1,
            detail: detail.into(),
        });
    }
}

/// Inches per unit, for the units that convert without an assumption (CSS Values 4: 1in = 96px
/// = 72pt = 25.4mm).
fn per_inch(unit: Unit) -> Option<f64> {
    match unit {
        Unit::CssPx => Some(96.0),
        Unit::Pt => Some(72.0),
        Unit::Mm => Some(25.4),
        _ => None,
    }
}

/// True when two numbers that should be equal differ only by the binary representation of
/// decimal values (0.3 / 0.1 is 2.9999999999999996): a relative slack of 1e-9, the same idea as
/// the grid sum's slack in validation. Not a design tolerance: a constraint has none.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

fn quantity(d: Dimension) -> Option<Quantity> {
    token_unit(d.unit).map(|unit| Quantity {
        value: d.value,
        unit,
    })
}

/// The pending method that will plan an unplanned value, if that is why it is unplanned.
fn pending(out: &Out, kind: TargetKind, id: &str) -> Option<Option<String>> {
    out.unplanned
        .iter()
        .find(|u| u.kind == kind && u.id == id)
        .map(|u| {
            (u.reason == UnplannedReason::MethodPending)
                .then(|| u.method.clone())
                .flatten()
        })
}

pub(super) fn evaluate(ctx: &Ctx<'_>, out: &mut Out) {
    for (c, about) in constraints(ctx) {
        let item = Item {
            constraint: &c.id,
            about: &about,
        };
        match &c.kind {
            ConstraintKind::MinFontSize { roles, min } => {
                for role in roles {
                    min_font_size(ctx, out, &item, role.as_str(), *min);
                }
            }
            ConstraintKind::RhythmMultiple { roles } => {
                for role in roles {
                    rhythm_multiple(ctx, out, &item, role.as_str());
                }
            }
            ConstraintKind::IntegerGrid {} => {
                for e in &ctx.entries {
                    integer_grid(out, &item, &e.id);
                }
            }
            ConstraintKind::LineLength { roles, .. } => {
                for role in roles {
                    pending_role(
                        ctx,
                        out,
                        &item,
                        role.as_str(),
                        LINE_LENGTH,
                        "characters per line are estimated from the shaped advance of the role's samples by a method this version does not implement",
                    );
                }
            }
            ConstraintKind::MaxLines { roles, .. } => {
                for role in roles {
                    pending_role(
                        ctx,
                        out,
                        &item,
                        role.as_str(),
                        LINE_COUNT,
                        "the lines of each sample at the inline size are estimated from the shaped advance and the break opportunities by a method this version does not implement",
                    );
                }
            }
            ConstraintKind::NoInkCollision { roles } => {
                for role in roles {
                    pending_role(
                        ctx,
                        out,
                        &item,
                        role.as_str(),
                        LINE_HEIGHT_SAFE,
                        "whether the ink of two lines collides is measured from the fonts and the samples, marks included, by a method this version does not implement",
                    );
                }
            }
        }
    }
}

fn pending_role(
    ctx: &Ctx<'_>,
    out: &mut Out,
    item: &Item<'_>,
    role: &str,
    method: &str,
    detail: &str,
) {
    if resolve::intent_role(ctx, role).is_none() {
        item.push(
            out,
            Some(role),
            Err(FeasibilityReason::InputMissing),
            method,
            (None, None),
            "the intent declares no such role",
        );
        return;
    }
    item.push(
        out,
        Some(role),
        Err(FeasibilityReason::MethodPending),
        method,
        (None, None),
        detail,
    );
}

fn min_font_size(ctx: &Ctx<'_>, out: &mut Out, item: &Item<'_>, role: &str, min: Dimension) {
    let limit = quantity(min);
    let Some(k) = resolve::intent_role(ctx, role) else {
        item.push(
            out,
            Some(role),
            Err(FeasibilityReason::InputMissing),
            MIN_FONT_SIZE_DECLARED,
            (None, limit),
            "the intent declares no such role",
        );
        return;
    };
    let r = &ctx.intent.roles[k];
    let Some(size) = r.font_size else {
        if r.type_step.is_some() {
            item.push(
                out,
                Some(role),
                Err(FeasibilityReason::MethodPending),
                TYPE_SCALE_ROLE_SIZE,
                (None, limit),
                "the role's size is its type scale step, which a method this version does not implement computes",
            );
        } else {
            item.push(
                out,
                Some(role),
                Err(FeasibilityReason::InputMissing),
                MIN_FONT_SIZE_DECLARED,
                (None, limit),
                "the role declares neither a font size nor a type scale step",
            );
        }
        return;
    };
    let value = quantity(size);
    // The same unit compares as declared, `rem` with `rem` included.
    if size.unit == min.unit {
        let verdict = if size.value >= min.value || same(size.value, min.value) {
            Ok(())
        } else {
            Err(FeasibilityReason::BelowMinimum)
        };
        item.push(
            out,
            Some(role),
            verdict,
            MIN_FONT_SIZE_DECLARED,
            (value, limit),
            format!(
                "declared {} against a minimum of {}, in the same unit",
                size.value, min.value
            ),
        );
        return;
    }
    let (Some(v), Some(l)) = (value, limit) else {
        item.push(
            out,
            Some(role),
            Err(FeasibilityReason::UnitNotConvertible),
            MIN_FONT_SIZE_DECLARED,
            (value, limit),
            "`rem` sizes compare only with a root font size, which is not declared",
        );
        return;
    };
    let (Some(vi), Some(li)) = (per_inch(v.unit), per_inch(l.unit)) else {
        item.push(
            out,
            Some(role),
            Err(FeasibilityReason::UnitNotConvertible),
            MIN_FONT_SIZE_DECLARED,
            (value, limit),
            "these units do not convert",
        );
        return;
    };
    // Compare in the role's unit: the minimum converted, exactly where the factors allow.
    let min_in_role_unit = l.value * vi / li;
    let verdict = if v.value >= min_in_role_unit || same(v.value, min_in_role_unit) {
        Ok(())
    } else {
        Err(FeasibilityReason::BelowMinimum)
    };
    item.push(
        out,
        Some(role),
        verdict,
        MIN_FONT_SIZE_DECLARED,
        (value, limit),
        format!(
            "declared {} {u} against a minimum of {min_in_role_unit} {u}",
            v.value,
            u = super::unit_name(v.unit)
        ),
    );
}

fn rhythm_multiple(ctx: &Ctx<'_>, out: &mut Out, item: &Item<'_>, role: &str) {
    let Some(rhythm) = out.system.rhythms.first().cloned() else {
        let (reason, method) = match pending(out, TargetKind::Rhythm, RHYTHM_ID) {
            Some(Some(m)) => (FeasibilityReason::MethodPending, m),
            Some(None) => (
                FeasibilityReason::NotPlanned,
                RHYTHM_MULTIPLE_DECLARED.to_owned(),
            ),
            None => (
                FeasibilityReason::InputMissing,
                RHYTHM_MULTIPLE_DECLARED.to_owned(),
            ),
        };
        item.push(
            out,
            Some(role),
            Err(reason),
            &method,
            (None, None),
            "no rhythm was planned",
        );
        return;
    };
    let step = Quantity {
        value: rhythm.step,
        unit: rhythm.unit,
    };
    let Some(k) = resolve::intent_role(ctx, role) else {
        item.push(
            out,
            Some(role),
            Err(FeasibilityReason::InputMissing),
            RHYTHM_MULTIPLE_DECLARED,
            (None, Some(step)),
            "the intent declares no such role",
        );
        return;
    };
    let r = &ctx.intent.roles[k];
    let Some(lh) = r.line_height else {
        let (reason, method) = if r.font_size.is_some() || r.type_step.is_some() {
            (FeasibilityReason::MethodPending, LINE_HEIGHT_SAFE)
        } else {
            (FeasibilityReason::InputMissing, RHYTHM_MULTIPLE_DECLARED)
        };
        item.push(
            out,
            Some(role),
            Err(reason),
            method,
            (None, Some(step)),
            "the role's line height is not declared",
        );
        return;
    };
    let value = quantity(lh);
    if value.map(|v| v.unit) != Some(rhythm.unit) {
        item.push(
            out,
            Some(role),
            Err(FeasibilityReason::UnitNotConvertible),
            RHYTHM_MULTIPLE_DECLARED,
            (value, Some(step)),
            "the line height and the rhythm step are declared in different units; this version compares them only in the same unit",
        );
        return;
    }
    let ratio = lh.value / rhythm.step;
    let whole = ratio.round();
    let verdict = if whole >= 1.0 && same(lh.value, whole * rhythm.step) {
        Ok(())
    } else {
        Err(FeasibilityReason::NotAMultiple)
    };
    item.push(
        out,
        Some(role),
        verdict,
        RHYTHM_MULTIPLE_DECLARED,
        (value, Some(step)),
        format!(
            "line height / rhythm step = {}",
            if same(lh.value, whole * rhythm.step) {
                whole
            } else {
                ratio
            }
        ),
    );
}

fn integer_grid(out: &mut Out, item: &Item<'_>, entry: &str) {
    let Some(g) = out
        .system
        .grids
        .iter()
        .find(|g| g.id.as_str() == entry)
        .cloned()
    else {
        let (reason, method, detail) = match pending(out, TargetKind::Grid, entry) {
            Some(Some(m)) => (
                FeasibilityReason::MethodPending,
                m,
                "the grid is solved by a method this version does not implement",
            ),
            Some(None) => (
                FeasibilityReason::NotPlanned,
                INTEGER_GRID_DECLARED.to_owned(),
                "the grid was not planned (`unplanned` says why)",
            ),
            None => (
                FeasibilityReason::InputMissing,
                INTEGER_GRID_DECLARED.to_owned(),
                "no grid is declared for this space entry",
            ),
        };
        item.push(out, Some(entry), Err(reason), &method, (None, None), detail);
        return;
    };
    let lengths = [
        ("container_inline_size", g.container_inline_size),
        ("column_width", g.column_width),
        ("gutter", g.gutter),
        ("margin_inline_start", g.margin_inline_start),
        ("margin_inline_end", g.margin_inline_end),
    ];
    match lengths.iter().find(|(_, v)| v.fract() != 0.0) {
        None => item.push(
            out,
            Some(entry),
            Ok(()),
            INTEGER_GRID_DECLARED,
            (None, None),
            format!(
                "every length is a whole number of {}",
                super::unit_name(g.unit)
            ),
        ),
        Some((name, v)) => item.push(
            out,
            Some(entry),
            Err(FeasibilityReason::NotAnInteger),
            INTEGER_GRID_DECLARED,
            (
                Some(Quantity {
                    value: *v,
                    unit: g.unit,
                }),
                None,
            ),
            format!(
                "{name} is {v}, not a whole number of {}",
                super::unit_name(g.unit)
            ),
        ),
    }
}
