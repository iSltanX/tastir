//! `lutea` — the command line. M0 offers the format tools only:
//!
//! ```text
//! lutea schema --out <dir>     write the generated JSON Schemas
//! lutea schema --check <dir>   fail if the schemas in <dir> differ from the generated ones
//! lutea validate <file>...     read each document, check it against its format, report issues
//! ```
//!
//! Exit codes: 0 success, 1 a check or validation failed, 2 usage or I/O error.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use lutea_core::Document;

const USAGE: &str = "usage:
  lutea schema --out <dir>
  lutea schema --check <dir>
  lutea validate <file>...";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("schema") => schema(&args[1..]),
        Some("validate") if args.len() > 1 => validate(&args[1..]),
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
