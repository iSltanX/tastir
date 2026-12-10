//! Reports of a check (charter §5.2, layer `report`): the Findings document as JSON, SARIF 2.1.0,
//! and an annotated SVG drawn from the scene's geometry. Pure functions: bytes in, text out.

pub mod sarif;
pub mod svg;

use crate::findings::Findings;

pub use sarif::sarif;
pub use svg::{AnnotateError, annotate_svg};

/// The Findings document as pretty JSON (the `tastir.findings/0.2` format), with a final newline.
pub fn json(findings: &Findings) -> String {
    let mut s = serde_json::to_string_pretty(findings).expect("findings serialise");
    s.push('\n');
    s
}

/// A number for people: the shortest text that reads back as the same `f64`.
pub(crate) fn num(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    format!("{v}")
}
