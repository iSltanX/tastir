//! `check`: evaluate a contract on a scene into findings in three states (ADR-0002).
//!
//! Pure functions over two valid documents. Every finding names its rule, its elements (the
//! subject first, then what it was measured against), the geometry it used, and — for a verdict —
//! the measured and expected values in the scene's root unit with the tolerance; an abstention
//! names its reason. The measuring itself is the business of [`crate::measure`]; this module
//! decides which elements a rule covers, what the contract allows, and the verdict.
//!
//! # Semantics shared by the six rules
//!
//! - **No finding without a rule:** only the contract's rules produce findings, one per covered
//!   element (or per consecutive pair, for `spacing`).
//! - **Members** of a rule are the union of its roles' members, in role order, without repeats
//!   ([`select`]). An explicit id the scene does not have abstains (`no-match`).
//! - **Exceptions:** a member an exception of the rule selects abstains
//!   (`excepted-by-contract`, the exception's reason as detail), and is no peer of the others.
//! - **Proposed values are not checked:** a proposed rule abstains (`not-adopted`) on every
//!   member; a proposed grid likewise. A measured value that meets only a proposed allowed value
//!   abstains (`not-adopted`); one that meets no allowed value, adopted or proposed, violates.
//! - **The unknown stays unknown:** a geometry the scene does not know abstains
//!   (`font-file-unavailable` when that is why, `geometry-unknown` otherwise), never a zero.
//! - **Verdict:** `violation` when `|measured − expected| > tolerance`, `pass` otherwise, both in
//!   the root unit (the contract's units are converted; `rem` and ratios without a base cannot be).
//!   A deviation past the tolerance only by the binary representation of the numbers (16.1 − 16 is
//!   `0.10000000000000142`) is on it, not past it ([`within_tolerance`]).
//! - **The nearest allowed value** is the expected one. On a tie (a value halfway between two
//!   allowed values) the one most other members sit on wins, then the smaller: the delta is
//!   reported from the value the peers use, and the tie is stated in the evidence.
//!
//! The per-rule semantics are documented on [`check`].

pub mod select;
pub mod values;

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use crate::common::{
    Axis, Direction, ElementId, GeometryKind, LogicalEdge, Measured, Origin, Point, Quantity, Rect,
    Unit, UnknownReason, within_tolerance,
};
use crate::contract::CenterContainer;
use crate::contract::{
    AlignTarget, CenterTarget, Contract, GridLines, Rule, RuleKind, TypeProperty,
};
use crate::findings::{
    AbstainReason, Diagnostic, DocumentRef, EngineInfo, Evidence, Expected, Finding, Findings,
    FindingsFormat, Outcome,
};
use crate::geom::edges::{LogicalRect, Orientation};
use crate::measure::{self, ClipBounds, MeasureError, SceneView, rect as mrect};
use crate::scene::{Scene, YAxis};
use crate::validate::Issue;
use values::{Allowed, AllowedValue, convert, nearest, unit_name};

/// Name of the engine written into findings.
pub const ENGINE_NAME: &str = "tastir";

/// The engine that produced findings: this crate and its version.
pub fn engine() -> EngineInfo {
    EngineInfo {
        name: ENGINE_NAME.into(),
        version: concat!("tastir-core ", env!("CARGO_PKG_VERSION")).into(),
    }
}

/// Something the check could not do silently: an unresolved selector, an exception that covers
/// no member, an allowed value it could not use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// Stable code (for example `selector-unresolvable`).
    pub code: &'static str,
    /// Where in the contract, as a JSON-pointer-like path.
    pub path: String,
    /// Human message.
    pub message: String,
}

impl std::fmt::Display for Note {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} [{}] {}", self.path, self.code, self.message)
    }
}

/// What a drawn shape stands for in an annotated image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkRole {
    /// The element the finding is about.
    Subject,
    /// Another element it was measured against (a peer, a neighbour).
    Reference,
    /// The containing box it was measured in.
    Container,
    /// Where the contract expects the edge, centre or gap.
    Expected,
    /// Where it was measured.
    Measured,
    /// The part of the subject outside its container or clip.
    Overflow,
}

/// A shape in the root frame's coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mark {
    /// A rectangle.
    Box {
        /// The rectangle.
        rect: Rect,
        /// What it stands for.
        role: MarkRole,
    },
    /// A segment.
    Line {
        /// One end.
        from: Point,
        /// The other end.
        to: Point,
        /// What it stands for.
        role: MarkRole,
    },
}

/// The result of a check: the findings, what to draw for each (same order), and the notes.
#[derive(Debug, Clone, Default)]
pub struct Checked {
    /// The findings, in contract rule order.
    pub findings: Vec<Finding>,
    /// For each finding, the shapes that show it (root frame coordinates).
    pub marks: Vec<Vec<Mark>>,
    /// What could not be done silently.
    pub notes: Vec<Note>,
}

impl Checked {
    /// The findings as a document.
    pub fn to_document(&self, scene: DocumentRef, contract: DocumentRef) -> Findings {
        let mut doc = Findings {
            format: FindingsFormat::V0_2,
            scene,
            contract,
            engine: engine(),
            findings: self.findings.clone(),
            summary: Default::default(),
            diagnostics: self
                .notes
                .iter()
                .map(|n| Diagnostic {
                    code: n.code.to_owned(),
                    path: n.path.clone(),
                    message: n.message.clone(),
                })
                .collect(),
        };
        doc.summary = doc.computed_summary();
        doc
    }
}

/// What a `size-in-tokens` rule asks for.
#[derive(Debug, Clone, Copy)]
struct SizeSpec<'r> {
    property: TypeProperty,
    allowed: &'r crate::contract::AllowedValues,
    harmonized: Option<&'r crate::contract::AllowedValues>,
    descendants: bool,
}

/// What a `center` rule asks, its offset already in the scene's unit.
#[derive(Debug, Clone, Copy)]
struct CenterSpec {
    axis: Axis,
    target: CenterTarget,
    offset: f64,
    within: CenterContainer,
}

/// Why a check could not run.
#[derive(Debug, Clone, PartialEq)]
pub enum CheckError {
    /// The scene is not valid (semantic validation issues).
    InvalidScene(Vec<Issue>),
    /// The contract is not valid.
    InvalidContract(Vec<Issue>),
    /// The scene refers to something that is not there (a valid scene never does this).
    Scene(MeasureError),
}

impl std::fmt::Display for CheckError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let list = |f: &mut std::fmt::Formatter<'_>, what: &str, v: &[Issue]| {
            write!(f, "the {what} is not valid:")?;
            for i in v {
                write!(f, "\n  {i}")?;
            }
            Ok(())
        };
        match self {
            CheckError::InvalidScene(v) => list(f, "scene", v),
            CheckError::InvalidContract(v) => list(f, "contract", v),
            CheckError::Scene(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for CheckError {}

impl From<MeasureError> for CheckError {
    fn from(e: MeasureError) -> Self {
        CheckError::Scene(e)
    }
}

/// Evaluate `contract` on `scene`.
///
/// Both documents are validated first ([`crate::validate`]); an invalid one is refused, not
/// checked. Per rule type (positions and sizes in the root frame's unit):
///
/// - **`align-edge`**, target `grid`: the member's `edge` on `geometry`, measured from the
///   `inline-start` of its **grid container** — the nearest ancestor (then the root frame's
///   extent) whose layout inline size equals the grid's `container_inline_size` within the
///   tolerance — in that container's direction; expected one of the grid's column lines. No such
///   container: `no-match`. A block edge has no column line: `no-match`.
/// - **`align-edge`**, target `shared`: the members' edges, in logical coordinates of their
///   containing blocks (which must agree in direction for an inline edge), should coincide. The
///   reference is the coordinate the most members sit on (within the tolerance); when two groups
///   tie, no reference can be named and every member abstains (`insufficient-members`), as does a
///   rule with fewer than two measurable members.
/// - **`size-in-tokens`**: `font-size` is the size of each text run (the size the document set,
///   in the element frame's unit), or the computed `font-size` without runs; every distinct size
///   must be allowed, and the farthest is reported. Under CSS `zoom`, which no frame carries, both
///   properties are judged as drawn: the computed value times the zoom. With `harmonized` (0.4), a run in the
///   secondary script of one of the contract's harmonizations is judged against those values,
///   every other run against `allowed`; with `descendants` (0.4), the runs of the elements below
///   the member in the scene are judged with its own (ADR-0017 §8). `line-height` is the
///   computed `line-height` in px, or else (`normal`, or no computed value) the pitch of the
///   element's lines: the distinct baselines of all its lines sorted by value, a baseline that
///   several text nodes share on one line counted once (MR, PR.1: an inline element splitting a
///   line used to give a pitch of 0); a `number` token is a ratio of the element's font size.
/// - **`spacing`**: members are ordered by their start on `axis`; each consecutive pair is one
///   finding on the later member (`elements = [later, earlier]`), measured as the signed gap
///   between their `geometry`; expected one of the allowed gaps (tokens, type scales or spacing
///   scales). A member whose `geometry` is unknown keeps its place, read from its layout box, and
///   both pairs it is in abstain: its neighbours are not consecutive. When its layout box is
///   unknown too, its place is, and every pair abstains.
/// - **`center`**: the member in its parent's layout box (the root frame's extent without a
///   parent), along `axis`, by the named target (`box`, `ink` or `baseline`); expected the
///   declared `offset` (0 when absent); delta `measured − offset`.
/// - **`no-overflow`**: how far the member's `geometry` sticks out of its parent's layout box (the
///   root frame's extent without a parent) and of its own recorded clip, the largest over the
///   four logical sides; expected 0.
/// - **`font-identity`**: the share of the element's text (in code points) set in an allowed
///   face — family (ASCII case-insensitive, quotes ignored) and/or SHA-256 fingerprint, both when
///   both are listed; expected 1. A run in a disallowed face violates; a run whose face is
///   unknown abstains unless another run already violates.
pub fn check(scene: &Scene, contract: &Contract) -> Result<Checked, CheckError> {
    let issues = crate::validate::scene(scene);
    if !issues.is_empty() {
        return Err(CheckError::InvalidScene(issues));
    }
    let issues = crate::validate::contract(contract);
    if !issues.is_empty() {
        return Err(CheckError::InvalidContract(issues));
    }
    let view = SceneView::new(scene);
    let root = scene
        .frames
        .iter()
        .find(|f| f.id == scene.root_frame)
        .expect("validated: the root frame exists");
    let mut ctx = Ctx {
        scene,
        contract,
        view,
        unit: root.unit,
        dpr: root.device_pixel_ratio,
        root_dir: root.direction.unwrap_or(Direction::Ltr),
        extent: root.extent.filter(|r| r.is_well_formed()),
        resolver: select::Resolver::new(scene),
        out: Checked::default(),
    };
    for (i, rule) in contract.rules.iter().enumerate() {
        ctx.rule(i, rule)?;
    }
    Ok(ctx.out)
}

struct Ctx<'a> {
    scene: &'a Scene,
    contract: &'a Contract,
    view: SceneView<'a>,
    unit: Unit,
    dpr: Option<f64>,
    root_dir: Direction,
    extent: Option<Rect>,
    resolver: select::Resolver,
    out: Checked,
}

/// A member's state before a rule looks at it.
#[derive(Clone)]
enum Member {
    Active(ElementId),
    Missing(ElementId),
    Excepted(ElementId, String),
}

impl Member {
    fn id(&self) -> &ElementId {
        match self {
            Member::Active(id) | Member::Missing(id) | Member::Excepted(id, _) => id,
        }
    }
}

/// A finding's fixed parts for one rule.
struct Head<'r> {
    rule: &'r Rule,
    geometry: GeometryKind,
    axis: Option<Axis>,
    edge: Option<LogicalEdge>,
}

fn abstain(reason: AbstainReason, detail: impl Into<String>) -> Outcome {
    Outcome::Abstain {
        reason,
        detail: Some(detail.into()),
    }
}

fn evidence(
    kind: &str,
    description: impl Into<String>,
    data: Option<serde_json::Value>,
) -> Evidence {
    Evidence {
        kind: kind.into(),
        description: description.into(),
        data,
    }
}

/// The abstention for a geometry the scene does not know.
fn unknown(what: &str, id: &ElementId, u: UnknownReason) -> Outcome {
    let reason = match u {
        UnknownReason::FontFileUnavailable => AbstainReason::FontFileUnavailable,
        UnknownReason::NotApplicable => AbstainReason::NotApplicable,
        _ => AbstainReason::GeometryUnknown,
    };
    let why = serde_json::to_value(u)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default();
    abstain(reason, format!("{what} of `{id}` is unknown ({why})"))
}

fn geometry_name(g: GeometryKind) -> &'static str {
    match g {
        GeometryKind::Layout => "layout",
        GeometryKind::Ink => "ink",
        GeometryKind::Control => "control",
        GeometryKind::Visible => "visible",
    }
}

fn edge_name(e: LogicalEdge) -> &'static str {
    match e {
        LogicalEdge::InlineStart => "inline-start",
        LogicalEdge::InlineEnd => "inline-end",
        LogicalEdge::BlockStart => "block-start",
        LogicalEdge::BlockEnd => "block-end",
    }
}

fn axis_of(e: LogicalEdge) -> Axis {
    match e {
        LogicalEdge::InlineStart | LogicalEdge::InlineEnd => Axis::Inline,
        LogicalEdge::BlockStart | LogicalEdge::BlockEnd => Axis::Block,
    }
}

/// The physical coordinate (x for the inline axis, y for the block axis) of logical position `v`
/// measured from the start corner of `container`.
fn physical(container: &Rect, axis: Axis, v: f64, o: Orientation) -> f64 {
    match (axis, o.direction, o.y_axis) {
        (Axis::Inline, Direction::Ltr, _) => container.x0 + v,
        (Axis::Inline, Direction::Rtl, _) => container.x1 - v,
        (Axis::Block, _, YAxis::Down) => container.y0 + v,
        (Axis::Block, _, YAxis::Up) => container.y1 - v,
    }
}

/// A segment across `r` at physical coordinate `c` of `axis` (vertical for inline, horizontal
/// for block), overhanging by `pad`.
fn across(r: &Rect, axis: Axis, c: f64, pad: f64, role: MarkRole) -> Mark {
    match axis {
        Axis::Inline => Mark::Line {
            from: Point {
                x: c,
                y: r.y0 - pad,
            },
            to: Point {
                x: c,
                y: r.y1 + pad,
            },
            role,
        },
        Axis::Block => Mark::Line {
            from: Point {
                x: r.x0 - pad,
                y: c,
            },
            to: Point {
                x: r.x1 + pad,
                y: c,
            },
            role,
        },
    }
}

fn q(value: f64, unit: Unit) -> Quantity {
    Quantity { value, unit }
}

fn expected_of(values: &[f64], unit: Unit) -> Expected {
    match values {
        [one] => Expected::Value { value: *one, unit },
        _ => Expected::OneOf {
            values: values.to_vec(),
            unit,
        },
    }
}

/// The CSS `zoom` in force on an element (`computed["zoom"]`, 1 when the adapter reports none): the
/// computed lengths are without it, and the text is drawn at them times it.
fn zoom(el: &crate::scene::Element) -> f64 {
    el.computed
        .get("zoom")
        .and_then(|z| z.trim().parse::<f64>().ok())
        .filter(|z| z.is_finite() && *z > 0.0)
        .unwrap_or(1.0)
}

/// Parse a CSS length in px (`"16px"`).
fn css_px(s: &str) -> Option<f64> {
    s.trim()
        .strip_suffix("px")?
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

impl<'a> Ctx<'a> {
    fn push(
        &mut self,
        head: &Head<'_>,
        elements: Vec<ElementId>,
        outcome: Outcome,
        ev: Vec<Evidence>,
        marks: Vec<Mark>,
    ) {
        self.out.findings.push(Finding {
            rule: head.rule.id.clone(),
            rule_type: head.rule.kind.type_name().into(),
            elements,
            geometry: head.geometry,
            axis: head.axis,
            edge: head.edge,
            outcome,
            evidence: ev,
        });
        self.out.marks.push(marks);
    }

    fn note(&mut self, code: &'static str, path: String, message: String) {
        // A role shared by several rules is resolved once per rule: say each thing once.
        if self
            .out
            .notes
            .iter()
            .any(|n| n.code == code && n.path == path && n.message == message)
        {
            return;
        }
        self.out.notes.push(Note {
            code,
            path,
            message,
        });
    }

    fn tol(&self, t: f64) -> Quantity {
        q(t, self.unit)
    }

    /// Resolve a selector, reporting what did not resolve.
    fn resolve(&mut self, sel: &crate::contract::Selector, path: &str) -> Vec<ElementId> {
        let r = self.resolver.resolve(sel);
        for id in &r.missing {
            self.note(
                "element-not-in-scene",
                format!("{path}/elements"),
                format!("the scene has no element `{id}`"),
            );
        }
        for (s, why) in &r.unresolvable {
            self.note(
                "selector-unresolvable",
                format!("{path}/css"),
                format!("`{s}` is not resolved: {why}"),
            );
        }
        for s in &r.unmatched {
            self.note(
                "selector-unmatched",
                format!("{path}/css"),
                format!("`{s}` matches no anchor in the scene"),
            );
        }
        r.members
    }

    /// The members of a rule with their state (missing, excepted, active).
    fn members(&mut self, index: usize, rule: &Rule) -> Vec<Member> {
        let mut ids: Vec<ElementId> = Vec::new();
        let mut seen = BTreeSet::new();
        for role_id in &rule.applies_to {
            let Some((ri, role)) = self
                .contract
                .roles
                .iter()
                .enumerate()
                .find(|(_, r)| &r.id == role_id)
            else {
                continue;
            };
            for id in self.resolve(&role.select, &format!("/roles/{ri}/select")) {
                if seen.insert(id.clone()) {
                    ids.push(id);
                }
            }
        }
        let mut excepted: BTreeMap<ElementId, Vec<String>> = BTreeMap::new();
        for (ei, ex) in self.contract.exceptions.iter().enumerate() {
            if ex.rule != rule.id {
                continue;
            }
            for id in self.resolve(&ex.select, &format!("/exceptions/{ei}/select")) {
                if !seen.contains(&id) {
                    self.note(
                        "exception-not-a-member",
                        format!("/exceptions/{ei}"),
                        format!("`{id}` is not covered by rule `{}`, so the exception has no effect on it", rule.id),
                    );
                }
                excepted.entry(id).or_default().push(ex.reason.clone());
            }
        }
        if ids.is_empty() {
            self.note(
                "rule-without-members",
                format!("/rules/{index}"),
                format!(
                    "rule `{}` covers no element of the scene, so it produced no finding",
                    rule.id
                ),
            );
        }
        ids.into_iter()
            .map(|id| {
                if self.view.element(&id).is_err() {
                    Member::Missing(id)
                } else if let Some(reasons) = excepted.get(&id) {
                    Member::Excepted(id, reasons.join("; "))
                } else {
                    Member::Active(id)
                }
            })
            .collect()
    }

    /// The abstention of a member that is missing or excepted, if it is.
    fn inactive(m: &Member) -> Option<(Outcome, Vec<Evidence>)> {
        match m {
            Member::Active(_) => None,
            Member::Missing(id) => Some((
                abstain(
                    AbstainReason::NoMatch,
                    format!("the scene has no element `{id}`"),
                ),
                vec![],
            )),
            Member::Excepted(_, reason) => Some((
                abstain(AbstainReason::ExceptedByContract, reason.clone()),
                vec![evidence("exception", reason.clone(), None)],
            )),
        }
    }

    /// A rectangle of `id` in the root frame, or the abstention when it is unknown.
    fn rect(&self, id: &ElementId, g: GeometryKind) -> Result<Result<Rect, Outcome>, CheckError> {
        Ok(match self.view.rect(id, g)? {
            Measured::Known(r) => Ok(r),
            Measured::Unknown(u) => Err(unknown(geometry_name(g), id, u.unknown)),
        })
    }

    /// The box `id` is contained in: its parent's layout box, or the root frame's extent.
    fn container(&self, id: &ElementId) -> Result<Result<(Rect, String), Outcome>, CheckError> {
        let el = self.view.element(id)?;
        Ok(match &el.parent {
            Some(p) => match self.view.rect(p, GeometryKind::Layout)? {
                Measured::Known(r) => Ok((r, format!("`{p}` (layout)"))),
                Measured::Unknown(u) => Err(unknown("layout", p, u.unknown)),
            },
            None => match self.extent {
                Some(r) => Ok((r, "the root frame's extent".into())),
                None => Err(abstain(
                    AbstainReason::GeometryUnknown,
                    format!("`{id}` has no parent and the root frame declares no extent"),
                )),
            },
        })
    }

    fn rule(&mut self, index: usize, rule: &'a Rule) -> Result<(), CheckError> {
        let members = self.members(index, rule);
        let head = match &rule.kind {
            RuleKind::AlignEdge { edge, geometry, .. } => Head {
                rule,
                geometry: *geometry,
                axis: Some(axis_of(*edge)),
                edge: Some(*edge),
            },
            RuleKind::Spacing { axis, geometry, .. } => Head {
                rule,
                geometry: *geometry,
                axis: Some(*axis),
                edge: None,
            },
            RuleKind::Center { axis, target, .. } => Head {
                rule,
                geometry: if *target == CenterTarget::Ink {
                    GeometryKind::Ink
                } else {
                    GeometryKind::Layout
                },
                axis: Some(*axis),
                edge: None,
            },
            RuleKind::NoOverflow { geometry } => Head {
                rule,
                geometry: *geometry,
                axis: None,
                edge: None,
            },
            RuleKind::SizeInTokens { .. } | RuleKind::FontIdentity { .. } => Head {
                rule,
                geometry: GeometryKind::Layout,
                axis: None,
                edge: None,
            },
        };
        // Everything below abstains on all members for one reason, when there is one.
        let all = |ctx: &mut Self, outcome: Outcome| {
            for m in &members {
                let (o, ev) = Self::inactive(m).unwrap_or((outcome.clone(), vec![]));
                ctx.push(&head, vec![m.id().clone()], o, ev, vec![]);
            }
        };
        if rule.provenance.origin == Origin::Proposed {
            all(
                self,
                abstain(
                    AbstainReason::NotAdopted,
                    format!("rule `{}` is proposed, not adopted", rule.id),
                ),
            );
            return Ok(());
        }
        let tol = match &rule.tolerance {
            None => 0.0,
            Some(t) => match convert(t.value, t.unit, self.unit, self.dpr) {
                Some(v) => v,
                None => {
                    let msg = format!(
                        "the tolerance of rule `{}` ({} {}) cannot be expressed in {}",
                        rule.id,
                        t.value,
                        unit_name(t.unit),
                        unit_name(self.unit)
                    );
                    self.note(
                        "value-unusable",
                        format!("/rules/{index}/tolerance"),
                        msg.clone(),
                    );
                    all(self, abstain(AbstainReason::UnitNotConvertible, msg));
                    return Ok(());
                }
            },
        };
        match &rule.kind {
            RuleKind::AlignEdge {
                edge,
                geometry,
                target: AlignTarget::Grid { grid, lines },
            } => self.align_grid(index, &head, &members, *edge, *geometry, grid, *lines, tol),
            RuleKind::AlignEdge {
                edge,
                geometry,
                target: AlignTarget::Shared,
            } => self.align_shared(&head, &members, *edge, *geometry, tol),
            RuleKind::SizeInTokens {
                property,
                allowed,
                harmonized,
                descendants,
            } => self.size(
                index,
                &head,
                &members,
                SizeSpec {
                    property: *property,
                    allowed,
                    harmonized: harmonized.as_ref(),
                    descendants: *descendants,
                },
                tol,
            ),
            RuleKind::Spacing {
                axis,
                geometry,
                allowed,
            } => self.spacing(index, &head, &members, *axis, *geometry, allowed, tol),
            RuleKind::Center {
                axis,
                target,
                offset,
                container,
            } => {
                let off = match offset {
                    None => Some(0.0),
                    Some(o) => convert(o.value, o.unit, self.unit, self.dpr),
                };
                match off {
                    Some(off) => self.center(
                        &head,
                        &members,
                        CenterSpec {
                            axis: *axis,
                            target: *target,
                            offset: off,
                            within: *container,
                        },
                        tol,
                    ),
                    None => {
                        all(
                            self,
                            abstain(
                                AbstainReason::GeometryUnknown,
                                "the declared offset cannot be expressed in the root unit",
                            ),
                        );
                        Ok(())
                    }
                }
            }
            RuleKind::NoOverflow { geometry } => self.no_overflow(&head, &members, *geometry, tol),
            RuleKind::FontIdentity { families, sha256 } => {
                self.font_identity(&head, &members, families, sha256)
            }
        }
    }

    /// Judge `measured` against an allowed set (see the module documentation).
    fn judge(
        &self,
        measured: f64,
        allowed: &Allowed,
        peers: &[f64],
        tol: f64,
    ) -> (Outcome, Vec<Evidence>, Option<f64>) {
        let unit = self.unit;
        let adopted = allowed.adopted();
        let mut ev = Vec::new();
        if let Some((choice, tie)) = nearest(measured, &adopted, peers, tol) {
            if tie {
                ev.push(evidence(
                    "tie",
                    format!(
                        "{measured} is as far from {choice} as from another allowed value; {choice} is the one the rule's other members use most (then the smaller)"
                    ),
                    None,
                ));
            }
            let delta = measured - choice;
            if within_tolerance(measured, choice, tol) {
                return (
                    Outcome::Pass {
                        measured: q(measured, unit),
                        expected: expected_of(&adopted, unit),
                        tolerance: Some(self.tol(tol)),
                    },
                    ev,
                    Some(choice),
                );
            }
            if let Some(p) = proposed_match(allowed, measured, tol) {
                return (
                    abstain(
                        AbstainReason::NotAdopted,
                        format!(
                            "{measured} meets only {} from `{}`, which is proposed, not adopted",
                            p.value, p.source
                        ),
                    ),
                    ev,
                    None,
                );
            }
            return (
                Outcome::Violation {
                    measured: q(measured, unit),
                    expected: expected_of(&adopted, unit),
                    delta: q(delta, unit),
                    tolerance: Some(self.tol(tol)),
                },
                ev,
                Some(choice),
            );
        }
        if allowed.values.iter().any(|v| !v.adopted) {
            let detail = match proposed_match(allowed, measured, tol) {
                Some(p) => format!(
                    "{measured} meets {} from `{}`, which is proposed, not adopted",
                    p.value, p.source
                ),
                None => "every allowed value is proposed, not adopted".into(),
            };
            return (abstain(AbstainReason::NotAdopted, detail), ev, None);
        }
        (
            abstain(
                AbstainReason::GeometryUnknown,
                format!(
                    "no allowed value is usable: {}",
                    allowed.problems.join("; ")
                ),
            ),
            ev,
            None,
        )
    }

    fn report_problems(&mut self, index: usize, allowed: &Allowed) {
        self.report_problems_at(index, "allowed", allowed);
    }

    fn report_problems_at(&mut self, index: usize, field: &str, allowed: &Allowed) {
        for p in &allowed.problems {
            self.note(
                "value-unusable",
                format!("/rules/{index}/kind/{field}"),
                p.clone(),
            );
        }
    }

    // ------------------------------------------------------------------ align-edge on a grid

    #[allow(clippy::too_many_arguments)]
    fn align_grid(
        &mut self,
        index: usize,
        head: &Head<'_>,
        members: &[Member],
        edge: LogicalEdge,
        geometry: GeometryKind,
        grid_id: &crate::common::SystemId,
        lines: GridLines,
        tol: f64,
    ) -> Result<(), CheckError> {
        let grid = self
            .contract
            .system
            .grids
            .iter()
            .find(|g| &g.id == grid_id)
            .expect("validated: the grid exists");
        let blocked: Option<Outcome> = if grid.provenance.origin == Origin::Proposed {
            Some(abstain(
                AbstainReason::NotAdopted,
                format!("grid `{grid_id}` is proposed, not adopted"),
            ))
        } else if axis_of(edge) == Axis::Block {
            Some(abstain(
                AbstainReason::NotApplicable,
                format!(
                    "a grid has column lines on the inline axis; `{}` is a block edge",
                    edge_name(edge)
                ),
            ))
        } else {
            None
        };
        let factor = convert(1.0, grid.unit, self.unit, self.dpr);
        let blocked = blocked.or_else(|| {
            factor.is_none().then(|| {
                abstain(
                    AbstainReason::GeometryUnknown,
                    format!(
                        "grid `{grid_id}` is in {}, which cannot be expressed in {}",
                        unit_name(grid.unit),
                        unit_name(self.unit)
                    ),
                )
            })
        });
        if let Some(o) = blocked {
            if factor.is_none() {
                self.note(
                    "value-unusable",
                    format!("/rules/{index}/kind/target"),
                    format!("grid `{grid_id}` cannot be expressed in the root unit"),
                );
            }
            for m in members {
                let (o, ev) = Self::inactive(m).unwrap_or((o.clone(), vec![]));
                self.push(head, vec![m.id().clone()], o, ev, vec![]);
            }
            return Ok(());
        }
        let k = factor.expect("checked above");
        let len = |v: f64| if k == 1.0 { v } else { v * k };
        let pitch = len(grid.column_width) + len(grid.gutter);
        let first = len(grid.margin_inline_start)
            + match lines {
                GridLines::ColumnStart => 0.0,
                GridLines::ColumnEnd => len(grid.column_width),
            };
        let mut line_values = Vec::new();
        let mut v = first;
        for _ in 0..grid.columns {
            line_values.push(v);
            v += pitch;
        }
        let allowed = Allowed {
            values: line_values
                .iter()
                .map(|&value| AllowedValue {
                    value,
                    source: grid_id.to_string(),
                    adopted: true,
                })
                .collect(),
            problems: vec![],
        };
        let size = len(grid.container_inline_size);
        // First pass: measure every active member.
        struct Got {
            measured: f64,
            subject: Rect,
            container: Rect,
            o: Orientation,
            what: String,
        }
        let mut got: Vec<Option<Result<Got, Outcome>>> = Vec::new();
        for m in members {
            let Member::Active(id) = m else {
                got.push(None);
                continue;
            };
            let subject = match self.rect(id, geometry)? {
                Ok(r) => r,
                Err(o) => {
                    got.push(Some(Err(o)));
                    continue;
                }
            };
            match self.grid_container(id, size, tol)? {
                None => got.push(Some(Err(abstain(
                    AbstainReason::NotApplicable,
                    format!(
                        "no containing block of `{id}` has the inline size {size} {} that grid `{grid_id}` is drawn for",
                        unit_name(self.unit)
                    ),
                )))),
                Some((container, o, what)) => {
                    let measured = LogicalRect::within(&subject, o, &container).edge(edge);
                    got.push(Some(Ok(Got {
                        measured,
                        subject,
                        container,
                        o,
                        what,
                    })));
                }
            }
        }
        let all_measured: Vec<(usize, f64)> = got
            .iter()
            .enumerate()
            .filter_map(|(i, g)| match g {
                Some(Ok(g)) => Some((i, g.measured)),
                _ => None,
            })
            .collect();
        for (i, m) in members.iter().enumerate() {
            if let Some((o, ev)) = Self::inactive(m) {
                self.push(head, vec![m.id().clone()], o, ev, vec![]);
                continue;
            }
            match got[i].take().expect("active members were measured") {
                Err(o) => self.push(head, vec![m.id().clone()], o, vec![], vec![]),
                Ok(g) => {
                    let peers: Vec<f64> = all_measured
                        .iter()
                        .filter(|(j, _)| *j != i)
                        .map(|(_, v)| *v)
                        .collect();
                    let (outcome, mut ev, choice) = self.judge(g.measured, &allowed, &peers, tol);
                    ev.insert(
                        0,
                        evidence(
                            "measurement",
                            format!(
                                "{} edge of `{}` ({}) is {} {} from the inline-start of its grid container, {}",
                                edge_name(edge),
                                m.id(),
                                geometry_name(geometry),
                                g.measured,
                                unit_name(self.unit),
                                g.what
                            ),
                            Some(json!({"grid": grid_id, "lines": line_values})),
                        ),
                    );
                    let peer_desc: Vec<String> = all_measured
                        .iter()
                        .filter(|(j, _)| *j != i)
                        .map(|(j, v)| format!("{} at {v}", members[*j].id()))
                        .collect();
                    if !peer_desc.is_empty() {
                        ev.push(evidence(
                            "peers",
                            format!("other members: {}", peer_desc.join(", ")),
                            None,
                        ));
                    }
                    let axis = Axis::Inline;
                    let mut marks = vec![
                        Mark::Box {
                            rect: g.subject,
                            role: MarkRole::Subject,
                        },
                        across(
                            &g.subject,
                            axis,
                            physical(&g.container, axis, g.measured, g.o),
                            6.0,
                            MarkRole::Measured,
                        ),
                    ];
                    if let Some(c) = choice {
                        marks.push(across(
                            &g.subject,
                            axis,
                            physical(&g.container, axis, c, g.o),
                            12.0,
                            MarkRole::Expected,
                        ));
                    }
                    self.push(head, vec![m.id().clone()], outcome, ev, marks);
                }
            }
        }
        Ok(())
    }

    /// The nearest ancestor of `id` (then the root frame's extent) whose layout inline size is
    /// `size` within `tol`, with the orientation of its content.
    fn grid_container(
        &self,
        id: &ElementId,
        size: f64,
        tol: f64,
    ) -> Result<Option<(Rect, Orientation, String)>, CheckError> {
        let mut cur = self.view.element(id)?.parent.clone();
        let mut guard = self.scene.elements.len();
        while let Some(p) = cur {
            if guard == 0 {
                break;
            }
            guard -= 1;
            if let Measured::Known(r) = self.view.rect(&p, GeometryKind::Layout)?
                && within_tolerance(r.width(), size, tol)
            {
                let o = self.view.content_orientation(&p)?;
                return Ok(Some((r, o, format!("`{p}`"))));
            }
            cur = self.view.element(&p)?.parent.clone();
        }
        if let Some(r) = self.extent
            && within_tolerance(r.width(), size, tol)
        {
            let o = self.view.orientation(self.root_dir)?;
            return Ok(Some((r, o, "the root frame's extent".into())));
        }
        Ok(None)
    }

    // ------------------------------------------------------------------ align-edge, shared

    fn align_shared(
        &mut self,
        head: &Head<'_>,
        members: &[Member],
        edge: LogicalEdge,
        geometry: GeometryKind,
        tol: f64,
    ) -> Result<(), CheckError> {
        let axis = axis_of(edge);
        // Positions relative to the root frame's extent (or the frame origin without one).
        let mut pos: Vec<Option<Result<Placed, Outcome>>> = Vec::new();
        for m in members {
            let Member::Active(id) = m else {
                pos.push(None);
                continue;
            };
            match self.rect(id, geometry)? {
                Err(o) => pos.push(Some(Err(o))),
                Ok(r) => {
                    let o = self.view.container_orientation(id)?;
                    let p = match self.extent {
                        Some(ext) => LogicalRect::within(&r, o, &ext).edge(edge),
                        None => LogicalRect::of(&r, o).edge(edge),
                    };
                    pos.push(Some(Ok((p, r, o))));
                }
            }
        }
        let known: Vec<(usize, f64, Orientation)> = pos
            .iter()
            .enumerate()
            .filter_map(|(i, p)| match p {
                Some(Ok((v, _, o))) => Some((i, *v, *o)),
                _ => None,
            })
            .collect();
        let mixed = axis == Axis::Inline
            && known
                .windows(2)
                .any(|w| w[0].2.direction != w[1].2.direction);
        // The reference: the position the most members sit on.
        let support = |v: f64| -> BTreeSet<usize> {
            known
                .iter()
                .filter(|(_, p, _)| within_tolerance(*p, v, tol))
                .map(|(i, _, _)| *i)
                .collect()
        };
        let mut best: Option<(f64, BTreeSet<usize>)> = None;
        let mut split = false;
        for (_, v, _) in &known {
            let s = support(*v);
            match &best {
                None => best = Some((*v, s)),
                Some((bv, bs)) => {
                    if s.len() > bs.len() {
                        best = Some((*v, s));
                        split = false;
                    } else if s.len() == bs.len() {
                        if s != *bs {
                            split = true;
                        } else if *v < *bv {
                            best = Some((*v, s));
                        }
                    }
                }
            }
        }
        let blocked = if mixed {
            Some(abstain(
                AbstainReason::InsufficientMembers,
                "the members sit in containing blocks of different directions, so their inline edges are not comparable",
            ))
        } else if known.len() < 2 {
            Some(abstain(
                AbstainReason::InsufficientMembers,
                format!(
                    "a shared edge needs two measurable members; this rule has {}",
                    known.len()
                ),
            ))
        } else if split {
            Some(abstain(
                AbstainReason::InsufficientMembers,
                "the members split into equal groups on different coordinates: they do not share one edge, and no majority names the one they should",
            ))
        } else {
            None
        };
        let reference = best.map(|(v, _)| v);
        for (i, m) in members.iter().enumerate() {
            if let Some((o, ev)) = Self::inactive(m) {
                self.push(head, vec![m.id().clone()], o, ev, vec![]);
                continue;
            }
            match pos[i].take().expect("measured") {
                Err(o) => self.push(head, vec![m.id().clone()], o, vec![], vec![]),
                Ok((p, r, o)) => {
                    if let Some(b) = &blocked {
                        self.push(
                            head,
                            vec![m.id().clone()],
                            b.clone(),
                            vec![],
                            vec![Mark::Box {
                                rect: r,
                                role: MarkRole::Subject,
                            }],
                        );
                        continue;
                    }
                    let reference = reference.expect("two known members");
                    let delta = p - reference;
                    let outcome = if within_tolerance(p, reference, tol) {
                        Outcome::Pass {
                            measured: q(p, self.unit),
                            expected: Expected::Value {
                                value: reference,
                                unit: self.unit,
                            },
                            tolerance: Some(self.tol(tol)),
                        }
                    } else {
                        Outcome::Violation {
                            measured: q(p, self.unit),
                            expected: Expected::Value {
                                value: reference,
                                unit: self.unit,
                            },
                            delta: q(delta, self.unit),
                            tolerance: Some(self.tol(tol)),
                        }
                    };
                    let peers: Vec<String> = known
                        .iter()
                        .filter(|(j, _, _)| *j != i)
                        .map(|(j, v, _)| format!("{} at {v}", members[*j].id()))
                        .collect();
                    let ev = vec![
                        evidence(
                            "measurement",
                            format!(
                                "{} edge of `{}` ({}) at {p} {}",
                                edge_name(edge),
                                m.id(),
                                geometry_name(geometry),
                                unit_name(self.unit)
                            ),
                            None,
                        ),
                        evidence(
                            "peers",
                            format!(
                                "the reference {reference} is the coordinate most members share; other members: {}",
                                peers.join(", ")
                            ),
                            None,
                        ),
                    ];
                    let frame = self.extent.unwrap_or(Rect {
                        x0: 0.0,
                        y0: 0.0,
                        x1: 0.0,
                        y1: 0.0,
                    });
                    let to_phys = |v: f64| match self.extent {
                        Some(_) => physical(&frame, axis, v, o),
                        None => match (axis, o.direction, o.y_axis) {
                            (Axis::Inline, Direction::Ltr, _) | (Axis::Block, _, YAxis::Down) => v,
                            _ => -v,
                        },
                    };
                    let marks = vec![
                        Mark::Box {
                            rect: r,
                            role: MarkRole::Subject,
                        },
                        across(&r, axis, to_phys(p), 6.0, MarkRole::Measured),
                        across(&r, axis, to_phys(reference), 12.0, MarkRole::Expected),
                    ];
                    self.push(head, vec![m.id().clone()], outcome, ev, marks);
                }
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------ size-in-tokens

    /// The font sizes of an element (each distinct run size, or the computed size), in the root
    /// unit.
    fn font_sizes(&self, id: &ElementId) -> Result<Vec<f64>, CheckError> {
        Ok(values::sorted_unique(
            self.text_sizes(id, false)?.into_iter().map(|(v, _)| v),
        ))
    }

    /// The size of every text run of an element, with the run's script, in the root unit: its
    /// own runs, then (with `descendants`) those of every element below it in the scene, in
    /// scene order. Without a run, the element's computed `font-size`, of no script.
    fn text_sizes(
        &self,
        id: &ElementId,
        descendants: bool,
    ) -> Result<Vec<(f64, Option<String>)>, CheckError> {
        let el = self.view.element(id)?;
        let mut sizes = self.run_sizes(el);
        if descendants {
            // Depth first through an index of children, built once, every element visited at
            // most once (a cycle of parents, which validation does not refuse, ends the walk).
            let mut children: BTreeMap<&ElementId, Vec<&crate::scene::Element>> = BTreeMap::new();
            for e in &self.scene.elements {
                if let Some(p) = &e.parent {
                    children.entry(p).or_default().push(e);
                }
            }
            let mut seen: BTreeSet<&ElementId> = BTreeSet::from([id]);
            let mut stack: Vec<&ElementId> = vec![id];
            while let Some(top) = stack.pop() {
                for c in children.get(top).into_iter().flatten() {
                    if seen.insert(&c.id) {
                        sizes.extend(self.run_sizes(c));
                        stack.push(&c.id);
                    }
                }
            }
        }
        if sizes.is_empty()
            && let Some(px) = el.computed.get("font-size").and_then(|s| css_px(s))
            && let Some(v) = convert(px * zoom(el), Unit::CssPx, self.unit, self.dpr)
        {
            sizes.push((v, None));
        }
        Ok(sizes)
    }

    /// The finite sizes of an element's own text runs, in the root unit, with their scripts.
    fn run_sizes(&self, el: &crate::scene::Element) -> Vec<(f64, Option<String>)> {
        let frame_unit = self
            .scene
            .frames
            .iter()
            .find(|f| f.id == el.frame)
            .map(|f| f.unit)
            .unwrap_or(self.unit);
        el.text
            .iter()
            .flat_map(|t| t.runs.iter())
            .filter_map(|r| {
                convert(r.font_size, frame_unit, self.unit, self.dpr)
                    .filter(|v| v.is_finite())
                    .map(|v| (v, Some(r.script.clone())))
            })
            .collect()
    }

    /// The line heights of an element: the computed `line-height` in px, or else each pitch
    /// between consecutive distinct known baselines, sorted by value (a single column of lines:
    /// a baseline shifted inside a line, `vertical-align: super`, or a second column would add
    /// a pitch of its own, a known limit). The lines of the element's
    /// text nodes are listed node by node, so a line an inline element splits appears once per
    /// node at one baseline: taking the baselines in list order gave a pitch of 0 there, and a
    /// pitch across the nodes' lists elsewhere.
    fn line_heights(&self, id: &ElementId) -> Result<Vec<f64>, CheckError> {
        let el = self.view.element(id)?;
        if let Some(px) = el.computed.get("line-height").and_then(|s| css_px(s))
            && let Some(v) = convert(px * zoom(el), Unit::CssPx, self.unit, self.dpr)
        {
            return Ok(vec![v]);
        }
        let frame_unit = self
            .scene
            .frames
            .iter()
            .find(|f| f.id == el.frame)
            .map(|f| f.unit)
            .unwrap_or(self.unit);
        let mut baselines: Vec<f64> = el
            .text
            .iter()
            .flat_map(|t| t.lines.iter())
            .filter_map(|l| l.baseline.known().copied())
            .filter(|b| b.is_finite())
            .collect();
        baselines.sort_by(f64::total_cmp);
        baselines.dedup();
        Ok(values::sorted_unique(baselines.windows(2).filter_map(
            |w| convert((w[1] - w[0]).abs(), frame_unit, self.unit, self.dpr),
        )))
    }

    fn size(
        &mut self,
        index: usize,
        head: &Head<'_>,
        members: &[Member],
        spec: SizeSpec<'_>,
        tol: f64,
    ) -> Result<(), CheckError> {
        let property = spec.property;
        let prop = match property {
            TypeProperty::FontSize => "font-size",
            TypeProperty::LineHeight => "line-height",
        };
        // The secondary scripts of the contract's harmonizations, when the rule names values for
        // them (`font-size` only, as validation requires).
        let secondary: BTreeSet<&str> = match (spec.harmonized, property) {
            (Some(_), TypeProperty::FontSize) => self
                .contract
                .system
                .harmonizations
                .iter()
                .map(|h| h.secondary_script.as_str())
                .collect(),
            _ => BTreeSet::new(),
        };
        let descendants = spec.descendants && property == TypeProperty::FontSize;
        // Per member: the values judged against `allowed`, those judged against `harmonized`,
        // and the font size a ratio line height is a ratio of.
        type Got = (Vec<f64>, Vec<f64>, Option<f64>);
        let mut got: Vec<Option<Got>> = Vec::new();
        for m in members {
            match m {
                Member::Active(id) => {
                    let base = self.font_sizes(id)?.first().copied();
                    let (primary, harmonized) = match property {
                        TypeProperty::FontSize => {
                            let (h, p): (Vec<_>, Vec<_>) = self
                                .text_sizes(id, descendants)?
                                .into_iter()
                                .partition(|(_, script)| {
                                    script.as_deref().is_some_and(|s| secondary.contains(s))
                                });
                            (
                                values::sorted_unique(p.into_iter().map(|(v, _)| v)),
                                values::sorted_unique(h.into_iter().map(|(v, _)| v)),
                            )
                        }
                        TypeProperty::LineHeight => (self.line_heights(id)?, Vec::new()),
                    };
                    got.push(Some((primary, harmonized, base)));
                }
                _ => got.push(None),
            }
        }
        let firsts = |pick: fn(&Got) -> &Vec<f64>, i: usize| -> Vec<f64> {
            got.iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .filter_map(|(_, g)| g.as_ref().and_then(|g| pick(g).first().copied()))
                .collect()
        };
        let mut reported = BTreeSet::new();
        for (i, m) in members.iter().enumerate() {
            if let Some((o, ev)) = Self::inactive(m) {
                self.push(head, vec![m.id().clone()], o, ev, vec![]);
                continue;
            }
            let id = m.id().clone();
            let (sizes, harmonized_sizes, base) = got[i].clone().expect("active");
            let ratio_base = if property == TypeProperty::LineHeight {
                base
            } else {
                None
            };
            let allowed = values::allowed_values(
                self.contract,
                spec.allowed,
                self.unit,
                self.dpr,
                ratio_base,
            );
            let key = allowed.problems.join("\n");
            if !allowed.problems.is_empty() && reported.insert(key) {
                self.report_problems(index, &allowed);
            }
            let allowed_h = match spec.harmonized {
                Some(h) if !harmonized_sizes.is_empty() => {
                    let a = values::allowed_values(self.contract, h, self.unit, self.dpr, None);
                    let key = format!("harmonized\n{}", a.problems.join("\n"));
                    if !a.problems.is_empty() && reported.insert(key) {
                        self.report_problems_at(index, "harmonized", &a);
                    }
                    Some(a)
                }
                _ => None,
            };
            let rect = match self.view.rect(&id, GeometryKind::Layout)? {
                Measured::Known(r) => vec![Mark::Box {
                    rect: r,
                    role: MarkRole::Subject,
                }],
                Measured::Unknown(_) => vec![],
            };
            if sizes.is_empty() && harmonized_sizes.is_empty() {
                self.push(
                    head,
                    vec![id.clone()],
                    abstain(
                        AbstainReason::GeometryUnknown,
                        format!(
                            "`{id}` has no {prop} in the scene (no text run, no computed value)"
                        ),
                    ),
                    vec![],
                    rect,
                );
                continue;
            }
            let peers = firsts(|g| &g.0, i);
            let peers_h = firsts(|g| &g.1, i);
            // Judge every distinct value, each against the values of its script; report the
            // worst (a violation over an abstention over a pass).
            let mut worst: Option<(u8, f64, Outcome, Vec<Evidence>)> = None;
            let mut judged: Vec<(f64, &Allowed, &[f64])> = sizes
                .iter()
                .map(|v| (*v, &allowed, peers.as_slice()))
                .collect();
            if let Some(a) = &allowed_h {
                judged.extend(harmonized_sizes.iter().map(|v| (*v, a, peers_h.as_slice())));
            }
            for (v, allowed, peers) in judged {
                let (o, ev, choice) = self.judge(v, allowed, peers, tol);
                let rank = match &o {
                    Outcome::Violation { .. } => 2,
                    Outcome::Abstain { .. } => 1,
                    Outcome::Pass { .. } => 0,
                };
                let dist = choice.map_or(0.0, |c| (v - c).abs());
                if worst
                    .as_ref()
                    .is_none_or(|(r, d, _, _)| rank > *r || (rank == *r && dist > *d))
                {
                    worst = Some((rank, dist, o, ev));
                }
            }
            let (_, _, outcome, mut ev) = worst.expect("at least one value");
            let source = match property {
                TypeProperty::FontSize if descendants => {
                    "text runs of the element and of the elements below it (or the computed font-size)"
                }
                TypeProperty::FontSize => "text runs (or the computed font-size)",
                TypeProperty::LineHeight => "the computed line-height (or the baseline pitch)",
            };
            if !harmonized_sizes.is_empty() {
                let scripts: Vec<&str> = secondary.iter().copied().collect();
                ev.insert(
                    0,
                    evidence(
                        "harmonized",
                        format!(
                            "{prop} of the runs of `{id}` in {} (the secondary script of a harmonization), judged against the rule's harmonized values: {:?} {}",
                            scripts.join(", "),
                            harmonized_sizes,
                            unit_name(self.unit)
                        ),
                        Some(json!({"values": harmonized_sizes, "scripts": scripts})),
                    ),
                );
            }
            ev.insert(
                0,
                evidence(
                    "measurement",
                    format!(
                        "{prop} of `{id}` from {source}: {:?} {}",
                        sizes,
                        unit_name(self.unit)
                    ),
                    Some(json!({"values": sizes})),
                ),
            );
            self.push(head, vec![id], outcome, ev, rect);
        }
        Ok(())
    }

    // ------------------------------------------------------------------ spacing

    #[allow(clippy::too_many_arguments)]
    fn spacing(
        &mut self,
        index: usize,
        head: &Head<'_>,
        members: &[Member],
        axis: Axis,
        geometry: GeometryKind,
        allowed_spec: &crate::contract::AllowedValues,
        tol: f64,
    ) -> Result<(), CheckError> {
        let allowed =
            values::allowed_values(self.contract, allowed_spec, self.unit, self.dpr, None);
        self.report_problems(index, &allowed);
        // Members that can be placed on the axis, in axis order; the others abstain. A member
        // whose `geometry` is unknown still stands between its neighbours: its layout box places
        // it, and the pairs it is in abstain. Dropping it would join its neighbours into a pair
        // that is not consecutive, and judge the gap across it.
        let mut placed: Vec<(usize, Rect, Orientation)> = Vec::new();
        let mut unmeasured: BTreeMap<usize, Outcome> = BTreeMap::new();
        let mut unplaced: Vec<&ElementId> = Vec::new();
        for (i, m) in members.iter().enumerate() {
            match m {
                Member::Missing(_) => {
                    let (o, ev) = Self::inactive(m).expect("missing");
                    self.push(head, vec![m.id().clone()], o, ev, vec![]);
                }
                Member::Active(id) | Member::Excepted(id, _) => {
                    let (r, why) = match self.rect(id, geometry)? {
                        Ok(r) => (r, None),
                        Err(why) => match self.rect(id, GeometryKind::Layout)? {
                            Ok(r) => (r, Some(why)),
                            Err(_) => {
                                let (o, ev) = Self::inactive(m).unwrap_or((why, vec![]));
                                self.push(head, vec![id.clone()], o, ev, vec![]);
                                unplaced.push(id);
                                continue;
                            }
                        },
                    };
                    if let Some(why) = why {
                        unmeasured.insert(i, why);
                    }
                    placed.push((i, r, self.view.container_orientation(id)?));
                }
            }
        }
        if axis == Axis::Inline
            && placed
                .windows(2)
                .any(|w| w[0].2.direction != w[1].2.direction)
        {
            for (i, r, _) in &placed {
                self.push(
                    head,
                    vec![members[*i].id().clone()],
                    abstain(
                        AbstainReason::InsufficientMembers,
                        "the members sit in containing blocks of different directions",
                    ),
                    vec![],
                    vec![Mark::Box {
                        rect: *r,
                        role: MarkRole::Subject,
                    }],
                );
            }
            return Ok(());
        }
        placed.sort_by(|a, b| {
            let sa = LogicalRect::of(&a.1, a.2).span(axis).0;
            let sb = LogicalRect::of(&b.1, b.2).span(axis).0;
            sa.total_cmp(&sb).then(a.0.cmp(&b.0))
        });
        if placed.len() == 1 {
            let (i, r, _) = placed[0];
            let m = &members[i];
            let (o, ev) = Self::inactive(m).unwrap_or((
                unmeasured.remove(&i).unwrap_or_else(|| {
                    abstain(
                        AbstainReason::InsufficientMembers,
                        "a spacing needs two members on the axis",
                    )
                }),
                vec![],
            ));
            self.push(
                head,
                vec![m.id().clone()],
                o,
                ev,
                vec![Mark::Box {
                    rect: r,
                    role: MarkRole::Subject,
                }],
            );
            return Ok(());
        }
        let gaps: Vec<f64> = placed
            .windows(2)
            .map(|w| mrect::gap(&w[0].1, &w[1].1, axis, w[1].2))
            .collect();
        // The gaps the other pairs measured: an excepted member is no peer, and a member placed by
        // its layout box has no gap of `geometry`.
        let is_peer = |j: usize| {
            placed[j..j + 2].iter().all(|(i, _, _)| {
                matches!(members[*i], Member::Active(_)) && !unmeasured.contains_key(i)
            })
        };
        for (k, w) in placed.windows(2).enumerate() {
            let (ia, ra, _) = w[0];
            let (ib, rb, o) = w[1];
            let (a, b) = (&members[ia], &members[ib]);
            let elements = vec![b.id().clone(), a.id().clone()];
            let boxes = vec![
                Mark::Box {
                    rect: rb,
                    role: MarkRole::Subject,
                },
                Mark::Box {
                    rect: ra,
                    role: MarkRole::Reference,
                },
            ];
            if let Some((o, ev)) = Self::inactive(b).or_else(|| Self::inactive(a)) {
                self.push(head, elements, o, ev, boxes);
                continue;
            }
            if let Some(o) = unmeasured.get(&ib).or_else(|| unmeasured.get(&ia)) {
                self.push(head, elements, o.clone(), vec![], boxes);
                continue;
            }
            // A member that could not be placed at all may stand between any two others.
            if let Some(id) = unplaced.first() {
                let o = abstain(
                    AbstainReason::GeometryUnknown,
                    format!(
                        "where `{id}` stands on the axis is unknown, so whether `{}` and `{}` are consecutive is too",
                        a.id(),
                        b.id()
                    ),
                );
                self.push(head, elements, o, vec![], boxes);
                continue;
            }
            // The gap, through the predicate (it reads the same rectangles).
            let gap = match measure::distance(&self.view, a.id(), b.id(), axis, geometry, o)? {
                Measured::Known(m) => m.value.value,
                Measured::Unknown(_) => gaps[k],
            };
            let peers: Vec<f64> = gaps
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != k && is_peer(*j))
                .map(|(_, g)| *g)
                .collect();
            let (outcome, mut ev, choice) = self.judge(gap, &allowed, &peers, tol);
            ev.insert(
                0,
                evidence(
                    "measurement",
                    format!(
                        "gap between `{}` and `{}` along the {} axis ({}): {gap} {}",
                        a.id(),
                        b.id(),
                        if axis == Axis::Inline {
                            "inline"
                        } else {
                            "block"
                        },
                        geometry_name(geometry),
                        unit_name(self.unit)
                    ),
                    None,
                ),
            );
            let mut marks = boxes;
            let la = LogicalRect::of(&ra, o);
            let lb = LogicalRect::of(&rb, o);
            let end_a = la.span(axis).1;
            let start_b = lb.span(axis).0;
            let to_phys = |v: f64| match (axis, o.direction, o.y_axis) {
                (Axis::Inline, Direction::Ltr, _) | (Axis::Block, _, YAxis::Down) => v,
                _ => -v,
            };
            let mid = match axis {
                Axis::Inline => (rb.y0 + rb.y1) / 2.0,
                Axis::Block => (rb.x0 + rb.x1) / 2.0,
            };
            let seg = |from: f64, to: f64, role| match axis {
                Axis::Inline => Mark::Line {
                    from: Point {
                        x: to_phys(from),
                        y: mid,
                    },
                    to: Point {
                        x: to_phys(to),
                        y: mid,
                    },
                    role,
                },
                Axis::Block => Mark::Line {
                    from: Point {
                        x: mid,
                        y: to_phys(from),
                    },
                    to: Point {
                        x: mid,
                        y: to_phys(to),
                    },
                    role,
                },
            };
            marks.push(seg(end_a, start_b, MarkRole::Measured));
            if let Some(c) = choice {
                marks.push(across(
                    &rb,
                    axis,
                    to_phys(end_a + c),
                    8.0,
                    MarkRole::Expected,
                ));
            }
            self.push(head, elements, outcome, ev, marks);
        }
        Ok(())
    }

    // ------------------------------------------------------------------ center

    /// `center` with `container: self` (contract 0.3): the member's own text (`ink`, or the
    /// `baseline` of its single line) against the centre line of its own layout box, along the axis
    /// and toward the end of the element's own content direction.
    fn center_in_own_box(
        &mut self,
        head: &Head<'_>,
        id: &ElementId,
        axis: Axis,
        target: CenterTarget,
        offset: f64,
        tol: f64,
    ) -> Result<(), CheckError> {
        let own = match self.view.rect(id, GeometryKind::Layout)? {
            Measured::Known(r) => r,
            Measured::Unknown(u) => {
                self.push(
                    head,
                    vec![id.clone()],
                    unknown("layout", id, u.unknown),
                    vec![],
                    vec![],
                );
                return Ok(());
            }
        };
        let o = self.view.content_orientation(id)?;
        let reading = match target {
            CenterTarget::Ink => match self.view.rect(id, GeometryKind::Ink)? {
                Measured::Known(r) => Measured::Known(mrect::center_offset(&r, &own, axis, o)),
                Measured::Unknown(u) => Measured::Unknown(u),
            },
            CenterTarget::Baseline if axis == Axis::Block => match self.view.baseline(id)? {
                Measured::Known(y) => Measured::Known(mrect::line_offset_from_center(y, &own, o)),
                Measured::Unknown(u) => Measured::Unknown(u),
            },
            // `box` in itself is rejected by validation; the baseline has no inline position.
            _ => Measured::unknown(UnknownReason::NotApplicable),
        };
        let target_name = match target {
            CenterTarget::Box => "box",
            CenterTarget::Ink => "ink",
            CenterTarget::Baseline => "baseline",
        };
        let marks = vec![Mark::Box {
            rect: own,
            role: MarkRole::Container,
        }];
        let measured = match reading {
            Measured::Known(v) => v,
            Measured::Unknown(u) => {
                self.push(
                    head,
                    vec![id.clone()],
                    unknown(target_name, id, u.unknown),
                    vec![],
                    marks,
                );
                return Ok(());
            }
        };
        let delta = measured - offset;
        let expected = Expected::Value {
            value: offset,
            unit: self.unit,
        };
        let outcome = if within_tolerance(measured, offset, tol) {
            Outcome::Pass {
                measured: q(measured, self.unit),
                expected,
                tolerance: Some(self.tol(tol)),
            }
        } else {
            Outcome::Violation {
                measured: q(measured, self.unit),
                expected,
                delta: q(delta, self.unit),
                tolerance: Some(self.tol(tol)),
            }
        };
        let ev = vec![evidence(
            "measurement",
            format!(
                "the {target_name} of `{id}` is {measured} {} from the centre line of its own layout box toward the {} end; the contract puts it at {offset}",
                unit_name(self.unit),
                if axis == Axis::Inline {
                    "inline"
                } else {
                    "block"
                }
            ),
            Some(json!({"target": target_name, "offset": offset, "container": "self"})),
        )];
        self.push(head, vec![id.clone()], outcome, ev, marks);
        Ok(())
    }

    fn center(
        &mut self,
        head: &Head<'_>,
        members: &[Member],
        spec: CenterSpec,
        tol: f64,
    ) -> Result<(), CheckError> {
        let CenterSpec {
            axis,
            target,
            offset,
            within,
        } = spec;
        for m in members {
            if let Some((o, ev)) = Self::inactive(m) {
                self.push(head, vec![m.id().clone()], o, ev, vec![]);
                continue;
            }
            let id = m.id().clone();
            if within == CenterContainer::OwnBox {
                self.center_in_own_box(head, &id, axis, target, offset, tol)?;
                continue;
            }
            let (container, what) = match self.container(&id)? {
                Ok(c) => c,
                Err(o) => {
                    self.push(head, vec![id], o, vec![], vec![]);
                    continue;
                }
            };
            let o = self.view.container_orientation(&id)?;
            let parent = self.view.element(&id)?.parent.clone();
            let mut elements = vec![id.clone()];
            elements.extend(parent.clone());
            // The measurement: the predicate when there is a parent element, the same rectangle
            // measures against the root frame's extent otherwise.
            let reading = match &parent {
                Some(p) => measure::center(&self.view, &id, p, axis, target, o)?
                    .map_value(|m| m.value.value),
                None => match target {
                    CenterTarget::Box | CenterTarget::Ink => {
                        let g = if target == CenterTarget::Box {
                            GeometryKind::Layout
                        } else {
                            GeometryKind::Ink
                        };
                        match self.view.rect(&id, g)? {
                            Measured::Known(r) => {
                                Measured::Known(mrect::center_offset(&r, &container, axis, o))
                            }
                            Measured::Unknown(u) => Measured::Unknown(u),
                        }
                    }
                    CenterTarget::Baseline if axis == Axis::Block => {
                        match self.view.baseline(&id)? {
                            Measured::Known(y) => {
                                Measured::Known(mrect::line_offset_from_center(y, &container, o))
                            }
                            Measured::Unknown(u) => Measured::Unknown(u),
                        }
                    }
                    CenterTarget::Baseline => Measured::unknown(UnknownReason::NotApplicable),
                },
            };
            let target_name = match target {
                CenterTarget::Box => "box",
                CenterTarget::Ink => "ink",
                CenterTarget::Baseline => "baseline",
            };
            let measured = match reading {
                Measured::Known(v) => v,
                Measured::Unknown(u) => {
                    let what_unknown = if target == CenterTarget::Baseline && axis == Axis::Inline {
                        "the baseline (a block-axis target) on the inline axis".to_owned()
                    } else {
                        target_name.to_owned()
                    };
                    self.push(
                        head,
                        elements,
                        unknown(&what_unknown, &id, u.unknown),
                        vec![],
                        vec![Mark::Box {
                            rect: container,
                            role: MarkRole::Container,
                        }],
                    );
                    continue;
                }
            };
            let delta = measured - offset;
            let expected = Expected::Value {
                value: offset,
                unit: self.unit,
            };
            let outcome = if within_tolerance(measured, offset, tol) {
                Outcome::Pass {
                    measured: q(measured, self.unit),
                    expected,
                    tolerance: Some(self.tol(tol)),
                }
            } else {
                Outcome::Violation {
                    measured: q(measured, self.unit),
                    expected,
                    delta: q(delta, self.unit),
                    tolerance: Some(self.tol(tol)),
                }
            };
            let ev = vec![evidence(
                "measurement",
                format!(
                    "the {target_name} of `{id}` is {measured} {} from the centre line of {what} toward the {} end; the contract puts it at {offset}",
                    unit_name(self.unit),
                    if axis == Axis::Inline {
                        "inline"
                    } else {
                        "block"
                    }
                ),
                Some(json!({"target": target_name, "offset": offset})),
            )];
            // Marks: container, subject, the expected and the measured centre lines.
            let lc = LogicalRect::of(&container, o);
            let centre = lc.center(axis);
            let to_phys = |v: f64| match (axis, o.direction, o.y_axis) {
                (Axis::Inline, Direction::Ltr, _) | (Axis::Block, _, YAxis::Down) => v,
                _ => -v,
            };
            let mut marks = vec![Mark::Box {
                rect: container,
                role: MarkRole::Container,
            }];
            let g = if target == CenterTarget::Ink {
                GeometryKind::Ink
            } else {
                GeometryKind::Layout
            };
            if let Measured::Known(r) = self.view.rect(&id, g)? {
                marks.push(Mark::Box {
                    rect: r,
                    role: MarkRole::Subject,
                });
            }
            marks.push(across(
                &container,
                axis,
                to_phys(centre + offset),
                0.0,
                MarkRole::Expected,
            ));
            marks.push(across(
                &container,
                axis,
                to_phys(centre + measured),
                0.0,
                MarkRole::Measured,
            ));
            self.push(head, elements, outcome, ev, marks);
        }
        Ok(())
    }

    // ------------------------------------------------------------------ no-overflow

    fn no_overflow(
        &mut self,
        head: &Head<'_>,
        members: &[Member],
        geometry: GeometryKind,
        tol: f64,
    ) -> Result<(), CheckError> {
        for m in members {
            if let Some((o, ev)) = Self::inactive(m) {
                self.push(head, vec![m.id().clone()], o, ev, vec![]);
                continue;
            }
            let id = m.id().clone();
            let subject = match self.rect(&id, geometry)? {
                Ok(r) => r,
                Err(o) => {
                    self.push(head, vec![id], o, vec![], vec![]);
                    continue;
                }
            };
            let (container, what) = match self.container(&id)? {
                Ok(c) => c,
                Err(o) => {
                    self.push(head, vec![id], o, vec![], vec![]);
                    continue;
                }
            };
            let o = self.view.container_orientation(&id)?;
            let parent = self.view.element(&id)?.parent.clone();
            let mut elements = vec![id.clone()];
            elements.extend(parent.clone());
            // Overflow out of the container: the containment predicate's insets, negated.
            let insets = match &parent {
                Some(p) => {
                    match measure::contains(&self.view, p, GeometryKind::Layout, &id, geometry, o)?
                    {
                        Measured::Known(c) => c.insets,
                        Measured::Unknown(_) => mrect::insets(&subject, &container, o),
                    }
                }
                None => mrect::insets(&subject, &container, o),
            };
            let sides = [
                LogicalEdge::InlineStart,
                LogicalEdge::InlineEnd,
                LogicalEdge::BlockStart,
                LogicalEdge::BlockEnd,
            ];
            let mut worst = (0.0f64, None::<(LogicalEdge, &str)>);
            let mut data = serde_json::Map::new();
            let mut out_of_container = serde_json::Map::new();
            for e in sides {
                let v = (-insets.get(e)).max(0.0);
                out_of_container.insert(edge_name(e).into(), json!(v));
                if v > worst.0 {
                    worst = (v, Some((e, "container")));
                }
            }
            data.insert("outside_container".into(), out_of_container.into());
            // Clipping by the element's own recorded clip.
            if let Measured::Known(c) =
                measure::clip(&self.view, &id, geometry, ClipBounds::OwnClip, o)?
            {
                let mut clipped = serde_json::Map::new();
                for e in sides {
                    let v = c.overflow.get(e);
                    clipped.insert(edge_name(e).into(), json!(v));
                    if v > worst.0 {
                        worst = (v, Some((e, "clip")));
                    }
                }
                data.insert("clipped".into(), clipped.into());
            }
            let measured = worst.0;
            let outcome = if within_tolerance(measured, 0.0, tol) {
                Outcome::Pass {
                    measured: q(measured, self.unit),
                    expected: Expected::Value {
                        value: 0.0,
                        unit: self.unit,
                    },
                    tolerance: Some(self.tol(tol)),
                }
            } else {
                Outcome::Violation {
                    measured: q(measured, self.unit),
                    expected: Expected::Value {
                        value: 0.0,
                        unit: self.unit,
                    },
                    delta: q(measured, self.unit),
                    tolerance: Some(self.tol(tol)),
                }
            };
            let desc = match worst.1 {
                Some((e, "clip")) => format!(
                    "the {} of `{id}` is cut by its clip by {measured} {} on the {} side",
                    geometry_name(geometry),
                    unit_name(self.unit),
                    edge_name(e)
                ),
                Some((e, _)) => format!(
                    "the {} of `{id}` sticks out of {what} by {measured} {} on the {} side",
                    geometry_name(geometry),
                    unit_name(self.unit),
                    edge_name(e)
                ),
                None => format!(
                    "the {} of `{id}` stays inside {what} and is not clipped",
                    geometry_name(geometry)
                ),
            };
            let ev = vec![evidence("measurement", desc, Some(data.into()))];
            let mut marks = vec![
                Mark::Box {
                    rect: container,
                    role: MarkRole::Container,
                },
                Mark::Box {
                    rect: subject,
                    role: MarkRole::Subject,
                },
            ];
            let mut outside = |r: Rect| {
                if r.x1 > r.x0 && r.y1 > r.y0 {
                    marks.push(Mark::Box {
                        rect: r,
                        role: MarkRole::Overflow,
                    });
                }
            };
            let bounds = match self.view.clip_rect(&id)? {
                Measured::Known(c) => mrect::intersection(&container, &c).unwrap_or(c),
                Measured::Unknown(_) => container,
            };
            outside(Rect {
                x0: subject.x0,
                y0: subject.y0,
                x1: subject.x1.min(bounds.x0),
                y1: subject.y1,
            });
            outside(Rect {
                x0: subject.x0.max(bounds.x1),
                y0: subject.y0,
                x1: subject.x1,
                y1: subject.y1,
            });
            outside(Rect {
                x0: subject.x0,
                y0: subject.y0,
                x1: subject.x1,
                y1: subject.y1.min(bounds.y0),
            });
            outside(Rect {
                x0: subject.x0,
                y0: subject.y0.max(bounds.y1),
                x1: subject.x1,
                y1: subject.y1,
            });
            self.push(head, elements, outcome, ev, marks);
        }
        Ok(())
    }

    // ------------------------------------------------------------------ font-identity

    fn font_identity(
        &mut self,
        head: &Head<'_>,
        members: &[Member],
        families: &[String],
        sha256: &[String],
    ) -> Result<(), CheckError> {
        let norm = |s: &str| {
            s.trim()
                .trim_matches(|c| c == '"' || c == '\'')
                .trim()
                .to_ascii_lowercase()
        };
        let allowed_families: BTreeSet<String> = families.iter().map(|f| norm(f)).collect();
        let allowed_sha: BTreeSet<String> = sha256
            .iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .collect();
        for m in members {
            if let Some((o, ev)) = Self::inactive(m) {
                self.push(head, vec![m.id().clone()], o, ev, vec![]);
                continue;
            }
            let id = m.id().clone();
            let el = self.view.element(&id)?;
            let marks = match self.view.rect(&id, GeometryKind::Layout)? {
                Measured::Known(r) => vec![Mark::Box {
                    rect: r,
                    role: MarkRole::Subject,
                }],
                Measured::Unknown(_) => vec![],
            };
            let runs: Vec<_> = el.text.iter().flat_map(|t| t.runs.iter()).collect();
            if runs.is_empty() {
                self.push(
                    head,
                    vec![id.clone()],
                    abstain(
                        AbstainReason::GeometryUnknown,
                        format!("`{id}` has no text run, so no face to identify"),
                    ),
                    vec![],
                    marks,
                );
                continue;
            }
            let mut total = 0u64;
            let mut ok = 0u64;
            let mut bad: Vec<String> = Vec::new();
            let mut unknown_reason: Option<(UnknownReason, String)> = None;
            let mut seen_faces = Vec::new();
            for run in &runs {
                let n = u64::from(run.range.end.saturating_sub(run.range.start));
                total += n;
                let Some(face) = self.scene.fonts.iter().find(|f| f.id == run.font) else {
                    unknown_reason.get_or_insert((
                        UnknownReason::NotComputed,
                        format!("face `{}` is not in the scene", run.font),
                    ));
                    continue;
                };
                let mut verdict = Some(true);
                if !allowed_families.is_empty() {
                    match &face.family {
                        Measured::Known(f) => {
                            if !allowed_families.contains(&norm(f)) {
                                verdict = Some(false);
                            }
                        }
                        Measured::Unknown(u) => {
                            verdict = verdict.and(None);
                            unknown_reason.get_or_insert((
                                u.unknown,
                                format!("the family of face `{}`", face.id),
                            ));
                        }
                    }
                }
                if !allowed_sha.is_empty() && verdict != Some(false) {
                    match &face.sha256 {
                        Measured::Known(s) => {
                            if !allowed_sha.contains(&s.to_ascii_lowercase()) {
                                verdict = Some(false);
                            }
                        }
                        Measured::Unknown(u) => {
                            verdict = None;
                            unknown_reason.get_or_insert((
                                u.unknown,
                                format!("the fingerprint of face `{}`", face.id),
                            ));
                        }
                    }
                }
                let family = face
                    .family
                    .known()
                    .cloned()
                    .unwrap_or_else(|| "unknown".into());
                let sha = face
                    .sha256
                    .known()
                    .cloned()
                    .unwrap_or_else(|| "unknown".into());
                seen_faces.push(json!({"run": [run.range.start, run.range.end], "face": face.id, "family": family, "sha256": sha}));
                match verdict {
                    Some(true) => ok += n,
                    Some(false) => bad.push(format!("{} ({family})", face.id)),
                    None => {}
                }
            }
            let share = if total == 0 {
                0.0
            } else {
                ok as f64 / total as f64
            };
            let ev = vec![evidence(
                "measurement",
                format!(
                    "faces of `{id}`'s runs, against families {families:?} and fingerprints {sha256:?}"
                ),
                Some(json!({"runs": seen_faces})),
            )];
            let expected = Expected::Value {
                value: 1.0,
                unit: Unit::Ratio,
            };
            let outcome = if !bad.is_empty() {
                Outcome::Violation {
                    measured: q(share, Unit::Ratio),
                    expected,
                    delta: q(share - 1.0, Unit::Ratio),
                    tolerance: None,
                }
            } else if let Some((u, what)) = unknown_reason {
                let o = unknown(&what, &id, u);
                match o {
                    Outcome::Abstain { reason, .. } => abstain(
                        reason,
                        format!("{what} is unknown, so the face cannot be identified"),
                    ),
                    other => other,
                }
            } else {
                Outcome::Pass {
                    measured: q(share, Unit::Ratio),
                    expected,
                    tolerance: None,
                }
            };
            self.push(head, vec![id], outcome, ev, marks);
        }
        Ok(())
    }
}

/// A member placed on a shared edge: its position, its box and its containing block's orientation.
type Placed = (f64, Rect, Orientation);

/// An allowed value that is only proposed and meets `measured` within `tol`.
fn proposed_match(allowed: &Allowed, measured: f64, tol: f64) -> Option<&AllowedValue> {
    allowed
        .values
        .iter()
        .filter(|v| !v.adopted)
        .find(|v| within_tolerance(measured, v.value, tol))
}

/// Map a known value; keep an unknown.
trait MapValue<T> {
    fn map_value<U>(self, f: impl FnOnce(T) -> U) -> Measured<U>;
}

impl<T> MapValue<T> for Measured<T> {
    fn map_value<U>(self, f: impl FnOnce(T) -> U) -> Measured<U> {
        match self {
            Measured::Known(v) => Measured::Known(f(v)),
            Measured::Unknown(u) => Measured::Unknown(u),
        }
    }
}

#[cfg(test)]
mod tests;
