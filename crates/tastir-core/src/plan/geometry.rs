//! The geometric system: the spacing scale, the vertical rhythm and a grid for each space entry,
//! in logical coordinates (margins at `inline-start` and `inline-end`, so a mirror plans the same).
//! The methods are those of ADR-0018.
//!
//! - [`GRID_SOLVE`]: a grid declared with **one** of its five parts left out (the columns, the
//!   column width, the gutter, or a margin) is solved in whole numbers of its unit from the one
//!   equation `margin-start + margin-end + columns × column-width + (columns − 1) × gutter =
//!   container`. The arithmetic is exact (integers). When no whole solution exists the grid is not
//!   planned, and the implicit item `grid.<entry>` says why: `not-an-integer` (a length, or the
//!   solution, is not a whole number), `below-minimum` (the declared parts do not fit: a negative
//!   margin or gutter, or a column narrower than 1), `does-not-add-up`. Two or more parts left out
//!   leave the equation undetermined: they are listed as missing, and nothing is invented.
//! - [`RHYTHM_FROM_BASE`]: with a base unit and no rhythm declared, the rhythm step is the base
//!   unit, counted from the container's block-start edge. It reads no line height: line heights
//!   are rounded up to the rhythm afterwards, so there is no cycle (ADR-0017 §6, ADR-0018).
//! - [`SPACING_FROM_BASE`]: with a base unit and no spacing scale declared, the allowed spacings
//!   are every whole multiple of the base unit that fits in the widest container of the space.
//!   No multiple is left out: choosing some would be a design choice.
//!
//! A primitive declared in full passes through, and a declared grid is checked to add up to its
//! container. A choice group declared in part is not completed from the base unit: groups are
//! taken whole (ADR-0016).

use crate::common::{Quantity, SystemId, Unit};
use crate::contract::{Grid, MOST_COLUMNS, Rhythm, SpacingScale};
use crate::intent::GridChoice;

use super::out::{Input, Out};
use super::resolve::{self, Ctx, Level};
use super::{
    Feasibility, FeasibilityItem, FeasibilityReason, GRID_ADDS_UP, GRID_SOLVE, PASSTHROUGH,
    RHYTHM_FROM_BASE, RHYTHM_ID, SPACING_FROM_BASE, SPACING_ID, TargetKind, UnplannedReason,
};

/// The most multiples [`SPACING_FROM_BASE`] writes. A guard against a base unit far too small for
/// its space (a contract listing millions of values), not a design limit: past it the scale is not
/// planned and the item says so.
const MOST_MULTIPLES: f64 = 4096.0;

/// The largest length the solver takes: every whole number up to it is exact in binary64.
const LARGEST_LENGTH: f64 = 9_007_199_254_740_992.0;

pub(super) fn plan(ctx: &Ctx<'_>, out: &mut Out) {
    spacing(ctx, out);
    rhythm(ctx, out);
    for e in &ctx.entries {
        grid(ctx, e, out);
    }
}

fn spacing(ctx: &Ctx<'_>, out: &mut Out) {
    let Some((g, level)) = resolve::group(ctx, "spacing", |c| c.spacing.as_ref()) else {
        spacing_from_base(ctx, out);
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

/// `spacing.from-base-unit/1`.
fn spacing_from_base(ctx: &Ctx<'_>, out: &mut Out) {
    let Some((b, level)) = resolve::group(ctx, "base_unit", |c| c.base_unit.as_ref()) else {
        return;
    };
    // The widest container of the space; the first of them when several are as wide.
    let Some(widest) = ctx
        .entries
        .iter()
        .reduce(|a, e| if e.container > a.container { e } else { a })
    else {
        return;
    };
    // A conversion that overflows gives no width either.
    let Some(width) =
        super::convert(widest.container, widest.unit, b.unit).filter(|w| w.is_finite())
    else {
        out.unplanned(
            TargetKind::Spacing,
            SPACING_ID,
            UnplannedReason::UnitMismatch,
            Some(SPACING_FROM_BASE),
            vec![level.field("unit")],
            "the widest container does not convert to the unit of the base unit",
        );
        return;
    };
    let count = whole_steps(width / b.value);
    let u = super::unit_name(b.unit);
    let failure = if count < 1.0 {
        Some((
            FeasibilityReason::AboveMaximum,
            format!(
                "the base unit ({} {u}) is wider than the widest container ({width} {u}): no multiple of it fits",
                b.value
            ),
        ))
    } else if count > MOST_MULTIPLES {
        Some((
            FeasibilityReason::BelowMinimum,
            format!(
                "the base unit ({} {u}) is too small for the widest container ({width} {u}): more than {MOST_MULTIPLES} multiples",
                b.value
            ),
        ))
    } else {
        None
    };
    if let Some((reason, detail)) = failure {
        let limit = if reason == FeasibilityReason::AboveMaximum {
            width
        } else {
            width / MOST_MULTIPLES
        };
        out.feasibility.push(FeasibilityItem {
            constraint: format!("spacing.{SPACING_ID}"),
            subject: None,
            status: Feasibility::Infeasible,
            reason: Some(reason),
            method: SPACING_FROM_BASE.into(),
            about: level.base(),
            value: Some(Quantity {
                value: b.value,
                unit: b.unit,
            }),
            limit: Some(Quantity {
                value: limit,
                unit: b.unit,
            }),
            detail: detail.clone(),
        });
        out.unplanned(
            TargetKind::Spacing,
            SPACING_ID,
            UnplannedReason::Infeasible,
            Some(SPACING_FROM_BASE),
            Vec::new(),
            detail,
        );
        return;
    }
    let multiples: Vec<f64> = (1..=count as u32).map(f64::from).collect();
    let provenance = out.derive(
        format!("spacing.{SPACING_ID}"),
        SPACING_FROM_BASE,
        vec![
            Input::new("unit", b.unit, level.field("unit")),
            Input::new("value", b.value, level.field("value")),
            Input::new(
                "container_inline_size",
                widest.container,
                widest.container_from.clone(),
            ),
        ],
    );
    out.annotate(
        &provenance,
        Vec::new(),
        Some(format!(
            "every whole multiple of the base unit that fits in the widest container ({width} {u}): 1 to {count}"
        )),
    );
    out.system.spacing.push(SpacingScale {
        id: SystemId(SPACING_ID.into()),
        unit: b.unit,
        base: b.value,
        multiples,
        provenance,
    });
}

/// How many whole steps fit in a quotient, counting a quotient that differs from a whole number
/// only by its binary representation (0.3 / 0.1) as that number.
fn whole_steps(q: f64) -> f64 {
    let nearest = (q + 0.5).floor();
    if (q - nearest).abs() <= 1e-9 * q.abs().max(1.0) {
        nearest
    } else {
        q.floor()
    }
}

fn rhythm(ctx: &Ctx<'_>, out: &mut Out) {
    let Some((g, level)) = resolve::group(ctx, "rhythm", |c| c.rhythm.as_ref()) else {
        rhythm_from_base(ctx, out);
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

/// `rhythm.from-base-unit/1`.
fn rhythm_from_base(ctx: &Ctx<'_>, out: &mut Out) {
    let Some((b, level)) = resolve::group(ctx, "base_unit", |c| c.base_unit.as_ref()) else {
        return;
    };
    let provenance = out.derive(
        format!("rhythm.{RHYTHM_ID}"),
        RHYTHM_FROM_BASE,
        vec![
            Input::new("unit", b.unit, level.field("unit")),
            Input::new("value", b.value, level.field("value")),
        ],
    );
    out.annotate(
        &provenance,
        Vec::new(),
        Some(
            "the step is the base unit, counted from the container's block-start edge (origin 0); line heights are then rounded up to whole steps"
                .to_owned(),
        ),
    );
    out.system.rhythms.push(Rhythm {
        id: SystemId(RHYTHM_ID.into()),
        unit: b.unit,
        step: b.value,
        origin: 0.0,
        provenance,
    });
}

/// The five parts of a grid, as declared.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Parts {
    columns: Option<u32>,
    column_width: Option<f64>,
    gutter: Option<f64>,
    margin_inline_start: Option<f64>,
    margin_inline_end: Option<f64>,
}

impl Parts {
    fn of(g: &GridChoice) -> Parts {
        Parts {
            columns: g.columns,
            column_width: g.column_width,
            gutter: g.gutter,
            margin_inline_start: g.margin_inline_start,
            margin_inline_end: g.margin_inline_end,
        }
    }

    /// The names of the parts left out, in the order of the format.
    fn missing(&self) -> Vec<&'static str> {
        [
            ("columns", self.columns.is_none()),
            ("column_width", self.column_width.is_none()),
            ("gutter", self.gutter.is_none()),
            ("margin_inline_start", self.margin_inline_start.is_none()),
            ("margin_inline_end", self.margin_inline_end.is_none()),
        ]
        .into_iter()
        .filter_map(|(name, absent)| absent.then_some(name))
        .collect()
    }
}

/// A grid with every part.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Complete {
    columns: u32,
    column_width: f64,
    gutter: f64,
    margin_inline_start: f64,
    margin_inline_end: f64,
}

/// Why a grid with one part left out has no solution.
#[derive(Debug, Clone, PartialEq)]
enum Unsolved {
    /// No whole-number value of the part satisfies the equation.
    Infeasible {
        reason: FeasibilityReason,
        /// The value at fault: a declared length, or the solution that is not allowed.
        value: Quantity,
        /// What it was compared with.
        limit: Option<Quantity>,
        detail: String,
    },
    /// Every value satisfies it (the gutter of a single column), so none is the solution.
    Undetermined,
}

/// Solve the one part of a grid that `parts` leaves out, in whole numbers of `unit`, so that the
/// grid fills `container` exactly. `parts` leaves out exactly one part; `None` otherwise.
fn solve(container: f64, unit: Unit, parts: Parts) -> Option<Result<Complete, Unsolved>> {
    if parts.missing().len() != 1 {
        return None;
    }
    Some(solve_one(container, unit, parts))
}

fn solve_one(container: f64, unit: Unit, p: Parts) -> Result<Complete, Unsolved> {
    let q = |value: f64| Quantity { value, unit };
    let count = |value: f64| Quantity {
        value,
        unit: Unit::Ratio,
    };
    let u = super::unit_name(unit);
    let infeasible = |reason, value: Quantity, limit: Option<Quantity>, detail: String| {
        Err(Unsolved::Infeasible {
            reason,
            value,
            limit,
            detail,
        })
    };
    // Every declared length is a whole number the arithmetic holds exactly.
    for (name, length) in [
        ("container_inline_size", Some(container)),
        ("column_width", p.column_width),
        ("gutter", p.gutter),
        ("margin_inline_start", p.margin_inline_start),
        ("margin_inline_end", p.margin_inline_end),
    ] {
        let Some(v) = length else { continue };
        if v.fract() != 0.0 {
            return infeasible(
                FeasibilityReason::NotAnInteger,
                q(v),
                None,
                format!("{name} is {v}, not a whole number of {u}: no grid in whole numbers"),
            );
        }
        if v > LARGEST_LENGTH {
            return infeasible(
                FeasibilityReason::AboveMaximum,
                q(v),
                Some(q(LARGEST_LENGTH)),
                format!("{name} is too large to solve exactly"),
            );
        }
    }
    if let Some(w) = p.column_width
        && w < 1.0
    {
        return infeasible(
            FeasibilityReason::BelowMinimum,
            q(w),
            Some(q(1.0)),
            format!("a column is at least 1 {u} wide"),
        );
    }
    let whole = |v: Option<f64>| v.unwrap_or(0.0) as i128;
    let c = container as i128;
    let n = i128::from(p.columns.unwrap_or(0));
    let w = whole(p.column_width);
    let g = whole(p.gutter);
    let start = whole(p.margin_inline_start);
    let end = whole(p.margin_inline_end);
    let ratio = |num: i128, den: i128| num as f64 / den as f64;
    let done = |columns: u32, w: i128, g: i128, start: i128, end: i128| {
        Ok(Complete {
            columns,
            column_width: w as f64,
            gutter: g as f64,
            margin_inline_start: start as f64,
            margin_inline_end: end as f64,
        })
    };
    if p.columns.is_none() {
        // n·(w + g) = container − start − end + g
        let (room, pitch) = (c - start - end + g, w + g);
        if room < pitch {
            return infeasible(
                FeasibilityReason::BelowMinimum,
                count(ratio(room, pitch)),
                Some(count(1.0)),
                format!(
                    "not even one column of {w} {u} fits between the margins {start} and {end} of a {c} {u} container"
                ),
            );
        }
        if room % pitch != 0 {
            let fits = room / pitch;
            return infeasible(
                FeasibilityReason::NotAnInteger,
                count(ratio(room, pitch)),
                None,
                format!(
                    "(container − margins + gutter) / (column + gutter) = {room} / {pitch} is not a whole number of columns: {fits} columns leave {} {u} over",
                    room % pitch
                ),
            );
        }
        let columns = room / pitch;
        let Some(columns) = u32::try_from(columns).ok().filter(|n| *n <= MOST_COLUMNS) else {
            return infeasible(
                FeasibilityReason::AboveMaximum,
                count(columns as f64),
                Some(count(f64::from(MOST_COLUMNS))),
                format!("{columns} columns: a grid has at most {MOST_COLUMNS}"),
            );
        };
        return done(columns, w, g, start, end);
    }
    let columns = p.columns.unwrap_or(0);
    let gutters = n - 1;
    if p.column_width.is_none() {
        let room = c - start - end - gutters * g;
        if room < n {
            return infeasible(
                FeasibilityReason::BelowMinimum,
                q(ratio(room, n)),
                Some(q(1.0)),
                format!(
                    "the margins and {gutters} gutters leave {room} {u} for {n} columns: less than 1 {u} each"
                ),
            );
        }
        if room % n != 0 {
            return infeasible(
                FeasibilityReason::NotAnInteger,
                q(ratio(room, n)),
                None,
                format!(
                    "column width = {room} / {n} is not a whole number: columns of {} {u} leave {} {u} over",
                    room / n,
                    room % n
                ),
            );
        }
        return done(columns, room / n, g, start, end);
    }
    if p.gutter.is_none() {
        let room = c - start - end - n * w;
        if gutters == 0 {
            return if room == 0 {
                Err(Unsolved::Undetermined)
            } else {
                infeasible(
                    FeasibilityReason::DoesNotAddUp,
                    q((start + end + w) as f64),
                    Some(q(container)),
                    format!(
                        "one column has no gutter, and margins {start} + {end} + column {w} is not the container {c}"
                    ),
                )
            };
        }
        if room < 0 {
            return infeasible(
                FeasibilityReason::BelowMinimum,
                q(ratio(room, gutters)),
                Some(q(0.0)),
                format!(
                    "the margins and {n} columns of {w} {u} are wider than the container {c} {u}"
                ),
            );
        }
        if room % gutters != 0 {
            return infeasible(
                FeasibilityReason::NotAnInteger,
                q(ratio(room, gutters)),
                None,
                format!(
                    "gutter = {room} / {gutters} is not a whole number: gutters of {} {u} leave {} {u} over",
                    room / gutters,
                    room % gutters
                ),
            );
        }
        return done(columns, w, room / gutters, start, end);
    }
    // One margin is left out: it takes what the rest leaves.
    let other = if p.margin_inline_start.is_none() {
        end
    } else {
        start
    };
    let margin = c - other - n * w - gutters * g;
    if margin < 0 {
        return infeasible(
            FeasibilityReason::BelowMinimum,
            q(margin as f64),
            Some(q(0.0)),
            format!(
                "the other margin, {n} columns of {w} and {gutters} gutters of {g} are wider than the container {c} {u}"
            ),
        );
    }
    if p.margin_inline_start.is_none() {
        done(columns, w, g, margin, end)
    } else {
        done(columns, w, g, start, margin)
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
    let parts = Parts::of(g);
    match (
        parts.columns,
        parts.column_width,
        parts.gutter,
        parts.margin_inline_start,
        parts.margin_inline_end,
    ) {
        (Some(columns), Some(column_width), Some(gutter), Some(start), Some(end)) => declared_grid(
            e,
            &level,
            unit,
            Complete {
                columns,
                column_width,
                gutter,
                margin_inline_start: start,
                margin_inline_end: end,
            },
            out,
        ),
        _ => solved_grid(e, &level, unit, parts, out),
    }
}

fn candidate(e: &resolve::Entry, unit: Unit, g: Complete) -> Grid {
    Grid {
        id: SystemId(e.id.clone()),
        unit,
        container_inline_size: e.container,
        columns: g.columns,
        column_width: g.column_width,
        gutter: g.gutter,
        margin_inline_start: g.margin_inline_start,
        margin_inline_end: g.margin_inline_end,
        provenance: Default::default(),
    }
}

/// The inputs every grid derivation has: the unit, the container, and the parts declared.
fn grid_inputs(e: &resolve::Entry, level: &Level, unit: Unit, parts: Parts) -> Vec<Input> {
    let mut inputs = vec![
        Input::new("unit", unit, level.field("unit")),
        Input::new(
            "container_inline_size",
            e.container,
            e.container_from.clone(),
        ),
    ];
    if let Some(v) = parts.columns {
        inputs.push(Input::new("columns", v, level.field("columns")));
    }
    for (name, v) in [
        ("column_width", parts.column_width),
        ("gutter", parts.gutter),
        ("margin_inline_start", parts.margin_inline_start),
        ("margin_inline_end", parts.margin_inline_end),
    ] {
        if let Some(v) = v {
            inputs.push(Input::new(name, v, level.field(name)));
        }
    }
    inputs
}

/// A grid declared in full: it passes through when it adds up to its container.
fn declared_grid(e: &resolve::Entry, level: &Level, unit: Unit, g: Complete, out: &mut Out) {
    let grid = candidate(e, unit, g);
    let total = crate::validate::grid_total(&grid);
    let adds_up = crate::validate::grid_adds_up(&grid);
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
        // Lengths near the largest number can overflow their sum.
        value: total.is_finite().then_some(Quantity { value: total, unit }),
        limit: Some(Quantity {
            value: e.container,
            unit,
        }),
        detail: format!(
            "margins + {} columns + {} gutters = {total}; the container is {}",
            g.columns,
            g.columns.saturating_sub(1),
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
    let parts = Parts {
        columns: Some(g.columns),
        column_width: Some(g.column_width),
        gutter: Some(g.gutter),
        margin_inline_start: Some(g.margin_inline_start),
        margin_inline_end: Some(g.margin_inline_end),
    };
    let provenance = out.derive(
        format!("grid.{}", e.id),
        PASSTHROUGH,
        grid_inputs(e, level, unit, parts),
    );
    out.system.grids.push(Grid { provenance, ..grid });
}

/// A grid declared in part: `grid.integer-solve/1`.
fn solved_grid(e: &resolve::Entry, level: &Level, unit: Unit, parts: Parts, out: &mut Out) {
    let missing = parts.missing();
    let sources = || missing.iter().map(|name| level.field(name)).collect();
    let Some(solution) = solve(e.container, unit, parts) else {
        out.unplanned(
            TargetKind::Grid,
            e.id.clone(),
            UnplannedReason::InputMissing,
            Some(GRID_SOLVE),
            sources(),
            format!(
                "margins + columns × column width + gutters = container is one equation: it gives one part, and {} are left out ({}); declare all but one of them",
                missing.len(),
                missing.join(", ")
            ),
        );
        return;
    };
    let solved = missing[0];
    match solution {
        Err(Unsolved::Undetermined) => out.unplanned(
            TargetKind::Grid,
            e.id.clone(),
            UnplannedReason::InputMissing,
            Some(GRID_SOLVE),
            sources(),
            "a grid of one column has no gutter between columns: any gutter fills the container, so it is not solved but declared",
        ),
        Err(Unsolved::Infeasible {
            reason,
            value,
            limit,
            detail,
        }) => {
            out.feasibility.push(FeasibilityItem {
                constraint: format!("grid.{}", e.id),
                subject: Some(e.id.clone()),
                status: Feasibility::Infeasible,
                reason: Some(reason),
                method: GRID_SOLVE.into(),
                about: level.base(),
                value: Some(value),
                limit,
                detail: detail.clone(),
            });
            out.unplanned(
                TargetKind::Grid,
                e.id.clone(),
                UnplannedReason::Infeasible,
                Some(GRID_SOLVE),
                Vec::new(),
                detail,
            );
        }
        Ok(g) => {
            let grid = candidate(e, unit, g);
            let total = crate::validate::grid_total(&grid);
            let value = match solved {
                "columns" => f64::from(g.columns),
                "column_width" => g.column_width,
                "gutter" => g.gutter,
                "margin_inline_start" => g.margin_inline_start,
                _ => g.margin_inline_end,
            };
            let note = format!(
                "{solved} = {value}: margins {} + {}, columns {} × {}, gutters {} × {}, in all {}",
                g.margin_inline_start,
                g.margin_inline_end,
                g.columns,
                g.column_width,
                g.columns.saturating_sub(1),
                g.gutter,
                e.container
            );
            out.feasibility.push(FeasibilityItem {
                constraint: format!("grid.{}", e.id),
                subject: Some(e.id.clone()),
                status: Feasibility::Feasible,
                reason: None,
                method: GRID_SOLVE.into(),
                about: level.base(),
                value: Some(Quantity { value: total, unit }),
                limit: Some(Quantity {
                    value: e.container,
                    unit,
                }),
                detail: note.clone(),
            });
            let provenance = out.derive(
                format!("grid.{}", e.id),
                GRID_SOLVE,
                grid_inputs(e, level, unit, parts),
            );
            out.annotate(&provenance, Vec::new(), Some(note));
            out.system.grids.push(Grid { provenance, ..grid });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const U: Unit = Unit::CssPx;

    fn parts(n: u32, w: i64, g: i64, s: i64, e: i64) -> Parts {
        Parts {
            columns: Some(n),
            column_width: Some(w as f64),
            gutter: Some(g as f64),
            margin_inline_start: Some(s as f64),
            margin_inline_end: Some(e as f64),
        }
    }

    fn without(mut p: Parts, part: usize) -> Parts {
        match part {
            0 => p.columns = None,
            1 => p.column_width = None,
            2 => p.gutter = None,
            3 => p.margin_inline_start = None,
            _ => p.margin_inline_end = None,
        }
        p
    }

    /// The equation in plain integers, the reference the solver is checked against.
    fn total(n: i64, w: i64, g: i64, s: i64, e: i64) -> i64 {
        s + e + n * w + (n - 1) * g
    }

    /// Every whole value of the part left out that fills the container, found by trying them all.
    fn by_trial(c: i64, p: [i64; 5], part: usize) -> Vec<i64> {
        let lowest = if part < 2 { 1 } else { 0 };
        (lowest..=c.max(1) + 1)
            .filter(|&x| {
                let mut v = p;
                v[part] = x;
                total(v[0], v[1], v[2], v[3], v[4]) == c
            })
            .collect()
    }

    /// Over every small grid: the solver finds the solution trying every value finds, and says
    /// there is none exactly when there is none.
    #[test]
    fn the_solver_agrees_with_trying_every_whole_value() {
        let (mut solved, mut refused) = (0, 0);
        for c in [1, 7, 24, 40, 97, 120] {
            for n in 1..=5 {
                for w in [1, 3, 8, 20] {
                    for g in [0, 2, 8] {
                        for s in [0, 4, 9] {
                            for e in [0, 4] {
                                let full = [n, w, g, s, e];
                                let p = parts(n as u32, w, g, s, e);
                                for part in 0..5 {
                                    let want = by_trial(c, full, part);
                                    match solve(c as f64, U, without(p, part)).unwrap() {
                                        Ok(x) => {
                                            solved += 1;
                                            let got = [
                                                i64::from(x.columns),
                                                x.column_width as i64,
                                                x.gutter as i64,
                                                x.margin_inline_start as i64,
                                                x.margin_inline_end as i64,
                                            ];
                                            assert_eq!(
                                                want,
                                                vec![got[part]],
                                                "c={c} {full:?} {part}"
                                            );
                                            let mut expected = full;
                                            expected[part] = got[part];
                                            assert_eq!(got, expected, "declared parts are kept");
                                            assert_eq!(
                                                total(got[0], got[1], got[2], got[3], got[4]),
                                                c
                                            );
                                        }
                                        Err(Unsolved::Undetermined) => {
                                            assert!(part == 2 && n == 1 && want.len() > 1);
                                        }
                                        Err(Unsolved::Infeasible { .. }) => {
                                            refused += 1;
                                            assert!(
                                                want.is_empty(),
                                                "c={c} {full:?} {part}: {want:?}"
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(
            solved > 500 && refused > 500,
            "{solved} solved, {refused} refused"
        );
    }

    fn scaled(p: Parts, k: f64) -> Parts {
        Parts {
            columns: p.columns,
            column_width: p.column_width.map(|v| v * k),
            gutter: p.gutter.map(|v| v * k),
            margin_inline_start: p.margin_inline_start.map(|v| v * k),
            margin_inline_end: p.margin_inline_end.map(|v| v * k),
        }
    }

    /// Scaling every length scales every length of the solution and keeps the number of columns.
    #[test]
    fn a_solution_scales_with_its_lengths() {
        let p = parts(12, 70, 24, 48, 48);
        for part in 0..5 {
            let base = solve(1200.0, U, without(p, part)).unwrap().unwrap();
            for k in [2.0, 3.0, 8.0, 1000.0] {
                let big = solve(1200.0 * k, U, without(scaled(p, k), part))
                    .unwrap()
                    .unwrap();
                assert_eq!(big.columns, base.columns);
                assert_eq!(big.column_width, base.column_width * k);
                assert_eq!(big.gutter, base.gutter * k);
                assert_eq!(big.margin_inline_start, base.margin_inline_start * k);
                assert_eq!(big.margin_inline_end, base.margin_inline_end * k);
            }
        }
    }

    /// Margins are logical: exchanging them exchanges them in the solution, and changes nothing
    /// else.
    #[test]
    fn exchanging_the_margins_exchanges_them_in_the_solution() {
        for (c, p) in [
            (360.0, parts(4, 68, 16, 24, 16)),
            (210.0, parts(2, 80, 6, 24, 20)),
            (1280.0, parts(12, 74, 24, 64, 64)),
        ] {
            let mirrored = Parts {
                margin_inline_start: p.margin_inline_end,
                margin_inline_end: p.margin_inline_start,
                ..p
            };
            for (part, twin) in [(0, 0), (1, 1), (2, 2), (3, 4), (4, 3)] {
                let a = solve(c, U, without(p, part)).unwrap().unwrap();
                let b = solve(c, U, without(mirrored, twin)).unwrap().unwrap();
                assert_eq!(a.columns, b.columns);
                assert_eq!(a.column_width, b.column_width);
                assert_eq!(a.gutter, b.gutter);
                assert_eq!(a.margin_inline_start, b.margin_inline_end);
                assert_eq!(a.margin_inline_end, b.margin_inline_start);
            }
        }
    }

    fn reason(c: f64, p: Parts) -> FeasibilityReason {
        match solve(c, U, p).unwrap() {
            Err(Unsolved::Infeasible { reason, .. }) => reason,
            other => panic!("expected no solution, got {other:?}"),
        }
    }

    #[test]
    fn each_failure_has_its_reason() {
        let p = parts(12, 70, 24, 48, 48);
        // 1280 − 96 − 264 = 920, not divisible by 12.
        assert_eq!(
            reason(1280.0, without(p, 1)),
            FeasibilityReason::NotAnInteger
        );
        // A fraction among the declared lengths, or a fractional container.
        let half = Parts {
            gutter: Some(6.5),
            ..p
        };
        assert_eq!(
            reason(1200.0, without(half, 1)),
            FeasibilityReason::NotAnInteger
        );
        assert_eq!(
            reason(1200.5, without(p, 3)),
            FeasibilityReason::NotAnInteger
        );
        // The columns and gutters alone are wider than the container.
        assert_eq!(
            reason(300.0, without(p, 1)),
            FeasibilityReason::BelowMinimum
        );
        assert_eq!(
            reason(300.0, without(p, 3)),
            FeasibilityReason::BelowMinimum
        );
        assert_eq!(
            reason(300.0, without(p, 2)),
            FeasibilityReason::BelowMinimum
        );
        assert_eq!(reason(90.0, without(p, 0)), FeasibilityReason::BelowMinimum);
        // A column of no width.
        let flat = Parts {
            column_width: Some(0.0),
            ..p
        };
        assert_eq!(
            reason(1200.0, without(flat, 3)),
            FeasibilityReason::BelowMinimum
        );
        // One column: the gutter does not enter the sum, and the rest must fill it.
        let one = parts(1, 100, 0, 10, 10);
        assert_eq!(
            reason(200.0, without(one, 2)),
            FeasibilityReason::DoesNotAddUp
        );
        assert_eq!(
            solve(120.0, U, without(one, 2)),
            Some(Err(Unsolved::Undetermined))
        );
        // More columns than a contract may hold (`validate` refuses past it): 4096, not 4097.
        let thin = Parts {
            column_width: Some(1.0),
            ..parts(1, 1, 1, 0, 0)
        };
        assert_eq!(
            solve(8191.0, U, without(thin, 0)).unwrap().unwrap().columns,
            MOST_COLUMNS
        );
        assert_eq!(
            reason(8193.0, without(thin, 0)),
            FeasibilityReason::AboveMaximum
        );
        // Beyond what binary64 holds exactly.
        assert_eq!(reason(1e17, without(p, 1)), FeasibilityReason::AboveMaximum);
    }

    #[test]
    fn two_parts_left_out_are_not_solved() {
        let p = parts(4, 68, 16, 24, 16);
        assert_eq!(solve(360.0, U, p), None);
        assert_eq!(solve(360.0, U, without(without(p, 3), 4)), None);
        assert_eq!(solve(360.0, U, without(without(p, 1), 2)), None);
    }

    #[test]
    fn whole_steps_forgive_only_the_binary_representation() {
        assert_eq!(whole_steps(0.3 / 0.1), 3.0);
        assert_eq!(whole_steps(300.0), 300.0);
        assert_eq!(whole_steps(299.999), 299.0);
        assert_eq!(whole_steps(0.5), 0.0);
    }
}
