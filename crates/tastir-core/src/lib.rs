//! # tastir-core
//!
//! The data formats of Tastir and the pure functions over them. Three formats underlie the rest:
//!
//! - [`scene::Scene`]: what was actually rendered, with named geometries (`layout`, `ink`,
//!   `control`, `visible`), each with its source, in declared frames and units.
//! - [`contract::Contract`]: what the designer declares, including system primitives (scales,
//!   grids, rhythms, spacing, harmonizations) and the provenance of every value
//!   (`declared`, `planned`, `proposed`).
//! - [`findings::Findings`]: the verdict of each rule, in three states (violation, pass,
//!   abstain).
//!
//! JSON Schemas are generated from these types ([`schema`]), so there is one source of truth.
//!
//! The typesetting engine ([`typeset`]): fonts from bytes, itemisation (UAX #9 and scripts),
//! shaping (harfrust), analytic ink (skrifa outlines, kurbo extrema) with marks apart from bases,
//! and measured metrics.
//!
//! The check: [`check`] evaluates a contract on a scene into findings in three states, [`report`]
//! writes them as JSON, SARIF 2.1.0 and an annotated SVG, and [`dtcg`] imports DTCG 2025.10 token
//! files into a contract.
//!
//! Planning (ADR-0016): the planning formats, [`intent::Intent`] and [`profile::Profile`], and
//! [`plan`], which turns an intent under a profile into a contract whose every value has a
//! derivation, with the feasibility of its constraints.
//!
//! Repair (ADR-0007): [`verify`] (the difference between the scenes before and after an edit,
//! with its side effects) and [`repair`] (the repair request and the computation of an edit:
//! projection, then sensitivity by trial rendering).
//!
//! Measuring a page: [`fragment`] converts a probe fragment (what the browser knows of the page)
//! into a scene, with the font bytes it names, so that every surface, the packages included,
//! measures a page as the command line does.
//!
//! The crate does no I/O: it builds for `wasm32-unknown-unknown` in CI to prove it.

pub mod check;
pub mod common;
pub mod contract;
pub mod dtcg;
pub mod findings;
pub mod fragment;
pub mod geom;
pub mod intent;
pub mod logical;
pub mod measure;
pub mod plan;
pub mod profile;
pub mod repair;
pub mod report;
pub mod scene;
pub mod schema;
pub mod text;
pub mod typeset;
pub mod validate;
pub mod verify;

use serde::de::DeserializeOwned;

/// A Tastir document of any of the formats.
#[derive(Debug, Clone, PartialEq)]
pub enum Document {
    /// A scene.
    Scene(Box<scene::Scene>),
    /// A contract (0.3 or 0.4).
    Contract(Box<contract::Contract>),
    /// Findings.
    Findings(Box<findings::Findings>),
    /// An intent (ADR-0016).
    Intent(Box<intent::Intent>),
    /// A domain profile (ADR-0016).
    Profile(Box<profile::Profile>),
    /// A plan report (ADR-0016).
    Plan(Box<plan::PlanReport>),
}

/// Why a document could not be read.
#[derive(Debug)]
pub enum ReadError {
    /// Not JSON, or not an object with a `format` string.
    NotADocument(String),
    /// The `format` names no known format or version.
    UnknownFormat(String),
    /// The document does not match its format.
    Invalid(serde_json::Error),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadError::NotADocument(m) => write!(f, "not a Tastir document: {m}"),
            ReadError::UnknownFormat(m) => write!(f, "unknown format `{m}`"),
            ReadError::Invalid(e) => write!(f, "invalid document: {e}"),
        }
    }
}

impl std::error::Error for ReadError {}

/// Read a value as `T`, as strictly as the schemas say: what is an object there is written as an
/// object. Every surface reads documents, objectives and repair requests through here.
///
/// serde reads a struct from an array of its fields in order as well, so a rectangle written
/// `[x, y, width, height]` would be taken for `[x0, y0, x1, y1]`, silently, and judged. The shape
/// given is compared with the shape `T` writes: an array where an object is written is an error
/// that names its place.
pub fn read<T: DeserializeOwned + serde::Serialize>(
    value: &serde_json::Value,
) -> Result<T, serde_json::Error> {
    use serde::de::Error;
    let read = T::deserialize(value)?;
    let written = serde_json::to_value(&read)?;
    match array_for_object(value, &written) {
        None => Ok(read),
        Some(path) => Err(serde_json::Error::custom(format!(
            "invalid type: an array at `{path}`, expected an object"
        ))),
    }
}

/// Where `given` has an array and `written` an object (as a JSON pointer), if anywhere.
fn array_for_object(given: &serde_json::Value, written: &serde_json::Value) -> Option<String> {
    use serde_json::Value;
    match (given, written) {
        (Value::Array(_), Value::Object(_)) => Some(String::new()),
        (Value::Array(g), Value::Array(w)) => g
            .iter()
            .zip(w)
            .enumerate()
            .find_map(|(i, (g, w))| array_for_object(g, w).map(|p| format!("/{i}{p}"))),
        (Value::Object(g), Value::Object(w)) => g.iter().find_map(|(k, g)| {
            let found = match w.get(k) {
                Some(w) => array_for_object(g, w),
                // Left out of what is written because it is the default: an empty list, or an
                // object that says nothing new. Only an object is left out with items in it.
                None => g
                    .as_array()
                    .is_some_and(|items| !items.is_empty())
                    .then(String::new),
            };
            found.map(|p| format!("/{}{p}", k.replace('~', "~0").replace('/', "~1")))
        }),
        _ => None,
    }
}

fn parse<T: DeserializeOwned + serde::Serialize>(value: serde_json::Value) -> Result<T, ReadError> {
    read(&value).map_err(ReadError::Invalid)
}

impl Document {
    /// Read a document from JSON text, choosing the format from its `format` field.
    pub fn from_json(text: &str) -> Result<Document, ReadError> {
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|e| ReadError::NotADocument(e.to_string()))?;
        let format = value
            .get("format")
            .and_then(|f| f.as_str())
            .ok_or_else(|| ReadError::NotADocument("no `format` string".into()))?
            .to_owned();
        match format.as_str() {
            "tastir.scene/0.2" => Ok(Document::Scene(Box::new(parse(value)?))),
            "tastir.contract/0.3" | "tastir.contract/0.4" => {
                Ok(Document::Contract(Box::new(parse(value)?)))
            }
            "tastir.findings/0.2" => Ok(Document::Findings(Box::new(parse(value)?))),
            "tastir.intent/0.1" => Ok(Document::Intent(Box::new(parse(value)?))),
            "tastir.profile/0.1" => Ok(Document::Profile(Box::new(parse(value)?))),
            "tastir.plan/0.1" => Ok(Document::Plan(Box::new(parse(value)?))),
            _ => Err(ReadError::UnknownFormat(format)),
        }
    }

    /// The format tag.
    pub fn format(&self) -> &'static str {
        match self {
            Document::Scene(_) => "tastir.scene/0.2",
            Document::Contract(c) => c.format.tag(),
            Document::Findings(_) => "tastir.findings/0.2",
            Document::Intent(_) => "tastir.intent/0.1",
            Document::Profile(_) => "tastir.profile/0.1",
            Document::Plan(_) => "tastir.plan/0.1",
        }
    }

    /// Semantic validation issues (empty when the document is valid).
    pub fn validate(&self) -> Vec<validate::Issue> {
        match self {
            Document::Scene(s) => validate::scene(s),
            Document::Contract(c) => validate::contract(c),
            Document::Findings(f) => validate::findings(f),
            Document::Intent(i) => validate::intent(i),
            Document::Profile(p) => validate::profile(p),
            Document::Plan(r) => validate::plan(r),
        }
    }
}
