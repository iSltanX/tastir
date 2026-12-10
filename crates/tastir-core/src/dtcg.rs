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
//!   reaches. Chains are followed to an explicit value; a cycle is an error naming every token in
//!   it. A pointer into part of a value is not supported (reported, not guessed).
//! - `$extends` on a group (a curly reference to another group): the group gets the extended
//!   group's tokens and subgroups, its own children winning at the same name; cycles are errors.
//! - Types carried into a Tastir contract: `dimension` (`{value, unit}`, units `px` and `rem`),
//!   `number`, `fontFamily` (a name or a list of names) and `fontWeight` (a number in [1, 1000]
//!   or one of the specification's aliases, mapped to its number). Every other type (`color`,
//!   `duration`, `cubicBezier`, the composite types) is skipped and listed, not dropped silently.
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

/// Resolve `$extends` of every group in place (deep, own children win).
fn extend_groups(root: &Value) -> Result<Value, Vec<DtcgError>> {
    fn group_at<'v>(root: &'v Value, path: &str) -> Option<&'v Value> {
        let mut cur = root;
        for seg in path.split('.') {
            cur = cur.as_object()?.get(seg)?;
        }
        cur.as_object()
            .filter(|o| !o.contains_key("$value"))
            .map(|_| cur)
    }
    fn merge(base: &Value, own: &Value) -> Value {
        match (base, own) {
            (Value::Object(b), Value::Object(o))
                if !o.contains_key("$value") && !b.contains_key("$value") =>
            {
                let mut out = b.clone();
                out.remove("$extends");
                for (k, v) in o {
                    let merged = match b.get(k) {
                        Some(bv) if !k.starts_with('$') => merge(bv, v),
                        _ => v.clone(),
                    };
                    out.insert(k.clone(), merged);
                }
                Value::Object(out)
            }
            _ => own.clone(),
        }
    }
    fn walk(
        root: &Value,
        node: &Value,
        path: &str,
        stack: &mut Vec<String>,
        errors: &mut Vec<DtcgError>,
    ) -> Value {
        let Value::Object(obj) = node else {
            return node.clone();
        };
        if obj.contains_key("$value") {
            return node.clone();
        }
        let mut node = node.clone();
        if let Some(ext) = obj.get("$extends") {
            let target = ext
                .as_str()
                .and_then(|s| s.strip_prefix('{'))
                .and_then(|s| s.strip_suffix('}'));
            match target {
                None => errors.push(err(path, "`$extends` is a reference `{group.path}`")),
                Some(t) if stack.iter().any(|s| s == t) || t == path => {
                    errors.push(err(path, format!("`$extends` cycle through `{t}`")));
                }
                Some(t) => match group_at(root, t) {
                    None => errors.push(err(
                        path,
                        format!("`$extends` names `{t}`, which is not a group"),
                    )),
                    Some(base) => {
                        stack.push(path.to_owned());
                        let base = walk(root, base, t, stack, errors);
                        stack.pop();
                        node = merge(&base, &node);
                    }
                },
            }
        }
        let Value::Object(obj) = &node else {
            unreachable!()
        };
        let mut out = Map::new();
        for (k, v) in obj {
            if k == "$extends" {
                continue;
            }
            let child = if k.starts_with('$') && k != "$root" {
                v.clone()
            } else {
                walk(root, v, &join(path, k), stack, errors)
            };
            out.insert(k.clone(), child);
        }
        Value::Object(out)
    }
    let mut errors = Vec::new();
    let out = walk(root, root, "", &mut Vec::new(), &mut errors);
    if errors.is_empty() {
        Ok(out)
    } else {
        Err(errors)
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
            let p = p.strip_prefix('#').unwrap_or(p);
            let segs: Vec<String> = p
                .split('/')
                .skip(1)
                .map(|s| s.replace("~1", "/").replace("~0", "~"))
                .collect();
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
        let mut alias_type: Option<String> = None;
        let resolved = loop {
            let node = &raw[&cur];
            match alias_of(&node.value, &cur) {
                Err(e) => break Err(e),
                Ok(None) => break Ok(node),
                Ok(Some(target)) => {
                    if target == *path || chain.contains(&target) {
                        let mut cycle = chain.clone();
                        cycle.insert(0, path.clone());
                        break Err(err(
                            path,
                            format!("circular reference: {} → {target}", cycle.join(" → ")),
                        ));
                    }
                    let Some(t) = raw.get(&target) else {
                        break Err(err(
                            &cur,
                            format!(
                                "`{{{target}}}` names no token (a reference names a whole token, never a group)"
                            ),
                        ));
                    };
                    if alias_type.is_none() {
                        alias_type = t.own_type.clone().or_else(|| t.group_type.clone());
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
        let ty = r
            .own_type
            .clone()
            .or(alias_type)
            .or_else(|| r.group_type.clone());
        let Some(ty) = ty else {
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
            Some(e) => match serde_json::from_value::<TokenExtensions>(e.clone()) {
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
}
