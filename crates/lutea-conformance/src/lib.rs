//! The conformance-suite protocol (`conformance/README.md`) over the Lutea core.
//!
//! One JSON request in, one JSON response out. The core never reads files, so neither does this
//! crate: a [`FontSource`] supplied by the surface turns the repository-relative font path of a
//! case into bytes (the CLI reads the file; the wasm host is handed the bytes by its runner).
//! Native and wasm32 builds run this same code, so their responses can be compared byte for byte.

use std::collections::{BTreeMap, HashMap};

use lutea_core::common::{Point, Rect};
use lutea_core::text::TextRange;
use lutea_core::typeset::{
    Font, GlyphInk, LineRequest, run_ink, script_ink_stats, shape_text, typeset_line,
};
use serde_json::{Map, Value, json};

/// The kinds this implementation answers.
pub const KINDS: &[&str] = &[
    "check",
    "glyph-bounds",
    "ink-prediction",
    "mark-split",
    "measure-text",
    "outline-moments",
    "script-ink",
];

/// Where font bytes come from.
pub trait FontSource {
    /// The bytes of the font at `path` (repository-relative, as written in the case).
    fn font_bytes(&mut self, path: &str) -> Result<Vec<u8>, String>;
}

/// A protocol endpoint with its font cache.
pub struct Implementation<S> {
    source: S,
    fonts: HashMap<String, Font>,
    instances: HashMap<(String, String), Font>,
}

enum Reply {
    Output(Value),
    Unsupported(String),
}

type Outcome = Result<Reply, String>;

fn rect(r: Option<Rect>) -> Value {
    r.map_or(Value::Null, |r| json!([r.x0, r.y0, r.x1, r.y1]))
}

fn field<'a>(input: &'a Value, name: &str) -> Result<&'a Value, String> {
    input
        .get(name)
        .ok_or_else(|| format!("input has no `{name}`"))
}

fn str_field<'a>(input: &'a Value, name: &str) -> Result<&'a str, String> {
    field(input, name)?
        .as_str()
        .ok_or_else(|| format!("`{name}` is not a string"))
}

fn num_field(input: &Value, name: &str) -> Result<f64, String> {
    field(input, name)?
        .as_f64()
        .ok_or_else(|| format!("`{name}` is not a number"))
}

impl<S: FontSource> Implementation<S> {
    /// A new endpoint reading fonts through `source`.
    pub fn new(source: S) -> Self {
        Implementation {
            source,
            fonts: HashMap::new(),
            instances: HashMap::new(),
        }
    }

    /// The font source, to hand it more fonts.
    pub fn source_mut(&mut self) -> &mut S {
        &mut self.source
    }

    /// Drop the fonts parsed from `path` (every location), so that new bytes given for the same
    /// path are read again.
    pub fn forget_font(&mut self, path: &str) {
        self.fonts.remove(path);
        self.instances.retain(|(p, _), _| p != path);
    }

    /// Answer one request line with one response line (no trailing newline). A line that is not
    /// JSON gets an `error` response without an id.
    pub fn handle_line(&mut self, line: &str) -> String {
        let response = match serde_json::from_str::<Value>(line) {
            Ok(request) => self.handle(&request),
            Err(e) => json!({"error": format!("request is not JSON: {e}")}),
        };
        response.to_string()
    }

    /// Answer one request.
    pub fn handle(&mut self, request: &Value) -> Value {
        let kind = request.get("kind").and_then(Value::as_str).unwrap_or("");
        if kind == "capabilities" {
            return json!({"kinds": KINDS});
        }
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let null = Value::Null;
        let input = request.get("input").unwrap_or(&null);
        let outcome = match kind {
            "measure-text" => self.measure_text(input),
            "ink-prediction" => self.ink_prediction(input),
            "glyph-bounds" => self.glyph_bounds(input),
            "mark-split" => self.mark_split(input),
            "script-ink" => self.script_ink(input),
            // Green moments of an explicit path (P1.3): no font, so no font source either.
            "outline-moments" => lutea_core::geom::segments::outline_moments_output(input)
                .map(Reply::Output)
                .map_err(|e| e.to_string()),
            // A contract on a scene (P2.1): no font either.
            "check" => check(input),
            other => Ok(Reply::Unsupported(format!("kind `{other}`"))),
        };
        match outcome {
            Ok(Reply::Output(output)) => json!({"id": id, "output": output}),
            Ok(Reply::Unsupported(reason)) => json!({"id": id, "unsupported": reason}),
            Err(message) => json!({"id": id, "error": message}),
        }
    }

    /// The font of a case at the case's variation location (`variations`, user space).
    fn font(&mut self, input: &Value) -> Result<Font, String> {
        let path = str_field(input, "font")?.to_owned();
        let mut variations = BTreeMap::new();
        if let Some(v) = input.get("variations") {
            let obj = v
                .as_object()
                .ok_or("`variations` is not an object of axis tag to number")?;
            for (tag, value) in obj {
                let value = value
                    .as_f64()
                    .ok_or_else(|| format!("variation `{tag}` is not a number"))?;
                variations.insert(tag.clone(), value);
            }
        }
        if !self.fonts.contains_key(&path) {
            let bytes = self.source.font_bytes(&path)?;
            let font = Font::from_bytes(bytes).map_err(|e| format!("{path}: {e}"))?;
            self.fonts.insert(path.clone(), font);
        }
        let base = &self.fonts[&path];
        if variations.is_empty() {
            return Ok(base.clone());
        }
        let key = (
            path.clone(),
            serde_json::to_string(&variations).unwrap_or_default(),
        );
        if let Some(f) = self.instances.get(&key) {
            return Ok(f.clone());
        }
        let font = base
            .with_variations(&variations)
            .map_err(|e| format!("{path}: {e}"))?;
        self.instances.insert(key, font.clone());
        Ok(font)
    }

    /// `measure-text`: the D1 configuration (one buffer, script and direction guessed).
    fn measure_text(&mut self, input: &Value) -> Outcome {
        let font = self.font(input)?;
        let text = str_field(input, "text")?;
        let run = shape_text(&font, text).map_err(|e| e.to_string())?;
        let ink = run_ink(&font, &run.glyphs);
        let glyphs: Vec<Value> = run
            .glyphs
            .iter()
            .map(|g| {
                json!([
                    g.glyph_id,
                    g.cluster,
                    g.x_advance,
                    g.y_advance,
                    g.x_offset,
                    g.y_offset
                ])
            })
            .collect();
        Ok(Reply::Output(json!({
            "glyphs": glyphs,
            "advance": run.advance,
            "ink": rect(ink.ink),
            "control": rect(ink.control),
        })))
    }

    /// `ink-prediction`: the product path, [`typeset_line`] on the whole text as one line.
    fn ink_prediction(&mut self, input: &Value) -> Outcome {
        let font = self.font(input)?;
        let text = str_field(input, "text")?;
        let upem = num_field(input, "units_per_em")?;
        if upem != f64::from(font.units_per_em()) {
            return Err(format!(
                "units_per_em {upem} differs from the font's {}",
                font.units_per_em()
            ));
        }
        let origin = field(input, "origin")?;
        let origin = Point {
            x: num_field(origin, "x")?,
            y: num_field(origin, "y")?,
        };
        let n = text.chars().count() as u32;
        let line = typeset_line(
            &font,
            &LineRequest {
                text,
                line: TextRange::codepoints(0, n),
                base_direction: None,
                language: None,
                font_size: num_field(input, "font_size")?,
                origin,
            },
        )
        .map_err(|e| e.to_string())?;
        Ok(Reply::Output(json!({"ink": rect(line.ink)})))
    }

    /// `glyph-bounds`: ink and control box of one glyph at its own origin.
    fn glyph_bounds(&mut self, input: &Value) -> Outcome {
        let font = self.font(input)?;
        let gid = field(input, "glyph_id")?
            .as_u64()
            .and_then(|g| u32::try_from(g).ok())
            .ok_or("`glyph_id` is not a glyph id")?;
        let out = match font.glyph_ink(gid) {
            GlyphInk::Bounds { ink, control } => {
                json!({"ink": rect(Some(ink)), "control": rect(Some(control))})
            }
            GlyphInk::Empty | GlyphInk::Missing => json!({"ink": null, "control": null}),
        };
        Ok(Reply::Output(out))
    }

    /// `mark-split`: ink of base glyphs and of marks (GDEF class 3), D1 shaping configuration.
    fn mark_split(&mut self, input: &Value) -> Outcome {
        let font = self.font(input)?;
        let text = str_field(input, "text")?;
        let run = shape_text(&font, text).map_err(|e| e.to_string())?;
        let ink = run_ink(&font, &run.glyphs);
        if !ink.marks_classified {
            return Err("the font has no GDEF glyph classes: marks cannot be told apart".into());
        }
        Ok(Reply::Output(json!({
            "base_ink": rect(ink.base_ink),
            "marks_ink": rect(ink.marks_ink),
        })))
    }

    /// `script-ink`: ink statistics of a corpus and the measured metrics of the font.
    fn script_ink(&mut self, input: &Value) -> Outcome {
        let font = self.font(input)?;
        let texts: Vec<&str> = field(input, "texts")?
            .as_array()
            .ok_or("`texts` is not an array")?
            .iter()
            .map(|t| t.as_str().ok_or("a corpus text is not a string"))
            .collect::<Result<_, _>>()?;
        let stats = script_ink_stats(&font, &texts);
        let mut out = Map::new();
        out.insert(
            "ink_ascent".into(),
            stats.ink_ascent.map_or(Value::Null, |e| json!(e.value)),
        );
        out.insert(
            "ink_descent".into(),
            stats.ink_descent.map_or(Value::Null, |e| json!(e.value)),
        );
        out.insert(
            "arabic_body".into(),
            stats
                .arabic_body
                .map_or(Value::Null, |b| json!([b.bottom, b.top])),
        );
        out.insert("x_height".into(), json!(stats.x_height));
        out.insert("cap_height".into(), json!(stats.cap_height));
        Ok(Reply::Output(Value::Object(out)))
    }
}

/// `check`: the contract on the scene, as `{findings: [{rule, element, status}]}`. A finding is
/// keyed by its subject, the first of its elements (for `spacing`, the later member of the pair).
fn check(input: &Value) -> Outcome {
    let scene: lutea_core::scene::Scene = serde_json::from_value(field(input, "scene")?.clone())
        .map_err(|e| format!("scene: {e}"))?;
    let contract: lutea_core::contract::Contract =
        serde_json::from_value(field(input, "contract")?.clone())
            .map_err(|e| format!("contract: {e}"))?;
    let checked = lutea_core::check::check(&scene, &contract).map_err(|e| e.to_string())?;
    let findings: Vec<Value> = checked
        .findings
        .iter()
        .map(|f| {
            json!({
                "rule": f.rule.as_str(),
                "element": f.elements.first().map_or("", |e| e.as_str()),
                "status": f.outcome.status(),
            })
        })
        .collect();
    Ok(Reply::Output(json!({"findings": findings})))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoFonts;
    impl FontSource for NoFonts {
        fn font_bytes(&mut self, path: &str) -> Result<Vec<u8>, String> {
            Err(format!("no font {path}"))
        }
    }

    #[test]
    fn capabilities_and_a_malformed_check_is_an_error() {
        let mut imp = Implementation::new(NoFonts);
        let caps: Value =
            serde_json::from_str(&imp.handle_line(r#"{"kind":"capabilities"}"#)).unwrap();
        assert!(
            caps["kinds"]
                .as_array()
                .unwrap()
                .contains(&json!("measure-text"))
        );
        let r: Value =
            serde_json::from_str(&imp.handle_line(r#"{"id":"ck-x","kind":"check","input":{}}"#))
                .unwrap();
        assert_eq!(r["id"], "ck-x");
        assert_eq!(r["error"], "input has no `scene`");
    }

    #[test]
    fn a_missing_font_is_an_error_not_a_crash() {
        let mut imp = Implementation::new(NoFonts);
        let r: Value = serde_json::from_str(&imp.handle_line(
            r#"{"id":"mt-x","kind":"measure-text","input":{"font":"f.ttf","text":"a"}}"#,
        ))
        .unwrap();
        assert_eq!(r["error"], "no font f.ttf");
    }
}
