//! Roles: which elements of a scene a contract selector names.
//!
//! `select.elements` names elements by id. `select.css` names them by CSS selector, and the core
//! has no DOM: a selector is resolved **against the source anchors in the scene**
//! (`anchor.selector` of kind `css-selector`), by this declared subset of CSS:
//!
//! - a selector list (`a, b`) is the union of its selectors;
//! - a selector is a chain of compound steps joined by the child combinator `>`;
//! - a step is `#id`, `tag`, `*`, `tag:nth-of-type(n)` or `tag:nth-child(n)`;
//! - a chain matches an element when the element's anchor has as many steps and each step
//!   matches: `#id` and the `:nth-*` forms match only the same step in the anchor, `tag` matches
//!   the anchor steps `tag`, `tag:nth-of-type(n)` and `tag:nth-child(n)` (ASCII case-insensitive),
//!   and `*` matches any step.
//!
//! So `#grid > div` selects every `div` child of `#grid` that the probe anchored as
//! `#grid > div:nth-of-type(k)`. Anything outside the subset (classes, attributes, other
//! pseudo-classes, the descendant and sibling combinators) is not guessed: the selector is
//! reported unresolved, with its reason, and selects nothing. A selector that resolves but
//! matches no element is reported as well. Nothing is silent.

use std::collections::BTreeSet;

use crate::common::ElementId;
use crate::contract::Selector;
use crate::scene::{Scene, SourceAnchor};

/// One step of a selector chain.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    Id(String),
    Any,
    Tag { tag: String, nth: Option<String> },
}

/// Why a selector is outside the resolvable subset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unresolvable(pub String);

/// Split on `sep` outside backslash escapes and parentheses, keeping escapes in the parts.
fn split_top(s: &str, sep: char) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut depth = 0usize;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let last = parts.last_mut().expect("never empty");
                last.push(c);
                if let Some(n) = chars.next() {
                    last.push(n);
                }
            }
            '(' => {
                depth += 1;
                parts.last_mut().expect("never empty").push(c);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                parts.last_mut().expect("never empty").push(c);
            }
            c if c == sep && depth == 0 => parts.push(String::new()),
            c => parts.last_mut().expect("never empty").push(c),
        }
    }
    parts
}

/// Remove CSS backslash escapes (`\.` → `.`). Hex escapes are kept verbatim: the probe writes ids
/// with `CSS.escape`, and the same text on both sides compares equal either way.
fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(n) = chars.next() {
                if n.is_ascii_hexdigit() {
                    out.push('\\');
                }
                out.push(n);
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// True when `s` contains one of `chars` outside a backslash escape.
fn has_unescaped(s: &str, chars: &[char]) -> bool {
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            it.next();
        } else if chars.contains(&c) {
            return true;
        }
    }
    false
}

fn is_tag(s: &str) -> bool {
    let mut c = s.chars();
    matches!(c.next(), Some(f) if f.is_ascii_alphabetic())
        && c.all(|x| x.is_ascii_alphanumeric() || x == '-')
}

fn parse_step(raw: &str) -> Result<Step, Unresolvable> {
    let s = raw.trim();
    if s.is_empty() {
        return Err(Unresolvable("an empty step".into()));
    }
    if s.chars().any(char::is_whitespace) {
        return Err(Unresolvable(format!(
            "`{s}`: the descendant combinator (a space) is outside the subset; use `>`"
        )));
    }
    if let Some(id) = s.strip_prefix('#') {
        if id.is_empty() || has_unescaped(id, &['.', '[', ':', '#']) {
            return Err(Unresolvable(format!(
                "`{s}`: only a bare `#id` step is resolvable"
            )));
        }
        return Ok(Step::Id(unescape(id)));
    }
    if s == "*" {
        return Ok(Step::Any);
    }
    let (tag, rest) = match s.find(':') {
        Some(i) => (&s[..i], &s[i..]),
        None => (s, ""),
    };
    if !is_tag(tag) {
        return Err(Unresolvable(format!(
            "`{s}`: classes, attributes and other compound forms are outside the subset (`#id`, `tag`, `*`, `tag:nth-of-type(n)`, `tag:nth-child(n)`)"
        )));
    }
    let nth = if rest.is_empty() {
        None
    } else {
        let ok = ["nth-of-type", "nth-child"].iter().any(|p| {
            rest.strip_prefix(':')
                .and_then(|r| r.strip_prefix(p))
                .and_then(|r| r.strip_prefix('('))
                .and_then(|r| r.strip_suffix(')'))
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        });
        if !ok {
            return Err(Unresolvable(format!(
                "`{s}`: the pseudo-class `{rest}` is outside the subset (only `:nth-of-type(n)` and `:nth-child(n)` as the probe writes them)"
            )));
        }
        Some(rest.to_owned())
    };
    Ok(Step::Tag {
        tag: tag.to_ascii_lowercase(),
        nth,
    })
}

fn parse_chain(s: &str) -> Result<Vec<Step>, Unresolvable> {
    for bad in ['+', '~'] {
        if split_top(s, bad).len() > 1 {
            return Err(Unresolvable(format!(
                "`{s}`: the sibling combinator `{bad}` is outside the subset"
            )));
        }
    }
    split_top(s, '>').iter().map(|p| parse_step(p)).collect()
}

/// Parse a contract selector (a selector list) into chains.
fn parse_list(s: &str) -> Result<Vec<Vec<Step>>, Unresolvable> {
    if s.trim().is_empty() {
        return Err(Unresolvable("an empty selector".into()));
    }
    split_top(s, ',').iter().map(|p| parse_chain(p)).collect()
}

fn step_matches(contract: &Step, anchor: &Step) -> bool {
    match (contract, anchor) {
        (Step::Any, _) => true,
        (Step::Id(a), Step::Id(b)) => a == b,
        (Step::Tag { tag: t, nth: None }, Step::Tag { tag: u, .. }) => t == u,
        (
            Step::Tag {
                tag: t,
                nth: Some(n),
            },
            Step::Tag {
                tag: u,
                nth: Some(m),
            },
        ) => t == u && n == m,
        _ => false,
    }
}

/// A scene's elements with their parsed anchors.
#[derive(Debug, Clone)]
pub struct Resolver {
    anchors: Vec<(ElementId, Option<Vec<Step>>)>,
    ids: BTreeSet<ElementId>,
}

/// The members a selector names, and what went wrong resolving it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Resolved {
    /// Element ids, in the order of `elements` then the scene's document order, without repeats.
    /// Explicit ids are kept even when the scene has no such element (the rule abstains on them).
    pub members: Vec<ElementId>,
    /// Explicit ids that are not in the scene.
    pub missing: Vec<ElementId>,
    /// CSS selectors outside the subset, with the reason.
    pub unresolvable: Vec<(String, String)>,
    /// CSS selectors that resolved but matched no element.
    pub unmatched: Vec<String>,
}

impl Resolver {
    /// Index the anchors of `scene`.
    pub fn new(scene: &Scene) -> Self {
        Resolver {
            anchors: scene
                .elements
                .iter()
                .map(|e| {
                    let steps = match &e.anchor {
                        SourceAnchor::CssSelector { selector } => parse_chain(selector).ok(),
                        _ => None,
                    };
                    (e.id.clone(), steps)
                })
                .collect(),
            ids: scene.elements.iter().map(|e| e.id.clone()).collect(),
        }
    }

    /// The elements matching one CSS selector (a selector list).
    pub fn css(&self, selector: &str) -> Result<Vec<ElementId>, Unresolvable> {
        let chains = parse_list(selector)?;
        Ok(self
            .anchors
            .iter()
            .filter(|(_, a)| {
                a.as_ref().is_some_and(|a| {
                    chains.iter().any(|c| {
                        c.len() == a.len() && c.iter().zip(a).all(|(x, y)| step_matches(x, y))
                    })
                })
            })
            .map(|(id, _)| id.clone())
            .collect())
    }

    /// Resolve a selector into its members.
    pub fn resolve(&self, select: &Selector) -> Resolved {
        let mut r = Resolved::default();
        let mut seen = BTreeSet::new();
        for id in &select.elements {
            if seen.insert(id.clone()) {
                r.members.push(id.clone());
                if !self.ids.contains(id) {
                    r.missing.push(id.clone());
                }
            }
        }
        let mut matched = BTreeSet::new();
        for s in &select.css {
            match self.css(s) {
                Err(Unresolvable(why)) => r.unresolvable.push((s.clone(), why)),
                Ok(ids) if ids.is_empty() => r.unmatched.push(s.clone()),
                Ok(ids) => matched.extend(ids),
            }
        }
        for (id, _) in &self.anchors {
            if matched.contains(id) && seen.insert(id.clone()) {
                r.members.push(id.clone());
            }
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolver(anchors: &[(&str, &str)]) -> Resolver {
        Resolver {
            anchors: anchors
                .iter()
                .map(|(id, a)| (ElementId::from(*id), parse_chain(a).ok()))
                .collect(),
            ids: anchors.iter().map(|(id, _)| ElementId::from(*id)).collect(),
        }
    }

    #[test]
    fn the_subset_resolves_against_anchors() {
        let r = resolver(&[
            ("g", "#grid"),
            ("a", "#grid > div:nth-of-type(1)"),
            ("b", "#grid > div:nth-of-type(2)"),
            ("p", "#grid > p"),
            ("x", "html > body > div:nth-child(3) > span"),
        ]);
        assert_eq!(
            r.css("#grid > div").unwrap(),
            ["a", "b"].map(ElementId::from)
        );
        assert_eq!(
            r.css("#grid > DIV:nth-of-type(2)").unwrap(),
            [ElementId::from("b")]
        );
        assert_eq!(
            r.css("#grid > *").unwrap(),
            ["a", "b", "p"].map(ElementId::from)
        );
        assert_eq!(
            r.css("#grid, #grid > p").unwrap(),
            ["g", "p"].map(ElementId::from)
        );
        assert_eq!(
            r.css("html > body > div > span").unwrap(),
            [ElementId::from("x")]
        );
        assert!(r.css("div > span").unwrap().is_empty());
    }

    #[test]
    fn what_is_outside_the_subset_is_unresolvable_not_guessed() {
        let r = resolver(&[("a", "#grid > div:nth-of-type(1)")]);
        for s in [
            "button.latin > span",
            "#grid div",
            "a[href]",
            "span:first-child",
            "#grid > div + div",
            "",
        ] {
            assert!(r.css(s).is_err(), "{s:?} should be unresolvable");
        }
    }

    #[test]
    fn explicit_ids_come_first_and_missing_ones_are_reported() {
        let r = resolver(&[("a", "#a"), ("b", "#b"), ("c", "#c")]);
        let got = r.resolve(&Selector {
            elements: vec!["c".into(), "zz".into()],
            css: vec!["#a, #c".into(), "p.x".into(), "#none".into()],
        });
        assert_eq!(got.members, ["c", "zz", "a"].map(ElementId::from));
        assert_eq!(got.missing, [ElementId::from("zz")]);
        assert_eq!(got.unresolvable.len(), 1);
        assert_eq!(got.unmatched, ["#none".to_owned()]);
    }
}
