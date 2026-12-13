//! Roles: which elements of a scene a contract selector names.
//!
//! `select.elements` names elements by id. `select.css` names them by CSS selector, and the core
//! has no DOM: a selector is resolved **against the source anchors in the scene**
//! (`anchor.selector` of kind `css-selector`), by this declared subset of CSS:
//!
//! - a selector list (`a, b`) is the union of its selectors;
//! - a selector is a chain of compound steps joined by the child combinator `>`;
//! - a step is `#id`, `tag`, `*`, `tag:nth-of-type(n)` or `tag:nth-child(n)`; an id may hold CSS
//!   escapes (CSS Syntax 3 §4.3.7), as the probe writes them with `CSS.escape`: `#\32 024` is the
//!   element whose id is `2024`, and the space that ends the escape is no combinator;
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

/// A character of a selector: written as itself, or by an escape (and then never syntax).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Plain(char),
    Escaped(char),
}

/// White space as CSS has it: a no-break space is a character of an id like any other.
fn is_css_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}')
}

/// Read a selector's characters, escapes decoded (CSS Syntax 3 §4.3.7): `\` and up to six hex
/// digits, with one white space after them taken as their end, is that code point (U+FFFD for
/// zero, a surrogate or a value past Unicode); `\` and anything else is that character.
fn units(s: &str) -> Vec<Unit> {
    let mut out = Vec::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(Unit::Plain(c));
            continue;
        }
        let mut code = 0u32;
        let mut digits = 0;
        while digits < 6
            && let Some(d) = chars.peek().and_then(|c| c.to_digit(16))
        {
            code = code * 16 + d;
            digits += 1;
            chars.next();
        }
        if digits > 0 {
            if chars.peek().is_some_and(|c| is_css_space(*c)) {
                chars.next();
            }
            let decoded = char::from_u32(code).filter(|c| *c != '\0');
            out.push(Unit::Escaped(decoded.unwrap_or('\u{FFFD}')));
        } else if let Some(n) = chars.next() {
            out.push(Unit::Escaped(n));
        }
    }
    out
}

/// The text the units stand for.
fn text(units: &[Unit]) -> String {
    units
        .iter()
        .map(|u| match u {
            Unit::Plain(c) | Unit::Escaped(c) => *c,
        })
        .collect()
}

fn is_plain_space(u: &Unit) -> bool {
    matches!(u, Unit::Plain(c) if is_css_space(*c))
}

/// The units without the white space around them (an escaped space is not white space).
fn trimmed(units: &[Unit]) -> &[Unit] {
    let start = units.iter().take_while(|u| is_plain_space(u)).count();
    let end = units.iter().rev().take_while(|u| is_plain_space(u)).count();
    &units[start..units.len().max(start + end) - end]
}

/// Split on `sep` outside escapes and parentheses.
fn split_top(units: &[Unit], sep: char) -> Vec<&[Unit]> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0usize, 0);
    for (i, u) in units.iter().enumerate() {
        match u {
            Unit::Plain('(') => depth += 1,
            Unit::Plain(')') => depth = depth.saturating_sub(1),
            Unit::Plain(c) if *c == sep && depth == 0 => {
                parts.push(&units[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&units[start..]);
    parts
}

fn is_tag(s: &str) -> bool {
    let mut c = s.chars();
    matches!(c.next(), Some(f) if f.is_ascii_alphabetic())
        && c.all(|x| x.is_ascii_alphanumeric() || x == '-')
}

fn parse_step(raw: &[Unit]) -> Result<Step, Unresolvable> {
    let units = trimmed(raw);
    let s = text(units);
    if units.is_empty() {
        return Err(Unresolvable("an empty step".into()));
    }
    if units.iter().any(is_plain_space) {
        return Err(Unresolvable(format!(
            "`{s}`: the descendant combinator (a space) is outside the subset; use `>`"
        )));
    }
    if let [Unit::Plain('#'), id @ ..] = units {
        if id.is_empty()
            || id
                .iter()
                .any(|u| matches!(u, Unit::Plain('.' | '[' | ':' | '#')))
        {
            return Err(Unresolvable(format!(
                "`{s}`: only a bare `#id` step is resolvable"
            )));
        }
        return Ok(Step::Id(text(id)));
    }
    if units == [Unit::Plain('*')] {
        return Ok(Step::Any);
    }
    let (tag, rest) = match s.find(':') {
        Some(i) => (&s[..i], &s[i..]),
        None => (s.as_str(), ""),
    };
    // Escapes are for ids: decoded in a tag, one would pass for syntax (an escaped `:`).
    if !is_tag(tag) || units.iter().any(|u| matches!(u, Unit::Escaped(_))) {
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

fn parse_chain(units: &[Unit]) -> Result<Vec<Step>, Unresolvable> {
    for bad in ['+', '~'] {
        if split_top(units, bad).len() > 1 {
            return Err(Unresolvable(format!(
                "`{}`: the sibling combinator `{bad}` is outside the subset",
                text(trimmed(units))
            )));
        }
    }
    split_top(units, '>').into_iter().map(parse_step).collect()
}

/// Parse a contract selector (a selector list) into chains.
fn parse_list(s: &str) -> Result<Vec<Vec<Step>>, Unresolvable> {
    let units = units(s);
    if trimmed(&units).is_empty() {
        return Err(Unresolvable("an empty selector".into()));
    }
    split_top(&units, ',')
        .into_iter()
        .map(parse_chain)
        .collect()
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
                        SourceAnchor::CssSelector { selector } => {
                            parse_chain(&units(selector)).ok()
                        }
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
                .map(|(id, a)| (ElementId::from(*id), parse_chain(&units(a)).ok()))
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

    /// Ids as `CSS.escape` writes them (the probe's anchors): a first digit as a hex escape that a
    /// space ends, a space and punctuation after a backslash. Every anchor selects its element,
    /// and an id written another way in CSS is the same id.
    #[test]
    fn escaped_ids_are_the_ids_they_stand_for() {
        let r = resolver(&[
            ("year", r"#\32 024"),
            ("p1", r"#\32 024 > p:nth-of-type(1)"),
            ("dash", r"#-\35 x"),
            ("space", r"#two\ words"),
            ("dot", r"#a\.b > p"),
            ("child", r"#a\>b"),
            ("list", r"#a\,b"),
            ("paren", r"#\(p > p"),
            ("ar", "#قسم > p"),
            ("nbsp", "#a\u{a0}b"),
        ]);
        for (id, anchor) in [
            ("year", r"#\32 024"),
            ("p1", r"#\32 024 > p:nth-of-type(1)"),
            ("dash", r"#-\35 x"),
            ("space", r"#two\ words"),
            ("dot", r"#a\.b > p"),
            ("child", r"#a\>b"),
            ("list", r"#a\,b"),
            ("paren", r"#\(p > p"),
            ("ar", "#قسم > p"),
            ("nbsp", "#a\u{a0}b"),
            // The same ids escaped otherwise.
            ("year", r"#\000032024"),
            ("year", "#\\32\t024 "),
            ("space", r"#two\20 words"),
            ("ar", r"#\642 \633 \645 > P"),
        ] {
            assert_eq!(r.css(anchor), Ok(vec![ElementId::from(id)]), "{anchor}");
        }
        // A space that ends no escape is still the descendant combinator, and an escaped
        // character is never syntax.
        for s in [
            r"#\32 024 p",
            r"#two words",
            r"#a.b",
            "#a\\",
            r"p\.x",
            r"#x p\>q",
            r"\*",
            r"p\:nth-child(1)",
        ] {
            if let Ok(ids) = r.css(s) {
                assert!(ids.is_empty(), "{s}: {ids:?}");
            }
        }
        assert!(r.css(r"#\32 024 p").is_err());
        assert_eq!(
            text(&units(r"\0 \D800 \110000 \41")),
            "\u{FFFD}\u{FFFD}\u{FFFD}A"
        );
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
