//! Feasibility: each constraint of the profile and the intent, per role or space entry, in three
//! states. A constraint that compares values is decided here, on the values as planned (declared,
//! or computed by a method); the typographic ones measure the fonts (PP.2, ADR-0017): the safe
//! line height for `no-ink-collision`, the shaped advance of the samples for `line-length`, the
//! greedy line count for `max-lines`; the grid ones read the grid as planned, declared or solved
//! (PP.3, ADR-0018). An intent is never declared feasible by silence.

use crate::common::{Quantity, Unit};
use crate::contract::{Dimension, InputSource, TokenValue};
use crate::intent::{Constraint, ConstraintKind};

use super::out::Out;
use super::per_inch;
use super::resolve::{self, Ctx};
use super::text::{self, Text};
use super::typography::{self, token_unit};
use super::{
    Feasibility, FeasibilityItem, FeasibilityReason, INTEGER_GRID_DECLARED, LINE_COUNT,
    LINE_HEIGHT_SAFE, LINE_LENGTH, MIN_FONT_SIZE_DECLARED, MIN_FONT_SIZE_HARMONIZED,
    RHYTHM_MULTIPLE_DECLARED, TargetKind, harmonized_size_token, line_height_token,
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
            ConstraintKind::LineLength {
                roles,
                min_chars,
                max_chars,
            } => {
                for role in roles {
                    line_length(ctx, out, &item, role.as_str(), *min_chars, *max_chars);
                }
            }
            ConstraintKind::MaxLines {
                roles,
                lines,
                inline_size,
            } => {
                for role in roles {
                    max_lines(ctx, out, &item, role.as_str(), *lines, *inline_size);
                }
            }
            ConstraintKind::NoInkCollision { roles } => {
                for role in roles {
                    no_ink_collision(ctx, out, &item, role.as_str());
                }
            }
        }
    }
}

/// The role of a constraint, or the item that says the intent declares none.
fn role_of(
    ctx: &Ctx<'_>,
    out: &mut Out,
    item: &Item<'_>,
    role: &str,
    method: &str,
) -> Option<usize> {
    let k = resolve::intent_role(ctx, role);
    if k.is_none() {
        item.push(
            out,
            Some(role),
            Err(FeasibilityReason::InputMissing),
            method,
            (None, None),
            "the intent declares no such role",
        );
    }
    k
}

/// What a typographic estimate is measured in: the role's size and unit, and its setting.
struct Measured<'a> {
    unit: Unit,
    setting: text::Setting<'a>,
    samples: Vec<(usize, Text<'a>)>,
}

/// The setting of a role's samples at its planned size, or the abstention that says why there is
/// none.
fn measured<'a>(
    ctx: &'a Ctx<'_>,
    out: &mut Out,
    item: &Item<'_>,
    k: usize,
    method: &str,
) -> Option<Measured<'a>> {
    let r = &ctx.intent.roles[k];
    let role = r.id.as_str();
    let abstain = |out: &mut Out, reason, detail: &str| {
        item.push(
            out,
            Some(role),
            Err(reason),
            method,
            (None, None),
            detail.to_owned(),
        );
        None
    };
    let Some((size, _)) = typography::role_size_of(out, k, r) else {
        return abstain(
            out,
            if r.type_step.is_some() {
                FeasibilityReason::NotPlanned
            } else {
                FeasibilityReason::InputMissing
            },
            "the role's font size was not planned",
        );
    };
    let Some(unit) = token_unit(size.unit) else {
        return abstain(
            out,
            FeasibilityReason::UnitNotConvertible,
            "the role's size is in `rem`, which needs a root font size",
        );
    };
    let samples = match text::samples(ctx, role) {
        Ok(s) => s,
        Err(too_long) => {
            return abstain(out, FeasibilityReason::SampleTooLong, &too_long.detail());
        }
    };
    if samples.is_empty() {
        return abstain(
            out,
            FeasibilityReason::InputMissing,
            "the role has no content sample to measure",
        );
    }
    let scripts = text::role_scripts(ctx, role);
    let factors = match typography::factors(ctx, out, &scripts) {
        Ok((f, _)) => f,
        Err(e) => return abstain(out, e.abstain, &e.detail),
    };
    let setting = match text::setting(ctx, &scripts, size.value, unit, &factors) {
        Ok((s, _)) => s,
        Err(_) => {
            return abstain(
                out,
                FeasibilityReason::InputMissing,
                "the samples are measured in the fonts of the role's scripts, and one of them was not loaded",
            );
        }
    };
    Some(Measured {
        unit,
        setting,
        samples,
    })
}

/// The narrowest inline size a role's text can be set in over the space: each entry's grid
/// content (its container less its margins) when a grid is planned for it, else its container,
/// in the space unit.
fn narrowest_measure(ctx: &Ctx<'_>, out: &Out) -> Option<f64> {
    let unit = ctx.intent.space.unit;
    ctx.entries
        .iter()
        .filter_map(
            |e| match out.system.grids.iter().find(|g| g.id.as_str() == e.id) {
                Some(g) => super::convert(
                    g.container_inline_size - g.margin_inline_start - g.margin_inline_end,
                    g.unit,
                    unit,
                ),
                None => Some(e.container),
            },
        )
        .reduce(f64::min)
}

fn line_length(
    ctx: &Ctx<'_>,
    out: &mut Out,
    item: &Item<'_>,
    role: &str,
    min_chars: Option<u32>,
    max_chars: Option<u32>,
) {
    let Some(k) = role_of(ctx, out, item, role, LINE_LENGTH) else {
        return;
    };
    let Some(m) = measured(ctx, out, item, k, LINE_LENGTH) else {
        return;
    };
    let space = ctx.intent.space.unit;
    // The advance per character of each sample, in the space unit.
    let per_char: Vec<(String, f64)> = m
        .samples
        .iter()
        .filter_map(|(_, t)| {
            let n = text::chars(t.text);
            if n == 0 {
                return None;
            }
            let adv = text::text_advance(&m.setting, t);
            super::convert(adv / n as f64, m.unit, space)
                .map(|a| (t.lang.unwrap_or("").to_owned(), a))
        })
        .collect();
    let u = super::unit_name(space);
    let q = |v: f64| {
        Some(Quantity {
            value: v,
            unit: space,
        })
    };
    let (Some(widest), Some(narrowest)) = (
        per_char.iter().map(|p| p.1).reduce(f64::max),
        per_char.iter().map(|p| p.1).reduce(f64::min),
    ) else {
        item.push(
            out,
            Some(role),
            Err(FeasibilityReason::InputMissing),
            LINE_LENGTH,
            (None, None),
            "the role's samples have no character to measure",
        );
        return;
    };
    let lo = min_chars.map(|c| f64::from(c) * widest);
    let hi = max_chars.map(|c| f64::from(c) * narrowest);
    let advances = per_char
        .iter()
        .map(|(l, a)| format!("{l} {a} {u}"))
        .collect::<Vec<_>>()
        .join(", ");
    let range = match (lo, hi) {
        (Some(lo), Some(hi)) => format!("between {lo} and {hi} {u}"),
        (Some(lo), None) => format!("of at least {lo} {u}"),
        (None, Some(hi)) => format!("of at most {hi} {u}"),
        (None, None) => "of any size".to_owned(),
    };
    let basis = format!(
        "the advance per character ({}) of each sample is {advances}; lines hold the declared characters in a measure {range}",
        text::CHAR_RULE
    );
    if let (Some(lo), Some(hi)) = (lo, hi)
        && hi < lo
        && !text::same(hi, lo)
    {
        item.push(
            out,
            Some(role),
            Err(FeasibilityReason::BelowMinimum),
            LINE_LENGTH,
            (q(hi), q(lo)),
            format!(
                "no measure holds every sample within the declared characters: {basis}, an empty range"
            ),
        );
        return;
    }
    match lo {
        Some(lo) => {
            let Some(available) = narrowest_measure(ctx, out) else {
                item.push(
                    out,
                    Some(role),
                    Err(FeasibilityReason::InputMissing),
                    LINE_LENGTH,
                    (None, q(lo)),
                    "the intent declares no space entry",
                );
                return;
            };
            let verdict = if available >= lo || text::same(available, lo) {
                Ok(())
            } else {
                Err(FeasibilityReason::BelowMinimum)
            };
            item.push(
                out,
                Some(role),
                verdict,
                LINE_LENGTH,
                (q(available), q(lo)),
                format!("{basis}; the narrowest measure of the space is {available} {u}"),
            );
        }
        None => item.push(
            out,
            Some(role),
            Ok(()),
            LINE_LENGTH,
            (None, hi.and_then(q)),
            basis,
        ),
    }
}

fn max_lines(
    ctx: &Ctx<'_>,
    out: &mut Out,
    item: &Item<'_>,
    role: &str,
    lines: u32,
    inline_size: Dimension,
) {
    let Some(k) = role_of(ctx, out, item, role, LINE_COUNT) else {
        return;
    };
    let Some(m) = measured(ctx, out, item, k, LINE_COUNT) else {
        return;
    };
    let Some(width) =
        token_unit(inline_size.unit).and_then(|u| super::convert(inline_size.value, u, m.unit))
    else {
        item.push(
            out,
            Some(role),
            Err(FeasibilityReason::UnitNotConvertible),
            LINE_COUNT,
            (None, None),
            "the inline size does not convert to the role's size unit",
        );
        return;
    };
    let estimates: Vec<(&str, u32)> = m
        .samples
        .iter()
        .map(|(_, t)| (t.lang.unwrap_or(""), text::line_count(&m.setting, t, width)))
        .collect();
    let worst = estimates.iter().map(|e| e.1).max().unwrap_or(0);
    let count = |v: u32| {
        Some(Quantity {
            value: f64::from(v),
            unit: Unit::Ratio,
        })
    };
    let verdict = if worst <= lines {
        Ok(())
    } else {
        Err(FeasibilityReason::AboveMaximum)
    };
    item.push(
        out,
        Some(role),
        verdict,
        LINE_COUNT,
        (count(worst), count(lines)),
        format!(
            "estimated lines of each sample at {} {}: {}; greedy filling at the breaks of {}, an estimate whose error ADR-0017 declares at one line",
            inline_size.value,
            super::unit_name(m.unit),
            estimates
                .iter()
                .map(|(l, n)| format!("{l} {n}"))
                .collect::<Vec<_>>()
                .join(", "),
            text::BREAK_RULE
        ),
    );
}

fn no_ink_collision(ctx: &Ctx<'_>, out: &mut Out, item: &Item<'_>, role: &str) {
    let Some(k) = role_of(ctx, out, item, role, LINE_HEIGHT_SAFE) else {
        return;
    };
    let r = &ctx.intent.roles[k];
    let safe = match typography::safe_minimum(ctx, out, k, r) {
        Ok(s) => s,
        Err(e) => {
            item.push(
                out,
                Some(role),
                Err(e.abstain),
                LINE_HEIGHT_SAFE,
                (None, None),
                e.detail,
            );
            return;
        }
    };
    let lh = match out.tokens.get(&line_height_token(role)).map(|t| &t.value) {
        Some(crate::contract::TokenValue::Dimension(d)) => *d,
        _ => {
            item.push(
                out,
                Some(role),
                Err(FeasibilityReason::NotPlanned),
                LINE_HEIGHT_SAFE,
                (None, None),
                "the role's line height was not planned (`unplanned` says why)",
            );
            return;
        }
    };
    let Some((lh_unit, min)) =
        token_unit(lh.unit).and_then(|u| super::convert(safe.value, safe.unit, u).map(|m| (u, m)))
    else {
        item.push(
            out,
            Some(role),
            Err(FeasibilityReason::UnitNotConvertible),
            LINE_HEIGHT_SAFE,
            (None, None),
            "the line height is not in a length that converts to the role's size unit",
        );
        return;
    };
    let verdict = if lh.value >= min || text::same(lh.value, min) {
        Ok(())
    } else {
        Err(FeasibilityReason::BelowMinimum)
    };
    let u = super::unit_name(safe.unit);
    item.push(
        out,
        Some(role),
        verdict,
        LINE_HEIGHT_SAFE,
        (
            Some(Quantity {
                value: lh.value,
                unit: lh_unit,
            }),
            Some(Quantity {
                value: min,
                unit: lh_unit,
            }),
        ),
        format!(
            "line height {} {} against the least that keeps the ink of two lines apart: {} {u} above the baseline + {} {u} below + clearance {} {u} = {} {u}",
            lh.value,
            super::unit_name(lh_unit),
            safe.ascent,
            safe.descent,
            safe.clearance,
            safe.value
        ),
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
    let Some((size, _)) = typography::role_size_of(out, k, r) else {
        if r.type_step.is_some() {
            item.push(
                out,
                Some(role),
                Err(FeasibilityReason::NotPlanned),
                MIN_FONT_SIZE_DECLARED,
                (None, limit),
                "the role's size at its type scale step was not planned (`unplanned` says why)",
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
    let (verdict, values, detail) = against_minimum(size, min, "declared");
    item.push(
        out,
        Some(role),
        verdict,
        MIN_FONT_SIZE_DECLARED,
        values,
        detail,
    );
    // The secondary script's size, when the role has one (ADR-0017 §8): the same minimum.
    let path = harmonized_size_token(role);
    match out.tokens.get(&path).map(|t| &t.value) {
        Some(TokenValue::Dimension(h)) => {
            let (verdict, values, detail) = against_minimum(*h, min, "planned");
            item.push(
                out,
                Some(role),
                verdict,
                MIN_FONT_SIZE_HARMONIZED,
                values,
                format!("the secondary script at its harmonized size (`{path}`): {detail}"),
            );
        }
        _ if out
            .unplanned
            .iter()
            .any(|u| u.kind == TargetKind::Token && u.id == path) =>
        {
            item.push(
                out,
                Some(role),
                Err(FeasibilityReason::NotPlanned),
                MIN_FONT_SIZE_HARMONIZED,
                (None, limit),
                format!(
                    "the role's harmonized size `{path}` was not planned (`unplanned` says why)"
                ),
            );
        }
        _ => {}
    }
}

/// A font size (`what`: declared, or planned) against a minimum: the verdict, the value and the
/// limit, and the explanation.
#[allow(clippy::type_complexity)]
fn against_minimum(
    size: Dimension,
    min: Dimension,
    what: &str,
) -> (
    Result<(), FeasibilityReason>,
    (Option<Quantity>, Option<Quantity>),
    String,
) {
    let (value, limit) = (quantity(size), quantity(min));
    // The same unit compares as declared, `rem` with `rem` included.
    if size.unit == min.unit {
        let verdict = if size.value >= min.value || same(size.value, min.value) {
            Ok(())
        } else {
            Err(FeasibilityReason::BelowMinimum)
        };
        return (
            verdict,
            (value, limit),
            format!(
                "{what} {} against a minimum of {}, in the same unit",
                size.value, min.value
            ),
        );
    }
    let (Some(v), Some(l)) = (value, limit) else {
        return (
            Err(FeasibilityReason::UnitNotConvertible),
            (value, limit),
            "`rem` sizes compare only with a root font size, which is not declared".to_owned(),
        );
    };
    let (Some(vi), Some(li)) = (per_inch(v.unit), per_inch(l.unit)) else {
        return (
            Err(FeasibilityReason::UnitNotConvertible),
            (value, limit),
            "these units do not convert".to_owned(),
        );
    };
    // Compare in the role's unit: the minimum converted, exactly where the factors allow.
    let min_in_role_unit = l.value * vi / li;
    let verdict = if v.value >= min_in_role_unit || same(v.value, min_in_role_unit) {
        Ok(())
    } else {
        Err(FeasibilityReason::BelowMinimum)
    };
    (
        verdict,
        (value, limit),
        format!(
            "{what} {} {u} against a minimum of {min_in_role_unit} {u}",
            v.value,
            u = super::unit_name(v.unit)
        ),
    )
}

fn rhythm_multiple(ctx: &Ctx<'_>, out: &mut Out, item: &Item<'_>, role: &str) {
    let Some(rhythm) = out.system.rhythms.first().cloned() else {
        let reason = if out.unplanned.iter().any(|u| u.kind == TargetKind::Rhythm) {
            FeasibilityReason::NotPlanned
        } else {
            FeasibilityReason::InputMissing
        };
        item.push(
            out,
            Some(role),
            Err(reason),
            RHYTHM_MULTIPLE_DECLARED,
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
    let lh = match out.tokens.get(&line_height_token(role)).map(|t| &t.value) {
        Some(crate::contract::TokenValue::Dimension(d)) => Some(*d),
        _ => None,
    };
    let Some(lh) = lh else {
        let (reason, method) = if r.font_size.is_some() || r.type_step.is_some() {
            (FeasibilityReason::NotPlanned, RHYTHM_MULTIPLE_DECLARED)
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
        // A grid the solver found no whole-number solution for fails the constraint; any other
        // unplanned grid leaves it undecided.
        let implicit = format!("grid.{entry}");
        let unsolved = out.feasibility.iter().find(|f| {
            f.constraint == implicit && f.reason == Some(FeasibilityReason::NotAnInteger)
        });
        if let Some(f) = unsolved {
            let (method, value, detail) = (f.method.clone(), f.value, f.detail.clone());
            item.push(
                out,
                Some(entry),
                Err(FeasibilityReason::NotAnInteger),
                &method,
                (value, None),
                detail,
            );
            return;
        }
        let unplanned = out
            .unplanned
            .iter()
            .any(|u| u.kind == TargetKind::Grid && u.id == entry);
        let (reason, detail) = if unplanned {
            (
                FeasibilityReason::NotPlanned,
                "the grid was not planned (`unplanned` says why)",
            )
        } else {
            (
                FeasibilityReason::InputMissing,
                "no grid is declared for this space entry",
            )
        };
        item.push(
            out,
            Some(entry),
            Err(reason),
            INTEGER_GRID_DECLARED,
            (None, None),
            detail,
        );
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
