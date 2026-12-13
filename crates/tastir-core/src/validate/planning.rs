//! Semantic validation of the planning formats (ADR-0016): the intent, the profile and the plan
//! report. What a JSON Schema cannot say: unique ids, references that resolve, sizes that are
//! positive, a source for every convention of a profile, and a plan report whose contract is
//! fully derived and whose summary counts its lists.

use std::collections::{BTreeSet, HashSet};

use super::{Out, contract, sha256};
use crate::common::Unit;
use crate::contract::{AlignTarget, CenterContainer, CenterTarget, Dimension, RuleKind};
use crate::intent::{Choices, Constraint, ConstraintKind, ConventionSource, Intent, SpaceKind};
use crate::plan::{
    Feasibility, PlanReport, RESERVED_SYSTEM_IDS, SPACING_ID, TYPE_SCALE_ID, UnplannedReason, audit,
};
use crate::profile::Profile;

use super::Issue;

/// Lowercase words joined by hyphens: ids that name tokens and grids.
fn kebab(id: &str) -> bool {
    !id.is_empty()
        && id.split('-').all(|w| {
            !w.is_empty()
                && w.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// An ISO 15924 code: one uppercase letter and three lowercase.
fn script_code(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 4 && b[0].is_ascii_uppercase() && b[1..].iter().all(u8::is_ascii_lowercase)
}

fn length_unit(u: Unit) -> bool {
    matches!(u, Unit::CssPx | Unit::Pt | Unit::Mm)
}

fn positive(v: f64) -> bool {
    v.is_finite() && v > 0.0
}

impl Out {
    fn kebab_ids<'a>(
        &mut self,
        path: &str,
        ids: impl Iterator<Item = &'a str>,
    ) -> HashSet<&'a str> {
        let ids: Vec<&str> = ids.collect();
        for (i, id) in ids.iter().enumerate() {
            if !kebab(id) {
                self.push(
                    format!("{path}/{i}/id"),
                    "id-ill-formed",
                    format!("`{id}` is not lowercase words joined by hyphens"),
                );
            }
        }
        self.unique(path, ids.into_iter())
    }

    fn cites(&mut self, path: String, cited: &[String], known: &HashSet<&str>, required: bool) {
        if required && cited.is_empty() {
            self.push(
                path.clone(),
                "convention-without-source",
                "a convention of a profile cites at least one of its sources",
            );
        }
        for s in cited {
            if !known.contains(s.as_str()) {
                self.push(path.clone(), "dangling-ref", format!("no source `{s}`"));
            }
        }
    }

    fn dimension(&mut self, path: String, d: Dimension) {
        if !positive(d.value) {
            self.push(path, "out-of-range", "a size is finite and positive");
        }
    }

    fn length_unit(&mut self, path: String, u: Unit) {
        if !length_unit(u) {
            self.push(path, "unit-not-length", "a length is in css-px, pt or mm");
        }
    }
}

fn sources(o: &mut Out, path: &str, list: &[ConventionSource]) -> HashSet<String> {
    let ids = o.unique(path, list.iter().map(|s| s.id.as_str()));
    for (i, s) in list.iter().enumerate() {
        if s.title.trim().is_empty() {
            o.push(
                format!("{path}/{i}/title"),
                "title-empty",
                "a source has a title",
            );
        }
    }
    ids.into_iter().map(str::to_owned).collect()
}

/// Where the choices are, and what they may refer to.
struct ChoiceScope<'a> {
    base: &'a str,
    profile: bool,
    entries: &'a HashSet<&'a str>,
    scripts: Option<&'a BTreeSet<&'a str>>,
    sources: &'a HashSet<&'a str>,
}

fn choices(o: &mut Out, c: &Choices, s: &ChoiceScope<'_>) {
    let b = s.base;
    let cite = |o: &mut Out, group: &str, cited: &[String]| {
        o.cites(format!("{b}/{group}/sources"), cited, s.sources, s.profile)
    };
    if let Some(t) = &c.type_scale {
        cite(o, "type_scale", &t.sources);
        if let Some(u) = t.unit {
            o.length_unit(format!("{b}/type_scale/unit"), u);
        }
        match &t.definition {
            Some(crate::contract::ScaleDefinition::Explicit { values }) => {
                if values.is_empty()
                    || values.windows(2).any(|w| w[0] >= w[1])
                    || values.iter().any(|v| !positive(*v))
                {
                    o.push(
                        format!("{b}/type_scale/definition/values"),
                        "scale-not-ascending",
                        "explicit values are positive, non-empty and strictly ascending",
                    );
                }
            }
            Some(crate::contract::ScaleDefinition::Modular {
                base,
                ratio,
                min_step,
                max_step,
            }) if !(positive(*base)
                && ratio.is_finite()
                && *ratio > 1.0
                && min_step <= max_step) =>
            {
                o.push(
                    format!("{b}/type_scale/definition"),
                    "scale-ill-formed",
                    "a modular scale needs base > 0, ratio > 1 and min_step <= max_step",
                );
            }
            _ => {}
        }
        if let Some(crate::contract::ScaleDefinition::Modular {
            min_step, max_step, ..
        }) = &t.definition
        {
            o.modular_steps(&format!("{b}/type_scale/definition"), *min_step, *max_step);
        }
        if let Some(r) = &t.rounding
            && !positive(r.step)
        {
            o.push(
                format!("{b}/type_scale/rounding/step"),
                "out-of-range",
                "a rounding step is positive",
            );
        }
    }
    if let Some(g) = &c.spacing {
        cite(o, "spacing", &g.sources);
        if let Some(u) = g.unit {
            o.length_unit(format!("{b}/spacing/unit"), u);
        }
        if let Some(v) = g.base
            && !positive(v)
        {
            o.push(
                format!("{b}/spacing/base"),
                "out-of-range",
                "a spacing base is positive",
            );
        }
        if let Some(m) = &g.multiples
            && (m.is_empty() || m.iter().any(|v| !positive(*v)))
        {
            o.push(
                format!("{b}/spacing/multiples"),
                "out-of-range",
                "multiples are positive, and there is at least one",
            );
        }
    }
    if let Some(r) = &c.rhythm {
        cite(o, "rhythm", &r.sources);
        if let Some(u) = r.unit {
            o.length_unit(format!("{b}/rhythm/unit"), u);
        }
        if let Some(v) = r.step
            && !positive(v)
        {
            o.push(
                format!("{b}/rhythm/step"),
                "out-of-range",
                "a rhythm step is positive",
            );
        }
        if let Some(v) = r.origin
            && !(v.is_finite() && v >= 0.0)
        {
            o.push(
                format!("{b}/rhythm/origin"),
                "out-of-range",
                "a rhythm origin is finite and not negative",
            );
        }
    }
    if let Some(u) = &c.base_unit {
        cite(o, "base_unit", &u.sources);
        o.length_unit(format!("{b}/base_unit/unit"), u.unit);
        if !positive(u.value) {
            o.push(
                format!("{b}/base_unit/value"),
                "out-of-range",
                "a base unit is positive",
            );
        }
    }
    let grid = |o: &mut Out, p: String, g: &crate::intent::GridChoice| {
        o.cites(format!("{p}/sources"), &g.sources, s.sources, s.profile);
        if let Some(u) = g.unit {
            o.length_unit(format!("{p}/unit"), u);
        }
        let lengths = [
            g.column_width,
            g.gutter,
            g.margin_inline_start,
            g.margin_inline_end,
        ];
        if g.unit.is_none() && lengths.iter().any(Option::is_some) {
            o.push(
                format!("{p}/unit"),
                "unit-missing",
                "a grid that declares lengths declares their unit",
            );
        }
        if lengths
            .iter()
            .flatten()
            .any(|v| !(v.is_finite() && *v >= 0.0))
        {
            o.push(
                p.clone(),
                "out-of-range",
                "grid lengths are finite and not negative",
            );
        }
        if g.columns == Some(0) {
            o.push(
                format!("{p}/columns"),
                "out-of-range",
                "a grid has at least one column",
            );
        }
        if let Some(n) = g.columns {
            o.grid_columns(&p, n);
        }
    };
    if let Some(g) = &c.grid {
        grid(o, format!("{b}/grid"), g);
    }
    for (entry, g) in &c.grids {
        let p = format!("{b}/grids/{}", entry.replace('~', "~0").replace('/', "~1"));
        if s.profile {
            o.push(
                p.clone(),
                "profile-grid-entry",
                "a profile knows no space entries: its grid default is `grid`",
            );
        } else if !s.entries.contains(entry.as_str()) {
            o.push(
                p.clone(),
                "dangling-ref",
                format!("no space entry `{entry}`"),
            );
        }
        grid(o, p, g);
    }
    if let Some(h) = &c.harmonization {
        cite(o, "harmonization", &h.sources);
        for (name, script) in [
            ("primary_script", &h.primary_script),
            ("secondary_script", &h.secondary_script),
        ] {
            let Some(script) = script else { continue };
            let p = format!("{b}/harmonization/{name}");
            if !script_code(script) {
                o.push(p, "script-ill-formed", "an ISO 15924 code, such as `Arab`");
            } else if let Some(known) = s.scripts
                && !known.contains(script.as_str())
            {
                o.push(
                    p,
                    "dangling-ref",
                    format!("the intent declares no script `{script}`"),
                );
            }
        }
        if h.primary_script.is_some() && h.primary_script == h.secondary_script {
            o.push(
                format!("{b}/harmonization"),
                "harmonization-same-script",
                "a harmonization is between two different scripts",
            );
        }
        if let Some(f) = h.factor
            && !positive(f)
        {
            o.push(
                format!("{b}/harmonization/factor"),
                "out-of-range",
                "a harmonization factor is positive",
            );
        }
    }
    if let Some(l) = &c.line_height {
        cite(o, "line_height", &l.sources);
        if let Some(q) = l.clearance {
            o.length_unit(format!("{b}/line_height/clearance/unit"), q.unit);
            if !(q.value.is_finite() && q.value >= 0.0) {
                o.push(
                    format!("{b}/line_height/clearance/value"),
                    "out-of-range",
                    "a clearance is finite and not negative",
                );
            }
        }
    }
}

fn constraint_list(
    o: &mut Out,
    path: &str,
    list: &[Constraint],
    roles: &HashSet<&str>,
    sources: &HashSet<&str>,
    profile: bool,
) {
    o.unique(path, list.iter().map(|c| c.id.as_str()));
    for (i, c) in list.iter().enumerate() {
        let p = format!("{path}/{i}");
        o.cites(format!("{p}/sources"), &c.sources, sources, profile);
        for r in c.kind.roles() {
            if !roles.contains(r.as_str()) {
                o.push(
                    format!("{p}/kind/roles"),
                    "dangling-ref",
                    format!("no role `{r}`"),
                );
            }
        }
        match &c.kind {
            ConstraintKind::MinFontSize { min, .. } => o.dimension(format!("{p}/kind/min"), *min),
            ConstraintKind::LineLength {
                min_chars,
                max_chars,
                ..
            } => match (min_chars, max_chars) {
                (None, None) => o.push(
                    format!("{p}/kind"),
                    "out-of-range",
                    "a line length bounds the characters per line from below, above or both",
                ),
                (Some(a), Some(b)) if a > b => o.push(
                    format!("{p}/kind"),
                    "out-of-range",
                    "the fewest characters per line are not more than the most",
                ),
                _ => {}
            },
            ConstraintKind::MaxLines {
                lines, inline_size, ..
            } => {
                if *lines == 0 {
                    o.push(
                        format!("{p}/kind/lines"),
                        "out-of-range",
                        "at least one line",
                    );
                }
                o.dimension(format!("{p}/kind/inline_size"), *inline_size);
            }
            _ => {}
        }
        if c.kind.roles().is_empty() && !matches!(c.kind, ConstraintKind::IntegerGrid {}) {
            o.push(
                format!("{p}/kind/roles"),
                "selector-empty",
                "a constraint on roles names at least one",
            );
        }
    }
}

/// Validate an intent.
pub fn intent(i: &Intent) -> Vec<Issue> {
    let mut o = Out(Vec::new());
    if i.id.trim().is_empty() {
        o.push("/id", "id-empty", "an intent has an id");
    }
    if i.profile.id.trim().is_empty() || i.profile.version.trim().is_empty() {
        o.push(
            "/profile",
            "id-empty",
            "the profile is named by id and version",
        );
    }
    let src_owned = sources(&mut o, "/sources", &i.sources);
    let src: HashSet<&str> = src_owned.iter().map(String::as_str).collect();

    // Space.
    o.length_unit("/space/unit".into(), i.space.unit);
    if i.space.entries.is_empty() {
        o.push(
            "/space/entries",
            "space-empty",
            "a space has at least one entry",
        );
    }
    let entries = o.kebab_ids(
        "/space/entries",
        i.space.entries.iter().map(|e| e.id.as_str()),
    );
    for (k, e) in i.space.entries.iter().enumerate() {
        let p = format!("/space/entries/{k}");
        if RESERVED_SYSTEM_IDS.contains(&e.id.as_str()) {
            o.push(
                format!("{p}/id"),
                "reserved-id",
                format!(
                    "`{}` names a planned primitive; a grid cannot take it",
                    e.id
                ),
            );
        }
        match (&e.preset, e.inline_size) {
            (Some(_), Some(_)) => o.push(
                p.clone(),
                "size-ambiguous",
                "an entry is sized by a preset or by explicit sizes, not both",
            ),
            (None, None) => o.push(
                p.clone(),
                "size-missing",
                "an entry is sized by a preset or by an inline size",
            ),
            _ => {}
        }
        if i.space.kind == SpaceKind::Pages && e.preset.is_none() && e.block_size.is_none() {
            o.push(
                format!("{p}/block_size"),
                "size-missing",
                "a page has a block size (or a preset that gives it)",
            );
        }
        for (name, v) in [
            ("inline_size", e.inline_size),
            ("block_size", e.block_size),
            ("container_inline_size", e.container_inline_size),
        ] {
            if let Some(v) = v
                && !positive(v)
            {
                o.push(format!("{p}/{name}"), "out-of-range", "a size is positive");
            }
        }
        if let (Some(c), Some(w)) = (e.container_inline_size, e.inline_size)
            && c > w
        {
            o.push(
                format!("{p}/container_inline_size"),
                "out-of-range",
                "the container is not wider than the space it is in",
            );
        }
    }

    // Scripts and fonts.
    if i.scripts.is_empty() {
        o.push(
            "/scripts",
            "scripts-empty",
            "an intent names at least one script",
        );
    }
    let scripts: BTreeSet<&str> = i.scripts.iter().map(|s| s.script.as_str()).collect();
    o.unique("/scripts", i.scripts.iter().map(|s| s.script.as_str()));
    let mut languages = BTreeSet::new();
    for (k, s) in i.scripts.iter().enumerate() {
        if !script_code(&s.script) {
            o.push(
                format!("/scripts/{k}/script"),
                "script-ill-formed",
                "an ISO 15924 code, such as `Arab`",
            );
        }
        if s.languages.is_empty() || s.languages.iter().any(|l| l.trim().is_empty()) {
            o.push(
                format!("/scripts/{k}/languages"),
                "languages-empty",
                "a script lists the languages written in it",
            );
        }
        languages.extend(s.languages.iter().map(String::as_str));
    }
    o.kebab_ids("/fonts", i.fonts.iter().map(|f| f.id.as_str()));
    let mut covered = BTreeSet::new();
    for (k, f) in i.fonts.iter().enumerate() {
        let p = format!("/fonts/{k}");
        if f.family.trim().is_empty() {
            o.push(
                format!("{p}/family"),
                "family-empty",
                "a font has a family name",
            );
        }
        if f.scripts.is_empty() {
            o.push(
                format!("{p}/scripts"),
                "scripts-empty",
                "a font sets at least one script",
            );
        }
        for s in &f.scripts {
            if scripts.contains(s.as_str()) {
                covered.insert(s.as_str());
            } else {
                o.push(
                    format!("{p}/scripts"),
                    "dangling-ref",
                    format!("the intent declares no script `{s}`"),
                );
            }
        }
        if let Some(h) = &f.sha256
            && !sha256(h)
        {
            o.push(
                format!("{p}/sha256"),
                "bad-sha256",
                "a fingerprint is 64 lowercase hex digits",
            );
        }
        if f.variations.values().any(|v| !v.is_finite()) {
            o.push(
                format!("{p}/variations"),
                "not-finite",
                "axis values are finite",
            );
        }
    }
    for (k, s) in i.scripts.iter().enumerate() {
        if !covered.contains(s.script.as_str()) {
            o.push(
                format!("/scripts/{k}"),
                "script-without-font",
                format!("no font sets the script `{}`", s.script),
            );
        }
    }

    // Roles and content.
    let roles = o.kebab_ids("/roles", i.roles.iter().map(|r| r.id.as_str()));
    for (k, r) in i.roles.iter().enumerate() {
        let p = format!("/roles/{k}");
        if let Some(sel) = &r.select
            && sel.is_empty()
        {
            o.push(
                format!("{p}/select"),
                "selector-empty",
                "a binding selects at least one element",
            );
        }
        if let Some(d) = r.font_size {
            o.dimension(format!("{p}/font_size"), d);
        }
        if let Some(d) = r.line_height {
            o.dimension(format!("{p}/line_height"), d);
        }
    }
    for (k, c) in i.content.iter().enumerate() {
        let p = format!("/content/{k}");
        if !roles.contains(c.role.as_str()) {
            o.push(
                format!("{p}/role"),
                "dangling-ref",
                format!("no role `{}`", c.role),
            );
        }
        if !languages.contains(c.lang.as_str()) {
            o.push(
                format!("{p}/lang"),
                "dangling-ref",
                format!("no script of the intent lists the language `{}`", c.lang),
            );
        }
        if c.text.is_empty() {
            o.push(format!("{p}/text"), "text-empty", "a sample has text");
        }
    }

    choices(
        &mut o,
        &i.choices,
        &ChoiceScope {
            base: "/choices",
            profile: false,
            entries: &entries,
            scripts: Some(&scripts),
            sources: &src,
        },
    );
    constraint_list(&mut o, "/constraints", &i.constraints, &roles, &src, false);
    o.0
}

/// The values a profile rule allows: at least one, and only what `plan` produces under the
/// profile's roles (the two scales, and the size and line height tokens of each role).
fn profile_allowed(
    o: &mut Out,
    p: &str,
    allowed: &crate::contract::AllowedValues,
    produced_tokens: &BTreeSet<String>,
) {
    if allowed.tokens.is_empty() && allowed.scales.is_empty() {
        o.push(p, "allowed-empty", "name at least one token or scale");
    }
    for s in &allowed.scales {
        if s.as_str() != TYPE_SCALE_ID && s.as_str() != SPACING_ID {
            o.push(
                p,
                "dangling-ref",
                format!(
                    "`plan` produces the scales `{TYPE_SCALE_ID}` and `{SPACING_ID}`, not `{s}`"
                ),
            );
        }
    }
    for t in &allowed.tokens {
        if !produced_tokens.contains(t) {
            o.push(
                p,
                "dangling-ref",
                format!("`plan` produces no token `{t}` from this profile's roles"),
            );
        }
    }
}

/// Validate a profile.
pub fn profile(pr: &Profile) -> Vec<Issue> {
    let mut o = Out(Vec::new());
    if pr.id.trim().is_empty() || pr.version.trim().is_empty() {
        o.push("/id", "id-empty", "a profile has an id and a version");
    }
    let src_owned = sources(&mut o, "/sources", &pr.sources);
    let src: HashSet<&str> = src_owned.iter().map(String::as_str).collect();
    let roles = o.kebab_ids("/roles", pr.roles.iter().map(|r| r.id.as_str()));
    for (k, r) in pr.roles.iter().enumerate() {
        o.cites(format!("/roles/{k}/sources"), &r.sources, &src, false);
    }
    let produced_tokens: BTreeSet<String> = pr
        .roles
        .iter()
        .flat_map(|r| {
            [
                crate::plan::font_size_token(r.id.as_str()),
                crate::plan::line_height_token(r.id.as_str()),
                crate::plan::harmonized_size_token(r.id.as_str()),
            ]
        })
        .collect();
    o.unique("/rules", pr.rules.iter().map(|r| r.id.as_str()));
    for (k, r) in pr.rules.iter().enumerate() {
        let p = format!("/rules/{k}");
        o.cites(format!("{p}/sources"), &r.sources, &src, true);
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
            RuleKind::SizeInTokens {
                property,
                allowed,
                harmonized,
                descendants,
            } => {
                profile_allowed(&mut o, &format!("{p}/kind/allowed"), allowed, &produced_tokens);
                if let Some(h) = harmonized {
                    profile_allowed(&mut o, &format!("{p}/kind/harmonized"), h, &produced_tokens);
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
                profile_allowed(&mut o, &format!("{p}/kind/allowed"), allowed, &produced_tokens)
            }
            RuleKind::AlignEdge {
                target: AlignTarget::Grid { .. },
                ..
            } => o.push(
                format!("{p}/kind/target"),
                "profile-grid-entry",
                "a profile knows no space entries, so its rules name no grid",
            ),
            RuleKind::Center {
                target: CenterTarget::Box,
                container: CenterContainer::OwnBox,
                ..
            } => o.push(
                format!("{p}/kind/container"),
                "center-self-box",
                "a box is always centred in itself: `container: self` takes the target `ink` or `baseline`",
            ),
            RuleKind::FontIdentity { families, sha256 } if families.is_empty() && sha256.is_empty() => {
                o.push(format!("{p}/kind"), "allowed-empty", "name at least one family or fingerprint")
            }
            _ => {}
        }
    }
    let p = &pr.planning;
    o.unique("/planning/sizes", p.sizes.iter().map(|s| s.id.as_str()));
    for (k, s) in p.sizes.iter().enumerate() {
        let q = format!("/planning/sizes/{k}");
        o.cites(format!("{q}/sources"), &s.sources, &src, true);
        o.length_unit(format!("{q}/unit"), s.unit);
        if !positive(s.inline_size) || s.block_size.is_some_and(|b| !positive(b)) {
            o.push(q, "out-of-range", "a size is positive");
        }
    }
    let no_entries = HashSet::new();
    choices(
        &mut o,
        &p.choices,
        &ChoiceScope {
            base: "/planning/choices",
            profile: true,
            entries: &no_entries,
            scripts: None,
            sources: &src,
        },
    );
    constraint_list(
        &mut o,
        "/planning/constraints",
        &p.constraints,
        &roles,
        &src,
        true,
    );
    o.0
}

/// Validate a plan report: its contract (valid and fully derived), its verdicts and its counts.
pub fn plan(r: &PlanReport) -> Vec<Issue> {
    let mut o = Out(Vec::new());
    for i in contract(&r.contract).into_iter().chain(audit(&r.contract)) {
        o.0.push(Issue {
            path: format!("/contract{}", i.path),
            ..i
        });
    }
    if r.summary != r.computed_summary() {
        o.push(
            "/summary",
            "summary-mismatch",
            "the summary does not count the contract and the lists",
        );
    }
    for (k, f) in r.feasibility.iter().enumerate() {
        let ok = match (f.status, f.reason) {
            (Feasibility::Feasible, None) => true,
            (Feasibility::Infeasible, Some(x)) => x.is_infeasible(),
            (Feasibility::Abstain, Some(x)) => !x.is_infeasible(),
            _ => false,
        };
        if !ok {
            o.push(
                format!("/feasibility/{k}/reason"),
                "reason-mismatch",
                "`feasible` has no reason; `infeasible` and `abstain` each have one of their own",
            );
        }
    }
    for (k, u) in r.unplanned.iter().enumerate() {
        if u.reason == UnplannedReason::MethodPending && u.method.is_none() {
            o.push(
                format!("/unplanned/{k}/method"),
                "method-missing",
                "a pending value names the method that will plan it",
            );
        }
    }
    o.0
}
