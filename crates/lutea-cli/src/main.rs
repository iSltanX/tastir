//! `lutea` — the command line:
//!
//! ```text
//! lutea schema --out <dir>     write the generated JSON Schemas
//! lutea schema --check <dir>   fail if the schemas in <dir> differ from the generated ones
//! lutea validate <file>...     read each document, check it against its format, report issues
//! lutea conformance-impl       speak the conformance protocol (JSON Lines) on stdin/stdout
//! lutea measure <page.html|url> [--out scene.json] [--viewport WxH] [--dpr n] [--system-fonts]
//! lutea measure --fragment <fragment.json> [--fonts-dir <dir>] [--out scene.json]
//! ```
//!
//! Exit codes: 0 success, 1 a check or validation failed, 2 usage or I/O error.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use lutea_core::Document;

mod check;
mod measure;

const USAGE: &str = "usage:
  lutea schema --out <dir>
  lutea schema --check <dir>
  lutea validate <file>...
  lutea conformance-impl
  lutea measure <page.html|url> [--out scene.json] [--viewport WxH] [--dpr n] [--system-fonts]
  lutea measure --fragment <fragment.json> [--fonts-dir <dir>] [--out scene.json]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("schema") => schema(&args[1..]),
        Some("validate") if args.len() > 1 => validate(&args[1..]),
        Some("conformance-impl") if args.len() == 1 => conformance_impl(),
        Some("measure") if args.len() > 1 => measure_cmd(&args[1..]),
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

/// `lutea measure`: run the browser probe on a page (or read a fragment it wrote), then build the
/// scene with the core. The probe is `node probe/src/cli.ts` from the working directory, or the
/// script named by `LUTEA_PROBE`; it needs `npm --prefix probe install` once.
fn measure_cmd(args: &[String]) -> ExitCode {
    let mut page = None;
    let mut fragment_path = None;
    let mut fonts_dir = None;
    let mut out = None;
    let mut probe_args: Vec<String> = Vec::new();
    let mut system_fonts = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--fragment" => fragment_path = it.next().map(PathBuf::from),
            "--fonts-dir" => fonts_dir = it.next().map(PathBuf::from),
            "--out" => out = it.next().map(PathBuf::from),
            "--viewport" | "--dpr" | "--settle" | "--chrome" => {
                probe_args.push(a.clone());
                probe_args.extend(it.next().cloned());
            }
            "--system-fonts" => system_fonts = true,
            s if !s.starts_with("--") && page.is_none() => page = Some(s.to_owned()),
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    let work = std::env::temp_dir().join(format!("lutea-measure-{}", std::process::id()));
    let (fragment_path, fonts_dir) = match (fragment_path, page) {
        (Some(f), None) => {
            let dir = fonts_dir.unwrap_or_else(|| f.with_extension("fonts"));
            (f, dir)
        }
        (None, Some(page)) => {
            let f = work.join("fragment.json");
            let dir = work.join("fonts");
            let script = std::env::var("LUTEA_PROBE").unwrap_or_else(|_| "probe/src/cli.ts".into());
            let mut cmd = std::process::Command::new("node");
            cmd.arg(&script)
                .arg(&page)
                .arg("--out")
                .arg(&f)
                .arg("--fonts-dir")
                .arg(&dir);
            cmd.args(&probe_args);
            if !system_fonts {
                cmd.arg("--no-system-fonts");
            }
            match cmd.status() {
                Ok(s) if s.success() => {}
                Ok(s) => {
                    eprintln!("the probe failed ({s})");
                    return ExitCode::from(2);
                }
                Err(e) => {
                    eprintln!("cannot run the probe (node {script}): {e}");
                    return ExitCode::from(2);
                }
            }
            (f, dir)
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let fragment: serde_json::Value = match std::fs::read_to_string(&fragment_path)
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
    {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{}: {e}", fragment_path.display());
            return ExitCode::from(2);
        }
    };
    // Font bytes: web fonts from the directory the probe saved them in (by fingerprint), system
    // fonts from their path. A collection is read only when it is a single face (the core takes
    // one face per file in M1).
    let mut bytes = |face: &serde_json::Value| -> Result<Vec<u8>, String> {
        match face["file"]["kind"].as_str() {
            Some("web") => {
                let name = face["bytes_path"]
                    .as_str()
                    .ok_or("the probe did not save its bytes")?;
                std::fs::read(fonts_dir.join(name)).map_err(|e| format!("{name}: {e}"))
            }
            Some("system") => {
                if face["file"]["collection"].as_bool() == Some(true) {
                    return Err("a face inside a font collection".into());
                }
                let path = face["file"]["path"].as_str().ok_or("no path")?;
                std::fs::read(path).map_err(|e| format!("{path}: {e}"))
            }
            _ => Err("the probe could not tell which file drew the text".into()),
        }
    };
    let result = measure::scene_from_fragment(&fragment, &mut bytes);
    let _ = std::fs::remove_dir_all(&work);
    let measured = match result {
        Ok(m) => m,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    for n in &measured.notes {
        eprintln!("note: {n}");
    }
    let doc = Document::Scene(Box::new(measured.scene));
    let issues = doc.validate();
    let text = match &doc {
        Document::Scene(s) => serde_json::to_string_pretty(s).expect("a scene serialises"),
        _ => unreachable!(),
    };
    let written = match &out {
        Some(p) => std::fs::write(p, text + "\n").map_err(|e| format!("{}: {e}", p.display())),
        None => {
            println!("{text}");
            Ok(())
        }
    };
    if let Err(e) = written {
        eprintln!("{e}");
        return ExitCode::from(2);
    }
    if !issues.is_empty() {
        eprintln!("the scene is not valid:");
        for i in &issues {
            eprintln!("  {i}");
        }
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}
