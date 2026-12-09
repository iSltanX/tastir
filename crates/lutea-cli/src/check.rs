//! `lutea check`: evaluate a contract on a scene and report the findings.
//!
//! ```text
//! lutea check <scene.json> <contract.json> [--format json|sarif] [--annotate out.svg]
//!             [--background page.png] [--tokens tokens.json]...
//! ```
//!
//! The report goes to standard output (the Findings document by default, or SARIF 2.1.0). Notes
//! (unresolved selectors, values the check could not use) and a one-line summary go to standard
//! error. `--annotate` writes an SVG drawn from the scene, over the PNG given by `--background`
//! (a screenshot of the same page, taken elsewhere). `--tokens` imports a DTCG 2025.10 token file
//! into the contract's tokens before checking (repeatable; a path already in the contract with
//! another value is an error).
//!
//! Exit codes: 0 no violation, 1 at least one violation, 2 usage, I/O or invalid documents.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use lutea_core::Document;
use lutea_core::findings::DocumentRef;

const USAGE: &str = "usage: lutea check <scene.json> <contract.json> [--format json|sarif] [--annotate out.svg] [--background page.png] [--tokens tokens.json]...";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Json,
    Sarif,
}

struct Args {
    scene: PathBuf,
    contract: PathBuf,
    format: Format,
    annotate: Option<PathBuf>,
    background: Option<PathBuf>,
    tokens: Vec<PathBuf>,
}

fn parse(args: &[String]) -> Option<Args> {
    let mut paths = Vec::new();
    let mut format = Format::Json;
    let mut annotate = None;
    let mut background = None;
    let mut tokens = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--format" => {
                format = match it.next()?.as_str() {
                    "json" => Format::Json,
                    "sarif" => Format::Sarif,
                    _ => return None,
                }
            }
            "--annotate" => annotate = Some(PathBuf::from(it.next()?)),
            "--background" => background = Some(PathBuf::from(it.next()?)),
            "--tokens" => tokens.push(PathBuf::from(it.next()?)),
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
        }),
        Err(_) => None,
    }
}

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("{msg}");
    ExitCode::from(2)
}

/// Read a document of the expected format, with a reference to it (path as given, SHA-256).
fn read(path: &Path) -> Result<(Document, DocumentRef), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text =
        String::from_utf8(bytes.clone()).map_err(|_| format!("{}: not UTF-8", path.display()))?;
    let doc = Document::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((
        doc,
        DocumentRef {
            uri: Some(path.to_string_lossy().replace('\\', "/")),
            sha256: Some(lutea_core::typeset::sha256_hex(&bytes)),
        },
    ))
}

/// Run `lutea check` with the arguments after `check`.
pub fn run(args: &[String]) -> ExitCode {
    let Some(args) = parse(args) else {
        return fail(USAGE);
    };
    let (scene, scene_ref) = match read(&args.scene) {
        Ok((Document::Scene(s), r)) => (*s, r),
        Ok((d, _)) => {
            return fail(format!(
                "{}: a {} document, not a scene",
                args.scene.display(),
                d.format()
            ));
        }
        Err(e) => return fail(e),
    };
    let (mut contract, contract_ref) = match read(&args.contract) {
        Ok((Document::Contract(c), r)) => (*c, r),
        Ok((d, _)) => {
            return fail(format!(
                "{}: a {} document, not a contract",
                args.contract.display(),
                d.format()
            ));
        }
        Err(e) => return fail(e),
    };
    for path in &args.tokens {
        let value: serde_json::Value = match std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
        {
            Ok(v) => v,
            Err(e) => return fail(format!("{}: {e}", path.display())),
        };
        let imported = match lutea_core::dtcg::import(&value) {
            Ok(i) => i,
            Err(errors) => {
                eprintln!("{}: not a usable DTCG 2025.10 token file:", path.display());
                for e in errors {
                    eprintln!("  {e}");
                }
                return ExitCode::from(2);
            }
        };
        for (p, why) in &imported.skipped {
            eprintln!("note: {}: token `{p}` not imported: {why}", path.display());
        }
        if let Err(conflicts) = lutea_core::dtcg::merge_into(&mut contract, &imported) {
            for c in conflicts {
                eprintln!("{}: {c}", path.display());
            }
            return ExitCode::from(2);
        }
    }
    let checked = match lutea_core::check::check(&scene, &contract) {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    for n in &checked.notes {
        eprintln!("note: {n}");
    }
    let findings = checked.to_document(scene_ref, contract_ref);
    let out = match args.format {
        Format::Json => lutea_core::report::json(&findings),
        Format::Sarif => {
            let log = lutea_core::report::sarif(&findings, &scene, &contract, &checked.notes);
            let mut s = serde_json::to_string_pretty(&log).expect("a SARIF log serialises");
            s.push('\n');
            s
        }
    };
    print!("{out}");
    if let Some(svg_path) = &args.annotate {
        let background = match &args.background {
            None => None,
            Some(p) => match std::fs::read(p) {
                Ok(b) => Some(b),
                Err(e) => return fail(format!("{}: {e}", p.display())),
            },
        };
        let svg = match lutea_core::report::annotate_svg(&scene, &checked, background.as_deref()) {
            Ok(s) => s,
            Err(e) => return fail(e),
        };
        if let Err(e) = std::fs::write(svg_path, svg) {
            return fail(format!("{}: {e}", svg_path.display()));
        }
    }
    let s = findings.summary;
    eprintln!(
        "check: {} violation, {} pass, {} abstain",
        s.violation, s.pass, s.abstain
    );
    if s.violation > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
