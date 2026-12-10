//! The geometric system: the spacing scale, the vertical rhythm and a grid for each space entry,
//! in logical coordinates (margins at `inline-start` and `inline-end`, so a mirror plans the same).
//!
//! **Phase PP.3 implements the pending methods here** ([`GRID_SOLVE`], [`RHYTHM_FROM_BASE`],
//! [`SPACING_FROM_BASE`]): integer constraint solving per breakpoint or page size, declaring the
//! cause when there is no solution. Until then a primitive is planned only when it is declared in
//! full, and a declared grid is checked to add up to its container.

use crate::common::{Quantity, SystemId};
use crate::contract::{Grid, Rhythm, SpacingScale};

use super::out::{Input, Out};
use super::resolve::{self, Ctx};
use super::{
    Feasibility, FeasibilityItem, FeasibilityReason, GRID_ADDS_UP, GRID_SOLVE, PASSTHROUGH,
    RHYTHM_FROM_BASE, RHYTHM_ID, SPACING_FROM_BASE, SPACING_ID, TargetKind, UnplannedReason,
};

pub(super) fn plan(ctx: &Ctx<'_>, out: &mut Out) {
    spacing(ctx, out);
    rhythm(ctx, out);
    for e in &ctx.entries {
        grid(ctx, e, out);
    }
}

fn has_base_unit(ctx: &Ctx<'_>) -> bool {
    resolve::group(ctx, "base_unit", |c| c.base_unit.as_ref()).is_some()
}

fn spacing(ctx: &Ctx<'_>, out: &mut Out) {
    let Some((g, level)) = resolve::group(ctx, "spacing", |c| c.spacing.as_ref()) else {
        if has_base_unit(ctx) {
            out.unplanned(
                TargetKind::Spacing,
                SPACING_ID,
                UnplannedReason::MethodPending,
                Some(SPACING_FROM_BASE),
                Vec::new(),
                "a base unit is declared but no spacing scale; deriving the scale from the base unit is a method this version does not implement",
            );
        }
        return;
    };
    match (g.unit, g.base, &g.multiples) {
        (Some(unit), Some(base), Some(multiples)) => {
            let provenance = out.derive(
                format!("spacing.{SPACING_ID}"),
                PASSTHROUGH,
                vec![
                    Input::new("unit", unit, level.field("unit")),
                    Input::new("base", base, level.field("base")),
                    Input::new("multiples", multiples, level.field("multiples")),
                ],
            );
            out.system.spacing.push(SpacingScale {
                id: SystemId(SPACING_ID.into()),
                unit,
                base,
                multiples: multiples.clone(),
                provenance,
            });
        }
        _ => {
            let mut missing = Vec::new();
            for (name, absent) in [
                ("unit", g.unit.is_none()),
                ("base", g.base.is_none()),
                ("multiples", g.multiples.is_none()),
            ] {
                if absent {
                    missing.push(level.field(name));
                }
            }
            out.unplanned(
                TargetKind::Spacing,
                SPACING_ID,
                UnplannedReason::InputMissing,
                None,
                missing,
                "a spacing scale needs a unit, a base and its multiples",
            );
        }
    }
}

fn rhythm(ctx: &Ctx<'_>, out: &mut Out) {
    let Some((g, level)) = resolve::group(ctx, "rhythm", |c| c.rhythm.as_ref()) else {
        if has_base_unit(ctx) {
            out.unplanned(
                TargetKind::Rhythm,
                RHYTHM_ID,
                UnplannedReason::MethodPending,
                Some(RHYTHM_FROM_BASE),
                Vec::new(),
                "a base unit is declared but no rhythm; deriving the rhythm from the base unit and the line heights is a method this version does not implement",
            );
        }
        return;
    };
    match (g.unit, g.step, g.origin) {
        (Some(unit), Some(step), Some(origin)) => {
            let provenance = out.derive(
                format!("rhythm.{RHYTHM_ID}"),
                PASSTHROUGH,
                vec![
                    Input::new("unit", unit, level.field("unit")),
                    Input::new("step", step, level.field("step")),
                    Input::new("origin", origin, level.field("origin")),
                ],
            );
            out.system.rhythms.push(Rhythm {
                id: SystemId(RHYTHM_ID.into()),
                unit,
                step,
                origin,
                provenance,
            });
        }
        _ => {
            let mut missing = Vec::new();
            for (name, absent) in [
                ("unit", g.unit.is_none()),
                ("step", g.step.is_none()),
                ("origin", g.origin.is_none()),
            ] {
                if absent {
                    missing.push(level.field(name));
                }
            }
            out.unplanned(
                TargetKind::Rhythm,
                RHYTHM_ID,
                UnplannedReason::InputMissing,
                None,
                missing,
                "a rhythm needs a unit, a step and an origin",
            );
        }
    }
}

fn grid(ctx: &Ctx<'_>, e: &resolve::Entry, out: &mut Out) {
    let Some((g, level)) = resolve::grid(ctx, &e.id) else {
        return;
    };
    let Some(unit) = g.unit else {
        out.unplanned(
            TargetKind::Grid,
            e.id.clone(),
            UnplannedReason::InputMissing,
            None,
            vec![level.field("unit")],
            "a grid declares the unit of its lengths",
        );
        return;
    };
    let fields = [
        ("columns", g.columns.is_none()),
        ("column_width", g.column_width.is_none()),
        ("gutter", g.gutter.is_none()),
        ("margin_inline_start", g.margin_inline_start.is_none()),
        ("margin_inline_end", g.margin_inline_end.is_none()),
    ];
    let missing: Vec<_> = fields
        .iter()
        .filter(|(_, absent)| *absent)
        .map(|(name, _)| level.field(name))
        .collect();
    if !missing.is_empty() {
        out.unplanned(
            TargetKind::Grid,
            e.id.clone(),
            UnplannedReason::MethodPending,
            Some(GRID_SOLVE),
            missing,
            "the grid is declared in part; solving the rest in whole numbers is a method this version does not implement",
        );
        return;
    }
    if unit != e.unit {
        out.unplanned(
            TargetKind::Grid,
            e.id.clone(),
            UnplannedReason::UnitMismatch,
            None,
            vec![level.field("unit")],
            format!(
                "the grid is declared in {} and its container in {}; converting lengths is a computation, not a declared value",
                super::unit_name(unit),
                super::unit_name(e.unit)
            ),
        );
        return;
    }
    let (Some(columns), Some(column_width), Some(gutter), Some(start), Some(end)) = (
        g.columns,
        g.column_width,
        g.gutter,
        g.margin_inline_start,
        g.margin_inline_end,
    ) else {
        return;
    };
    let candidate = Grid {
        id: SystemId(e.id.clone()),
        unit,
        container_inline_size: e.container,
        columns,
        column_width,
        gutter,
        margin_inline_start: start,
        margin_inline_end: end,
        provenance: Default::default(),
    };
    let total = crate::validate::grid_total(&candidate);
    let adds_up = crate::validate::grid_adds_up(&candidate);
    out.feasibility.push(FeasibilityItem {
        constraint: format!("grid.{}", e.id),
        subject: Some(e.id.clone()),
        status: if adds_up {
            Feasibility::Feasible
        } else {
            Feasibility::Infeasible
        },
        reason: (!adds_up).then_some(FeasibilityReason::DoesNotAddUp),
        method: GRID_ADDS_UP.into(),
        about: level.base(),
        value: Some(Quantity { value: total, unit }),
        limit: Some(Quantity {
            value: e.container,
            unit,
        }),
        detail: format!(
            "margins + {columns} columns + {} gutters = {total}; the container is {}",
            columns.saturating_sub(1),
            e.container
        ),
    });
    if !adds_up {
        out.unplanned(
            TargetKind::Grid,
            e.id.clone(),
            UnplannedReason::Infeasible,
            Some(GRID_ADDS_UP),
            Vec::new(),
            "the declared margins, columns and gutters do not add up to the container",
        );
        return;
    }
    let provenance = out.derive(
        format!("grid.{}", e.id),
        PASSTHROUGH,
        vec![
            Input::new("unit", unit, level.field("unit")),
            Input::new(
                "container_inline_size",
                e.container,
                e.container_from.clone(),
            ),
            Input::new("columns", columns, level.field("columns")),
            Input::new("column_width", column_width, level.field("column_width")),
            Input::new("gutter", gutter, level.field("gutter")),
            Input::new(
                "margin_inline_start",
                start,
                level.field("margin_inline_start"),
            ),
            Input::new("margin_inline_end", end, level.field("margin_inline_end")),
        ],
    );
    out.system.grids.push(Grid {
        provenance,
        ..candidate
    });
}
