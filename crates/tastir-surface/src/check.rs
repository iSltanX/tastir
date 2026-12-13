//! `check` on every surface: a contract evaluated on a scene, both given as text, with optional
//! DTCG token files. Pure: no file is read here (the surface reads, or is handed, the texts).

use serde_json::Value;
use tastir_core::Document;
use tastir_core::check::Checked;
use tastir_core::contract::Contract;
use tastir_core::dtcg::ImportedTokens;
use tastir_core::findings::{DocumentRef, Findings};
use tastir_core::scene::Scene;

/// The report format of a check.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    /// The Findings document (`tastir.findings/0.2`).
    Json,
    /// SARIF 2.1.0.
    Sarif,
}

impl Format {
    /// `json` or `sarif`.
    pub fn parse(name: &str) -> Option<Format> {
        match name {
            "json" => Some(Format::Json),
            "sarif" => Some(Format::Sarif),
            _ => None,
        }
    }
}

/// A document given as text, with how to call it in messages and what to record as its origin.
#[derive(Clone, Copy)]
pub struct Source<'a> {
    /// What messages call it: a path, or `scene` / `contract` for text without one.
    pub label: &'a str,
    /// The origin recorded in the findings (a path as given), when it has one.
    pub uri: Option<&'a str>,
    /// The document's JSON text.
    pub text: &'a str,
}

/// A check, done.
pub struct Run {
    /// The scene.
    pub scene: Scene,
    /// The contract, with the imported tokens merged in.
    pub contract: Contract,
    /// The findings with what to draw for each.
    pub checked: Checked,
    /// The findings document.
    pub findings: Findings,
    /// What the check could not do silently: tokens not imported, then the check's own notes.
    pub notes: Vec<String>,
}

/// The reference to a document: where it came from (backslashes as slashes) and its SHA-256.
pub fn doc_ref(uri: Option<&str>, text: &str) -> DocumentRef {
    DocumentRef {
        uri: uri.map(|u| u.replace('\\', "/")),
        sha256: Some(tastir_core::typeset::sha256_hex(text.as_bytes())),
    }
}

/// Read a scene document from text.
pub fn read_scene(label: &str, text: &str) -> Result<Scene, String> {
    match Document::from_json(text).map_err(|e| format!("{label}: {e}"))? {
        Document::Scene(s) => Ok(*s),
        d => Err(format!("{label}: a {} document, not a scene", d.format())),
    }
}

/// Read a contract document from text.
pub fn read_contract(label: &str, text: &str) -> Result<Contract, String> {
    match Document::from_json(text).map_err(|e| format!("{label}: {e}"))? {
        Document::Contract(c) => Ok(*c),
        d => Err(format!(
            "{label}: a {} document, not a contract",
            d.format()
        )),
    }
}

/// What an import left out, one note for each reason: a file of design tokens holds colours by the
/// hundred, and a line for each says one thing as many times.
fn skipped_notes(label: &str, imported: &ImportedTokens) -> Vec<String> {
    /// How many tokens a note names before it counts the others.
    const NAMED: usize = 3;
    let mut by_reason: Vec<(&str, Vec<&str>)> = Vec::new();
    for (path, why) in &imported.skipped {
        match by_reason.iter_mut().find(|(w, _)| *w == why) {
            Some((_, paths)) => paths.push(path),
            None => by_reason.push((why, vec![path])),
        }
    }
    by_reason
        .into_iter()
        .map(|(why, paths)| {
            // A token whose `$deprecated` is not carried is imported all the same.
            let what = if imported.tokens.contains_key(paths[0]) {
                ""
            } else {
                " not imported"
            };
            if let [path] = paths[..] {
                return format!("{label}: token `{path}`{what}: {why}");
            }
            let named: Vec<String> = paths.iter().take(NAMED).map(|p| format!("`{p}`")).collect();
            let others = match paths.len().saturating_sub(NAMED) {
                0 => String::new(),
                n => format!(" and {n} more"),
            };
            format!(
                "{label}: {} tokens{what}: {why} ({}{others})",
                paths.len(),
                named.join(", ")
            )
        })
        .collect()
}

/// Evaluate `contract` on `scene`. `tokens` are DTCG 2025.10 token documents (a label for
/// messages, the parsed JSON) imported into the contract's tokens first; a path already in the
/// contract with another value is an error.
pub fn run(
    scene: Source<'_>,
    contract: Source<'_>,
    tokens: &[(String, Value)],
) -> Result<Run, String> {
    let scene_value = read_scene(scene.label, scene.text)?;
    let mut contract_value = read_contract(contract.label, contract.text)?;
    let mut notes = Vec::new();
    for (label, value) in tokens {
        let imported = tastir_core::dtcg::import(value).map_err(|errors| {
            let mut m = format!("{label}: not a usable DTCG 2025.10 token file:");
            for e in errors {
                m.push_str(&format!("\n  {e}"));
            }
            m
        })?;
        notes.extend(skipped_notes(label, &imported));
        tastir_core::dtcg::merge_into(&mut contract_value, &imported).map_err(|conflicts| {
            conflicts
                .iter()
                .map(|c| format!("{label}: {c}"))
                .collect::<Vec<_>>()
                .join("\n")
        })?;
    }
    let checked =
        tastir_core::check::check(&scene_value, &contract_value).map_err(|e| e.to_string())?;
    notes.extend(checked.notes.iter().map(ToString::to_string));
    let findings = checked.to_document(
        doc_ref(scene.uri, scene.text),
        doc_ref(contract.uri, contract.text),
    );
    Ok(Run {
        scene: scene_value,
        contract: contract_value,
        checked,
        findings,
        notes,
    })
}

/// The report: the Findings document as pretty JSON, or the SARIF log (also pretty, with a final
/// newline).
pub fn render(run: &Run, format: Format) -> String {
    match format {
        Format::Json => tastir_core::report::json(&run.findings),
        Format::Sarif => {
            let log = tastir_core::report::sarif(
                &run.findings,
                &run.scene,
                &run.contract,
                &run.checked.notes,
            );
            let mut s = serde_json::to_string_pretty(&log).expect("a SARIF log serialises");
            s.push('\n');
            s
        }
    }
}

/// The one-line summary a person reads.
pub fn summary_line(findings: &Findings) -> String {
    let s = findings.summary;
    format!(
        "check: {} violation, {} pass, {} abstain",
        s.violation, s.pass, s.abstain
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// One note for a reason, with how many tokens it holds for and the first of them.
    #[test]
    fn tokens_left_out_are_noted_by_reason() {
        let notes = |doc: Value| skipped_notes("t.json", &tastir_core::dtcg::import(&doc).unwrap());
        let colour = json!({"$value": "#fff"});
        assert_eq!(
            notes(json!({"c": {"$type": "color", "x": colour}})),
            [
                "t.json: token `c.x` not imported: type `color` has no place in a Tastir contract (version 0)"
            ]
        );
        let mut palette = serde_json::Map::new();
        palette.insert("$type".into(), json!("color"));
        for i in 0..300 {
            palette.insert(format!("s{i:03}"), colour.clone());
        }
        let size = json!({"$type": "dimension", "$value": {"value": 1, "unit": "px"}, "$deprecated": true});
        assert_eq!(
            notes(
                json!({"c": palette, "d": {"$type": "duration", "$value": {"value": 1, "unit": "s"}}, "e": size, "f": size})
            ),
            [
                "t.json: 300 tokens not imported: type `color` has no place in a Tastir contract (version 0) (`c.s000`, `c.s001`, `c.s002` and 297 more)",
                "t.json: token `d` not imported: type `duration` has no place in a Tastir contract (version 0)",
                "t.json: 2 tokens: `$deprecated` is not carried into the contract (`e`, `f`)",
            ]
        );
    }
}
