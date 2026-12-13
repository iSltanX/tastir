//! JSON Schema generation (draft 2020-12) from the Rust types: one source of truth (ADR-0004).
//!
//! The contract type reads two versions (ADR-0016): 0.4, and 0.3 unchanged. Its 0.4 schema is the
//! type's; its 0.3 schema is the same schema without what 0.4 added (the `intent` reference, the
//! `from` sources of derivations, and the `harmonized` values and `descendants` of a size rule),
//! so that the 0.3 schema stays the one already published.

use schemars::schema_for;
use serde_json::Value;

/// Write the range of every integer the types hold in 32 bits: `format` alone (`uint32`,
/// `int32`) constrains nothing for a validator, and a number past it is refused by the reader.
fn bound_integers(v: &mut Value) {
    match v {
        Value::Object(o) => {
            let range = match o.get("format").and_then(Value::as_str) {
                Some("uint32") => Some((0, i64::from(u32::MAX))),
                Some("int32") => Some((i64::from(i32::MIN), i64::from(i32::MAX))),
                _ => None,
            };
            if let Some((low, high)) = range {
                o.entry("minimum").or_insert_with(|| low.into());
                o.entry("maximum").or_insert_with(|| high.into());
            }
            o.values_mut().for_each(bound_integers);
        }
        Value::Array(items) => items.iter_mut().for_each(bound_integers),
        _ => {}
    }
}

fn tag(mut v: Value, id: &str) -> Value {
    bound_integers(&mut v);
    if let Some(obj) = v.as_object_mut() {
        obj.insert(
            "$id".into(),
            // A URN, not a URL: no domain is claimed before the name is reserved (ADR-0009).
            Value::String(format!("urn:tastir:schema:{id}")),
        );
    }
    v
}

/// The contract 0.3 schema: the contract type's schema without what 0.4 added.
fn contract_0_3(mut v: Value) -> Value {
    if let Some(props) = v.get_mut("properties").and_then(Value::as_object_mut) {
        props.remove("intent");
    }
    if let Some(defs) = v.get_mut("$defs").and_then(Value::as_object_mut) {
        defs.remove("IntentRef");
        defs.remove("InputSource");
        if let Some(props) = defs
            .get_mut("Derivation")
            .and_then(|d| d.get_mut("properties"))
            .and_then(Value::as_object_mut)
        {
            props.remove("from");
        }
        // The harmonized values and the descendants of a size rule (ADR-0017 §8).
        for variant in defs
            .get_mut("RuleKind")
            .and_then(|k| k.get_mut("oneOf"))
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            let props = variant.get_mut("properties").and_then(Value::as_object_mut);
            if let Some(props) = props
                && props.get("type").and_then(|t| t.get("const"))
                    == Some(&Value::from("size-in-tokens"))
            {
                props.remove("harmonized");
                props.remove("descendants");
            }
        }
        if let Some(variants) = defs
            .get_mut("ContractFormat")
            .and_then(|f| f.get_mut("oneOf"))
            .and_then(Value::as_array_mut)
        {
            variants.retain(|x| x.get("const") == Some(&Value::from("tastir.contract/0.3")));
        }
    }
    v
}

/// The generated schemas, as `(file name, schema)` pairs, in a fixed order.
pub fn all() -> Vec<(&'static str, Value)> {
    let contract = serde_json::to_value(schema_for!(crate::contract::Contract)).expect("schema");
    vec![
        (
            "tastir.scene.v0.2.schema.json",
            tag(
                serde_json::to_value(schema_for!(crate::scene::Scene)).expect("schema"),
                "scene:0.2",
            ),
        ),
        (
            "tastir.contract.v0.3.schema.json",
            tag(contract_0_3(contract.clone()), "contract:0.3"),
        ),
        (
            "tastir.contract.v0.4.schema.json",
            tag(contract, "contract:0.4"),
        ),
        (
            "tastir.findings.v0.2.schema.json",
            tag(
                serde_json::to_value(schema_for!(crate::findings::Findings)).expect("schema"),
                "findings:0.2",
            ),
        ),
        (
            "tastir.intent.v0.1.schema.json",
            tag(
                serde_json::to_value(schema_for!(crate::intent::Intent)).expect("schema"),
                "intent:0.1",
            ),
        ),
        (
            "tastir.profile.v0.1.schema.json",
            tag(
                serde_json::to_value(schema_for!(crate::profile::Profile)).expect("schema"),
                "profile:0.1",
            ),
        ),
        (
            "tastir.plan.v0.1.schema.json",
            tag(
                serde_json::to_value(schema_for!(crate::plan::PlanReport)).expect("schema"),
                "plan:0.1",
            ),
        ),
    ]
}

/// A schema serialized as the files in `schemas/` are: pretty JSON with a final newline.
pub fn to_file_text(schema: &Value) -> String {
    let mut s = serde_json::to_string_pretty(schema).expect("schema serializes");
    s.push('\n');
    s
}
