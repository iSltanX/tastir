//! `check` on every surface: a contract evaluated on a scene, both given as text, with optional
//! DTCG token files. Pure: no file is read here (the surface reads, or is handed, the texts).

use serde_json::Value;
use tastir_core::Document;
use tastir_core::check::Checked;
use tastir_core::contract::Contract;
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
        for (p, why) in &imported.skipped {
            notes.push(format!("{label}: token `{p}` not imported: {why}"));
        }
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
