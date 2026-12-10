//! The tools of the surfaces (`validate`, `check`, `verify`, `plan`, `measure-text`, `truncate`)
//! for a wasm32 host, as one function from a JSON request to the text the tool prints.
//!
//! A thin layer over `lutea-surface`, the code the command line, the MCP server and the Python
//! binding also call, so that the package `@lutea/core` answers as they do. It mirrors the Python
//! binding (`crates/lutea-py`) call by call; the one difference is where font bytes come from: the
//! host hands them over beforehand ([`HostFonts`]), because the module reads no file.
//!
//! A request is `{"op": <tool>, ...}`; documents travel as their JSON text, so that the digests the
//! reports record are those of the bytes the caller holds.

use lutea_conformance::{FontSource, Implementation};
use lutea_surface::budget;
use lutea_surface::check::{Format, Source};
use serde_json::{Map, Value, json};

use crate::HostFonts;

fn text<'a>(request: &'a Value, name: &str) -> Result<&'a str, String> {
    request
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("`{name}` is a string"))
}

fn max_bytes(request: &Value) -> Result<usize, String> {
    match request.get("max_bytes") {
        None | Some(Value::Null) => Ok(0),
        Some(v) => v
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(|| "`max_bytes` is a whole number of bytes, 0 for none".to_owned()),
    }
}

/// Answer one request: the text the tool prints, or the reason it could not answer.
pub fn call(imp: &mut Implementation<HostFonts>, request: &str) -> Result<String, String> {
    let request: Value =
        serde_json::from_str(request).map_err(|e| format!("request is not JSON: {e}"))?;
    match text(&request, "op")? {
        "version" => Ok(lutea_surface::VERSION.to_owned()),
        "validate" => {
            let report = lutea_surface::validate::report(text(&request, "document")?);
            Ok(serde_json::to_string_pretty(&report).expect("a report serialises") + "\n")
        }
        "check" => check(&request),
        "verify" => verify(&request),
        "plan" => plan(imp, &request),
        "measure-text" => measure_text(imp, &request),
        "truncate" => {
            let value: Value = serde_json::from_str(text(&request, "document")?)
                .map_err(|e| format!("document: {e}"))?;
            let full = serde_json::to_string_pretty(&value).expect("a value serialises") + "\n";
            Ok(budget::finish(full, max_bytes(&request)?))
        }
        other => Err(format!("unknown op `{other}`")),
    }
}

fn check(request: &Value) -> Result<String, String> {
    let format = match request.get("format").and_then(Value::as_str) {
        None => Format::Json,
        Some(name) => Format::parse(name).ok_or("format is json or sarif")?,
    };
    let mut tokens = Vec::new();
    if let Some(list) = request.get("tokens").and_then(Value::as_array) {
        for (i, t) in list.iter().enumerate() {
            let t = t.as_str().ok_or("`tokens` is a list of strings")?;
            let value: Value = serde_json::from_str(t).map_err(|e| format!("tokens[{i}]: {e}"))?;
            tokens.push((format!("tokens[{i}]"), value));
        }
    }
    let run = lutea_surface::check::run(
        Source {
            label: "scene",
            uri: None,
            text: text(request, "scene")?,
        },
        Source {
            label: "contract",
            uri: None,
            text: text(request, "contract")?,
        },
        &tokens,
    )?;
    Ok(budget::finish(
        lutea_surface::check::render(&run, format),
        max_bytes(request)?,
    ))
}

fn verify(request: &Value) -> Result<String, String> {
    let before = lutea_surface::check::read_scene("before", text(request, "before")?)?;
    let after = lutea_surface::check::read_scene("after", text(request, "after")?)?;
    let objectives = match request.get("objectives").and_then(Value::as_str) {
        Some(t) => serde_json::from_str(t).map_err(|e| format!("objectives: {e}"))?,
        None => Vec::new(),
    };
    let targets = match request.get("targets").and_then(Value::as_array) {
        Some(list) => list
            .iter()
            .map(|t| {
                t.as_str()
                    .map(|s| lutea_core::common::ElementId(s.to_owned()))
                    .ok_or("`targets` is a list of element ids")
            })
            .collect::<Result<Vec<_>, _>>()?,
        None => Vec::new(),
    };
    let tolerance = request.get("tolerance").and_then(Value::as_f64);
    let v = lutea_surface::verify::diff(&before, &after, targets, objectives, tolerance)?;
    Ok(budget::finish(
        lutea_surface::verify::render(&v) + "\n",
        max_bytes(request)?,
    ))
}

fn plan(imp: &mut Implementation<HostFonts>, request: &Value) -> Result<String, String> {
    let intent = text(request, "intent")?;
    let profile = text(request, "profile")?;
    let intent_original = request
        .get("intent_original")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let read = lutea_surface::plan::read_intent("intent", intent)?;
    let (fonts, _notes) =
        lutea_surface::plan::load_fonts(&read, |file| imp.source_mut().font_bytes(file))?;
    let report = lutea_surface::plan::plan(
        Source {
            label: "intent",
            uri: None,
            text: intent,
        },
        Source {
            label: "profile",
            uri: None,
            text: profile,
        },
        &fonts,
        intent_original,
    )?;
    Ok(budget::finish(
        lutea_surface::plan::render(&report),
        max_bytes(request)?,
    ))
}

/// As `lutea_surface::fonts::measure_text`, over the fonts of the host.
fn measure_text(imp: &mut Implementation<HostFonts>, request: &Value) -> Result<String, String> {
    let mut input = Map::new();
    input.insert("font".into(), json!(text(request, "font")?));
    input.insert("text".into(), json!(text(request, "text")?));
    if let Some(v) = request.get("variations").filter(|v| !v.is_null()) {
        input.insert("variations".into(), v.clone());
    }
    let response =
        imp.handle(&json!({"id": "measure_text", "kind": "measure-text", "input": input}));
    match response.get("output") {
        Some(output) => Ok(output.to_string()),
        None => Err(response
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("the engine gave no answer")
            .to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn imp() -> Implementation<HostFonts> {
        Implementation::new(HostFonts::default())
    }

    #[test]
    fn a_text_that_is_not_a_document_is_reported_not_refused() {
        let out = call(&mut imp(), r#"{"op":"validate","document":"{}"}"#).unwrap();
        assert!(out.contains("\"valid\": false"), "{out}");
    }

    #[test]
    fn an_unknown_op_and_a_missing_field_are_errors() {
        assert!(call(&mut imp(), r#"{"op":"paint"}"#).is_err());
        assert_eq!(
            call(&mut imp(), r#"{"op":"check"}"#).unwrap_err(),
            "`scene` is a string"
        );
    }

    #[test]
    fn a_font_the_host_did_not_give_is_an_error() {
        let e = call(
            &mut imp(),
            r#"{"op":"measure-text","font":"f.ttf","text":"ا"}"#,
        )
        .unwrap_err();
        assert!(e.contains("f.ttf"), "{e}");
    }
}
