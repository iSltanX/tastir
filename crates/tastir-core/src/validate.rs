//! Semantic validation: what a JSON Schema cannot say. Unique ids, resolvable references,
//! ordered rectangles, text ranges on character boundaries in code points, token values that
//! match their type, planned values with a derivation, and summaries that match the findings.

use std::collections::{BTreeSet, HashSet};

use crate::common::{Measured, Origin, Provenance, Rect};
use crate::contract::{
    AlignTarget, Contract, ContractFormat, Grid, InputSource, MOST_COLUMNS, MOST_STEPS, RuleKind,
    TokenType, TokenValue,
};
use crate::findings::Findings;
use crate::scene::Scene;
use crate::text::OffsetUnit;

mod planning;
pub use planning::{intent, plan, profile};

/// One validation problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// Where, as a JSON-pointer-like path.
    pub path: String,
    /// Stable code (for example `dangling-ref`).
    pub code: &'static str,
    /// Human message.
    pub message: String,
}

impl std::fmt::Display for Issue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} [{}] {}", self.path, self.code, self.message)
    }
}

/// A SHA-256 fingerprint as the formats write it: 64 lowercase hex digits.
fn sha256(h: &str) -> bool {
    h.len() == 64
        && h.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

struct Out(Vec<Issue>);

impl Out {
    fn push(&mut self, path: impl Into<String>, code: &'static str, message: impl Into<String>) {
        self.0.push(Issue {
            path: path.into(),
            code,
            message: message.into(),
        });
    }
    fn rect(&mut self, path: String, r: &Rect) {
        if !r.is_well_formed() {
            self.push(
                path,
                "rect-ill-formed",
                "a rectangle needs finite extremes with x0 <= x1 and y0 <= y1",
            );
        }
    }
    /// The steps of a modular scale stay within [`MOST_STEPS`] of its base.
    fn modular_steps(&mut self, path: &str, min_step: i32, max_step: i32) {
        for (name, step) in [("min_step", min_step), ("max_step", max_step)] {
            if step.unsigned_abs() > MOST_STEPS.unsigned_abs() {
                self.push(
                    format!("{path}/{name}"),
                    "over-limit",
                    format!(
                        "step {step} is over {MOST_STEPS} steps from the base, the most a modular scale computes"
                    ),
                );
            }
        }
    }
    /// A grid has at most [`MOST_COLUMNS`] columns.
    fn grid_columns(&mut self, path: &str, columns: u32) {
        if columns > MOST_COLUMNS {
            self.push(
                format!("{path}/columns"),
                "over-limit",
                format!("{columns} columns: a grid has at most {MOST_COLUMNS}"),
            );
        }
    }
    fn unique<'a>(&mut self, path: &str, ids: impl Iterator<Item = &'a str>) -> HashSet<&'a str> {
        let mut seen = HashSet::new();
        for (i, id) in ids.enumerate() {
            if !seen.insert(id) {
                self.push(
                    format!("{path}/{i}/id"),
                    "duplicate-id",
                    format!("id `{id}` is used twice"),
                );
            }
        }
        seen
    }
}

/// Validate a scene.
pub fn scene(s: &Scene) -> Vec<Issue> {
    let mut o = Out(Vec::new());
    let frames = o.unique("/frames", s.frames.iter().map(|f| f.id.as_str()));
    let fonts = o.unique("/fonts", s.fonts.iter().map(|f| f.id.as_str()));
    let elements = o.unique("/elements", s.elements.iter().map(|e| e.id.as_str()));

    if let Some(root) = s.frames.iter().find(|f| f.id == s.root_frame)
        && root.direction.is_none()
    {
        o.push(
            "/root_frame",
            "root-direction-missing",
            "the root frame states its inline base direction: it decides inline-start for top-level elements",
        );
    }
    if !frames.contains(s.root_frame.as_str()) {
        o.push(
            "/root_frame",
            "dangling-ref",
            format!("no frame `{}`", s.root_frame),
        );
    }
    for (i, f) in s.frames.iter().enumerate() {
        let p = format!("/frames/{i}");
        match (&f.parent, f.id == s.root_frame) {
            (Some(_), true) => o.push(
                format!("{p}/parent"),
                "root-has-parent",
                "the root frame has no parent",
            ),
            (None, false) => o.push(
                format!("{p}/parent"),
                "orphan-frame",
                "every frame but the root names its parent",
            ),
            (Some(parent), false) if !frames.contains(parent.as_str()) => o.push(
                format!("{p}/parent"),
                "dangling-ref",
                format!("no frame `{parent}`"),
            ),
            _ => {}
        }
        if f.transform.iter().any(|v| !v.is_finite()) {
            o.push(
                format!("{p}/transform"),
                "not-finite",
                "transform values must be finite",
            );
        }
        if let Some(r) = &f.extent {
            o.rect(format!("{p}/extent"), r);
        }
    }
    // Every frame reaches the root: a circle of parents maps no coordinate anywhere.
    let parents: std::collections::HashMap<&str, &str> = s
        .frames
        .iter()
        .filter_map(|f| f.parent.as_ref().map(|p| (f.id.as_str(), p.as_str())))
        .collect();
    for (i, f) in s.frames.iter().enumerate() {
        let mut at = parents.get(f.id.as_str());
        let mut steps = 0;
        while let Some(p) = at {
            if *p == f.id.as_str() {
                o.push(
                    format!("/frames/{i}/parent"),
                    "frame-cycle",
                    format!(
                        "the frame `{}` is inside itself: its parents lead back to it",
                        f.id
                    ),
                );
                break;
            }
            steps += 1;
            if steps > s.frames.len() {
                break; // it leads into a circle it is not in, reported on the frames that are
            }
            at = parents.get(p);
        }
    }
    for (i, f) in s.fonts.iter().enumerate() {
        if let Measured::Known(h) = &f.sha256
            && (h.len() != 64
                || !h
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()))
        {
            o.push(
                format!("/fonts/{i}/sha256"),
                "bad-sha256",
                "a fingerprint is 64 lowercase hex digits",
            );
        }
    }
    for (i, e) in s.elements.iter().enumerate() {
        let p = format!("/elements/{i}");
        if !frames.contains(e.frame.as_str()) {
            o.push(
                format!("{p}/frame"),
                "dangling-ref",
                format!("no frame `{}`", e.frame),
            );
        }
        if let Some(parent) = &e.parent
            && !elements.contains(parent.as_str())
        {
            o.push(
                format!("{p}/parent"),
                "dangling-ref",
                format!("no element `{parent}`"),
            );
        }
        if let Some(c) = &e.clip {
            o.rect(format!("{p}/clip"), c);
        }
        if let Some(g) = &e.geometry.layout {
            o.rect(format!("{p}/geometry/layout/rect"), &g.rect);
        }
        if let Some(Measured::Known(g)) = &e.geometry.ink {
            o.rect(format!("{p}/geometry/ink/rect"), &g.rect);
        }
        if let Some(Measured::Known(g)) = &e.geometry.control {
            o.rect(format!("{p}/geometry/control/rect"), &g.rect);
        }
        if let Some(Measured::Known(v)) = &e.geometry.visible {
            o.rect(format!("{p}/geometry/visible/rect"), &v.rect);
            if !(0.0..=1.0).contains(&v.weight) {
                o.push(
                    format!("{p}/geometry/visible/weight"),
                    "out-of-range",
                    "a presence weight lies in [0, 1]",
                );
            }
        }
        if let Some(t) = &e.text {
            let codepoints = t.content.chars().count() as u32;
            let check_range = |o: &mut Out, path: String, r: &crate::text::TextRange| {
                if r.unit != OffsetUnit::Codepoint {
                    o.push(
                        path.clone(),
                        "offset-unit-not-codepoint",
                        "scene text ranges count code points; adapters convert at the border",
                    );
                }
                if !r.is_valid_for(&t.content) {
                    o.push(
                        path,
                        "range-out-of-bounds",
                        "range must satisfy start <= end <= length, on character boundaries",
                    );
                }
            };
            for (j, l) in t.lines.iter().enumerate() {
                check_range(&mut o, format!("{p}/text/lines/{j}/range"), &l.range);
                o.rect(format!("{p}/text/lines/{j}/layout"), &l.layout);
            }
            for (j, r) in t.runs.iter().enumerate() {
                let rp = format!("{p}/text/runs/{j}");
                check_range(&mut o, format!("{rp}/range"), &r.range);
                if !fonts.contains(r.font.as_str()) {
                    o.push(
                        format!("{rp}/font"),
                        "dangling-ref",
                        format!("no font `{}`", r.font),
                    );
                }
                if r.script.len() != 4 || !r.script.chars().next().is_some_and(char::is_uppercase) {
                    o.push(
                        format!("{rp}/script"),
                        "bad-script",
                        "scripts are ISO 15924 codes such as `Arab` or `Latn`",
                    );
                }
                if let Some(line) = r.line
                    && line as usize >= t.lines.len()
                {
                    o.push(
                        format!("{rp}/line"),
                        "dangling-ref",
                        format!("no line {line}"),
                    );
                }
                if let Some(sh) = &r.shaping {
                    if sh.cluster_unit != OffsetUnit::Codepoint {
                        o.push(
                            format!("{rp}/shaping/cluster_unit"),
                            "offset-unit-not-codepoint",
                            "clusters in a scene count code points",
                        );
                    }
                    for (k, g) in sh.glyphs.iter().enumerate() {
                        if g.cluster < r.range.start
                            || g.cluster >= r.range.end
                            || g.cluster >= codepoints
                        {
                            o.push(
                                format!("{rp}/shaping/glyphs/{k}/cluster"),
                                "cluster-outside-run",
                                "a glyph's cluster lies inside its run's range",
                            );
                        }
                        if let Some(Measured::Known(b)) = &g.ink {
                            o.rect(format!("{rp}/shaping/glyphs/{k}/ink"), b);
                        }
                    }
                }
                for (name, ink) in [
                    ("ink", &r.ink),
                    ("base_ink", &r.base_ink),
                    ("marks_ink", &r.marks_ink),
                ] {
                    if let Some(Measured::Known(b)) = ink {
                        o.rect(format!("{rp}/{name}"), b);
                    }
                }
            }
        }
    }
    o.0
}

/// Units a contract may use for a length (a font unit or a ratio is not a length of the page).
fn is_length_unit(u: crate::common::Unit) -> bool {
    use crate::common::Unit;
    matches!(u, Unit::CssPx | Unit::DevicePx | Unit::Pt | Unit::Mm)
}

fn provenance(o: &mut Out, path: String, p: &Provenance, derivations: &HashSet<&str>) {
    match (&p.origin, &p.derivation) {
        (Origin::Planned, None) => o.push(
            path,
            "planned-without-derivation",
            "a planned value names the derivation that justifies it",
        ),
        (_, Some(d)) if !derivations.contains(d.as_str()) => {
            o.push(path, "dangling-ref", format!("no derivation `{d}`"))
        }
        _ => {}
    }
}

/// Margins plus columns plus gutters of a grid.
pub(crate) fn grid_total(g: &Grid) -> f64 {
    g.margin_inline_start
        + g.margin_inline_end
        + g.columns as f64 * g.column_width
        + g.columns.saturating_sub(1) as f64 * g.gutter
}

/// True when a grid has columns and its lengths add up to its container. The slack absorbs the
/// binary representation of decimal lengths (0.1 + 0.2), not a design tolerance.
pub(crate) fn grid_adds_up(g: &Grid) -> bool {
    g.columns > 0 && (grid_total(g) - g.container_inline_size).abs() <= 1e-6
}

/// What only a 0.4 contract may hold (ADR-0016): the intent reference and the sources of
/// derivation inputs, and the harmonized values and descendants of a size rule (ADR-0017 §8);
/// and whether those sources resolve.
fn contract_0_4(o: &mut Out, c: &Contract) {
    let v0_3 = c.format == ContractFormat::V0_3;
    if v0_3 && c.intent.is_some() {
        o.push(
            "/intent",
            "field-not-in-version",
            "`intent` is a field of contract 0.4; a 0.3 document does not hold it",
        );
    }
    if let Some(h) = c.intent.as_ref().and_then(|i| i.sha256.as_deref())
        && !sha256(h)
    {
        o.push(
            "/intent/sha256",
            "bad-sha256",
            "a fingerprint is 64 lowercase hex digits",
        );
    }
    for (i, r) in c.rules.iter().enumerate() {
        if let RuleKind::SizeInTokens {
            harmonized,
            descendants,
            ..
        } = &r.kind
            && v0_3
        {
            for (field, present) in [
                ("harmonized", harmonized.is_some()),
                ("descendants", *descendants),
            ] {
                if present {
                    o.push(
                        format!("/rules/{i}/kind/{field}"),
                        "field-not-in-version",
                        format!(
                            "`{field}` is a field of contract 0.4; a 0.3 document does not hold it"
                        ),
                    );
                }
            }
        }
    }
    let ids: BTreeSet<&str> = c.derivations.iter().map(|d| d.id.as_str()).collect();
    for (i, d) in c.derivations.iter().enumerate() {
        let p = format!("/derivations/{i}/from");
        if v0_3 && !d.from.is_empty() {
            o.push(
                p.clone(),
                "field-not-in-version",
                "`from` is a field of contract 0.4; a 0.3 document does not hold it",
            );
        }
        for (name, source) in &d.from {
            let q = format!("{p}/{}", name.replace('~', "~0").replace('/', "~1"));
            if !d.inputs.contains_key(name) {
                o.push(q.clone(), "dangling-ref", format!("no input `{name}`"));
            }
            match source {
                InputSource::Intent(ptr) | InputSource::Profile(ptr)
                    if !(ptr.is_empty() || ptr.starts_with('/')) =>
                {
                    o.push(
                        q.clone(),
                        "pointer-ill-formed",
                        "a source is a JSON pointer: empty, or starting with `/`",
                    )
                }
                InputSource::Intent(_) if c.intent.is_none() => o.push(
                    q.clone(),
                    "dangling-ref",
                    "an intent source needs the contract's `intent`",
                ),
                InputSource::Profile(_) if c.profile.is_none() => o.push(
                    q.clone(),
                    "dangling-ref",
                    "a profile source needs the contract's `profile`",
                ),
                InputSource::Derivation(other) if !ids.contains(other.as_str()) => o.push(
                    q.clone(),
                    "dangling-ref",
                    format!("no derivation `{other}`"),
                ),
                _ => {}
            }
        }
    }
    // Derivations that feed each other form no cycle: a value cannot justify itself.
    let edges = |d: &crate::contract::Derivation| -> Vec<String> {
        d.from
            .values()
            .filter_map(|s| match s {
                InputSource::Derivation(x) => Some(x.as_str().to_owned()),
                _ => None,
            })
            .collect()
    };
    let by_id: std::collections::BTreeMap<&str, Vec<String>> = c
        .derivations
        .iter()
        .map(|d| (d.id.as_str(), edges(d)))
        .collect();
    for (i, d) in c.derivations.iter().enumerate() {
        if by_id[d.id.as_str()]
            .iter()
            .any(|n| reaches(n, d.id.as_str(), &by_id))
        {
            o.push(
                format!("/derivations/{i}/from"),
                "derivation-cycle",
                format!("the derivation `{}` depends on itself", d.id),
            );
        }
    }
}

/// True when `to` is reachable from `from` along derivation sources.
fn reaches(from: &str, to: &str, by_id: &std::collections::BTreeMap<&str, Vec<String>>) -> bool {
    let mut seen = BTreeSet::new();
    let mut stack = vec![from.to_owned()];
    while let Some(n) = stack.pop() {
        if n == to {
            return true;
        }
        if seen.insert(n.clone())
            && let Some(next) = by_id.get(n.as_str())
        {
            stack.extend(next.iter().cloned());
        }
    }
    false
}

/// Validate a contract.
pub fn contract(c: &Contract) -> Vec<Issue> {
    let mut o = Out(Vec::new());
    contract_0_4(&mut o, c);
    let derivations = o.unique("/derivations", c.derivations.iter().map(|d| d.id.as_str()));
    let roles = o.unique("/roles", c.roles.iter().map(|r| r.id.as_str()));
    let rules = o.unique("/rules", c.rules.iter().map(|r| r.id.as_str()));
    let sys = &c.system;
    // `allowed.scales` names type scales and spacing scales alike (both are scales of lengths).
    let scale_ids: BTreeSet<&str> = sys
        .scales
        .iter()
        .map(|s| s.id.as_str())
        .chain(sys.spacing.iter().map(|s| s.id.as_str()))
        .collect();
    let grid_ids: BTreeSet<&str> = sys.grids.iter().map(|g| g.id.as_str()).collect();
    let all_system = sys
        .scales
        .iter()
        .map(|s| s.id.as_str())
        .chain(sys.grids.iter().map(|g| g.id.as_str()))
        .chain(sys.rhythms.iter().map(|r| r.id.as_str()))
        .chain(sys.spacing.iter().map(|s| s.id.as_str()))
        .chain(sys.harmonizations.iter().map(|h| h.id.as_str()));
    o.unique("/system", all_system);

    for (path, t) in &c.tokens {
        let p = format!("/tokens/{path}");
        let ok = matches!(
            (t.token_type, &t.value),
            (TokenType::Dimension, TokenValue::Dimension(_))
                | (TokenType::Number, TokenValue::Number(_))
                | (TokenType::FontWeight, TokenValue::Number(_))
                | (
                    TokenType::FontFamily,
                    TokenValue::Family(_) | TokenValue::Families(_)
                )
        );
        if !ok {
            o.push(
                format!("{p}/$value"),
                "token-type-mismatch",
                "the value does not match the token's $type",
            );
        }
        provenance(
            &mut o,
            format!("{p}/$extensions/org.tastir/provenance"),
            &t.provenance(),
            &derivations,
        );
    }
    for (i, s) in sys.scales.iter().enumerate() {
        let p = format!("/system/scales/{i}");
        match &s.definition {
            crate::contract::ScaleDefinition::Explicit { values } => {
                if values.is_empty() || values.windows(2).any(|w| w[0] >= w[1]) {
                    o.push(
                        format!("{p}/definition/values"),
                        "scale-not-ascending",
                        "explicit values are non-empty and strictly ascending",
                    );
                }
            }
            crate::contract::ScaleDefinition::Modular {
                base,
                ratio,
                min_step,
                max_step,
            } => {
                if *base <= 0.0 || *ratio <= 1.0 || min_step > max_step {
                    o.push(
                        format!("{p}/definition"),
                        "scale-ill-formed",
                        "a modular scale needs base > 0, ratio > 1 and min_step <= max_step",
                    );
                }
                o.modular_steps(&format!("{p}/definition"), *min_step, *max_step);
            }
        }
        provenance(
            &mut o,
            format!("{p}/provenance"),
            &s.provenance,
            &derivations,
        );
    }
    for (i, g) in sys.grids.iter().enumerate() {
        let p = format!("/system/grids/{i}");
        o.grid_columns(&p, g.columns);
        let total = grid_total(g);
        if !grid_adds_up(g) {
            o.push(
                p.clone(),
                "grid-does-not-add-up",
                format!(
                    "margins + columns + gutters = {total}, but the container is {}",
                    g.container_inline_size
                ),
            );
        }
        provenance(
            &mut o,
            format!("{p}/provenance"),
            &g.provenance,
            &derivations,
        );
    }
    for (i, r) in sys.rhythms.iter().enumerate() {
        if r.step <= 0.0 {
            o.push(
                format!("/system/rhythms/{i}/step"),
                "out-of-range",
                "a rhythm step is positive",
            );
        }
        provenance(
            &mut o,
            format!("/system/rhythms/{i}/provenance"),
            &r.provenance,
            &derivations,
        );
    }
    for (i, s) in sys.spacing.iter().enumerate() {
        provenance(
            &mut o,
            format!("/system/spacing/{i}/provenance"),
            &s.provenance,
            &derivations,
        );
    }
    for (i, h) in sys.harmonizations.iter().enumerate() {
        if h.factor <= 0.0 {
            o.push(
                format!("/system/harmonizations/{i}/factor"),
                "out-of-range",
                "a harmonization factor is positive",
            );
        }
        provenance(
            &mut o,
            format!("/system/harmonizations/{i}/provenance"),
            &h.provenance,
            &derivations,
        );
    }
    for (i, r) in c.roles.iter().enumerate() {
        if r.select.is_empty() {
            o.push(
                format!("/roles/{i}/select"),
                "selector-empty",
                "a role selects at least one element",
            );
        }
    }
    let check_allowed = |o: &mut Out, p: String, a: &crate::contract::AllowedValues| {
        if a.tokens.is_empty() && a.scales.is_empty() {
            o.push(
                p.clone(),
                "allowed-empty",
                "name at least one token or scale",
            );
        }
        for t in &a.tokens {
            if !c.tokens.contains_key(t) {
                o.push(p.clone(), "dangling-ref", format!("no token `{t}`"));
            }
        }
        for s in &a.scales {
            if !scale_ids.contains(s.as_str()) {
                o.push(p.clone(), "dangling-ref", format!("no scale `{s}`"));
            }
        }
    };
    for (i, r) in c.rules.iter().enumerate() {
        let p = format!("/rules/{i}");
        if r.applies_to.is_empty() {
            o.push(
                format!("{p}/applies_to"),
                "rule-without-role",
                "a rule applies to at least one role",
            );
        }
        for role in &r.applies_to {
            if !roles.contains(role.as_str()) {
                o.push(
                    format!("{p}/applies_to"),
                    "dangling-ref",
                    format!("no role `{role}`"),
                );
            }
        }
        let measured = !matches!(r.kind, RuleKind::FontIdentity { .. });
        match (&r.tolerance, measured) {
            (None, true) => o.push(
                format!("{p}/tolerance"),
                "tolerance-missing",
                "a measured rule declares its tolerance and the reason for it",
            ),
            (Some(t), _) if t.value < 0.0 || t.reason.trim().is_empty() => o.push(
                format!("{p}/tolerance"),
                "tolerance-ill-formed",
                "a tolerance is non-negative and gives a reason",
            ),
            _ => {}
        }
        match &r.kind {
            RuleKind::AlignEdge {
                target: AlignTarget::Grid { grid, .. },
                ..
            } if !grid_ids.contains(grid.as_str()) => o.push(
                format!("{p}/kind/target/grid"),
                "dangling-ref",
                format!("no grid `{grid}`"),
            ),
            RuleKind::SizeInTokens {
                property,
                allowed,
                harmonized,
                descendants,
            } => {
                check_allowed(&mut o, format!("{p}/kind/allowed"), allowed);
                if let Some(h) = harmonized {
                    check_allowed(&mut o, format!("{p}/kind/harmonized"), h);
                }
                if *property != crate::contract::TypeProperty::FontSize
                    && (harmonized.is_some() || *descendants)
                {
                    o.push(
                        format!("{p}/kind"),
                        "font-size-only",
                        "`harmonized` and `descendants` judge text runs, which carry a font size; a line height belongs to the element that sets it",
                    );
                }
            }
            RuleKind::Spacing { allowed, .. } => {
                check_allowed(&mut o, format!("{p}/kind/allowed"), allowed)
            }
            RuleKind::Center {
                target: crate::contract::CenterTarget::Box,
                container: crate::contract::CenterContainer::OwnBox,
                ..
            } => o.push(
                format!("{p}/kind/container"),
                "center-self-box",
                "a box is always centred in itself: `container: self` takes the target `ink` or `baseline`",
            ),
            RuleKind::Center {
                offset: Some(q), ..
            } if !q.value.is_finite() || !is_length_unit(q.unit) => o.push(
                format!("{p}/kind/offset"),
                "offset-ill-formed",
                "a centring offset is a finite length (css-px, device-px, pt or mm)",
            ),
            RuleKind::FontIdentity { families, sha256 }
                if families.is_empty() && sha256.is_empty() =>
            {
                o.push(
                    format!("{p}/kind"),
                    "allowed-empty",
                    "name at least one family or fingerprint",
                )
            }
            _ => {}
        }
        provenance(
            &mut o,
            format!("{p}/provenance"),
            &r.provenance,
            &derivations,
        );
    }
    for (i, e) in c.exceptions.iter().enumerate() {
        let p = format!("/exceptions/{i}");
        if !rules.contains(e.rule.as_str()) {
            o.push(
                format!("{p}/rule"),
                "dangling-ref",
                format!("no rule `{}`", e.rule),
            );
        }
        if e.select.is_empty() {
            o.push(
                format!("{p}/select"),
                "selector-empty",
                "an exception selects at least one element",
            );
        }
        if e.reason.trim().is_empty() {
            o.push(
                format!("{p}/reason"),
                "reason-missing",
                "an exception states its reason",
            );
        }
    }
    o.0
}

/// Validate findings.
pub fn findings(f: &Findings) -> Vec<Issue> {
    let mut o = Out(Vec::new());
    if f.summary != f.computed_summary() {
        o.push(
            "/summary",
            "summary-mismatch",
            "the summary does not count the findings",
        );
    }
    for (i, x) in f.findings.iter().enumerate() {
        if x.elements.is_empty() {
            o.push(
                format!("/findings/{i}/elements"),
                "finding-without-element",
                "a finding concerns at least one element",
            );
        }
    }
    o.0
}
