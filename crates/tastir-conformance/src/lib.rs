//! The conformance-suite protocol (`conformance/README.md`) over the Tastir core.
//!
//! One JSON request in, one JSON response out. The core never reads files, so neither does this
//! crate: a [`FontSource`] supplied by the surface turns the repository-relative font path of a
//! case into bytes (the CLI reads the file; the wasm host is handed the bytes by its runner).
//! Native and wasm32 builds run this same code, so their responses can be compared byte for byte.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Map, Value, json};
use tastir_core::common::{Point, Rect};
use tastir_core::text::TextRange;
use tastir_core::typeset::{
    Font, GlyphInk, LineRequest, run_ink, script_ink_stats, shape_text, typeset_line,
};

/// The kinds this implementation answers.
pub const KINDS: &[&str] = &[
    "check",
    "fragment-scene",
    "glyph-bounds",
    "ink-prediction",
    "mark-split",
    "measure-text",
    "outline-moments",
    "plan",
    "script-ink",
];

/// The methods whose verdicts a `plan` case compares: the typographic methods of phase PP.2
/// (ADR-0017) with the minimum of the harmonized size (ADR-0017 §8), and the geometric ones of
/// phase PP.3 with the checks that read their grid and rhythm (ADR-0018). Feasibility items decided by another method are left out of the projection.
pub const PLAN_METHODS: &[&str] = &[
    tastir_core::plan::TYPE_SCALE_ROLE_SIZE,
    tastir_core::plan::LINE_HEIGHT_SAFE,
    tastir_core::plan::HARMONIZATION_INK,
    tastir_core::plan::MIN_FONT_SIZE_HARMONIZED,
    tastir_core::plan::LINE_LENGTH,
    tastir_core::plan::LINE_COUNT,
    tastir_core::plan::GRID_SOLVE,
    tastir_core::plan::GRID_ADDS_UP,
    tastir_core::plan::INTEGER_GRID_DECLARED,
    tastir_core::plan::SPACING_FROM_BASE,
    tastir_core::plan::RHYTHM_MULTIPLE_DECLARED,
];

/// The kinds of unplanned values a `plan` case compares: everything but the rules.
pub const PLAN_UNPLANNED_KINDS: &[&str] = &[
    "token",
    "scale",
    "harmonization",
    "spacing",
    "rhythm",
    "grid",
];

/// The output of a `plan` case, projected from a plan report (as JSON): the font size, harmonized
/// size and line height tokens (`[value, unit]`), the harmonization factor, the facts of every derivation that
/// has some, the feasibility items of [`PLAN_METHODS`] and the unplanned values of
/// [`PLAN_UNPLANNED_KINDS`] (each `[constraint, subject, status, reason, value, limit]` and
/// `[kind, id, reason, method]`), then the geometry: each grid by its id (`[unit, container,
/// columns, column width, gutter, margin-start, margin-end, method]`), the spacing scale
/// (`[unit, base, multiples, method]`) and the rhythm (`[unit, step, origin, method]`), `method`
/// being that of the value's derivation. The numbers are the report's own, so a surface that
/// projects the same report writes the same bytes.
pub fn plan_output(report: &Value) -> Value {
    let null = Value::Null;
    let contract = &report["contract"];
    let mut tokens = Map::new();
    if let Some(map) = contract["tokens"].as_object() {
        for (path, t) in map {
            let typographic = path.starts_with("font.size.")
                || path.starts_with("font.harmonized-size.")
                || path.starts_with("line-height.");
            if typographic && t["$type"] == "dimension" {
                tokens.insert(
                    path.clone(),
                    json!([t["$value"]["value"], t["$value"]["unit"]]),
                );
            }
        }
    }
    let harmonization = contract["system"]["harmonizations"]
        .get(0)
        .map_or(Value::Null, |h| h["factor"].clone());
    let mut facts = Map::new();
    for d in contract["derivations"].as_array().into_iter().flatten() {
        let list = d["facts"].as_array().into_iter().flatten();
        let named: Map<String, Value> = list
            .map(|f| {
                (
                    f["name"].as_str().unwrap_or("").to_owned(),
                    f["value"].clone(),
                )
            })
            .collect();
        if !named.is_empty() {
            facts.insert(
                d["id"].as_str().unwrap_or("").to_owned(),
                Value::Object(named),
            );
        }
    }
    let quantity = |q: &Value| {
        if q.is_null() {
            Value::Null
        } else {
            json!([q["value"], q["unit"]])
        }
    };
    let feasibility: Vec<Value> = report["feasibility"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| PLAN_METHODS.contains(&f["method"].as_str().unwrap_or("")))
        .map(|f| {
            json!([
                f["constraint"],
                f.get("subject").unwrap_or(&null),
                f["status"],
                f.get("reason").unwrap_or(&null),
                quantity(f.get("value").unwrap_or(&null)),
                quantity(f.get("limit").unwrap_or(&null)),
            ])
        })
        .collect();
    let unplanned: Vec<Value> = report["unplanned"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|u| PLAN_UNPLANNED_KINDS.contains(&u["kind"].as_str().unwrap_or("")))
        .map(|u| {
            json!([
                u["kind"],
                u["id"],
                u["reason"],
                u.get("method").unwrap_or(&null)
            ])
        })
        .collect();
    let method = |primitive: &Value| {
        let id = &primitive["provenance"]["derivation"];
        contract["derivations"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|d| &d["id"] == id)
            .map_or(Value::Null, |d| d["method"].clone())
    };
    let mut grids = Map::new();
    for g in contract["system"]["grids"].as_array().into_iter().flatten() {
        grids.insert(
            g["id"].as_str().unwrap_or("").to_owned(),
            json!([
                g["unit"],
                g["container_inline_size"],
                g["columns"],
                g["column_width"],
                g["gutter"],
                g["margin_inline_start"],
                g["margin_inline_end"],
                method(g),
            ]),
        );
    }
    let spacing = contract["system"]["spacing"]
        .get(0)
        .map_or(Value::Null, |s| {
            json!([s["unit"], s["base"], s["multiples"], method(s)])
        });
    let rhythm = contract["system"]["rhythms"]
        .get(0)
        .map_or(Value::Null, |r| {
            json!([r["unit"], r["step"], r["origin"], method(r)])
        });
    json!({
        "tokens": tokens,
        "harmonization": harmonization,
        "facts": facts,
        "feasibility": feasibility,
        "unplanned": unplanned,
        "grids": grids,
        "spacing": spacing,
        "rhythm": rhythm,
    })
}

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
            "outline-moments" => tastir_core::geom::segments::outline_moments_output(input)
                .map(Reply::Output)
                .map_err(|e| e.to_string()),
            // A contract on a scene (P2.1): no font either.
            "check" => check(input),
            // An intent planned under a profile (PP.2), with the fonts its intent names.
            "plan" => self.plan(input),
            // A probe fragment converted into a scene (L1), with the one font the case gives.
            "fragment-scene" => self.fragment_scene(input),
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

impl<S: FontSource> Implementation<S> {
    /// `plan`: the intent planned under the profile, with the fonts the intent names by `file`
    /// (repository-relative, like every font path of the suite; a declared SHA-256 must match),
    /// projected by [`plan_output`].
    fn plan(&mut self, input: &Value) -> Outcome {
        let intent: tastir_core::intent::Intent =
            serde_json::from_value(field(input, "intent")?.clone())
                .map_err(|e| format!("intent: {e}"))?;
        let profile: tastir_core::profile::Profile =
            serde_json::from_value(field(input, "profile")?.clone())
                .map_err(|e| format!("profile: {e}"))?;
        let mut fonts = tastir_core::plan::FontSet::new();
        for f in &intent.fonts {
            let Some(file) = &f.file else { continue };
            let bytes = self.source.font_bytes(file)?;
            let actual = tastir_core::typeset::sha256_hex(&bytes);
            if let Some(declared) = &f.sha256
                && declared != &actual
            {
                return Err(format!(
                    "font `{}` ({file}): the file's SHA-256 is {actual}, the intent declares {declared}",
                    f.id
                ));
            }
            let font = Font::from_bytes(bytes).map_err(|e| format!("{file}: {e}"))?;
            let font = if f.variations.is_empty() {
                font
            } else {
                font.with_variations(&f.variations)
                    .map_err(|e| format!("{file}: {e}"))?
            };
            fonts.insert(f.id.clone(), font);
        }
        // The intent arrives as a parsed object, with no original bytes: no digest (and the
        // projection does not carry the contract's `intent`).
        let report =
            tastir_core::plan::plan(&intent, &profile, &fonts, None).map_err(|e| e.to_string())?;
        let value = serde_json::to_value(&report).map_err(|e| e.to_string())?;
        Ok(Reply::Output(plan_output(&value)))
    }
}

/// A rectangle of the scene (`{x0, y0, x1, y1}`) as `[x0, y0, x1, y1]`.
fn corners(r: &Value) -> Value {
    json!([r["x0"], r["y0"], r["x1"], r["y1"]])
}

/// A measured geometry of the scene: its rectangle, `{"unknown": reason}`, or null when absent.
fn measured_rect(g: &Value) -> Value {
    if g.is_null() {
        Value::Null
    } else if let Some(reason) = g.get("unknown") {
        json!({"unknown": reason})
    } else if let Some(rect) = g.get("rect") {
        corners(rect)
    } else {
        corners(g)
    }
}

/// The output of a `fragment-scene` case, projected from a scene (as JSON):
/// - `faces`: `[id, loaded]` for every face, `loaded` when the core read its bytes (the face
///   carries metrics measured from its glyphs);
/// - `elements`: `[id, ink, control, runs]` for every element with text, the ink and control
///   boxes as `[x0, y0, x1, y1]` (CSS px), `{"unknown": reason}` or null, and each run as
///   `[start, end, script, direction, face, line, origin_x, origin_y, ink, glyph ids]`.
///
/// The numbers are the scene's own, so a surface that projects the same scene writes the same
/// bytes.
pub fn fragment_scene_output(scene: &Value) -> Value {
    let faces: Vec<Value> = scene["fonts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| json!([f["id"], f.get("measured_metrics").is_some()]))
        .collect();
    let elements: Vec<Value> = scene["elements"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e.get("text").is_some_and(|t| !t.is_null()))
        .map(|e| {
            let runs: Vec<Value> = e["text"]["runs"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|r| {
                    let glyphs: Vec<Value> = r["shaping"]["glyphs"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|g| g["glyph_id"].clone())
                        .collect();
                    json!([
                        r["range"]["start"],
                        r["range"]["end"],
                        r["script"],
                        r["direction"],
                        r["font"],
                        r["line"],
                        r["origin"]["x"],
                        r["origin"]["y"],
                        measured_rect(&r["ink"]),
                        glyphs,
                    ])
                })
                .collect();
            json!([
                e["id"],
                measured_rect(&e["geometry"]["ink"]),
                measured_rect(&e["geometry"]["control"]),
                runs,
            ])
        })
        .collect();
    json!({"faces": faces, "elements": elements})
}

impl<S: FontSource> Implementation<S> {
    /// `fragment-scene`: a probe fragment converted into a scene by the core
    /// (`tastir_core::fragment`). The case may give one font (`font`, a path): every face whose
    /// SHA-256 (as the probe recorded it) is that file's takes its bytes, and every other face is
    /// unavailable, as when the file is missing. Projected by [`fragment_scene_output`].
    fn fragment_scene(&mut self, input: &Value) -> Outcome {
        let fragment = field(input, "fragment")?;
        let given = match input.get("font") {
            None => None,
            Some(f) => {
                let path = f.as_str().ok_or("`font` is not a string")?;
                let bytes = self.source.font_bytes(path)?;
                Some((tastir_core::typeset::sha256_hex(&bytes), bytes))
            }
        };
        let converted = tastir_core::fragment::scene_from_fragment(fragment, &mut |face| {
            let sha = tastir_core::fragment::face_fingerprint(face)?;
            match &given {
                Some((s, bytes)) if s == sha => Ok(bytes.clone()),
                _ => Err(format!("no font with SHA-256 {sha} was given")),
            }
        })?;
        let scene = serde_json::to_value(&converted.scene).map_err(|e| e.to_string())?;
        Ok(Reply::Output(fragment_scene_output(&scene)))
    }
}

/// `check`: the contract on the scene, as `{findings: [{rule, element, status}]}`. A finding is
/// keyed by its subject, the first of its elements (for `spacing`, the later member of the pair).
fn check(input: &Value) -> Outcome {
    let scene: tastir_core::scene::Scene = serde_json::from_value(field(input, "scene")?.clone())
        .map_err(|e| format!("scene: {e}"))?;
    let contract: tastir_core::contract::Contract =
        serde_json::from_value(field(input, "contract")?.clone())
            .map_err(|e| format!("contract: {e}"))?;
    let checked = tastir_core::check::check(&scene, &contract).map_err(|e| e.to_string())?;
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
