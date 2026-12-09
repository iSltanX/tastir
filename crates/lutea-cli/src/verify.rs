//! `lutea verify <before.scene.json> <after.scene.json>`: the difference between two scenes of one
//! document ([`lutea_core::verify::diff`]): what changed, the objectives before and after, and the
//! side effects that reject an edit.
//!
//! ```text
//! lutea verify <before> <after> [--target <id>]... [--objectives <objectives.json>]
//!              [--tolerance <css-px>] [--out report.json]
//! ```
//!
//! `--objectives` reads a JSON array of objectives (`lutea_core::verify::Objective`). The report
//! (`lutea.verify/0.1`) goes to `--out` or standard output, a one-line verdict to standard error.
//! Exit 0 when the edit is accepted, 1 when it is rejected, 2 on a usage or input error.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use lutea_core::Document;
use lutea_core::common::{ElementId, Unit};
use lutea_core::contract::Tolerance;
use lutea_core::scene::Scene;
use lutea_core::verify::{Objective, Verification, VerifyRequest};

/// The default tolerance below which a geometry has not moved, in CSS px: 1/64.
pub const LAYOUT_UNIT: f64 = 1.0 / 64.0;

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

/// Read a scene document.
pub fn read_scene(path: &Path) -> Result<Scene, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    match Document::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))? {
        Document::Scene(s) => Ok(*s),
        d => Err(format!(
            "{}: a {} document, not a scene",
            path.display(),
            d.format()
        )),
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

/// The `lutea verify` command.
pub fn command(args: &[String], usage: &str) -> ExitCode {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut targets: Vec<ElementId> = Vec::new();
    let mut objectives_path = None;
    let mut tolerance = None;
    let mut out = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match (a.as_str(), it.clone().next()) {
            ("--target", Some(v)) => targets.push(ElementId(v.clone())),
            ("--objectives", Some(v)) => objectives_path = Some(PathBuf::from(v)),
            ("--tolerance", Some(v)) => match v.parse::<f64>() {
                Ok(t) => tolerance = Some(t),
                Err(_) => {
                    eprintln!("--tolerance expects a number of CSS px");
                    return ExitCode::from(2);
                }
            },
            ("--out", Some(v)) => out = Some(PathBuf::from(v)),
            (s, _) if !s.starts_with("--") => {
                files.push(PathBuf::from(s));
                continue;
            }
            _ => {
                eprintln!("{usage}");
                return ExitCode::from(2);
            }
        }
        it.next();
    }
    let [before, after] = files.as_slice() else {
        eprintln!("{usage}");
        return ExitCode::from(2);
    };
    let run = || -> Result<Verification, String> {
        let objectives: Vec<Objective> = match &objectives_path {
            Some(p) => std::fs::read_to_string(p)
                .map_err(|e| e.to_string())
                .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
                .map_err(|e| format!("{}: {e}", p.display()))?,
            None => Vec::new(),
        };
        let (b, a) = (read_scene(before)?, read_scene(after)?);
        let request = VerifyRequest {
            targets: targets.clone(),
            tolerance: default_tolerance(tolerance),
            objectives,
        };
        lutea_core::verify::diff(&b, &a, &request).map_err(|e| e.to_string())
    };
    let v = match run() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let text = serde_json::to_string_pretty(&v).expect("a report serialises");
    match &out {
        Some(p) => {
            if let Err(e) = std::fs::write(p, text + "\n") {
                eprintln!("{}: {e}", p.display());
                return ExitCode::from(2);
            }
        }
        None => println!("{text}"),
    }
    eprintln!("verify: {}", summary(&v));
    if v.verdict.accepted {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
