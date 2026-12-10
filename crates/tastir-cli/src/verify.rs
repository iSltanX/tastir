//! `tastir verify <before.scene.json> <after.scene.json>`: the difference between two scenes of one
//! document ([`tastir_core::verify::diff`]): what changed, the objectives before and after, and the
//! side effects that reject an edit.
//!
//! ```text
//! tastir verify <before> <after> [--target <id>]... [--objectives <objectives.json>]
//!              [--tolerance <css-px>] [--out report.json] [--max-bytes n|agent]
//! ```
//!
//! `--objectives` reads a JSON array of objectives (`tastir_core::verify::Objective`). The report
//! (`tastir.verify/0.1`) goes to `--out` or standard output, a one-line verdict to standard error.
//! `--max-bytes` cuts what goes to standard output to a size budget, explicitly
//! (`tastir_surface::budget`); a file written by `--out` is always whole.
//! Exit 0 when the edit is accepted, 1 when it is rejected, 2 on a usage or input error.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tastir_core::Document;
use tastir_core::common::ElementId;
use tastir_core::scene::Scene;
use tastir_core::verify::{Objective, Verification};
use tastir_surface::budget;

pub use tastir_surface::verify::{LAYOUT_UNIT, default_tolerance, summary};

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

/// The `tastir verify` command.
pub fn command(args: &[String], usage: &str) -> ExitCode {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut targets: Vec<ElementId> = Vec::new();
    let mut objectives_path = None;
    let mut tolerance = None;
    let mut out = None;
    let mut max_bytes = 0;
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
            ("--max-bytes", Some(v)) => match budget::parse_max_bytes(v) {
                Ok(n) => max_bytes = n,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::from(2);
                }
            },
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
        tastir_surface::verify::diff(&b, &a, targets.clone(), objectives, tolerance)
    };
    let v = match run() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let text = tastir_surface::verify::render(&v) + "\n";
    match &out {
        Some(p) => {
            if let Err(e) = std::fs::write(p, text) {
                eprintln!("{}: {e}", p.display());
                return ExitCode::from(2);
            }
        }
        None => print!("{}", budget::finish(text, max_bytes)),
    }
    eprintln!("verify: {}", summary(&v));
    if v.verdict.accepted {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
