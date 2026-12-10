//! Fonts from files, for the surfaces that name a font by a path: the conformance protocol
//! (`tastir conformance-impl`, the MCP conformance tool, the Python binding) and `measure_text`.

use serde_json::{Map, Value, json};

/// Fonts read from files, by the path a request gives (relative to the working directory, which
/// the conformance runner sets to the repository root). The only place a surface's font input
/// touches the file system: the core and the protocol take bytes.
pub struct FileFonts;

impl tastir_conformance::FontSource for FileFonts {
    fn font_bytes(&mut self, path: &str) -> Result<Vec<u8>, String> {
        std::fs::read(path).map_err(|e| format!("{path}: {e}"))
    }
}

/// The conformance-protocol endpoint over fonts read from files.
pub type Conformance = tastir_conformance::Implementation<FileFonts>;

/// A new conformance endpoint.
pub fn conformance() -> Conformance {
    tastir_conformance::Implementation::new(FileFonts)
}

/// `measure-text` of the conformance suite: the text shaped as one buffer in the font at `font`
/// (a path), at the variation location `variations` (axis tag to value, user space). Returns the
/// `output` of the protocol's response as compact JSON text: glyphs, advance, ink and control box.
pub fn measure_text(
    imp: &mut Conformance,
    font: &str,
    text: &str,
    variations: Option<&Map<String, Value>>,
) -> Result<String, String> {
    let mut input = Map::new();
    input.insert("font".into(), json!(font));
    input.insert("text".into(), json!(text));
    if let Some(v) = variations {
        input.insert("variations".into(), Value::Object(v.clone()));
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
