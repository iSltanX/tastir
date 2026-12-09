//! JSON Schema generation (draft 2020-12) from the Rust types: one source of truth (ADR-0004).

use schemars::schema_for;

/// The generated schemas, as `(file name, schema)` pairs, in a fixed order.
pub fn all() -> Vec<(&'static str, serde_json::Value)> {
    let tag = |mut v: serde_json::Value, id: &str| {
        if let Some(obj) = v.as_object_mut() {
            obj.insert(
                "$id".into(),
                // A URN, not a URL: no domain is claimed before the name is reserved (ADR-0009).
                serde_json::Value::String(format!("urn:lutea:schema:{id}")),
            );
        }
        v
    };
    vec![
        (
            "lutea.scene.v0.2.schema.json",
            tag(
                serde_json::to_value(schema_for!(crate::scene::Scene)).expect("schema"),
                "scene:0.2",
            ),
        ),
        (
            "lutea.contract.v0.2.schema.json",
            tag(
                serde_json::to_value(schema_for!(crate::contract::Contract)).expect("schema"),
                "contract:0.2",
            ),
        ),
        (
            "lutea.findings.v0.2.schema.json",
            tag(
                serde_json::to_value(schema_for!(crate::findings::Findings)).expect("schema"),
                "findings:0.2",
            ),
        ),
    ]
}

/// A schema serialized as the files in `schemas/` are: pretty JSON with a final newline.
pub fn to_file_text(schema: &serde_json::Value) -> String {
    let mut s = serde_json::to_string_pretty(schema).expect("schema serializes");
    s.push('\n');
    s
}
