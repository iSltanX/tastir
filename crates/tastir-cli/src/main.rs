//! `tastir` — the command line:
//!
//! ```text
//! tastir schema --out <dir>     write the generated JSON Schemas
//! tastir schema --check <dir>   fail if the schemas in <dir> differ from the generated ones
//! tastir validate <file>...     read each document, check it against its format, report issues
//! tastir conformance-impl       speak the conformance protocol (JSON Lines) on stdin/stdout
//! tastir measure <page.html|url> [--out scene.json] [--viewport WxH] [--dpr n] [--system-fonts]
//!               [--screenshot f.png]
//! tastir measure --fragment <fragment.json> [--fonts-dir <dir>] [--out scene.json]
//! tastir check <scene.json> <contract.json> [--format json|sarif] [--annotate out.svg] [--background page.png] [--tokens t.json]...
//! tastir plan <intent.json> --profile <profile.json> [--out plan.json] [--contract contract.json]
//!            [--max-bytes n|agent]
//! tastir verify <before.scene.json> <after.scene.json> [options]   (see verify.rs)
//! tastir repair <page.html> <edit or objective>... [options]       (see repair.rs)
//! tastir mcp [--conformance] [--timeout <seconds>]   the MCP server on stdio (see mcp.rs)
//! ```
//!
//! `measure`, `check`, `plan`, `verify` and `repair` take `--max-bytes n|agent`: a size budget for what they
//! print, with an explicit, deterministic truncation (`tastir_surface::budget`); 0 or none means the
//! whole document.
//!
//! Exit codes: 0 success, 1 a check or validation failed, 2 usage or I/O error.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tastir_core::Document;

mod out;

// The standard macros of these names panic when nobody reads what they write (`tastir check … |
// head`): every command prints through `out` instead.
macro_rules! print {
    ($($arg:tt)*) => { $crate::out::stdout(format_args!($($arg)*)) };
}
macro_rules! println {
    ($($arg:tt)*) => { $crate::out::stdout(format_args!("{}\n", format_args!($($arg)*))) };
}
macro_rules! eprintln {
    ($($arg:tt)*) => { $crate::out::stderr(format_args!("{}\n", format_args!($($arg)*))) };
}

mod check;
mod html_edit;
mod mcp;
mod measure;
mod plan;
mod repair;
mod verify;

const USAGE: &str = "usage:
  tastir schema --out <dir>
  tastir schema --check <dir>
  tastir validate <file>...
  tastir conformance-impl
  tastir measure <page.html|url> [--out scene.json] [--viewport WxH] [--dpr n] [--system-fonts]
                [--screenshot f.png] [--max-bytes n|agent]
  tastir measure --fragment <fragment.json> [--fonts-dir <dir>] [--out scene.json] [--max-bytes n|agent]
  tastir check <scene.json> <contract.json> [--format json|sarif] [--annotate out.svg]
              [--background page.png] [--tokens tokens.json]... [--max-bytes n|agent]
  tastir plan <intent.json> --profile <profile.json> [--out plan.json] [--contract contract.json]
             [--max-bytes n|agent]
  tastir verify <before.scene.json> <after.scene.json> [--target <id>]... [--objectives <file>]
               [--tolerance <css-px>] [--out report.json] [--max-bytes n|agent]
  tastir repair <page.html> --element <id> --property <p> --value <v> [--out new.html]
  tastir repair <page.html> --center <id> [--in <container-id>] --axis block|inline
               --target ink|box|baseline --tolerance <css-px> [--offset <css-px>] [--out new.html]
  tastir repair <page.html> --request <repair-request.json> [--out new.html]
       repair options: [--in-place] [--via style|rule] [--report r.json] [--trials n]
                       [--side-tolerance <css-px>] [--before-scene f] [--after-scene f]
                       [--screenshot-before f.png] [--screenshot-after f.png] [--max-bytes n|agent]
                       and the probe's options
  tastir mcp [--conformance] [--timeout <seconds>]
              the MCP server (JSON-RPC on stdio); a tool call over the limit (120 s by
              default, 0 for none) is a `timeout:` tool error
       --max-bytes: a size budget for what is printed, in bytes (0: none), or `agent` (32768).
       Over it the output is a tastir.truncated/0.1 envelope that says what it left out.

experimental (docs/capabilities.md): the mechanism is stable; the default or the judgement is not
yet calibrated with people, and stays yours to declare:
  plan        cross-script harmonization (no default target; the factor is not a recommendation),
              and whether the planned line heights look right (Arabic: 2.0-2.25 times the size)
  check, plan the 0.5 px tolerance of the bundled profiles' rules (an assumption)
  repair      --target for Arabic text (no default)";

/// The codes of the research plan (experiments R1, R3, VP, V0, assumption A-2) a public text names:
/// none should, as a reader without the plan cannot tell what they mean.
#[cfg(test)]
fn research_codes(text: &str) -> Vec<&str> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .filter(|w| ["R1", "R2", "R3", "VP", "V0", "A-2"].contains(w))
        .collect()
}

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
        Some("plan") => plan::run(&args[1..]),
        Some("mcp") => mcp::run(&args[1..]),
        Some("--version") => {
            println!("tastir {}", env!("CARGO_PKG_VERSION"));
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
    for (name, value) in tastir_core::schema::all() {
        let path = dir.join(name);
        let text = tastir_core::schema::to_file_text(&value);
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
            "{stale} schema file(s) differ from the types: run `tastir schema --out {}`",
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

/// The conformance-suite implementation: one JSON request per stdin line, one response per stdout
/// line (conformance/README.md).
fn conformance_impl() -> ExitCode {
    let mut imp = tastir_surface::fonts::conformance();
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

#[cfg(test)]
mod tests {
    /// The experimental capabilities of docs/capabilities.md are labelled in the help, in words a
    /// reader of the help understands without the research plan (no experiment codes).
    #[test]
    fn the_help_labels_what_is_experimental() {
        for needle in [
            "experimental (docs/capabilities.md)",
            "cross-script harmonization (no default target;",
            "whether the planned line heights look right (Arabic: 2.0-2.25 times the size)",
            "0.5 px tolerance of the bundled profiles' rules (an assumption)",
            "--target for Arabic text (no default)",
            "tastir plan <intent.json> --profile <profile.json> [--out plan.json] [--contract contract.json]",
            "[--max-bytes n|agent]",
        ] {
            assert!(super::USAGE.contains(needle), "{needle}");
        }
        assert_eq!(super::research_codes(super::USAGE), Vec::<&str>::new());
    }
}
