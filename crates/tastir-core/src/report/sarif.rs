//! Findings as SARIF 2.1.0 (OASIS, errata 01).
//!
//! - One run; the driver is Tastir and its `rules` are the contract's rules (id, description,
//!   default level from the rule's severity: `error`, `warning`, `review` → `note`).
//! - Every finding is a result: a violation is `kind: "fail"` at the rule's level; a pass is
//!   `kind: "pass"`; an abstention is `kind: "notApplicable"` when the contract itself set the
//!   rule aside (`excepted-by-contract`, `not-adopted`) and `kind: "open"` otherwise (the
//!   specification: insufficient information to decide). A result whose kind is not `fail` has
//!   level `none`, as the specification requires.
//! - The location of a result is the element's anchor in its source: the scene's source document
//!   as the artifact, and the anchor (a CSS selector, an SVG id, a PDF object) as a logical
//!   location of kind `element` (`object` for a PDF object). The subject is the first location;
//!   other elements of the finding are related locations.
//! - The finding itself (measured, expected, delta, tolerance, geometry, evidence) is kept whole
//!   under `properties.tastir`, so nothing is lost in the conversion.
//! - The check's notes (unresolved selectors…) are tool execution notifications.
//! - The artifact's `uri` is the scene's source URI as a URI reference (RFC 3986, which the
//!   schema's `uri-reference` format requires): every byte that is not allowed there (a space, a
//!   backslash, a backtick, any non-ASCII byte) is percent-encoded, and nothing else changes. A
//!   scene whose source is a description rather than a path (the conformance documents) stays
//!   readable, and validates (MR, PR.1: found by the SARIF validators of `scripts/surface-verify.sh`).

use serde_json::{Value, json};

use crate::check::Note;
use crate::contract::{Contract, Severity};
use crate::findings::{AbstainReason, Expected, Finding, Findings, Outcome};
use crate::report::num;
use crate::scene::{Scene, SourceAnchor};

/// The SARIF 2.1.0 schema the log declares.
pub const SARIF_SCHEMA: &str =
    "https://docs.oasis-open.org/sarif/sarif/v2.1.0/errata01/os/schemas/sarif-schema-2.1.0.json";

fn level(s: Severity) -> &'static str {
    match s {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Review => "note",
    }
}

fn unit(u: crate::common::Unit) -> &'static str {
    crate::check::values::unit_name(u)
}

fn expected_text(e: &Expected) -> String {
    match e {
        Expected::Value { value, unit: u } => format!("{} {}", num(*value), unit(*u)),
        Expected::OneOf { values, unit: u } => format!(
            "one of {} {}",
            values
                .iter()
                .map(|v| num(*v))
                .collect::<Vec<_>>()
                .join(", "),
            unit(*u)
        ),
    }
}

/// The message of a result.
pub fn message(f: &Finding) -> String {
    let subject = f.elements.first().map_or("?", |e| e.as_str());
    match &f.outcome {
        Outcome::Violation {
            measured,
            expected,
            delta,
            tolerance,
        } => format!(
            "{}: `{subject}` measures {} {}, expected {} (off by {} {}{})",
            f.rule,
            num(measured.value),
            unit(measured.unit),
            expected_text(expected),
            num(delta.value),
            unit(delta.unit),
            tolerance.map_or(String::new(), |t| format!(
                ", tolerance {} {}",
                num(t.value),
                unit(t.unit)
            ))
        ),
        Outcome::Pass {
            measured, expected, ..
        } => format!(
            "{}: `{subject}` measures {} {}, as expected ({})",
            f.rule,
            num(measured.value),
            unit(measured.unit),
            expected_text(expected)
        ),
        Outcome::Abstain { reason, detail } => format!(
            "{}: no verdict on `{subject}` ({}){}",
            f.rule,
            serde_json::to_value(reason)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default(),
            detail.as_ref().map_or(String::new(), |d| format!(": {d}"))
        ),
    }
}

/// `uri` as an RFC 3986 URI reference: the bytes of unreserved characters, of the reserved ones
/// a path, query or fragment may hold (not `[` and `]`, which only an IPv6 host may), and `%`
/// that begins a valid percent-encoding, are kept; every other byte is percent-encoded. A source
/// URI is taken as written: a `%20` in it already means a space, and `?` and `#` keep their
/// meaning.
pub fn uri_reference(uri: &str) -> String {
    let b = uri.as_bytes();
    let mut out = String::with_capacity(uri.len());
    for (i, &c) in b.iter().enumerate() {
        let keep = c.is_ascii_alphanumeric()
            || b"-._~:/?#@!$&'()*+,;=".contains(&c)
            || (c == b'%'
                && b.get(i + 1).is_some_and(u8::is_ascii_hexdigit)
                && b.get(i + 2).is_some_and(u8::is_ascii_hexdigit));
        if keep {
            out.push(char::from(c));
        } else {
            out.push_str(&format!("%{c:02X}"));
        }
    }
    out
}

fn location(scene: &Scene, id: &crate::common::ElementId) -> Value {
    let anchor = scene
        .elements
        .iter()
        .find(|e| &e.id == id)
        .map(|e| &e.anchor);
    let (name, kind) = match anchor {
        Some(SourceAnchor::CssSelector { selector }) => (selector.clone(), "element"),
        Some(SourceAnchor::SvgId { id }) => (format!("#{id}"), "element"),
        Some(SourceAnchor::PdfObject { reference }) => (reference.clone(), "object"),
        _ => (id.to_string(), "element"),
    };
    let mut loc = json!({
        "logicalLocations": [{"name": id.as_str(), "fullyQualifiedName": name, "kind": kind}]
    });
    if let Some(uri) = &scene.source.uri {
        loc["physicalLocation"] = json!({"artifactLocation": {"uri": uri_reference(uri)}});
    }
    loc
}

/// The SARIF log of a check.
pub fn sarif(findings: &Findings, scene: &Scene, contract: &Contract, notes: &[Note]) -> Value {
    let rules: Vec<Value> = contract
        .rules
        .iter()
        .map(|r| {
            let mut d = json!({
                "id": r.id.as_str(),
                "name": r.kind.type_name(),
                "shortDescription": {"text": r.description.clone().unwrap_or_else(|| format!("{} rule `{}`", r.kind.type_name(), r.id))},
                "defaultConfiguration": {"level": level(r.severity)},
                "properties": {"tastir": {"rule": r}}
            });
            if let Some(desc) = &r.description {
                d["fullDescription"] = json!({"text": desc});
            }
            d
        })
        .collect();
    let results: Vec<Value> = findings
        .findings
        .iter()
        .map(|f| {
            let index = contract.rules.iter().position(|r| r.id == f.rule);
            let severity = index.map_or(Severity::Error, |i| contract.rules[i].severity);
            let (kind, lvl) = match &f.outcome {
                Outcome::Violation { .. } => ("fail", level(severity)),
                Outcome::Pass { .. } => ("pass", "none"),
                Outcome::Abstain {
                    reason: AbstainReason::ExceptedByContract | AbstainReason::NotAdopted,
                    ..
                } => ("notApplicable", "none"),
                Outcome::Abstain { .. } => ("open", "none"),
            };
            let mut r = json!({
                "ruleId": f.rule.as_str(),
                "kind": kind,
                "level": lvl,
                "message": {"text": message(f)},
                "locations": f.elements.first().map(|e| vec![location(scene, e)]).unwrap_or_default(),
                "properties": {"tastir": f}
            });
            if let Some(i) = index {
                r["ruleIndex"] = json!(i);
            }
            if f.elements.len() > 1 {
                r["relatedLocations"] = Value::Array(
                    f.elements[1..]
                        .iter()
                        .enumerate()
                        .map(|(k, e)| {
                            let mut l = location(scene, e);
                            l["id"] = json!(k + 1);
                            l
                        })
                        .collect(),
                );
            }
            r
        })
        .collect();
    let notifications: Vec<Value> = notes
        .iter()
        .map(|n| json!({"level": "warning", "message": {"text": format!("{} ({})", n.message, n.path)}, "descriptor": {"id": n.code}}))
        .collect();
    let mut run = json!({
        "tool": {"driver": {
            "name": crate::check::ENGINE_NAME,
            "version": findings.engine.version,
            "rules": rules
        }},
        "invocations": [{"executionSuccessful": true, "toolExecutionNotifications": notifications}],
        "results": results,
        "properties": {"tastir": {"scene": findings.scene, "contract": findings.contract, "summary": findings.summary}}
    });
    if let Some(uri) = &scene.source.uri {
        let mut artifact = json!({"location": {"uri": uri_reference(uri)}});
        if let Some(sha) = &scene.source.sha256 {
            artifact["hashes"] = json!({"sha-256": sha});
        }
        run["artifacts"] = json!([artifact]);
    }
    json!({"$schema": SARIF_SCHEMA, "version": "2.1.0", "runs": [run]})
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MR, PR.1: a source that is a description, a path with a space, an Arabic name.
    #[test]
    fn artifact_uris_are_uri_references() {
        assert_eq!(
            uri_reference("file:///a/b.html?x=1#y"),
            "file:///a/b.html?x=1#y"
        );
        assert_eq!(
            uri_reference("examples/research/drift.html"),
            "examples/research/drift.html"
        );
        assert_eq!(
            uri_reference("conformance/generate.py: constructed page `asym-ar-clean`"),
            "conformance/generate.py:%20constructed%20page%20%60asym-ar-clean%60"
        );
        assert_eq!(uri_reference("a\\b 100%.html"), "a%5Cb%20100%25.html");
        assert_eq!(uri_reference("x%20y"), "x%20y");
        assert_eq!(uri_reference("page[1].html"), "page%5B1%5D.html");
        assert_eq!(uri_reference("صفحة.html"), "%D8%B5%D9%81%D8%AD%D8%A9.html");
    }
}
