//! `verify`: the difference between two scenes of the same document, before and after an edit
//! (charter §5.3, ADR-0007). Pure functions; no I/O.
//!
//! Elements are matched by their identifiers. The elements an edit was aimed at are the
//! **targets**; an element inside a target moves with it and counts as part of it. Everything
//! else must stay where it was. [`diff`] reports:
//!
//! - **what changed**: every element whose geometry moved beyond the declared tolerance, each
//!   difference with the geometry it was measured on ([`Part`]), its logical edge shifts and its
//!   unit ([`Displacement`]);
//! - **what improved and what got worse**: the declared [`Objective`]s, each measured on both
//!   scenes with the core predicates ([`crate::measure`]);
//! - **side effects** ([`SideEffect`]), the reasons ADR-0007 rejects an edit for:
//!   - a non-target element moved (`sibling-moved`): any of its named geometries, line boxes or
//!     baselines moved by more than the tolerance;
//!   - the wrapping of a text changed (`wrap-changed`): its number of lines, or the range of any
//!     line, targets included;
//!   - a new clip (`new-clip`): a geometry now sticks out of its element's clip rectangle further
//!     than it did, targets included;
//!   - a non-target geometry that was known became unknown (`unverifiable`), an element appeared
//!     or disappeared, or the computed style of a non-target that did not move changed
//!     (`style-changed`: the edit reached an element it was not aimed at).
//!
//! The [`Verdict`] accepts the edit only when there is no side effect, every objective is met
//! after it, and the targets changed at all (`no-effect` otherwise). A repair is never declared
//! successful without this second measurement.
//!
//! Values are in the unit of the root frame of the scenes (both must agree), edge shifts are
//! logical (positive toward the end of the axis, for the direction of the element's containing
//! block, ADR-0006), so mirroring both scenes leaves every reported shift unchanged.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::common::{Axis, ElementId, GeometryKind, LogicalEdge, Measured, Quantity, Rect, Unit};
use crate::contract::{CenterTarget, Tolerance};
use crate::geom::edges::{LogicalRect, Orientation};
use crate::geom::frames::{self, FrameTree};
use crate::measure::{self, ClipBounds, MeasureError, SceneView};
use crate::scene::{Element, Scene, YAxis};

/// Tag of a verification report.
pub const REPORT_FORMAT: &str = "tastir.verify/0.1";

/// What a verification compares: the targets of the edit, the tolerance below which a geometry
/// has not moved, and the objectives the edit is meant to improve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerifyRequest {
    /// The elements the edit was aimed at. Their descendants count as part of them.
    #[serde(default)]
    pub targets: Vec<ElementId>,
    /// A geometry that moved by at most this much has not moved. In the scenes' root unit.
    pub tolerance: Tolerance,
    /// What the edit is meant to achieve, measured on both scenes.
    #[serde(default)]
    pub objectives: Vec<Objective>,
}

/// A measured objective: a predicate of [`crate::measure`] and the value it should have.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Objective {
    /// `subject` centred in `container` along `axis` by `target` ([`measure::center`]), at the
    /// declared `offset` toward the end of the axis (0 when absent), within `tolerance`.
    Center {
        /// The centred element.
        subject: ElementId,
        /// The element it is centred in (its `layout` box).
        container: ElementId,
        /// The axis.
        axis: Axis,
        /// What is centred.
        target: CenterTarget,
        /// Declared offset of the target from the centre line, toward the end of the axis.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        offset: Option<Quantity>,
        /// Largest accepted deviation from the offset.
        tolerance: Tolerance,
    },
    /// The `edge` of `subject` on the same edge of `reference` ([`measure::align_edge`]), both
    /// on `geometry`, within `tolerance`.
    AlignEdge {
        /// The element that should be aligned.
        subject: ElementId,
        /// The element it is aligned with.
        reference: ElementId,
        /// The logical edge.
        edge: LogicalEdge,
        /// The geometry both are measured on.
        geometry: GeometryKind,
        /// Largest accepted deviation.
        tolerance: Tolerance,
    },
}

impl Objective {
    /// The element the objective is about (the one an edit would move).
    pub fn subject(&self) -> &ElementId {
        match self {
            Objective::Center { subject, .. } | Objective::AlignEdge { subject, .. } => subject,
        }
    }

    /// Its tolerance.
    pub fn tolerance(&self) -> &Tolerance {
        match self {
            Objective::Center { tolerance, .. } | Objective::AlignEdge { tolerance, .. } => {
                tolerance
            }
        }
    }
}

/// Why two scenes cannot be compared.
#[derive(Debug, Clone, PartialEq)]
pub enum VerifyError {
    /// A predicate could not be asked (unknown element or frame).
    Measure(MeasureError),
    /// Two quantities that must share a unit do not.
    UnitMismatch {
        /// What carried the unit.
        what: String,
        /// The unit of the scenes' root frames.
        expected: Unit,
        /// The unit found.
        found: Unit,
    },
    /// A scene has two elements with one identifier: elements cannot be matched.
    DuplicateId(ElementId),
    /// A tolerance is negative or not finite.
    BadTolerance(String),
}

impl std::fmt::Display for VerifyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VerifyError::Measure(e) => write!(f, "{e}"),
            VerifyError::UnitMismatch {
                what,
                expected,
                found,
            } => write!(f, "{what} is in {found:?}, the scenes are in {expected:?}"),
            VerifyError::DuplicateId(id) => write!(f, "two elements have the id `{id}`"),
            VerifyError::BadTolerance(m) => write!(f, "tolerance: {m}"),
        }
    }
}

impl std::error::Error for VerifyError {}

impl From<MeasureError> for VerifyError {
    fn from(e: MeasureError) -> Self {
        VerifyError::Measure(e)
    }
}

impl From<frames::FrameError> for VerifyError {
    fn from(e: frames::FrameError) -> Self {
        VerifyError::Measure(MeasureError::Frame(e))
    }
}

/// Which geometry of an element a difference was measured on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "of", rename_all = "kebab-case")]
pub enum Part {
    /// One of the element's named geometries (ADR-0005).
    Element {
        /// The geometry.
        geometry: GeometryKind,
    },
    /// The rectangle of one line of its text (`TextLine.layout`).
    LineLayout {
        /// Line index, in block order.
        line: u32,
    },
    /// The alphabetic baseline of one line of its text.
    LineBaseline {
        /// Line index, in block order.
        line: u32,
    },
}

impl Part {
    /// Sort key: the element's geometries in their declared order, then the lines in block order.
    fn key(&self) -> (u8, u32, u8) {
        match self {
            Part::Element { geometry } => (
                0,
                0,
                match geometry {
                    GeometryKind::Layout => 0,
                    GeometryKind::Ink => 1,
                    GeometryKind::Control => 2,
                    GeometryKind::Visible => 3,
                },
            ),
            Part::LineLayout { line } => (1, *line, 0),
            Part::LineBaseline { line } => (1, *line, 1),
        }
    }
}

impl PartialOrd for Part {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Part {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.key().cmp(&other.key())
    }
}

/// A geometry as it was: a rectangle, or the physical y of a baseline.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Shape {
    /// A rectangle in the root frame.
    Rect(Rect),
    /// A baseline: its y in the root frame.
    Baseline(f64),
}

/// How far each logical edge moved (after − before), positive toward the end of its axis. A
/// baseline moves its two block edges together and has no inline edges (0).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeShift {
    /// The `inline-start` edge.
    pub inline_start: f64,
    /// The `inline-end` edge.
    pub inline_end: f64,
    /// The `block-start` edge.
    pub block_start: f64,
    /// The `block-end` edge.
    pub block_end: f64,
}

impl EdgeShift {
    /// The largest absolute shift.
    pub fn max_abs(&self) -> f64 {
        [
            self.inline_start,
            self.inline_end,
            self.block_start,
            self.block_end,
        ]
        .iter()
        .fold(0.0_f64, |m, v| m.max(v.abs()))
    }
}

/// One geometry of one element that moved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Displacement {
    /// The geometry.
    pub part: Part,
    /// Before the edit, in the root frame.
    pub before: Shape,
    /// After the edit, in the root frame.
    pub after: Shape,
    /// How far each logical edge moved.
    pub shift: EdgeShift,
    /// The largest of those shifts.
    pub max_abs: f64,
    /// Unit of every number above.
    pub unit: Unit,
}

/// A geometry that was known on one side and unknown on the other.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnownChange {
    /// The geometry.
    pub part: Part,
    /// Known before the edit.
    pub known_before: bool,
    /// Known after the edit.
    pub known_after: bool,
}

/// A computed style value that changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StyleChange {
    /// The property.
    pub property: String,
    /// Its value before (absent when the adapter did not report it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    /// Its value after.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

/// How an element relates to the targets of the edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Relation {
    /// One of the targets.
    Target,
    /// A descendant of a target (it moves with it).
    InsideTarget,
    /// An ancestor of a target.
    Ancestor,
    /// Shares its parent with a target.
    Sibling,
    /// Anything else.
    Other,
}

impl Relation {
    /// True for the targets and what is inside them.
    pub fn is_target(self) -> bool {
        matches!(self, Relation::Target | Relation::InsideTarget)
    }
}

/// Everything that changed on one element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ElementChange {
    /// The element.
    pub element: ElementId,
    /// How it relates to the targets.
    pub relation: Relation,
    /// Geometries that moved beyond the tolerance.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moved: Vec<Displacement>,
    /// Geometries that became known or unknown.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known: Vec<KnownChange>,
    /// Computed style values that changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub style: Vec<StyleChange>,
}

/// The wrapping of a text before and after.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WrapChange {
    /// The text element.
    pub element: ElementId,
    /// How it relates to the targets.
    pub relation: Relation,
    /// Number of lines before.
    pub lines_before: usize,
    /// Number of lines after.
    pub lines_after: usize,
    /// Line ranges before, `[start, end)` in code points.
    pub ranges_before: Vec<[u32; 2]>,
    /// Line ranges after.
    pub ranges_after: Vec<[u32; 2]>,
    /// True when the text content itself changed.
    pub content_changed: bool,
}

/// A geometry that sticks out of its element's clip rectangle further than before.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewClip {
    /// The element.
    pub element: ElementId,
    /// How it relates to the targets.
    pub relation: Relation,
    /// The geometry that is cut.
    pub geometry: GeometryKind,
    /// How far it stuck out on each logical side before (0 where it was inside, or unclipped).
    pub overflow_before: EdgeShift,
    /// How far it sticks out after.
    pub overflow_after: EdgeShift,
    /// Unit of the overflows.
    pub unit: Unit,
}

/// A reason to reject an edit (ADR-0007).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum SideEffect {
    /// An element that is not a target moved.
    SiblingMoved(ElementChange),
    /// The wrapping of a text changed.
    WrapChanged(WrapChange),
    /// A geometry is newly cut by its clip.
    NewClip(NewClip),
    /// A geometry of a non-target that was known is no longer: the edit cannot be verified there.
    Unverifiable(ElementChange),
    /// A non-target's computed style changed.
    StyleChanged(ElementChange),
    /// An element exists only after the edit.
    Appeared {
        /// The element.
        element: ElementId,
    },
    /// An element exists only before the edit.
    Disappeared {
        /// The element.
        element: ElementId,
        /// How it related to the targets.
        relation: Relation,
    },
}

impl SideEffect {
    /// The rejection reason this side effect gives.
    pub fn reason(&self) -> Reason {
        match self {
            SideEffect::SiblingMoved(_) => Reason::SiblingMoved,
            SideEffect::WrapChanged(_) => Reason::WrapChanged,
            SideEffect::NewClip(_) => Reason::NewClip,
            SideEffect::Unverifiable(_) => Reason::Unverifiable,
            SideEffect::StyleChanged(_) => Reason::StyleChanged,
            SideEffect::Appeared { .. } => Reason::Appeared,
            SideEffect::Disappeared { .. } => Reason::Disappeared,
        }
    }
}

/// How an objective moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Trend {
    /// Its deviation shrank by more than the tolerance of the comparison.
    Improved,
    /// Its deviation grew by more than that.
    Worsened,
    /// Neither.
    Unchanged,
    /// It could not be measured on one of the scenes.
    Unknown,
}

/// An objective measured on both scenes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectiveOutcome {
    /// The objective.
    pub objective: Objective,
    /// Its deviation before (measured − expected), or why it is unknown.
    pub before: Measured<f64>,
    /// Its deviation after.
    pub after: Measured<f64>,
    /// Unit of the deviations.
    pub unit: Unit,
    /// Within the objective's tolerance before (absent when unknown).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub met_before: Option<bool>,
    /// Within the objective's tolerance after.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub met_after: Option<bool>,
    /// Improved, worsened or unchanged.
    pub trend: Trend,
}

/// Why an edit is rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// A non-target element moved.
    SiblingMoved,
    /// The wrapping of a text changed.
    WrapChanged,
    /// A geometry is newly cut by a clip.
    NewClip,
    /// A non-target geometry became unknown.
    Unverifiable,
    /// A non-target's computed style changed.
    StyleChanged,
    /// An element appeared.
    Appeared,
    /// An element disappeared.
    Disappeared,
    /// An objective is not within its tolerance after the edit.
    ObjectiveNotMet,
    /// An objective could not be measured after the edit.
    ObjectiveUnknown,
    /// The targets did not change at all: the edit did nothing measurable.
    NoEffect,
}

/// Accept or reject, and why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Verdict {
    /// True when the edit is accepted.
    pub accepted: bool,
    /// The reasons it is not (empty when accepted), each once, in a fixed order.
    pub reasons: Vec<Reason>,
}

/// Element counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Counts {
    /// Elements in the scene before.
    pub before: usize,
    /// Elements in the scene after.
    pub after: usize,
    /// Elements found in both.
    pub matched: usize,
}

/// Objective trends counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trends {
    /// Improved objectives.
    pub improved: usize,
    /// Worsened objectives.
    pub worsened: usize,
    /// Unchanged objectives.
    pub unchanged: usize,
    /// Objectives unknown on either side.
    pub unknown: usize,
}

/// The difference between two scenes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Verification {
    /// [`REPORT_FORMAT`].
    pub format: String,
    /// Unit of every value in the report: the root unit of the scenes.
    pub unit: Unit,
    /// The tolerance below which a geometry has not moved.
    pub tolerance: Tolerance,
    /// The targets of the edit.
    pub targets: Vec<ElementId>,
    /// Element counts.
    pub elements: Counts,
    /// The objectives, measured before and after.
    pub objectives: Vec<ObjectiveOutcome>,
    /// The objectives' trends counted.
    pub trends: Trends,
    /// Every element that changed, targets included, in the order of the scene before.
    pub changes: Vec<ElementChange>,
    /// The side effects.
    pub side_effects: Vec<SideEffect>,
    /// Accept or reject.
    pub verdict: Verdict,
}

/// Relations of every element of a scene to the targets.
fn relations(scene: &Scene, targets: &BTreeSet<&ElementId>) -> BTreeMap<ElementId, Relation> {
    let parent: BTreeMap<&ElementId, Option<&ElementId>> = scene
        .elements
        .iter()
        .map(|e| (&e.id, e.parent.as_ref()))
        .collect();
    let ancestors = |id: &ElementId| {
        let mut out = Vec::new();
        let mut cur = parent.get(id).copied().flatten();
        while let Some(p) = cur {
            if out.contains(&p) || out.len() > parent.len() {
                break;
            }
            out.push(p);
            cur = parent.get(p).copied().flatten();
        }
        out
    };
    let mut target_ancestors = BTreeSet::new();
    let mut target_parents = BTreeSet::new();
    for t in targets {
        target_ancestors.extend(ancestors(t));
        if let Some(Some(p)) = parent.get(*t) {
            target_parents.insert(*p);
        }
    }
    scene
        .elements
        .iter()
        .map(|e| {
            let r = if targets.contains(&e.id) {
                Relation::Target
            } else if ancestors(&e.id).iter().any(|a| targets.contains(a)) {
                Relation::InsideTarget
            } else if target_ancestors.contains(&e.id) {
                Relation::Ancestor
            } else if e
                .parent
                .as_ref()
                .is_some_and(|p| target_parents.contains(p))
            {
                Relation::Sibling
            } else {
                Relation::Other
            };
            (e.id.clone(), r)
        })
        .collect()
}

fn index(scene: &Scene) -> Result<BTreeMap<&ElementId, &Element>, VerifyError> {
    let mut out = BTreeMap::new();
    for e in &scene.elements {
        if out.insert(&e.id, e).is_some() {
            return Err(VerifyError::DuplicateId(e.id.clone()));
        }
    }
    Ok(out)
}

fn logical_shift(before: &Rect, after: &Rect, o: Orientation) -> EdgeShift {
    let (b, a) = (LogicalRect::of(before, o), LogicalRect::of(after, o));
    EdgeShift {
        inline_start: a.inline_start - b.inline_start,
        inline_end: a.inline_end - b.inline_end,
        block_start: a.block_start - b.block_start,
        block_end: a.block_end - b.block_end,
    }
}

fn block_of(y: f64, y_axis: YAxis) -> f64 {
    match y_axis {
        YAxis::Down => y,
        YAxis::Up => -y,
    }
}

/// The geometries of an element that can be compared, in the root frame: `Some(Known)`,
/// `Some(Unknown)` or absent.
fn parts(
    view: &SceneView<'_>,
    tree: &FrameTree<'_>,
    e: &Element,
) -> Result<BTreeMap<Part, Measured<Shape>>, VerifyError> {
    let mut out = BTreeMap::new();
    let g = &e.geometry;
    for (kind, present) in [
        (GeometryKind::Layout, g.layout.is_some()),
        (GeometryKind::Ink, g.ink.is_some()),
        (GeometryKind::Control, g.control.is_some()),
        (GeometryKind::Visible, g.visible.is_some()),
    ] {
        if present {
            let m = match view.rect(&e.id, kind)? {
                Measured::Known(r) => Measured::Known(Shape::Rect(r)),
                Measured::Unknown(u) => Measured::Unknown(u),
            };
            out.insert(Part::Element { geometry: kind }, m);
        }
    }
    if let Some(text) = &e.text {
        let t = tree.to_root(&e.frame)?;
        let [_, b, c, d, _, f] = t.as_coeffs();
        let upright = b.abs() <= 1e-12 * d.abs() && c.abs() <= 1e-12 * d.abs();
        for (i, line) in text.lines.iter().enumerate() {
            let i = i as u32;
            let rect = match frames::exact_rect(&t, &line.layout) {
                Some(r) if line.layout.is_well_formed() => Measured::Known(Shape::Rect(r)),
                _ => Measured::unknown(crate::common::UnknownReason::NotApplicable),
            };
            out.insert(Part::LineLayout { line: i }, rect);
            let baseline = match line.baseline {
                Measured::Known(y) if y.is_finite() && upright => {
                    Measured::Known(Shape::Baseline(d * y + f))
                }
                Measured::Known(_) => {
                    Measured::unknown(crate::common::UnknownReason::NotApplicable)
                }
                Measured::Unknown(u) => Measured::Unknown(u),
            };
            out.insert(Part::LineBaseline { line: i }, baseline);
        }
    }
    Ok(out)
}

fn displacement(
    part: Part,
    before: Shape,
    after: Shape,
    o: Orientation,
    unit: Unit,
) -> Option<Displacement> {
    let shift = match (before, after) {
        (Shape::Rect(b), Shape::Rect(a)) => logical_shift(&b, &a, o),
        (Shape::Baseline(b), Shape::Baseline(a)) => {
            let d = block_of(a, o.y_axis) - block_of(b, o.y_axis);
            EdgeShift {
                block_start: d,
                block_end: d,
                ..EdgeShift::default()
            }
        }
        _ => return None,
    };
    Some(Displacement {
        part,
        before,
        after,
        max_abs: shift.max_abs(),
        shift,
        unit,
    })
}

/// The deviation of an objective on a scene: measured − expected.
pub fn deviation(
    view: &SceneView<'_>,
    objective: &Objective,
) -> Result<Measured<f64>, VerifyError> {
    let unit = view.unit()?;
    match objective {
        Objective::Center {
            subject,
            container,
            axis,
            target,
            offset,
            ..
        } => {
            let expected = match offset {
                None => 0.0,
                Some(q) if q.unit == unit => q.value,
                Some(q) => {
                    return Err(VerifyError::UnitMismatch {
                        what: format!("the offset of the centring of `{subject}`"),
                        expected: unit,
                        found: q.unit,
                    });
                }
            };
            let o = view.content_orientation(container)?;
            Ok(
                match measure::center(view, subject, container, *axis, *target, o)? {
                    Measured::Known(m) => Measured::Known(m.value.value - expected),
                    Measured::Unknown(u) => Measured::Unknown(u),
                },
            )
        }
        Objective::AlignEdge {
            subject,
            reference,
            edge,
            geometry,
            ..
        } => {
            let o = view.container_orientation(subject)?;
            Ok(
                match measure::align_edge(view, reference, subject, *edge, *geometry, o)? {
                    Measured::Known(m) => Measured::Known(m.value.value),
                    Measured::Unknown(u) => Measured::Unknown(u),
                },
            )
        }
    }
}

fn check_tolerance(t: &Tolerance, unit: Unit, what: &str) -> Result<(), VerifyError> {
    if !t.value.is_finite() || t.value < 0.0 {
        return Err(VerifyError::BadTolerance(format!(
            "{what}: {} is not a finite non-negative value",
            t.value
        )));
    }
    if t.unit != unit {
        return Err(VerifyError::UnitMismatch {
            what: what.to_owned(),
            expected: unit,
            found: t.unit,
        });
    }
    Ok(())
}

/// Compare two scenes of one document: the scene `before` an edit and the scene `after` it.
pub fn diff(
    before: &Scene,
    after: &Scene,
    request: &VerifyRequest,
) -> Result<Verification, VerifyError> {
    let (vb, va) = (SceneView::new(before), SceneView::new(after));
    let (tb, ta) = (FrameTree::new(before), FrameTree::new(after));
    let unit = vb.unit()?;
    if va.unit()? != unit {
        return Err(VerifyError::UnitMismatch {
            what: "the root frame of the scene after".into(),
            expected: unit,
            found: va.unit()?,
        });
    }
    check_tolerance(&request.tolerance, unit, "the verification tolerance")?;
    for o in &request.objectives {
        check_tolerance(
            o.tolerance(),
            unit,
            &format!("the objective on `{}`", o.subject()),
        )?;
    }
    let eps = request.tolerance.value;
    let (ib, ia) = (index(before)?, index(after)?);
    let targets: BTreeSet<&ElementId> = request.targets.iter().collect();
    let rel = relations(before, &targets);

    let mut changes = Vec::new();
    let mut side_effects = Vec::new();
    let mut matched = 0;
    for eb in &before.elements {
        let relation = rel.get(&eb.id).copied().unwrap_or(Relation::Other);
        let Some(ea) = ia.get(&eb.id) else {
            side_effects.push(SideEffect::Disappeared {
                element: eb.id.clone(),
                relation,
            });
            continue;
        };
        matched += 1;
        let o = va.container_orientation(&ea.id)?;
        let (pb, pa) = (parts(&vb, &tb, eb)?, parts(&va, &ta, ea)?);
        let mut change = ElementChange {
            element: eb.id.clone(),
            relation,
            moved: Vec::new(),
            known: Vec::new(),
            style: Vec::new(),
        };
        let all: BTreeSet<&Part> = pb.keys().chain(pa.keys()).collect();
        for part in all {
            match (pb.get(part), pa.get(part)) {
                (Some(Measured::Known(b)), Some(Measured::Known(a))) => {
                    if let Some(d) = displacement(*part, *b, *a, o, unit)
                        && d.max_abs > eps
                    {
                        change.moved.push(d);
                    }
                }
                (b, a) => {
                    let known_before = matches!(b, Some(Measured::Known(_)));
                    let known_after = matches!(a, Some(Measured::Known(_)));
                    if known_before != known_after {
                        change.known.push(KnownChange {
                            part: *part,
                            known_before,
                            known_after,
                        });
                    }
                }
            }
        }
        let keys: BTreeSet<&String> = eb.computed.keys().chain(ea.computed.keys()).collect();
        for k in keys {
            let (b, a) = (eb.computed.get(k), ea.computed.get(k));
            if b != a {
                change.style.push(StyleChange {
                    property: k.clone(),
                    before: b.cloned(),
                    after: a.cloned(),
                });
            }
        }

        // Wrapping: line count and line ranges, for every text (targets included).
        if let (Some(t0), Some(t1)) = (&eb.text, &ea.text) {
            let ranges = |t: &crate::scene::TextBlock| -> Vec<[u32; 2]> {
                t.lines
                    .iter()
                    .map(|l| [l.range.start, l.range.end])
                    .collect()
            };
            let (r0, r1) = (ranges(t0), ranges(t1));
            if r0 != r1 || t0.content != t1.content {
                side_effects.push(SideEffect::WrapChanged(WrapChange {
                    element: eb.id.clone(),
                    relation,
                    lines_before: r0.len(),
                    lines_after: r1.len(),
                    ranges_before: r0,
                    ranges_after: r1,
                    content_changed: t0.content != t1.content,
                }));
            }
        }

        // New clip: a geometry sticking out of the element's own clip further than before.
        if ea.clip.is_some() {
            for kind in [GeometryKind::Layout, GeometryKind::Ink] {
                let after_clip = match measure::clip(&va, &ea.id, kind, ClipBounds::OwnClip, o)? {
                    Measured::Known(c) => c.overflow,
                    Measured::Unknown(_) => continue,
                };
                let ob = vb.container_orientation(&eb.id)?;
                let before_clip = if eb.clip.is_some() {
                    match measure::clip(&vb, &eb.id, kind, ClipBounds::OwnClip, ob)? {
                        Measured::Known(c) => c.overflow,
                        Measured::Unknown(_) => continue,
                    }
                } else {
                    Default::default()
                };
                let as_shift = |s: crate::geom::Sides| EdgeShift {
                    inline_start: s.inline_start,
                    inline_end: s.inline_end,
                    block_start: s.block_start,
                    block_end: s.block_end,
                };
                let grew = [
                    LogicalEdge::InlineStart,
                    LogicalEdge::InlineEnd,
                    LogicalEdge::BlockStart,
                    LogicalEdge::BlockEnd,
                ]
                .iter()
                .any(|e| after_clip.get(*e) > before_clip.get(*e) + eps);
                if grew {
                    side_effects.push(SideEffect::NewClip(NewClip {
                        element: eb.id.clone(),
                        relation,
                        geometry: kind,
                        overflow_before: as_shift(before_clip),
                        overflow_after: as_shift(after_clip),
                        unit,
                    }));
                }
            }
        }

        if change.moved.is_empty() && change.known.is_empty() && change.style.is_empty() {
            continue;
        }
        if !relation.is_target() {
            if !change.moved.is_empty() {
                side_effects.push(SideEffect::SiblingMoved(change.clone()));
            }
            if change
                .known
                .iter()
                .any(|k| k.known_before && !k.known_after)
            {
                side_effects.push(SideEffect::Unverifiable(change.clone()));
            }
            // Some computed values are resolved from the layout (`width`, `transform-origin`):
            // they follow a move, which is reported already. A style change on an element that
            // did not move is the edit reaching where it was not aimed.
            if !change.style.is_empty() && change.moved.is_empty() {
                side_effects.push(SideEffect::StyleChanged(change.clone()));
            }
        }
        changes.push(change);
    }
    for ea in &after.elements {
        if !ib.contains_key(&ea.id) {
            side_effects.push(SideEffect::Appeared {
                element: ea.id.clone(),
            });
        }
    }

    let mut objectives = Vec::new();
    let mut trends = Trends::default();
    for obj in &request.objectives {
        let (b, a) = (deviation(&vb, obj)?, deviation(&va, obj)?);
        let tol = obj.tolerance().value;
        let met = |m: &Measured<f64>| m.known().map(|v| v.abs() <= tol);
        let trend = match (b.known(), a.known()) {
            (Some(b), Some(a)) if a.abs() < b.abs() - eps => Trend::Improved,
            (Some(b), Some(a)) if a.abs() > b.abs() + eps => Trend::Worsened,
            (Some(_), Some(_)) => Trend::Unchanged,
            _ => Trend::Unknown,
        };
        match trend {
            Trend::Improved => trends.improved += 1,
            Trend::Worsened => trends.worsened += 1,
            Trend::Unchanged => trends.unchanged += 1,
            Trend::Unknown => trends.unknown += 1,
        }
        objectives.push(ObjectiveOutcome {
            objective: obj.clone(),
            met_before: met(&b),
            met_after: met(&a),
            before: b,
            after: a,
            unit,
            trend,
        });
    }

    let mut reasons: BTreeSet<Reason> = side_effects.iter().map(SideEffect::reason).collect();
    for o in &objectives {
        match o.met_after {
            Some(false) => {
                reasons.insert(Reason::ObjectiveNotMet);
            }
            None => {
                reasons.insert(Reason::ObjectiveUnknown);
            }
            Some(true) => {}
        }
    }
    let targets_changed = changes.iter().any(|c| c.relation.is_target())
        || side_effects.iter().any(|s| match s {
            SideEffect::WrapChanged(w) => w.relation.is_target(),
            SideEffect::NewClip(n) => n.relation.is_target(),
            _ => false,
        });
    if !request.targets.is_empty() && !targets_changed {
        reasons.insert(Reason::NoEffect);
    }
    let reasons: Vec<Reason> = reasons.into_iter().collect();

    Ok(Verification {
        format: REPORT_FORMAT.into(),
        unit,
        tolerance: request.tolerance.clone(),
        targets: request.targets.clone(),
        elements: Counts {
            before: before.elements.len(),
            after: after.elements.len(),
            matched,
        },
        objectives,
        trends,
        changes,
        side_effects,
        verdict: Verdict {
            accepted: reasons.is_empty(),
            reasons,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::{Direction, GeometrySource, UnknownReason};
    use crate::logical::mirror_inline;
    use crate::scene::{
        AdapterInfo, ElementKind, Frame, Geometries, Geometry, Media, SceneFormat, SourceAnchor,
        SourceDocument, TextBlock, TextLine,
    };
    use crate::text::{OffsetUnit, TextRange};

    const PAGE: Rect = Rect {
        x0: 0.0,
        y0: 0.0,
        x1: 400.0,
        y1: 300.0,
    };

    fn r(x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
        Rect { x0, y0, x1, y1 }
    }

    /// An element: layout, optional ink, optional parent, optional clip, optional lines.
    #[derive(Clone)]
    struct Spec {
        id: &'static str,
        parent: Option<&'static str>,
        layout: Rect,
        ink: Option<Rect>,
        clip: Option<Rect>,
        lines: Vec<(u32, u32, Rect, f64)>,
        text: &'static str,
    }

    fn el(id: &'static str, parent: Option<&'static str>, layout: Rect) -> Spec {
        Spec {
            id,
            parent,
            layout,
            ink: None,
            clip: None,
            lines: vec![],
            text: "",
        }
    }

    fn element(i: usize, s: &Spec, direction: Direction) -> Element {
        Element {
            id: s.id.into(),
            kind: if s.lines.is_empty() {
                ElementKind::Box
            } else {
                ElementKind::Text
            },
            anchor: SourceAnchor::None,
            frame: "page".into(),
            parent: s.parent.map(ElementId::from),
            paint_order: i as u32,
            tag: None,
            direction,
            clip: s.clip,
            paint: None,
            geometry: Geometries {
                layout: Some(Geometry {
                    rect: s.layout,
                    source: GeometrySource::Adapter,
                }),
                ink: s.ink.map(|rect| {
                    Measured::Known(Geometry {
                        rect,
                        source: GeometrySource::CoreAnalytic,
                    })
                }),
                control: None,
                visible: None,
            },
            text: (!s.lines.is_empty()).then(|| TextBlock {
                content: s.text.into(),
                lines: s
                    .lines
                    .iter()
                    .map(|(a, b, rect, base)| TextLine {
                        range: TextRange {
                            start: *a,
                            end: *b,
                            unit: OffsetUnit::Codepoint,
                        },
                        layout: *rect,
                        baseline: Measured::Known(*base),
                    })
                    .collect(),
                runs: vec![],
            }),
            computed: Default::default(),
        }
    }

    fn scene(direction: Direction, specs: &[Spec]) -> Scene {
        Scene {
            format: SceneFormat::V0_2,
            source: SourceDocument {
                media: Media::Html,
                uri: None,
                sha256: None,
            },
            adapter: AdapterInfo {
                name: "test".into(),
                version: "0".into(),
                engine: None,
                platform: None,
            },
            root_frame: "page".into(),
            frames: vec![Frame {
                id: "page".into(),
                parent: None,
                unit: Unit::CssPx,
                y_axis: YAxis::Down,
                direction: Some(direction),
                transform: crate::scene::IDENTITY,
                device_pixel_ratio: None,
                extent: Some(PAGE),
            }],
            fonts: vec![],
            elements: specs
                .iter()
                .enumerate()
                .map(|(i, s)| element(i, s, direction))
                .collect(),
        }
    }

    fn mirror(s: &Scene) -> Scene {
        let mut m = s.clone();
        let flip = |d: Direction| match d {
            Direction::Ltr => Direction::Rtl,
            Direction::Rtl => Direction::Ltr,
        };
        m.frames[0].direction = m.frames[0].direction.map(flip);
        for e in &mut m.elements {
            e.direction = flip(e.direction);
            if let Some(g) = &mut e.geometry.layout {
                g.rect = mirror_inline(&g.rect, &PAGE);
            }
            if let Some(Measured::Known(g)) = &mut e.geometry.ink {
                g.rect = mirror_inline(&g.rect, &PAGE);
            }
            if let Some(c) = &mut e.clip {
                *c = mirror_inline(c, &PAGE);
            }
            if let Some(t) = &mut e.text {
                for l in &mut t.lines {
                    l.layout = mirror_inline(&l.layout, &PAGE);
                }
            }
        }
        m
    }

    fn tol(value: f64) -> Tolerance {
        Tolerance {
            value,
            unit: Unit::CssPx,
            reason: "test".into(),
        }
    }

    /// A button with an Arabic label whose ink sits 2 px low, and a neighbour button.
    fn buttons(dy: f64) -> Vec<Spec> {
        let mut label = el("label", Some("button"), r(20.0, 10.0 + dy, 60.0, 30.0 + dy));
        label.ink = Some(r(22.0, 16.0 + dy, 58.0, 28.0 + dy));
        label.lines = vec![(0, 3, r(20.0, 10.0 + dy, 60.0, 30.0 + dy), 25.0 + dy)];
        label.text = "حفظ";
        vec![
            el("button", None, r(10.0, 0.0, 70.0, 40.0)),
            label,
            el("next", None, r(80.0, 0.0, 140.0, 40.0)),
        ]
    }

    fn request() -> VerifyRequest {
        VerifyRequest {
            targets: vec!["label".into()],
            tolerance: tol(1.0 / 64.0),
            objectives: vec![Objective::Center {
                subject: "label".into(),
                container: "button".into(),
                axis: Axis::Block,
                target: CenterTarget::Ink,
                offset: None,
                tolerance: tol(0.25),
            }],
        }
    }

    #[test]
    fn a_target_that_moves_alone_is_accepted_and_improves() {
        // Ink centre at 22 in a box centred at 20: +2. Moving the label up by 2 centres it.
        for dir in [Direction::Ltr, Direction::Rtl] {
            let before = scene(dir, &buttons(0.0));
            let after = scene(dir, &buttons(-2.0));
            let v = diff(&before, &after, &request()).unwrap();
            assert!(v.verdict.accepted, "{:?}", v.verdict);
            assert_eq!(v.objectives[0].before, Measured::Known(2.0));
            assert_eq!(v.objectives[0].after, Measured::Known(0.0));
            assert_eq!(v.objectives[0].trend, Trend::Improved);
            assert_eq!(v.trends.improved, 1);
            assert_eq!(v.changes.len(), 1);
            let c = &v.changes[0];
            assert_eq!(
                (c.element.as_str(), c.relation),
                ("label", Relation::Target)
            );
            // layout, ink, the line box and the baseline all moved 2 px toward block-start.
            assert_eq!(c.moved.len(), 4);
            for d in &c.moved {
                assert_eq!(d.shift.block_start, -2.0);
                assert_eq!(d.max_abs, 2.0);
                assert_eq!(d.unit, Unit::CssPx);
            }
        }
    }

    #[test]
    fn a_moved_sibling_is_rejected_with_its_named_geometry() {
        let before = scene(Direction::Rtl, &buttons(0.0));
        let mut specs = buttons(-2.0);
        specs[2].layout = r(83.0, 0.0, 143.0, 40.0); // the next button pushed 3 px right
        let after = scene(Direction::Rtl, &specs);
        let v = diff(&before, &after, &request()).unwrap();
        assert!(!v.verdict.accepted);
        assert_eq!(v.verdict.reasons, vec![Reason::SiblingMoved]);
        let SideEffect::SiblingMoved(c) = &v.side_effects[0] else {
            panic!("{:?}", v.side_effects)
        };
        assert_eq!(c.element.as_str(), "next");
        assert_eq!(c.relation, Relation::Other);
        assert_eq!(
            c.moved[0].part,
            Part::Element {
                geometry: GeometryKind::Layout
            }
        );
        // RTL: moving right is moving toward inline-start, negative.
        assert_eq!(c.moved[0].shift.inline_start, -3.0);
    }

    #[test]
    fn a_shift_within_the_tolerance_is_not_a_move() {
        let before = scene(Direction::Ltr, &buttons(0.0));
        let mut specs = buttons(-2.0);
        specs[2].layout = r(80.01, 0.0, 140.01, 40.0);
        let v = diff(&before, &scene(Direction::Ltr, &specs), &request()).unwrap();
        assert!(v.verdict.accepted, "{:?}", v.side_effects);
    }

    #[test]
    fn a_changed_wrap_is_rejected_for_the_target_too() {
        let mut para = el("para", None, r(0.0, 0.0, 120.0, 40.0));
        para.text = "تسجيل الدخول";
        para.lines = vec![(0, 12, r(0.0, 0.0, 120.0, 20.0), 15.0)];
        let mut wrapped = para.clone();
        wrapped.lines = vec![
            (0, 6, r(40.0, 0.0, 120.0, 20.0), 15.0),
            (6, 12, r(50.0, 20.0, 120.0, 40.0), 35.0),
        ];
        let req = VerifyRequest {
            targets: vec!["para".into()],
            tolerance: tol(1.0 / 64.0),
            objectives: vec![],
        };
        let v = diff(
            &scene(Direction::Rtl, &[para]),
            &scene(Direction::Rtl, &[wrapped]),
            &req,
        )
        .unwrap();
        assert_eq!(v.verdict.reasons, vec![Reason::WrapChanged]);
        let SideEffect::WrapChanged(w) = &v.side_effects[0] else {
            panic!("{:?}", v.side_effects)
        };
        assert_eq!((w.lines_before, w.lines_after), (1, 2));
        assert_eq!(w.ranges_after, vec![[0, 6], [6, 12]]);
        assert!(!w.content_changed);
    }

    #[test]
    fn a_box_pushed_out_of_its_clip_is_a_new_clip() {
        let clip = Some(r(10.0, 0.0, 70.0, 40.0));
        let mut specs = buttons(0.0);
        specs[1].clip = clip;
        let mut moved = buttons(-14.0);
        moved[1].clip = clip;
        let v = diff(
            &scene(Direction::Ltr, &specs),
            &scene(Direction::Ltr, &moved),
            &request(),
        )
        .unwrap();
        assert!(v.verdict.reasons.contains(&Reason::NewClip));
        let clips: Vec<&NewClip> = v
            .side_effects
            .iter()
            .filter_map(|s| match s {
                SideEffect::NewClip(c) => Some(c),
                _ => None,
            })
            .collect();
        // The layout box (top at -4) sticks out 4 px at block-start; the ink (top at 2) does not.
        assert_eq!(clips.len(), 1);
        assert_eq!(clips[0].geometry, GeometryKind::Layout);
        assert_eq!(clips[0].overflow_after.block_start, 4.0);
        assert_eq!(clips[0].overflow_before.block_start, 0.0);
    }

    #[test]
    fn an_edit_that_changes_nothing_has_no_effect() {
        let s = scene(Direction::Ltr, &buttons(0.0));
        let v = diff(&s, &s, &request()).unwrap();
        assert!(v.verdict.reasons.contains(&Reason::NoEffect));
        assert!(v.verdict.reasons.contains(&Reason::ObjectiveNotMet));
        assert_eq!(v.objectives[0].trend, Trend::Unchanged);
    }

    #[test]
    fn appearing_disappearing_and_lost_geometry_are_side_effects() {
        let mut inked = el("inked", None, r(0.0, 50.0, 10.0, 60.0));
        inked.ink = Some(r(1.0, 51.0, 9.0, 59.0));
        let mut specs = buttons(0.0);
        specs.push(inked.clone());
        let before = scene(Direction::Ltr, &specs);
        let mut specs = buttons(-2.0);
        specs.retain(|s| s.id != "next");
        specs.push(el("new", None, r(0.0, 0.0, 1.0, 1.0)));
        specs.push(inked);
        let mut after = scene(Direction::Ltr, &specs);
        after.elements.last_mut().unwrap().geometry.ink =
            Some(Measured::unknown(UnknownReason::FontFileUnavailable));
        let v = diff(&before, &after, &request()).unwrap();
        for reason in [Reason::Appeared, Reason::Disappeared, Reason::Unverifiable] {
            assert!(
                v.verdict.reasons.contains(&reason),
                "{reason:?}: {:?}",
                v.verdict
            );
        }
    }

    #[test]
    fn mirroring_both_scenes_leaves_the_report_unchanged() {
        let before = scene(Direction::Ltr, &buttons(0.0));
        let mut specs = buttons(-2.0);
        specs[2].layout = r(83.0, 0.0, 143.0, 40.0);
        let after = scene(Direction::Ltr, &specs);
        let a = diff(&before, &after, &request()).unwrap();
        let b = diff(&mirror(&before), &mirror(&after), &request()).unwrap();
        assert_eq!(a.verdict, b.verdict);
        assert_eq!(a.objectives[0].before, b.objectives[0].before);
        assert_eq!(a.objectives[0].after, b.objectives[0].after);
        let shifts = |v: &Verification| -> Vec<EdgeShift> {
            v.changes
                .iter()
                .flat_map(|c| c.moved.iter().map(|d| d.shift))
                .collect()
        };
        assert_eq!(shifts(&a), shifts(&b));
    }

    #[test]
    fn units_and_tolerances_are_checked() {
        let s = scene(Direction::Ltr, &buttons(0.0));
        let mut req = request();
        req.tolerance.unit = Unit::Pt;
        assert!(matches!(
            diff(&s, &s, &req),
            Err(VerifyError::UnitMismatch { .. })
        ));
        req.tolerance = tol(-1.0);
        assert!(matches!(
            diff(&s, &s, &req),
            Err(VerifyError::BadTolerance(_))
        ));
    }

    #[test]
    fn a_style_change_off_target_is_a_side_effect_only_when_nothing_moved() {
        let before = scene(Direction::Ltr, &buttons(0.0));
        // The neighbour's colour changed and it did not move: the edit reached it.
        let mut after = scene(Direction::Ltr, &buttons(-2.0));
        after.elements[2]
            .computed
            .insert("color".into(), "rgb(255, 0, 0)".into());
        let v = diff(&before, &after, &request()).unwrap();
        assert_eq!(v.verdict.reasons, vec![Reason::StyleChanged]);
        // A layout-resolved value that follows a move is reported with the move, once.
        let mut specs = buttons(-2.0);
        specs[2].layout = r(83.0, 0.0, 146.0, 40.0);
        let mut after = scene(Direction::Ltr, &specs);
        after.elements[2]
            .computed
            .insert("width".into(), "63px".into());
        let v = diff(&before, &after, &request()).unwrap();
        assert_eq!(v.verdict.reasons, vec![Reason::SiblingMoved]);
    }

    #[test]
    fn the_report_serialises_with_tagged_side_effects() {
        let before = scene(Direction::Ltr, &buttons(0.0));
        let mut specs = buttons(-2.0);
        specs[2].layout = r(83.0, 0.0, 143.0, 40.0);
        let v = diff(&before, &scene(Direction::Ltr, &specs), &request()).unwrap();
        let json = serde_json::to_value(&v).unwrap();
        assert_eq!(json["format"], REPORT_FORMAT);
        assert_eq!(json["side_effects"][0]["kind"], "sibling-moved");
        assert_eq!(json["side_effects"][0]["moved"][0]["part"]["of"], "element");
        assert_eq!(json["verdict"]["reasons"][0], "sibling-moved");
        let back: Verification = serde_json::from_value(json).unwrap();
        assert_eq!(back, v);
    }
}
