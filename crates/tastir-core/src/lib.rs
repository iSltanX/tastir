//! # tastir-core
//!
//! The data formats of Tastir and the pure functions over them. Version 0 (milestone M0) fixes
//! the three formats every later phase builds on:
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
//! Milestone M1 adds the typesetting engine ([`typeset`]): fonts from bytes, itemisation (UAX #9
//! and scripts), shaping (harfrust), analytic ink (skrifa outlines, kurbo extrema) with marks
//! apart from bases, and measured metrics.
//!
//! Milestone M2 (phase P2.1) adds the check loop's pure half: [`check`] evaluates a contract on a
//! scene into findings in three states, [`report`] writes them as JSON, SARIF 2.1.0 and an
//! annotated SVG, and [`dtcg`] imports DTCG 2025.10 token files into a contract.
//! Milestone MP (phase PP.1, ADR-0016) adds the planning formats, [`intent::Intent`] and
//! [`profile::Profile`], and [`plan`], which turns an intent under a profile into a contract whose
//! every value has a derivation, with the feasibility of its constraints.
//! Milestone M2 adds [`verify`] (the difference between the scenes before and after an edit, with
//! its side effects) and [`repair`] (the repair request and the computation of an edit:
//! projection, then sensitivity by trial rendering), ADR-0007.
//!
//! The launch of 0.1 (L1) moves here the conversion of a probe fragment into a scene
//! ([`fragment`]), so that every surface, the packages included, measures a page as the command
//! line does.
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

fn parse<T: DeserializeOwned>(value: serde_json::Value) -> Result<T, ReadError> {
    serde_json::from_value(value).map_err(ReadError::Invalid)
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
