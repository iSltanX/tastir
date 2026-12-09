//! `lutea` — the command line:
//!
//! ```text
//! lutea schema --out <dir>     write the generated JSON Schemas
//! lutea schema --check <dir>   fail if the schemas in <dir> differ from the generated ones
//! lutea validate <file>...     read each document, check it against its format, report issues
//! lutea conformance-impl       speak the conformance protocol (JSON Lines) on stdin/stdout
//! lutea measure <page.html|url> [--out scene.json] [--viewport WxH] [--dpr n] [--system-fonts]
//!               [--screenshot f.png]
//! lutea measure --fragment <fragment.json> [--fonts-dir <dir>] [--out scene.json]
//! lutea check <scene.json> <contract.json> [--format json|sarif] [--annotate out.svg] [--background page.png] [--tokens t.json]...
//! lutea verify <before.scene.json> <after.scene.json> [options]   (see verify.rs)
//! lutea repair <page.html> <edit or objective>... [options]       (see repair.rs)
//! ```
//!
//! Exit codes: 0 success, 1 a check or validation failed, 2 usage or I/O error.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use lutea_core::Document;

mod check;
mod html_edit;
mod measure;
mod repair;
mod verify;

const USAGE: &str = "usage:
  lutea schema --out <dir>
  lutea schema --check <dir>
  lutea validate <file>...
  lutea conformance-impl
  lutea measure <page.html|url> [--out scene.json] [--viewport WxH] [--dpr n] [--system-fonts]
                [--screenshot f.png]
  lutea measure --fragment <fragment.json> [--fonts-dir <dir>] [--out scene.json]
  lutea check <scene.json> <contract.json> [--format json|sarif] [--annotate out.svg]
              [--background page.png] [--tokens tokens.json]...
  lutea verify <before.scene.json> <after.scene.json> [--target <id>]... [--objectives <file>]
               [--tolerance <css-px>] [--out report.json]
  lutea repair <page.html> --element <id> --property <p> --value <v> [--out new.html]
  lutea repair <page.html> --center <id> [--in <container-id>] --axis block|inline
               --target ink|box|baseline --tolerance <css-px> [--offset <css-px>] [--out new.html]
  lutea repair <page.html> --request <repair-request.json> [--out new.html]
       repair options: [--in-place] [--via style|rule] [--report r.json] [--trials n]
                       [--side-tolerance <css-px>] [--before-scene f] [--after-scene f]
                       [--screenshot-before f.png] [--screenshot-after f.png] and the probe's options";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("schema") => schema(&args[1..]),
        Some("validate") if args.len() > 1 => validate(&args[1..]),
        Some("conformance-impl") if args.len() == 1 => conformance_impl(),
        Some("measure") if args.len() > 1 => measure::command(&args[1..], USAGE),
        Some("verify") if args.len() > 1 => verify::command(&args[1..], USAGE),
        Some("repair") if args.len() > 1 => repair::command(&args[1..], USAGE),
        Some("check") => check::run(&args[1..]),
        Some("--version") => {
            println!("lutea {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn schema(args: &[String]) -> ExitCode {
    let (mode, dir) = match args {
        [flag, dir] if flag == "--out" || flag == "--check" => (flag.as_str(), PathBuf::from(dir)),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let mut stale = 0;
    for (name, value) in lutea_core::schema::all() {
        let path = dir.join(name);
        let text = lutea_core::schema::to_file_text(&value);
        if mode == "--out" {
            if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, &text))
            {
                eprintln!("{}: {e}", path.display());
                return ExitCode::from(2);
            }
            println!("wrote {}", path.display());
        } else {
            match std::fs::read_to_string(&path) {
                Ok(current) if current == text => println!("up to date {}", path.display()),
                Ok(_) => {
                    println!("STALE {}", path.display());
                    stale += 1;
                }
                Err(e) => {
                    println!("MISSING {} ({e})", path.display());
                    stale += 1;
                }
            }
        }
    }
    if stale > 0 {
        eprintln!(
            "{stale} schema file(s) differ from the types: run `lutea schema --out {}`",
            dir.display()
        );
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

fn validate(files: &[String]) -> ExitCode {
    let mut failed = 0;
    for f in files {
        match validate_one(Path::new(f)) {
            Ok(None) => {}
            Ok(Some(n)) => failed += n,
            Err(e) => {
                eprintln!("{f}: {e}");
                return ExitCode::from(2);
            }
        }
    }
    if failed > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

/// `Ok(None)` when valid, `Ok(Some(n))` with the number of problems otherwise.
fn validate_one(path: &Path) -> Result<Option<usize>, std::io::Error> {
    let text = std::fs::read_to_string(path)?;
    match Document::from_json(&text) {
        Err(e) => {
            println!("INVALID {}: {e}", path.display());
            Ok(Some(1))
        }
        Ok(doc) => {
            let issues = doc.validate();
            if issues.is_empty() {
                println!("ok {} ({})", path.display(), doc.format());
                Ok(None)
            } else {
                println!("INVALID {} ({}):", path.display(), doc.format());
                for i in &issues {
                    println!("  {i}");
                }
                Ok(Some(issues.len()))
            }
        }
    }
}

/// Fonts read from files, by the path a case gives (relative to the working directory, which the
/// conformance runner sets to the repository root). This is the only place the engine's input
/// touches the file system: the core and the protocol take bytes.
struct FileFonts;

impl lutea_conformance::FontSource for FileFonts {
    fn font_bytes(&mut self, path: &str) -> Result<Vec<u8>, String> {
        std::fs::read(path).map_err(|e| format!("{path}: {e}"))
    }
}

/// The conformance-suite implementation: one JSON request per stdin line, one response per stdout
/// line (conformance/README.md).
fn conformance_impl() -> ExitCode {
    let mut imp = lutea_conformance::Implementation::new(FileFonts);
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                eprintln!("stdin: {e}");
                return ExitCode::from(2);
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        let answer = imp.handle_line(&line);
        if writeln!(stdout, "{answer}")
            .and_then(|_| stdout.flush())
            .is_err()
        {
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}
