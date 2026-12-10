//! `tastir plan`: plan a contract from an intent under a domain profile (ADR-0010, ADR-0016).
//!
//! ```text
//! tastir plan <intent.json> --profile <profile.json> [--out plan.json] [--contract contract.json]
//!            [--max-bytes n|agent]
//! ```
//!
//! The plan report (`tastir.plan/0.1`: the planned contract with a derivation for every value, the
//! feasibility of each constraint, and what was not planned with its reason) goes to standard
//! output, or to `--out`. `--contract` also writes the contract alone, ready for `tastir check`.
//! The fonts the intent names by `file` are read relative to the intent; a declared SHA-256 must
//! match. Notes and a one-line summary go to standard error. `--max-bytes` cuts what goes to
//! standard output to a size budget, explicitly (`tastir_surface::budget`: infeasible constraints
//! first); the files written by `--out` and `--contract` are always whole, as for `check` and
//! `verify`. A thin shell: the logic is in `tastir_core::plan`, reached through
//! `tastir_surface::plan`.
//!
//! Exit codes: 0 no infeasible constraint, 1 at least one, 2 usage, I/O or invalid documents.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tastir_surface::budget;
use tastir_surface::check::Source;
use tastir_surface::plan::{load_fonts, plan, read_intent, render, render_contract, summary_line};

const USAGE: &str = "usage: tastir plan <intent.json> --profile <profile.json> [--out plan.json] [--contract contract.json] [--max-bytes n|agent]";

struct Args {
    intent: PathBuf,
    profile: PathBuf,
    out: Option<PathBuf>,
    contract: Option<PathBuf>,
    max_bytes: usize,
}

fn parse(args: &[String]) -> Option<Args> {
    let mut intent = None;
    let mut profile = None;
    let mut out = None;
    let mut contract = None;
    let mut max_bytes = 0;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--profile" => profile = Some(PathBuf::from(it.next()?)),
            "--out" => out = Some(PathBuf::from(it.next()?)),
            "--contract" => contract = Some(PathBuf::from(it.next()?)),
            "--max-bytes" => max_bytes = budget::parse_max_bytes(it.next()?).ok()?,
            s if !s.starts_with("--") && intent.is_none() => intent = Some(PathBuf::from(s)),
            _ => return None,
        }
    }
    Some(Args {
        intent: intent?,
        profile: profile?,
        out,
        contract,
        max_bytes,
    })
}

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("{msg}");
    ExitCode::from(2)
}

fn read_text(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    String::from_utf8(bytes).map_err(|_| format!("{}: not UTF-8", path.display()))
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Run `tastir plan`.
pub fn run(args: &[String]) -> ExitCode {
    let Some(a) = parse(args) else {
        return fail(USAGE);
    };
    let intent_text = match read_text(&a.intent) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    let profile_text = match read_text(&a.profile) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    let intent_label = a.intent.display().to_string();
    let profile_label = a.profile.display().to_string();
    let intent = match read_intent(&intent_label, &intent_text) {
        Ok(i) => i,
        Err(e) => return fail(e),
    };
    let base = a.intent.parent().unwrap_or(Path::new("")).to_path_buf();
    let (fonts, notes) = match load_fonts(&intent, |file| {
        let p = base.join(file);
        std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))
    }) {
        Ok(x) => x,
        Err(e) => return fail(e),
    };
    let report = match plan(
        Source {
            label: &intent_label,
            uri: Some(&intent_label),
            text: &intent_text,
        },
        Source {
            label: &profile_label,
            uri: Some(&profile_label),
            text: &profile_text,
        },
        &fonts,
        true,
    ) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    let text = render(&report);
    let written = match &a.out {
        Some(p) => write(p, &text),
        None => {
            print!("{}", budget::finish(text, a.max_bytes));
            Ok(())
        }
    };
    if let Err(e) = written {
        return fail(e);
    }
    if let Some(p) = &a.contract
        && let Err(e) = write(p, &render_contract(&report))
    {
        return fail(e);
    }
    for n in &notes {
        eprintln!("note: {n}");
    }
    eprintln!("{}", summary_line(&report));
    if report.summary.infeasible > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    /// `--max-bytes` as `check` and `verify` take it (MR, PR.1): a whole number, 0 for none, or
    /// `agent`; anything else is a usage error.
    #[test]
    fn max_bytes_is_parsed_as_the_other_commands_parse_it() {
        let a = parse(&args(&["i.json", "--profile", "p.json"])).unwrap();
        assert_eq!(a.max_bytes, 0);
        let a = parse(&args(&[
            "i.json",
            "--profile",
            "p.json",
            "--max-bytes",
            "agent",
        ]))
        .unwrap();
        assert_eq!(a.max_bytes, budget::AGENT_MAX_BYTES);
        let a = parse(&args(&[
            "--max-bytes",
            "4000",
            "i.json",
            "--profile",
            "p.json",
        ]))
        .unwrap();
        assert_eq!(a.max_bytes, 4000);
        assert!(
            parse(&args(&[
                "i.json",
                "--profile",
                "p.json",
                "--max-bytes",
                "lots"
            ]))
            .is_none()
        );
        assert!(parse(&args(&["i.json", "--profile", "p.json", "--max-bytes"])).is_none());
    }
}
