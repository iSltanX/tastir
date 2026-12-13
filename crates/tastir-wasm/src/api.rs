//! The tools of the surfaces (`validate`, `check`, `verify`, `plan`, `measure`, `measure-text`,
//! `truncate`) for a wasm32 host, as one function from a JSON request to the text the tool prints.
//!
//! A thin layer over `tastir-surface`, the code the command line, the MCP server and the Python
//! binding also call, so that the package `@tastir/core` answers as they do. It mirrors the Python
//! binding (`crates/tastir-py`) call by call; the one difference is where font bytes come from: the
//! host hands them over beforehand ([`HostFonts`]), because the module reads no file. `measure`
//! finds the fonts of a probe fragment among them by the SHA-256 of their bytes, whatever name
//! they were given.
//!
//! A request is `{"op": <tool>, ...}`; documents travel as their JSON text, so that the digests the
//! reports record are those of the bytes the caller holds.

use serde_json::{Map, Value, json};
use tastir_conformance::{FontSource, Implementation};
use tastir_surface::budget;
use tastir_surface::check::{Format, Source};

use crate::HostFonts;

fn text<'a>(request: &'a Value, name: &str) -> Result<&'a str, String> {
    request
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("`{name}` is a string"))
}

/// An option that may be left out (or null). One that is present with the wrong type is an error,
/// never the default: a verdict must not rest on an option the caller did not give.
fn option<'a>(request: &'a Value, name: &str) -> Option<&'a Value> {
    request.get(name).filter(|v| !v.is_null())
}

fn strings<'a>(request: &'a Value, name: &str) -> Result<Vec<&'a str>, String> {
    let Some(v) = option(request, name) else {
        return Ok(Vec::new());
    };
    v.as_array()
        .and_then(|list| list.iter().map(Value::as_str).collect())
        .ok_or_else(|| format!("`{name}` is a list of strings"))
}

fn flag(request: &Value, name: &str) -> Result<bool, String> {
    match option(request, name) {
        None => Ok(false),
        Some(v) => v
            .as_bool()
            .ok_or_else(|| format!("`{name}` must be true or false")),
    }
}

fn max_bytes(request: &Value) -> Result<usize, String> {
    match option(request, "max_bytes") {
        None => Ok(0),
        // A budget beyond what wasm32 can address cuts nothing, as it does natively.
        Some(v) => v
            .as_u64()
            .map(|n| usize::try_from(n).unwrap_or(usize::MAX))
            .ok_or_else(|| "`max_bytes` is a whole number of bytes, 0 for none".to_owned()),
    }
}

/// Answer one request: the text the tool prints, or the reason it could not answer.
pub fn call(imp: &mut Implementation<HostFonts>, request: &str) -> Result<String, String> {
    let request: Value =
        serde_json::from_str(request).map_err(|e| format!("request is not JSON: {e}"))?;
    match text(&request, "op")? {
        "version" => Ok(tastir_surface::VERSION.to_owned()),
        "validate" => {
            let report = tastir_surface::validate::report(text(&request, "document")?);
            Ok(serde_json::to_string_pretty(&report).expect("a report serialises") + "\n")
        }
        "check" => check(&request),
        "verify" => verify(&request),
        "plan" => plan(imp, &request),
        "measure" => measure(imp, &request),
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
    let format = match option(request, "format") {
        None => Format::Json,
        Some(v) => v
            .as_str()
            .and_then(Format::parse)
            .ok_or("format is json or sarif")?,
    };
    let mut tokens = Vec::new();
    for (i, t) in strings(request, "tokens")?.into_iter().enumerate() {
        let value: Value = serde_json::from_str(t).map_err(|e| format!("tokens[{i}]: {e}"))?;
        tokens.push((format!("tokens[{i}]"), value));
    }
    let run = tastir_surface::check::run(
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
        tastir_surface::check::render(&run, format),
        max_bytes(request)?,
    ))
}

fn verify(request: &Value) -> Result<String, String> {
    let before = tastir_surface::check::read_scene("before", text(request, "before")?)?;
    let after = tastir_surface::check::read_scene("after", text(request, "after")?)?;
    let objectives = match option(request, "objectives") {
        Some(v) => {
            let t = v.as_str().ok_or("`objectives` is a string")?;
            tastir_surface::verify::objectives_from_text(t)
                .map_err(|e| format!("objectives: {e}"))?
        }
        None => Vec::new(),
    };
    let targets = strings(request, "targets")?
        .into_iter()
        .map(|s| tastir_core::common::ElementId(s.to_owned()))
        .collect();
    let tolerance = match option(request, "tolerance") {
        Some(v) => Some(v.as_f64().ok_or("`tolerance` is a number of CSS px")?),
        None => None,
    };
    let v = tastir_surface::verify::diff(&before, &after, targets, objectives, tolerance)?;
    Ok(budget::finish(
        tastir_surface::verify::render(&v) + "\n",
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
    let read = tastir_surface::plan::read_intent("intent", intent)?;
    let (fonts, _notes) =
        tastir_surface::plan::load_fonts(&read, |file| imp.source_mut().font_bytes(file))?;
    let report = tastir_surface::plan::plan(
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
        tastir_surface::plan::render(&report),
        max_bytes(request)?,
    ))
}

/// A probe fragment to a scene (`tastir_surface::measure`), with the fonts of the host matched to
/// its faces by their SHA-256. A face whose font was not given is refused by name, unless
/// `allow_missing_fonts`. The answer is the scene as the command line prints it, or, with
/// `notes`, `{"notes": [...], "scene": <that text>}`.
fn measure(imp: &mut Implementation<HostFonts>, request: &Value) -> Result<String, String> {
    use tastir_surface::measure::{self as m, Missing};
    let fragment = m::read_fragment("fragment", text(request, "fragment")?)?;
    let missing = if flag(request, "allow_missing_fonts")? {
        Missing::Abstain
    } else {
        Missing::Refuse
    };
    let with_notes = flag(request, "notes")?;
    let budget = max_bytes(request)?;
    let converted = m::valid(m::convert_with_fonts(&fragment, imp.source_mut(), missing)?)?;
    let scene = m::render(&converted.scene, budget);
    if with_notes {
        Ok(json!({"notes": converted.notes, "scene": scene}).to_string())
    } else {
        Ok(scene)
    }
}

/// As `tastir_surface::fonts::measure_text`, over the fonts of the host.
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
    fn an_option_of_the_wrong_type_is_refused_not_ignored() {
        let scene = include_str!("../../../examples/research/clean.scene.json");
        for (option, value) in [
            ("tolerance", json!("5")),
            ("targets", json!("title")),
            ("objectives", json!([])),
            ("max_bytes", json!(-1)),
        ] {
            let mut request = json!({"op": "verify", "before": scene, "after": scene});
            request[option] = value;
            let e = call(&mut imp(), &request.to_string()).unwrap_err();
            assert!(e.contains(option), "{option}: {e}");
        }
        let large =
            json!({"op": "verify", "before": scene, "after": scene, "max_bytes": 1u64 << 53});
        assert!(call(&mut imp(), &large.to_string()).is_ok());
    }

    const PLEX_AR: &str = "../../conformance/fonts/IBMPlexSansArabic-Regular.otf";

    /// «حفظ» in Plex Arabic at 14px, as the probe reports it.
    fn fragment() -> Value {
        let bytes = std::fs::read(PLEX_AR).unwrap();
        let cluster = |a: u32, x0: f64, x1: f64| {
            json!({"range": {"start": a, "end": a + 1, "unit": "codepoint"},
                   "rect": {"x0": x0, "y0": 27.5, "x1": x1, "y1": 48.5}, "line": 0})
        };
        json!({
            "format": "tastir.probe-fragment/0.1",
            "source": {"uri": "file:///page.html", "sha256": "00"},
            "adapter": {"name": "tastir-probe", "version": "0.1.0", "engine": "Chromium"},
            "page": {"viewport": {"extent": {"x0": 0, "y0": 0, "x1": 200, "y1": 100}},
                     "device_pixel_ratio": 1, "direction": "rtl"},
            "frames": [{"id": "page", "parent": null, "unit": "css-px", "y_axis": "down",
                        "direction": "rtl", "transform": [1, 0, 0, 1, 0, 0]}],
            "fonts": [{"id": "font-0", "family": "IBM Plex Sans Arabic", "weight": 400, "variations": {},
                       "file": {"kind": "web", "uri": "file:///plex.otf"},
                       "sha256": tastir_core::typeset::sha256_hex(&bytes),
                       "units_per_em": 1000, "bytes_path": "plex.otf"}],
            "elements": [{
                "id": "#save", "anchor": {"kind": "css-selector", "selector": "#save", "unique": true},
                "tag": "span", "kind": "text", "parent": null, "frame": "page", "paint_order": 1,
                "direction": "rtl", "language": "ar",
                "geometry": {"layout": {"rect": {"x0": 34, "y0": 27.5, "x1": 60.09375, "y1": 48.5}, "source": "adapter"}},
                "clip": null, "paint": {"color": "rgb(0, 0, 0)", "background": null, "opacity": 1},
                "computed": {"font-size": "14px", "direction": "rtl"},
                "text": {"content": "حفظ", "nodes": [{
                    "range": {"start": 0, "end": 3, "unit": "codepoint"}, "font": "font-0",
                    "lines": [{"range": {"start": 0, "end": 3, "unit": "codepoint"},
                               "box": {"x0": 34, "y0": 27.5, "x1": 60.09375, "y1": 48.5}, "baseline": 42.5}],
                    "clusters": [cluster(0, 51.203125, 60.09375), cluster(1, 45.015625, 51.21875),
                                 cluster(2, 34.0, 45.03125)]
                }]}
            }],
            "diagnostics": {"warnings": ["a warning"]}
        })
    }

    #[test]
    fn measure_finds_the_fonts_by_fingerprint_whatever_their_name() {
        let f = fragment().to_string();
        let request = json!({"op": "measure", "fragment": f});
        // Not given: refused, by name.
        let e = call(&mut imp(), &request.to_string()).unwrap_err();
        assert!(
            e.starts_with("fonts not given: font-0 \"IBM Plex Sans Arabic\""),
            "{e}"
        );
        // Allowed: the ink abstains.
        let mut allowed = request.clone();
        allowed["allow_missing_fonts"] = json!(true);
        let out = call(&mut imp(), &allowed.to_string()).unwrap();
        assert!(out.contains("font-file-unavailable"), "{out}");
        // Given under any name: the scene the shared conversion writes with those bytes.
        let mut i = imp();
        i.source_mut()
            .insert("anything.otf".into(), std::fs::read(PLEX_AR).unwrap());
        let out = call(&mut i, &request.to_string()).unwrap();
        let mut given = tastir_surface::measure::GivenFonts::new();
        given.add(std::fs::read(PLEX_AR).unwrap());
        let expected = tastir_surface::measure::convert_with_fonts(
            &fragment(),
            &given,
            tastir_surface::measure::Missing::Refuse,
        )
        .unwrap();
        assert_eq!(out, tastir_surface::measure::scene_text(&expected.scene));
        // With its notes.
        let mut noted = request.clone();
        noted["notes"] = json!(true);
        let v: Value = serde_json::from_str(&call(&mut i, &noted.to_string()).unwrap()).unwrap();
        assert_eq!(v["scene"], out);
        assert_eq!(v["notes"], json!(["probe: a warning"]));
        // Replacing a name's bytes forgets the old fingerprint.
        i.source_mut()
            .insert("anything.otf".into(), b"not a font".to_vec());
        assert!(call(&mut i, &request.to_string()).is_err());
        // An option of the wrong type is refused.
        let mut wrong = request;
        wrong["allow_missing_fonts"] = json!("yes");
        assert_eq!(
            call(&mut i, &wrong.to_string()).unwrap_err(),
            "`allow_missing_fonts` must be true or false"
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
