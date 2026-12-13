//! Import of a Design Tokens Community Group file (format 2025.10) into a contract's `tokens`.
//!
//! What the importer follows from the specification (designtokens.org/tr/2025.10/format):
//!
//! - An object with `$value` is a token; one without is a group. An object with `$value` and
//!   children is an error. Names are case-sensitive, must not begin with `$` and must not contain
//!   `{`, `}` or `.`; `$root` is the reserved name of a group's own token (its path keeps
//!   `$root`, as in `color.accent.$root`).
//! - A token's type is its own `$type`; else, for an alias, the type of the token it references;
//!   else the `$type` of the closest group that declares one. A token without a type is an error:
//!   no type is guessed from a value.
//! - References: a `$value` that is exactly `"{group.token}"` aliases a whole token (never a
//!   group); a `$value` that is `{"$ref": "#/json/pointer/$value"}` aliases the token the pointer
//!   reaches, percent-encoded as a URI fragment is (RFC 6901). Chains are followed to an explicit
//!   value, over at most [`MOST_ALIASES`] references; a cycle is an error naming every token in
//!   it. A pointer into part of a value is not supported (reported, not guessed).
//! - `$extends` on a group (a curly reference to another group): the group gets the extended
//!   group's tokens and subgroups, its own children winning at the same name. A cycle is an error,
//!   through a group that contains the one extending it as through one that extends it back; and
//!   so is a file whose `$extends` copy over [`MOST_COPIED`] tokens and groups, or nest them over
//!   [`MOST_DEPTH`] deep.
//! - Types carried into a Tastir contract: `dimension` (`{value, unit}`, units `px` and `rem`),
//!   `number`, `fontFamily` (a name or a list of names) and `fontWeight` (a number in [1, 1000]
//!   or one of the specification's aliases, mapped to its number). Every other type (`color`,
//!   `duration`, `cubicBezier`, the composite types) is skipped, and listed in
//!   [`ImportedTokens::skipped`]. The command line and the MCP server say what was skipped; the
//!   Python binding and `@tastir/core`, whose answer is the findings alone, do not.
//! - `$description` and `$extensions` are kept verbatim; Tastir's own provenance is read from
//!   `$extensions["org.tastir"]` (a value without one is `declared`: the designer wrote the file).
//!   `$deprecated` has no place in a Tastir token and is listed as not carried.
//!
//! Each imported value records where it came from: its path in the file and, for an alias, the
//! chain of tokens it was resolved through ([`ImportedTokens::origins`]).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use crate::contract::{
    Contract, Dimension, Token, TokenExtensions, TokenType, TokenUnit, TokenValue,
};

/// The fontWeight aliases of DTCG 2025.10 and their numeric values.
pub const FONT_WEIGHT_ALIASES: &[(&str, f64)] = &[
    ("thin", 100.0),
    ("hairline", 100.0),
    ("extra-light", 200.0),
    ("ultra-light", 200.0),
    ("light", 300.0),
    ("normal", 400.0),
    ("regular", 400.0),
    ("book", 400.0),
    ("medium", 500.0),
    ("semi-bold", 600.0),
    ("demi-bold", 600.0),
    ("bold", 700.0),
    ("extra-bold", 800.0),
    ("ultra-bold", 800.0),
    ("black", 900.0),
    ("heavy", 900.0),
    ("extra-black", 950.0),
    ("ultra-black", 950.0),
];

/// Where an imported value came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenOrigin {
    /// The token's path in the file.
    pub path: String,
    /// The tokens an alias was resolved through, in order, ending at the one holding the value.
    /// Empty for a token with an explicit value.
    pub aliases: Vec<String>,
}

/// The result of an import.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ImportedTokens {
    /// The tokens, by dotted path, ready for `Contract::tokens`.
    pub tokens: BTreeMap<String, Token>,
    /// Where each value came from.
    pub origins: BTreeMap<String, TokenOrigin>,
    /// Tokens (or parts) not carried, with the reason: an unsupported type, `$deprecated`.
    pub skipped: Vec<(String, String)>,
}

/// A problem that makes the file unusable (the import fails).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DtcgError {
    /// Where (a dotted path, or `/` for the document).
    pub path: String,
    /// What.
    pub message: String,
}

impl std::fmt::Display for DtcgError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.path, self.message)
    }
}

const TOKEN_KEYS: &[&str] = &[
    "$value",
    "$type",
    "$description",
    "$extensions",
    "$deprecated",
];
const GROUP_KEYS: &[&str] = &[
    "$type",
    "$description",
    "$extensions",
    "$deprecated",
    "$extends",
];

fn err(path: &str, message: impl Into<String>) -> DtcgError {
    DtcgError {
        path: if path.is_empty() {
            "/".into()
        } else {
            path.into()
        },
        message: message.into(),
    }
}

fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}.{name}")
    }
}

/// A token found while walking, before its references are resolved.
#[derive(Debug, Clone)]
struct Raw {
    value: Value,
    own_type: Option<String>,
    group_type: Option<String>,
    description: Option<String>,
    extensions: Option<Value>,
    deprecated: bool,
}

/// The most tokens and groups the `$extends` of one file may copy. What a chain of `$extends`
/// yields can double at every link, so a file of a kilobyte could ask for millions of tokens.
pub const MOST_COPIED: usize = 65_536;

/// The deepest groups may nest once every `$extends` is followed (JSON itself is read to a depth
/// of 128): the resolution is recursive, and its stack is bounded with it.
pub const MOST_DEPTH: usize = 256;

/// The most references between an alias and its value: each alias records the tokens it was
/// resolved through.
pub const MOST_ALIASES: usize = 256;

/// `$extends` of every group, resolved: deep, a group's own children winning.
struct Extends<'a> {
    root: &'a Value,
    /// The groups being resolved, outermost first. A group that needs one of them, by containing
    /// it or by extending it, needs itself.
    open: Vec<String>,
    /// How many `$extends` are being followed: what is resolved inside one is a copy.
    following: usize,
    copied: usize,
    errors: Vec<DtcgError>,
    /// A limit was passed and reported: nothing more is resolved.
    stopped: bool,
}

impl<'a> Extends<'a> {
    fn group_at(&self, path: &str) -> Option<&'a Map<String, Value>> {
        let mut cur = self.root.as_object()?;
        for seg in path.split('.') {
            cur = cur.get(seg)?.as_object()?;
        }
        (!cur.contains_key("$value")).then_some(cur)
    }

    fn stop(&mut self, path: &str, message: String) {
        if !self.stopped {
            self.errors.push(err(path, message));
        }
        self.stopped = true;
    }

    /// `over` laid on `base`, both resolved: `over` wins at the same name, group by group.
    fn lay(base: Map<String, Value>, over: Map<String, Value>) -> Map<String, Value> {
        let mut out = base;
        for (k, v) in over {
            let merged = match (out.remove(&k), v) {
                (Some(Value::Object(b)), Value::Object(o))
                    if !k.starts_with('$')
                        && !b.contains_key("$value")
                        && !o.contains_key("$value") =>
                {
                    Value::Object(Self::lay(b, o))
                }
                (_, v) => v,
            };
            out.insert(k, merged);
        }
        out
    }

    /// The group `own` at `path`, on top of what its place inherits from a group extended higher
    /// up (`inherited`, already resolved).
    fn group(
        &mut self,
        own: &Map<String, Value>,
        path: &str,
        inherited: Map<String, Value>,
    ) -> Map<String, Value> {
        if self.open.len() >= MOST_DEPTH {
            self.stop(
                path,
                format!("groups nest over {MOST_DEPTH} deep once `$extends` is followed"),
            );
        }
        if self.stopped {
            return Map::new();
        }
        self.open.push(path.to_owned());
        let mut out = inherited;
        if let Some(ext) = own.get("$extends") {
            let target = ext
                .as_str()
                .and_then(|s| s.strip_prefix('{'))
                .and_then(|s| s.strip_suffix('}'));
            match target {
                None => self
                    .errors
                    .push(err(path, "`$extends` is a reference `{group.path}`")),
                Some(t) if self.open.iter().any(|s| s == t) => self
                    .errors
                    .push(err(path, format!("`$extends` cycle through `{t}`"))),
                Some(t) => match self.group_at(t) {
                    None => self.errors.push(err(
                        path,
                        format!("`$extends` names `{t}`, which is not a group"),
                    )),
                    Some(base) => {
                        self.following += 1;
                        let base = self.group(base, t, Map::new());
                        self.following -= 1;
                        out = Self::lay(base, out);
                    }
                },
            }
        }
        for (k, v) in own {
            if k == "$extends" {
                continue;
            }
            let resolved = match v {
                Value::Object(child) if !k.starts_with('$') && !child.contains_key("$value") => {
                    self.copy(path);
                    let inherited = match out.remove(k) {
                        Some(Value::Object(i)) if !i.contains_key("$value") => i,
                        _ => Map::new(),
                    };
                    Value::Object(self.group(child, &join(path, k), inherited))
                }
                Value::Object(_) if !k.starts_with('$') || k == "$root" => {
                    self.copy(path);
                    v.clone()
                }
                _ => v.clone(),
            };
            if self.stopped {
                break;
            }
            out.insert(k.clone(), resolved);
        }
        self.open.pop();
        out
    }

    /// Count a token or a group that an `$extends` copies.
    fn copy(&mut self, path: &str) {
        if self.following == 0 {
            return;
        }
        self.copied += 1;
        if self.copied > MOST_COPIED {
            self.stop(
                path,
                format!("the `$extends` of the file copy over {MOST_COPIED} tokens and groups"),
            );
        }
    }
}

/// Resolve `$extends` of every group (deep, own children win).
fn extend_groups(root: &Value) -> Result<Value, Vec<DtcgError>> {
    let mut x = Extends {
        root,
        open: Vec::new(),
        following: 0,
        copied: 0,
        errors: Vec::new(),
        stopped: false,
    };
    let out = match root.as_object() {
        Some(o) if !o.contains_key("$value") => Value::Object(x.group(o, "", Map::new())),
        _ => root.clone(),
    };
    if x.errors.is_empty() {
        Ok(out)
    } else {
        Err(x.errors)
    }
}

fn collect(
    node: &Map<String, Value>,
    path: &str,
    group_type: Option<String>,
    out: &mut BTreeMap<String, Raw>,
    errors: &mut Vec<DtcgError>,
) {
    let group_type = match node.get("$type") {
        Some(Value::String(t)) => Some(t.clone()),
        Some(_) => {
            errors.push(err(path, "`$type` is a string"));
            group_type
        }
        None => group_type,
    };
    for (name, child) in node {
        if name.starts_with('$') && name != "$root" {
            if !GROUP_KEYS.contains(&name.as_str()) {
                errors.push(err(path, format!("unknown group property `{name}`")));
            }
            continue;
        }
        if name != "$root" && (name.contains(['{', '}', '.']) || name.is_empty()) {
            errors.push(err(
                &join(path, name),
                "a name must not contain `{`, `}` or `.`",
            ));
            continue;
        }
        let child_path = join(path, name);
        let Value::Object(obj) = child else {
            errors.push(err(&child_path, "a token or group is an object"));
            continue;
        };
        if let Some(value) = obj.get("$value") {
            if let Some(k) = obj.keys().find(|k| !TOKEN_KEYS.contains(&k.as_str())) {
                errors.push(err(
                    &child_path,
                    if k.starts_with('$') {
                        format!("unknown token property `{k}`")
                    } else {
                        format!("a token cannot have children (`{k}`)")
                    },
                ));
                continue;
            }
            let own_type = match obj.get("$type") {
                Some(Value::String(t)) => Some(t.clone()),
                Some(_) => {
                    errors.push(err(&child_path, "`$type` is a string"));
                    continue;
                }
                None => None,
            };
            out.insert(
                child_path,
                Raw {
                    value: value.clone(),
                    own_type,
                    group_type: group_type.clone(),
                    description: obj
                        .get("$description")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    extensions: obj.get("$extensions").cloned(),
                    deprecated: obj
                        .get("$deprecated")
                        .is_some_and(|d| d != &Value::Bool(false)),
                },
            );
        } else if name == "$root" {
            errors.push(err(&child_path, "`$root` is a token: it has a `$value`"));
        } else {
            collect(obj, &child_path, group_type.clone(), out, errors);
        }
    }
}

/// `s` with every `%XX` read as the byte it stands for (a `%` that begins none is itself);
/// `None` when the bytes are not UTF-8.
fn percent_decoded(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let byte = (b[i] == b'%')
            .then(|| b.get(i + 1..i + 3))
            .flatten()
            .filter(|h| h.iter().all(u8::is_ascii_hexdigit))
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(byte.unwrap_or(b[i]));
        i += if byte.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).ok()
}

/// The token a `$value` aliases, if it is a reference.
fn alias_of(value: &Value, path: &str) -> Result<Option<String>, DtcgError> {
    match value {
        Value::String(s) if s.starts_with('{') && s.ends_with('}') => {
            Ok(Some(s[1..s.len() - 1].to_owned()))
        }
        Value::Object(o) if o.contains_key("$ref") => {
            let p = o
                .get("$ref")
                .and_then(Value::as_str)
                .ok_or_else(|| err(path, "`$ref` is a string"))?;
            // `#…` is a JSON Pointer in a URI fragment: percent-encoded there (RFC 6901, section 6).
            let (p, fragment) = match p.strip_prefix('#') {
                Some(rest) => (rest, true),
                None => (p, false),
            };
            let segs: Vec<String> = p
                .split('/')
                .skip(1)
                .map(|s| {
                    let s = if fragment {
                        percent_decoded(s)
                            .ok_or_else(|| err(path, format!("`$ref` `#{p}` is not UTF-8")))?
                    } else {
                        s.to_owned()
                    };
                    Ok(s.replace("~1", "/").replace("~0", "~"))
                })
                .collect::<Result<_, DtcgError>>()?;
            match segs.split_last() {
                Some((last, rest)) if last == "$value" && !rest.is_empty() => {
                    Ok(Some(rest.join(".")))
                }
                _ => Err(err(
                    path,
                    format!(
                        "`$ref` `{p}` must point at a token's `$value`; a pointer into part of a value is not supported"
                    ),
                )),
            }
        }
        _ => Ok(None),
    }
}

fn parse_type(t: &str) -> Option<TokenType> {
    match t {
        "dimension" => Some(TokenType::Dimension),
        "number" => Some(TokenType::Number),
        "fontFamily" => Some(TokenType::FontFamily),
        "fontWeight" => Some(TokenType::FontWeight),
        _ => None,
    }
}

const KNOWN_TYPES: &[&str] = &[
    "color",
    "dimension",
    "fontFamily",
    "fontWeight",
    "duration",
    "cubicBezier",
    "number",
    "strokeStyle",
    "border",
    "transition",
    "shadow",
    "gradient",
    "typography",
];

fn parse_value(t: TokenType, v: &Value, path: &str) -> Result<TokenValue, DtcgError> {
    let bad = |what: &str| {
        err(
            path,
            format!(
                "a {what} value is {}",
                match t {
                    TokenType::Dimension => "`{value: number, unit: \"px\" | \"rem\"}`",
                    TokenType::Number => "a number",
                    TokenType::FontFamily => "a font name or a list of font names",
                    TokenType::FontWeight => "a number in [1, 1000] or a weight alias",
                }
            ),
        )
    };
    match t {
        TokenType::Dimension => {
            let o = v.as_object().ok_or_else(|| bad("dimension"))?;
            if o.len() != 2 {
                return Err(bad("dimension"));
            }
            let value = o
                .get("value")
                .and_then(Value::as_f64)
                .ok_or_else(|| bad("dimension"))?;
            let unit = match o.get("unit").and_then(Value::as_str) {
                Some("px") => TokenUnit::Px,
                Some("rem") => TokenUnit::Rem,
                _ => return Err(bad("dimension")),
            };
            Ok(TokenValue::Dimension(Dimension { value, unit }))
        }
        TokenType::Number => v
            .as_f64()
            .map(TokenValue::Number)
            .ok_or_else(|| bad("number")),
        TokenType::FontFamily => match v {
            Value::String(s) => Ok(TokenValue::Family(s.clone())),
            Value::Array(a) if !a.is_empty() => a
                .iter()
                .map(|x| x.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
                .map(TokenValue::Families)
                .ok_or_else(|| bad("fontFamily")),
            _ => Err(bad("fontFamily")),
        },
        TokenType::FontWeight => match v {
            Value::Number(n) => n
                .as_f64()
                .filter(|w| (1.0..=1000.0).contains(w))
                .map(TokenValue::Number)
                .ok_or_else(|| bad("fontWeight")),
            Value::String(s) => FONT_WEIGHT_ALIASES
                .iter()
                .find(|(a, _)| a == s)
                .map(|(_, w)| TokenValue::Number(*w))
                .ok_or_else(|| bad("fontWeight")),
            _ => Err(bad("fontWeight")),
        },
    }
}

/// Import a DTCG 2025.10 document.
pub fn import(doc: &Value) -> Result<ImportedTokens, Vec<DtcgError>> {
    if !doc.is_object() {
        return Err(vec![err("", "a token file is a JSON object")]);
    }
    let doc = extend_groups(doc)?;
    let mut raw = BTreeMap::new();
    let mut errors = Vec::new();
    collect(
        doc.as_object().expect("object"),
        "",
        None,
        &mut raw,
        &mut errors,
    );
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut out = ImportedTokens::default();
    for (path, r) in &raw {
        // Follow the alias chain to an explicit value.
        let mut chain: Vec<String> = Vec::new();
        let mut cur = path.clone();
        // Its own type, else that of the token it references (which is found the same way), else,
        // at the explicit value, that of the closest group.
        let mut ty: Option<String> = None;
        let resolved = loop {
            let node = &raw[&cur];
            if ty.is_none() {
                ty = node.own_type.clone();
            }
            match alias_of(&node.value, &cur) {
                Err(e) => break Err(e),
                Ok(None) => {
                    if ty.is_none() {
                        ty = node.group_type.clone();
                    }
                    break Ok(node);
                }
                Ok(Some(target)) => {
                    if target == *path || chain.contains(&target) {
                        let mut cycle = chain.clone();
                        cycle.insert(0, path.clone());
                        break Err(err(
                            path,
                            format!("circular reference: {} → {target}", cycle.join(" → ")),
                        ));
                    }
                    if chain.len() >= MOST_ALIASES {
                        break Err(err(
                            path,
                            format!(
                                "over {MOST_ALIASES} references to the value, at `{{{target}}}`"
                            ),
                        ));
                    }
                    if !raw.contains_key(&target) {
                        break Err(err(
                            &cur,
                            format!(
                                "`{{{target}}}` names no token (a reference names a whole token, never a group)"
                            ),
                        ));
                    }
                    chain.push(target.clone());
                    cur = target;
                }
            }
        };
        let resolved = match resolved {
            Ok(n) => n,
            Err(e) => {
                errors.push(e);
                continue;
            }
        };
        let Some(ty) = ty.or_else(|| r.group_type.clone()) else {
            errors.push(err(
                path,
                "the token has no `$type`, its alias has none, and no group declares one",
            ));
            continue;
        };
        let Some(t) = parse_type(&ty) else {
            if KNOWN_TYPES.contains(&ty.as_str()) {
                out.skipped.push((
                    path.clone(),
                    format!("type `{ty}` has no place in a Tastir contract (version 0)"),
                ));
            } else {
                errors.push(err(path, format!("unknown type `{ty}`")));
            }
            continue;
        };
        let value = match parse_value(t, &resolved.value, path) {
            Ok(v) => v,
            Err(e) => {
                errors.push(e);
                continue;
            }
        };
        let extensions = match &r.extensions {
            None => None,
            Some(e) => match crate::read::<TokenExtensions>(e) {
                Ok(x) => Some(x),
                Err(e) => {
                    errors.push(err(path, format!("`$extensions`: {e}")));
                    continue;
                }
            },
        };
        if r.deprecated {
            out.skipped.push((
                path.clone(),
                "`$deprecated` is not carried into the contract".into(),
            ));
        }
        out.tokens.insert(
            path.clone(),
            Token {
                token_type: t,
                value,
                description: r.description.clone(),
                extensions,
            },
        );
        out.origins.insert(
            path.clone(),
            TokenOrigin {
                path: path.clone(),
                aliases: chain,
            },
        );
    }
    if errors.is_empty() {
        Ok(out)
    } else {
        Err(errors)
    }
}

/// Add imported tokens to a contract. A path the contract already has with a different token is
/// a conflict (reported, nothing merged); the same token twice is fine.
pub fn merge_into(contract: &mut Contract, imported: &ImportedTokens) -> Result<(), Vec<String>> {
    let conflicts: Vec<String> = imported
        .tokens
        .iter()
        .filter(|(p, t)| contract.tokens.get(*p).is_some_and(|c| c != *t))
        .map(|(p, _)| format!("token `{p}` is already in the contract with another value"))
        .collect();
    if !conflicts.is_empty() {
        return Err(conflicts);
    }
    let paths: BTreeSet<&String> = imported.tokens.keys().collect();
    for p in paths {
        contract
            .tokens
            .insert(p.clone(), imported.tokens[p].clone());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::Origin;
    use serde_json::json;

    #[test]
    fn groups_types_aliases_and_provenance() {
        let doc = json!({
            "font": {
                "$type": "dimension",
                "size": {
                    "body": {"$value": {"value": 16, "unit": "px"}, "$description": "body text"},
                    "lead": {"$value": "{font.size.body}"},
                    "chain": {"$value": {"$ref": "#/font/size/lead/$value"}},
                    "planned": {"$value": {"value": 20, "unit": "px"},
                                "$extensions": {"org.tastir": {"provenance": {"origin": "proposed"}}, "com.example": 1}}
                },
                "weight": {"$type": "fontWeight", "bold": {"$value": "bold"}, "n": {"$value": 450}},
                "family": {"$type": "fontFamily", "ar": {"$value": ["IBM Plex Sans Arabic", "sans-serif"]}},
                "ratio": {"$type": "number", "$root": {"$value": 1.25}}
            },
            "color": {"$type": "color", "ink": {"$value": {"colorSpace": "srgb", "components": [0, 0, 0]}}}
        });
        let got = import(&doc).unwrap();
        assert_eq!(
            got.tokens["font.size.chain"].value,
            TokenValue::Dimension(Dimension {
                value: 16.0,
                unit: TokenUnit::Px
            })
        );
        assert_eq!(
            got.origins["font.size.chain"].aliases,
            vec!["font.size.lead", "font.size.body"]
        );
        assert_eq!(
            got.tokens["font.weight.bold"].value,
            TokenValue::Number(700.0)
        );
        assert_eq!(
            got.tokens["font.ratio.$root"].value,
            TokenValue::Number(1.25)
        );
        assert_eq!(
            got.tokens["font.size.planned"].provenance().origin,
            Origin::Proposed
        );
        assert_eq!(
            got.tokens["font.size.body"].description.as_deref(),
            Some("body text")
        );
        assert_eq!(
            got.skipped,
            vec![(
                "color.ink".to_owned(),
                "type `color` has no place in a Tastir contract (version 0)".to_owned()
            )]
        );
    }

    #[test]
    fn errors_are_reported_not_guessed() {
        let cycle = json!({"a": {"$type": "number", "$value": "{b}"}, "b": {"$type": "number", "$value": "{a}"}});
        assert!(
            import(&cycle)
                .unwrap_err()
                .iter()
                .any(|e| e.message.contains("circular"))
        );
        let to_group =
            json!({"g": {"x": {"$type": "number", "$value": 1}}, "t": {"$value": "{g}"}});
        assert!(import(&to_group).is_err());
        let no_type = json!({"t": {"$value": 1}});
        assert!(import(&no_type).is_err());
        let children = json!({"t": {"$type": "number", "$value": 1, "child": {"$value": 2}}});
        assert!(import(&children).is_err());
        let bad_unit = json!({"t": {"$type": "dimension", "$value": {"value": 1, "unit": "pt"}}});
        assert!(import(&bad_unit).is_err());
        let bad_weight = json!({"t": {"$type": "fontWeight", "$value": "Bold"}});
        assert!(import(&bad_weight).is_err());
        let dotted = json!({"a.b": {"$type": "number", "$value": 1}});
        assert!(import(&dotted).is_err());
    }

    #[test]
    fn extends_inherits_and_overrides() {
        let doc = json!({
            "base": {"$type": "dimension", "pad": {"$value": {"value": 8, "unit": "px"}}, "gap": {"$value": {"value": 4, "unit": "px"}}},
            "dense": {"$extends": "{base}", "gap": {"$value": {"value": 2, "unit": "px"}}}
        });
        let got = import(&doc).unwrap();
        assert_eq!(
            got.tokens["dense.pad"].value,
            TokenValue::Dimension(Dimension {
                value: 8.0,
                unit: TokenUnit::Px
            })
        );
        assert_eq!(
            got.tokens["dense.gap"].value,
            TokenValue::Dimension(Dimension {
                value: 2.0,
                unit: TokenUnit::Px
            })
        );
        let cyc = json!({"a": {"$extends": "{b}"}, "b": {"$extends": "{a}"}});
        assert!(import(&cyc).is_err());
    }

    fn errors(doc: Value) -> String {
        let list = import(&doc).unwrap_err();
        list.iter().map(|e| format!("{e}\n")).collect()
    }

    /// `$extends` to a group that contains the one extending it: the group would contain itself.
    /// It used to recurse until the stack overflowed, which aborts the process on every surface.
    #[test]
    fn extending_a_group_that_contains_the_extending_one_is_a_cycle() {
        let x = json!({"$type": "number", "$value": 1});
        let e = errors(json!({"a": {"x": x, "b": {"$extends": "{a}"}}}));
        assert_eq!(e, "a.b: `$extends` cycle through `a`\n");
        // Further up, and through another group.
        let e = errors(json!({"a": {"b": {"c": {"$extends": "{a}"}}, "x": x}}));
        assert!(e.contains("a.b.c: `$extends` cycle through `a`"), "{e}");
        let e = errors(json!({"a": {"b": {"$extends": "{c}"}}, "c": {"d": {"$extends": "{a}"}}}));
        assert!(e.contains("c.d: `$extends` cycle through `a`"), "{e}");
        let e = errors(json!({"خط": {"عربي": {"$extends": "{خط}"}}}));
        assert!(e.contains("خط.عربي: `$extends` cycle through `خط`"), "{e}");
        // A group may extend one inside it, or a sibling: no group contains itself.
        let ok = json!({"a": {"$extends": "{a.b}", "b": {"x": x}}, "c": {"d": {"$extends": "{c.e}"}, "e": {"y": x}}});
        let got = import(&ok).unwrap();
        let paths: Vec<&str> = got.tokens.keys().map(String::as_str).collect();
        assert_eq!(paths, ["a.b.x", "a.x", "c.d.y", "c.e.y"]);
    }

    /// Each link of a chain of `$extends` can double what it yields: a kilobyte used to take
    /// gigabytes. The copies, their depth and the references of an alias are bounded, by name.
    #[test]
    fn what_extends_and_aliases_yield_is_bounded() {
        let x = json!({"$type": "number", "$value": 1});
        let doubling = |links: usize| {
            let mut doc = Map::new();
            doc.insert("g0".into(), json!({"x": x}));
            for i in 1..=links {
                let up = format!("{{g{}}}", i - 1);
                doc.insert(
                    format!("g{i}"),
                    json!({"l": {"$extends": up}, "r": {"$extends": up}}),
                );
            }
            Value::Object(doc)
        };
        assert_eq!(import(&doubling(4)).unwrap().tokens.len(), 31);
        let e = errors(doubling(40));
        assert!(
            e.contains(&format!("copy over {MOST_COPIED} tokens and groups")),
            "{e}"
        );
        let chain = |links: usize| {
            let mut doc = Map::new();
            doc.insert("g0000".into(), json!({"x": x}));
            for i in 1..=links {
                doc.insert(
                    format!("g{i:04}"),
                    json!({"$extends": format!("{{g{:04}}}", i - 1)}),
                );
            }
            Value::Object(doc)
        };
        assert_eq!(import(&chain(100)).unwrap().tokens.len(), 101);
        let mut deep = chain(2000);
        // The deepest first, so that the depth is reached before the copies are counted.
        deep["a"] = json!({"$extends": "{g2000}"});
        let e = errors(deep);
        assert!(e.contains(&format!("nest over {MOST_DEPTH} deep")), "{e}");
        let aliases = |links: usize| {
            let mut doc = Map::new();
            doc.insert("t0000".into(), x.clone());
            for i in 1..=links {
                doc.insert(
                    format!("t{i:04}"),
                    json!({"$value": format!("{{t{:04}}}", i - 1)}),
                );
            }
            Value::Object(doc)
        };
        assert!(import(&aliases(MOST_ALIASES)).is_ok());
        let e = errors(aliases(MOST_ALIASES + 1));
        assert!(
            e.contains(&format!("over {MOST_ALIASES} references to the value")),
            "{e}"
        );
        // A large file without `$extends` copies nothing: no limit applies to it.
        let many: Map<String, Value> = (0..=MOST_COPIED)
            .map(|i| (format!("t{i}"), x.clone()))
            .collect();
        assert_eq!(
            import(&Value::Object(many)).unwrap().tokens.len(),
            MOST_COPIED + 1
        );
    }

    /// An alias has the type of the token it references, found the same way, before that of a
    /// group: an alias of an alias used to take the type of the first one's group.
    #[test]
    fn an_alias_of_an_alias_has_the_type_of_the_value() {
        let got = import(&json!({
            "space": {"$type": "dimension", "ratio": {"$value": "{number.lead}"}},
            "number": {"$type": "number", "lead": {"$value": 1.5}},
            "leading": {"$value": "{space.ratio}"}
        }))
        .unwrap();
        for path in ["space.ratio", "leading"] {
            assert_eq!(got.tokens[path].token_type, TokenType::Number, "{path}");
            assert_eq!(got.tokens[path].value, TokenValue::Number(1.5), "{path}");
        }
        assert_eq!(
            got.origins["leading"].aliases,
            ["space.ratio", "number.lead"]
        );
    }

    /// `$ref` is a JSON Pointer in a URI fragment: percent-encoded (RFC 6901, section 6), as any
    /// name that is not ASCII has to be.
    #[test]
    fn a_ref_is_read_as_a_uri_fragment() {
        let size = json!({"$type": "dimension", "$value": {"value": 16, "unit": "px"}});
        let doc = |pointer: &str| json!({"my group": {"x": size}, "خط": {"متن": size}, "50%": {"x": size}, "y": {"$value": {"$ref": pointer}}});
        for pointer in [
            "#/my%20group/x/$value",
            "#/my group/x/$value",
            "#/%D8%AE%D8%B7/%d9%85%d8%aa%d9%86/$value",
            "#/خط/متن/$value",
            "#/50%25/x/$value",
            "#/50%/x/$value",
            "#/my%20group/x/%24value",
        ] {
            let got = import(&doc(pointer)).unwrap_or_else(|e| panic!("{pointer}: {e:?}"));
            assert_eq!(got.tokens["y"].token_type, TokenType::Dimension);
        }
        assert!(errors(doc("#/%FF/x/$value")).contains("is not UTF-8"));
        assert!(errors(doc("#/absent/x/$value")).contains("`{absent.x}` names no token"));
    }
}
