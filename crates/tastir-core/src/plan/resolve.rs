//! Where each declared input comes from: the choice groups (intent first, then profile), the
//! sizes of the space entries (explicit or a profile preset), and JSON pointers to all of them.

use crate::common::Unit;
use crate::contract::InputSource;
use crate::intent::{Choices, GridChoice, Intent};
use crate::profile::Profile;
use crate::validate::Issue;

use super::FontSet;

/// What every stage reads.
pub(super) struct Ctx<'a> {
    pub intent: &'a Intent,
    pub profile: &'a Profile,
    /// Loaded fonts, by intent font id. Read by the ink methods of PP.2.
    #[allow(dead_code)]
    pub fonts: &'a FontSet,
    /// The space entries, sized, in the intent's order.
    pub entries: Vec<Entry>,
}

/// A space entry with its sizes resolved and their sources.
pub(super) struct Entry {
    pub id: String,
    pub unit: Unit,
    /// The inline size of the grid's container.
    pub container: f64,
    pub container_from: InputSource,
}

/// One segment of a JSON pointer, escaped (RFC 6901).
pub(super) fn esc(segment: &str) -> String {
    segment.replace('~', "~0").replace('/', "~1")
}

/// The document level a choice group was taken from, with the group's pointer.
#[derive(Debug, Clone)]
pub(super) enum Level {
    Intent(String),
    Profile(String),
}

impl Level {
    /// The source of the group itself.
    pub fn base(&self) -> InputSource {
        match self {
            Level::Intent(p) => InputSource::Intent(p.clone()),
            Level::Profile(p) => InputSource::Profile(p.clone()),
        }
    }

    /// The source of one field of the group.
    pub fn field(&self, name: &str) -> InputSource {
        match self {
            Level::Intent(p) => InputSource::Intent(format!("{p}/{}", esc(name))),
            Level::Profile(p) => InputSource::Profile(format!("{p}/{}", esc(name))),
        }
    }
}

const INTENT_CHOICES: &str = "/choices";
const PROFILE_CHOICES: &str = "/planning/choices";

/// A choice group, whole, from the intent if it declares it, else from the profile.
pub(super) fn group<'a, T>(
    ctx: &'a Ctx<'_>,
    name: &str,
    get: impl Fn(&'a Choices) -> Option<&'a T>,
) -> Option<(&'a T, Level)> {
    if let Some(g) = get(&ctx.intent.choices) {
        return Some((g, Level::Intent(format!("{INTENT_CHOICES}/{name}"))));
    }
    get(&ctx.profile.planning.choices)
        .map(|g| (g, Level::Profile(format!("{PROFILE_CHOICES}/{name}"))))
}

/// The grid choice of a space entry: the intent's for that entry, then the intent's default,
/// then the profile's default.
pub(super) fn grid<'a>(ctx: &'a Ctx<'_>, entry: &str) -> Option<(&'a GridChoice, Level)> {
    if let Some(g) = ctx.intent.choices.grids.get(entry) {
        return Some((
            g,
            Level::Intent(format!("{INTENT_CHOICES}/grids/{}", esc(entry))),
        ));
    }
    group(ctx, "grid", |c| c.grid.as_ref())
}

/// Resolve the sizes of the space entries. A preset must exist in the profile, in the space unit.
pub(super) fn space(
    intent: &Intent,
    profile: &Profile,
) -> Result<Vec<Entry>, Vec<(&'static str, Issue)>> {
    let mut out = Vec::new();
    let mut issues = Vec::new();
    for (i, e) in intent.space.entries.iter().enumerate() {
        let p = format!("/space/entries/{i}");
        let inline = match (&e.preset, e.inline_size) {
            (_, Some(size)) => Some((size, InputSource::Intent(format!("{p}/inline_size")))),
            (Some(preset), None) => {
                match profile
                    .planning
                    .sizes
                    .iter()
                    .enumerate()
                    .find(|(_, s)| &s.id == preset)
                {
                    None => {
                        issues.push((
                            "intent",
                            Issue {
                                path: format!("{p}/preset"),
                                code: "dangling-ref",
                                message: format!(
                                    "the profile `{}` has no size preset `{preset}`",
                                    profile.id
                                ),
                            },
                        ));
                        None
                    }
                    Some((_, s)) if s.unit != intent.space.unit => {
                        issues.push((
                            "intent",
                            Issue {
                                path: format!("{p}/preset"),
                                code: "preset-unit-mismatch",
                                message: format!(
                                    "the preset `{preset}` is in {}, the space in {}",
                                    super::unit_name(s.unit),
                                    super::unit_name(intent.space.unit)
                                ),
                            },
                        ));
                        None
                    }
                    Some((j, s)) => Some((
                        s.inline_size,
                        InputSource::Profile(format!("/planning/sizes/{j}/inline_size")),
                    )),
                }
            }
            // Validation already reports an entry with neither.
            (None, None) => None,
        };
        let Some((inline, inline_from)) = inline else {
            continue;
        };
        // A container wider than its page or viewport (validation sees this only for explicit
        // sizes; a preset's size is known here).
        if let Some(c) = e.container_inline_size
            && c > inline
        {
            issues.push((
                "intent",
                Issue {
                    path: format!("{p}/container_inline_size"),
                    code: "out-of-range",
                    message: format!(
                        "the container ({c}) is wider than the space it is in ({inline})"
                    ),
                },
            ));
            continue;
        }
        let (container, container_from) = match e.container_inline_size {
            Some(c) => (c, InputSource::Intent(format!("{p}/container_inline_size"))),
            None => (inline, inline_from),
        };
        out.push(Entry {
            id: e.id.clone(),
            unit: intent.space.unit,
            container,
            container_from,
        });
    }
    if issues.is_empty() {
        Ok(out)
    } else {
        Err(issues)
    }
}

/// The index of an intent role, by id.
pub(super) fn intent_role(ctx: &Ctx<'_>, id: &str) -> Option<usize> {
    ctx.intent.roles.iter().position(|r| r.id.as_str() == id)
}
