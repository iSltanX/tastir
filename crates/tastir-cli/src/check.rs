//! `tastir check`: evaluate a contract on a scene and report the findings.
//!
//! ```text
//! tastir check <scene.json> <contract.json> [--format json|sarif] [--annotate out.svg]
//!             [--background page.png] [--tokens tokens.json]... [--max-bytes n|agent]
//! ```
//!
//! The report goes to standard output (the Findings document by default, or SARIF 2.1.0). Notes
//! (unresolved selectors, values the check could not use) and a one-line summary go to standard
//! error. `--annotate` writes an SVG drawn from the scene, over the PNG given by `--background`
//! (a screenshot of the same page, taken elsewhere). `--tokens` imports a DTCG 2025.10 token file
//! into the contract's tokens before checking (repeatable; a path already in the contract with
//! another value is an error). `--max-bytes` cuts what goes to standard output to a size budget,
//! explicitly (`tastir_surface::budget`); the SVG is not cut.
//!
//! Exit codes: 0 no violation, 1 at least one violation, 2 usage, I/O or invalid documents.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tastir_surface::budget;
use tastir_surface::check::{Format, Source, render, summary_line};

const USAGE: &str = "usage: tastir check <scene.json> <contract.json> [--format json|sarif] [--annotate out.svg] [--background page.png] [--tokens tokens.json]... [--max-bytes n|agent]";

struct Args {
    scene: PathBuf,
    contract: PathBuf,
    format: Format,
    annotate: Option<PathBuf>,
    background: Option<PathBuf>,
    tokens: Vec<PathBuf>,
    max_bytes: usize,
}

fn parse(args: &[String]) -> Option<Args> {
    let mut paths = Vec::new();
    let mut format = Format::Json;
    let mut annotate = None;
    let mut background = None;
    let mut tokens = Vec::new();
    let mut max_bytes = 0;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--format" => format = Format::parse(it.next()?)?,
            "--annotate" => annotate = Some(PathBuf::from(it.next()?)),
            "--background" => background = Some(PathBuf::from(it.next()?)),
            "--tokens" => tokens.push(PathBuf::from(it.next()?)),
            "--max-bytes" => max_bytes = budget::parse_max_bytes(it.next()?).ok()?,
            s if !s.starts_with("--") => paths.push(PathBuf::from(s)),
            _ => return None,
        }
    }
    if background.is_some() && annotate.is_none() {
        return None;
    }
    match <[PathBuf; 2]>::try_from(paths) {
        Ok([scene, contract]) => Some(Args {
            scene,
            contract,
            format,
            annotate,
            background,
            tokens,
            max_bytes,
        }),
        Err(_) => None,
    }
}

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("{msg}");
    ExitCode::from(2)
}

/// Read a document's text (it must be UTF-8).
fn read_text(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    String::from_utf8(bytes).map_err(|_| format!("{}: not UTF-8", path.display()))
}

/// Run `tastir check` with the arguments after `check`.
pub fn run(args: &[String]) -> ExitCode {
    let Some(args) = parse(args) else {
        return fail(USAGE);
    };
    let (scene_text, contract_text) = match (read_text(&args.scene), read_text(&args.contract)) {
        (Ok(s), Ok(c)) => (s, c),
        (Err(e), _) | (_, Err(e)) => return fail(e),
    };
    let mut tokens = Vec::new();
    for path in &args.tokens {
        match std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).map_err(|e| e.to_string()))
        {
            Ok(v) => tokens.push((path.display().to_string(), v)),
            Err(e) => return fail(format!("{}: {e}", path.display())),
        }
    }
    let (scene_label, contract_label) = (
        args.scene.display().to_string(),
        args.contract.display().to_string(),
    );
    let checked = tastir_surface::check::run(
        Source {
            label: &scene_label,
            uri: Some(&args.scene.to_string_lossy()),
            text: &scene_text,
        },
        Source {
            label: &contract_label,
            uri: Some(&args.contract.to_string_lossy()),
            text: &contract_text,
        },
        &tokens,
    );
    let run = match checked {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    for n in &run.notes {
        eprintln!("note: {n}");
    }
    print!(
        "{}",
        budget::finish(render(&run, args.format), args.max_bytes)
    );
    if let Some(svg_path) = &args.annotate {
        let background = match &args.background {
            None => None,
            Some(p) => match std::fs::read(p) {
                Ok(b) => Some(b),
                Err(e) => return fail(format!("{}: {e}", p.display())),
            },
        };
        let svg = match tastir_core::report::annotate_svg(
            &run.scene,
            &run.checked,
            background.as_deref(),
        ) {
            Ok(s) => s,
            Err(e) => return fail(e),
        };
        if let Err(e) = std::fs::write(svg_path, svg) {
            return fail(format!("{}: {e}", svg_path.display()));
        }
    }
    eprintln!("{}", summary_line(&run.findings));
    if run.findings.summary.violation > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
