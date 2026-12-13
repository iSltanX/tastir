//! `verify` on every surface: the difference between two scenes of one document
//! ([`tastir_core::verify::diff`]).

use tastir_core::common::{ElementId, Unit};
use tastir_core::contract::Tolerance;
use tastir_core::scene::Scene;
use tastir_core::verify::{Objective, Verification, VerifyRequest};

/// The default tolerance below which a geometry has not moved, in CSS px: 1/64.
pub const LAYOUT_UNIT: f64 = 1.0 / 64.0;

/// The objectives of a request, read as strictly as a document ([`tastir_core::read`]).
pub fn read_objectives(value: &serde_json::Value) -> Result<Vec<Objective>, String> {
    tastir_core::read(value).map_err(|e| e.to_string())
}

/// [`read_objectives`] from JSON text.
pub fn objectives_from_text(text: &str) -> Result<Vec<Objective>, String> {
    let value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    read_objectives(&value)
}

/// The default verification tolerance, with its reason.
pub fn default_tolerance(value: Option<f64>) -> Tolerance {
    match value {
        Some(value) => Tolerance {
            value,
            unit: Unit::CssPx,
            reason: "given on the command line".into(),
        },
        None => Tolerance {
            value: LAYOUT_UNIT,
            unit: Unit::CssPx,
            reason: "one layout unit of Chromium (LayoutUnit, 1/64 CSS px): a smaller difference \
                     is below the resolution of the layout itself, not a move"
                .into(),
        },
    }
}

/// One line for a person: the verdict, its reasons and the objectives' trends.
pub fn summary(v: &Verification) -> String {
    let reasons: Vec<String> = v
        .verdict
        .reasons
        .iter()
        .map(|r| {
            serde_json::to_value(r)
                .ok()
                .and_then(|j| j.as_str().map(str::to_owned))
                .unwrap_or_default()
        })
        .collect();
    format!(
        "{}{}: {} element(s) changed, {} side effect(s); objectives improved {}, worsened {}, unchanged {}, unknown {}",
        if v.verdict.accepted {
            "accepted"
        } else {
            "rejected"
        },
        if reasons.is_empty() {
            String::new()
        } else {
            format!(" ({})", reasons.join(", "))
        },
        v.changes.len(),
        v.side_effects.len(),
        v.trends.improved,
        v.trends.worsened,
        v.trends.unchanged,
        v.trends.unknown,
    )
}

/// Compare two scenes. `tolerance` is in CSS px (the layout unit when absent).
pub fn diff(
    before: &Scene,
    after: &Scene,
    targets: Vec<ElementId>,
    objectives: Vec<Objective>,
    tolerance: Option<f64>,
) -> Result<Verification, String> {
    let request = VerifyRequest {
        targets,
        tolerance: default_tolerance(tolerance),
        objectives,
    };
    tastir_core::verify::diff(before, after, &request).map_err(|e| e.to_string())
}

/// The report as pretty JSON, without a final newline (the CLI adds it).
pub fn render(v: &Verification) -> String {
    serde_json::to_string_pretty(v).expect("a report serialises")
}
