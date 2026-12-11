//! `tastir measure`: run the browser probe on a page (or read a fragment it wrote), then build
//! the scene with the core.
//!
//! The conversion of a probe fragment (`tastir.probe-fragment/0.1`, see `probe/README.md`) into a
//! scene is the core's ([`tastir_core::fragment`]), shared with every surface through
//! `tastir_surface::measure`: the MCP server, `@tastir/core` and the Python binding give the same
//! scene, byte for byte, for the same fragment and font bytes. What is left here is what only a
//! process does: finding and running the probe ([`probe_script`]), and reading the files it wrote.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::Value;
use tastir_core::scene::Scene;

/// A scene and what the conversion could not compute (one line per element or face).
pub type Measured = tastir_surface::measure::Converted;

/// How the browser probe is run: the options `tastir measure` passes through to it.
#[derive(Debug, Clone, Default)]
pub struct ProbeOptions {
    /// Options given verbatim to the probe (`--viewport WxH`, `--dpr n`, `--settle ms`,
    /// `--chrome path`).
    pub passthrough: Vec<String>,
    /// Resolve system fonts to files (slower; needed for the ink of text in system fonts).
    pub system_fonts: bool,
    /// Write a PNG of the viewport here (the probe's `--screenshot`).
    pub screenshot: Option<PathBuf>,
}

impl ProbeOptions {
    /// Take `flag` (and its value from `rest`) when it is a probe option. True when taken.
    pub fn take(&mut self, flag: &str, rest: &mut std::slice::Iter<'_, String>) -> bool {
        match flag {
            "--viewport" | "--dpr" | "--settle" | "--chrome" => {
                self.passthrough.push(flag.to_owned());
                self.passthrough.extend(rest.next().cloned());
                true
            }
            "--system-fonts" => {
                self.system_fonts = true;
                true
            }
            "--screenshot" => {
                self.screenshot = rest.next().map(PathBuf::from);
                true
            }
            _ => false,
        }
    }
}

/// What to tell someone whose probe cannot be found.
pub const PROBE_NOT_FOUND: &str = "cannot find the probe (@tastir/probe), which measures a page in Chromium. \
Install it with `npm install @tastir/probe` in this directory or one above it, or with `npm install --global @tastir/probe`, \
or set TASTIR_PROBE to its script (node_modules/@tastir/probe/dist/cli.js). \
It needs Node 24.16 or later and Chromium: `npx playwright-core install chromium-headless-shell`. \
A fragment the probe already wrote is measured without it: tastir measure --fragment <fragment.json>";

/// The script of the probe package inside a `node_modules` directory.
fn package_script(node_modules: &Path) -> PathBuf {
    node_modules
        .join("@tastir")
        .join("probe")
        .join("dist")
        .join("cli.js")
}

fn is_script(p: &Path) -> bool {
    matches!(
        p.extension().and_then(|e| e.to_str()),
        Some("js" | "mjs" | "cjs" | "ts")
    )
}

/// The probe's script behind a `tastir-probe` command found in `dir` (a directory of `PATH`):
/// the file the command links to (npm links it to the package's `dist/cli.js` on macOS and
/// Linux), or the package beside the command: npm's Windows shims sit next to a `node_modules`
/// (a global install) or inside one (`node_modules/.bin`), and a global prefix keeps its packages
/// in `../lib/node_modules`.
fn script_behind(command: &Path, dir: &Path) -> Option<PathBuf> {
    if command
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink())
        && let Ok(target) = std::fs::canonicalize(command)
        && is_script(&target)
    {
        return Some(target);
    }
    [
        package_script(&dir.join("node_modules")),
        package_script(&dir.join("..")),
        package_script(&dir.join("..").join("lib").join("node_modules")),
    ]
    .into_iter()
    .find(|p| p.is_file())
}

/// Find the probe's script, in this order (`node` runs it):
///
/// 1. `TASTIR_PROBE`: the path of the script, as given;
/// 2. the package `@tastir/probe` in the `node_modules` of `cwd` or of a directory above it
///    (`npm install @tastir/probe`), as Node itself resolves a package;
/// 3. the command `tastir-probe` on `path` (`npm install --global @tastir/probe`), followed to the
///    package's script;
/// 4. `probe/src/cli.ts` under `cwd`: a checkout of the repository.
///
/// Otherwise [`PROBE_NOT_FOUND`], which says how to install it.
pub fn find_probe(
    env_probe: Option<std::ffi::OsString>,
    cwd: &Path,
    path: Option<std::ffi::OsString>,
) -> Result<PathBuf, String> {
    if let Some(p) = env_probe.filter(|p| !p.is_empty()) {
        let p = PathBuf::from(p);
        return if p.is_file() {
            Ok(p)
        } else {
            Err(format!(
                "TASTIR_PROBE is {}, which is not a file: set it to the probe's script (node_modules/@tastir/probe/dist/cli.js)",
                p.display()
            ))
        };
    }
    if let Some(found) = cwd
        .ancestors()
        .map(|d| package_script(&d.join("node_modules")))
        .find(|p| p.is_file())
    {
        return Ok(found);
    }
    for dir in path.iter().flat_map(std::env::split_paths) {
        for name in ["tastir-probe", "tastir-probe.cmd"] {
            let command = dir.join(name);
            if command.is_file() {
                return script_behind(&command, &dir).ok_or_else(|| {
                    format!(
                        "{} is on PATH, but the script of @tastir/probe is not beside it: set TASTIR_PROBE to that script (node_modules/@tastir/probe/dist/cli.js)",
                        command.display()
                    )
                });
            }
        }
    }
    let checkout = cwd.join("probe").join("src").join("cli.ts");
    if checkout.is_file() {
        return Ok(checkout);
    }
    Err(PROBE_NOT_FOUND.to_owned())
}

/// The probe's script for this process: [`find_probe`] with its environment and working directory.
pub fn probe_script() -> Result<PathBuf, String> {
    let cwd =
        std::env::current_dir().map_err(|e| format!("cannot read the working directory: {e}"))?;
    find_probe(
        std::env::var_os("TASTIR_PROBE"),
        &cwd,
        std::env::var_os("PATH"),
    )
}

/// A fresh scratch directory for one probe run.
fn scratch_dir(what: &str) -> PathBuf {
    static RUNS: AtomicU32 = AtomicU32::new(0);
    std::env::temp_dir().join(format!(
        "tastir-{what}-{}-{}",
        std::process::id(),
        RUNS.fetch_add(1, Ordering::Relaxed)
    ))
}

/// Build the scene of a fragment file, reading font bytes from `fonts_dir` (and system fonts from
/// their paths): `tastir_surface::measure::convert_with_files`.
pub fn measure_fragment(fragment_path: &Path, fonts_dir: &Path) -> Result<Measured, String> {
    let fragment: Value = std::fs::read_to_string(fragment_path)
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
        .map_err(|e| format!("{}: {e}", fragment_path.display()))?;
    tastir_surface::measure::convert_with_files(&fragment, fonts_dir)
}

/// Run the probe on `page` (a path or URL) and build its scene: what `tastir measure` does.
pub fn measure_page(page: &str, opts: &ProbeOptions) -> Result<Measured, String> {
    let work = scratch_dir("measure");
    let fragment = work.join("fragment.json");
    let fonts_dir = work.join("fonts");
    let script = probe_script()?;
    let mut cmd = std::process::Command::new("node");
    cmd.arg(&script)
        .arg(page)
        .arg("--out")
        .arg(&fragment)
        .arg("--fonts-dir")
        .arg(&fonts_dir)
        .args(&opts.passthrough);
    if let Some(png) = &opts.screenshot {
        cmd.arg("--screenshot").arg(png);
    }
    if !opts.system_fonts {
        cmd.arg("--no-system-fonts");
    }
    let result = match cmd.status() {
        Ok(s) if s.success() => measure_fragment(&fragment, &fonts_dir),
        Ok(s) => Err(format!("the probe failed ({s})")),
        Err(e) => Err(format!(
            "cannot run the probe (node {}): {e}",
            script.display()
        )),
    };
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// Write a scene as pretty JSON (to standard output when `out` is `None`, cut to `max_bytes` by
/// the size budget when that is not 0; a file is always written whole).
pub fn write_scene_budgeted(
    scene: &Scene,
    out: Option<&Path>,
    max_bytes: usize,
) -> Result<(), String> {
    let text = tastir_surface::measure::scene_text(scene);
    match out {
        Some(p) => std::fs::write(p, text).map_err(|e| format!("{}: {e}", p.display())),
        None => {
            print!("{}", tastir_surface::budget::finish(text, max_bytes));
            Ok(())
        }
    }
}

/// Write a scene as pretty JSON (to standard output when `out` is `None`).
pub fn write_scene(scene: &Scene, out: Option<&Path>) -> Result<(), String> {
    write_scene_budgeted(scene, out, 0)
}

/// `tastir measure`: run the browser probe on a page (or read a fragment it wrote), then build the
/// scene with the core. The probe is found by [`probe_script`]: `TASTIR_PROBE`, the installed
/// package `@tastir/probe`, or a checkout of the repository (`npm --prefix probe ci` once).
///
/// Exit codes: 0 a valid scene; 2 usage, I/O, or a measurement that could not be made (the page
/// or the fragment is missing, the probe or the browser did not run, the scene it built is not
/// valid). A `measure` judges nothing, so it never exits 1, which other commands keep for a
/// verdict (a violation, a rejected edit): MR, PR.1, where it used to exit 1 on a failed
/// measurement.
pub fn command(args: &[String], usage: &str) -> ExitCode {
    let mut page = None;
    let mut fragment_path = None;
    let mut fonts_dir = None;
    let mut out = None;
    let mut max_bytes = 0;
    let mut opts = ProbeOptions::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--max-bytes" => match it
                .next()
                .map(|v| tastir_surface::budget::parse_max_bytes(v))
            {
                Some(Ok(n)) => max_bytes = n,
                Some(Err(e)) => {
                    eprintln!("{e}");
                    return ExitCode::from(2);
                }
                None => {
                    eprintln!("{usage}");
                    return ExitCode::from(2);
                }
            },
            "--fragment" => fragment_path = it.next().map(PathBuf::from),
            "--fonts-dir" => fonts_dir = it.next().map(PathBuf::from),
            "--out" => out = it.next().map(PathBuf::from),
            flag if opts.take(flag, &mut it) => {}
            s if !s.starts_with("--") && page.is_none() => page = Some(s.to_owned()),
            _ => {
                eprintln!("{usage}");
                return ExitCode::from(2);
            }
        }
    }
    let result = match (fragment_path, page) {
        (Some(f), None) if opts.screenshot.is_none() => {
            let dir = fonts_dir.unwrap_or_else(|| f.with_extension("fonts"));
            measure_fragment(&f, &dir)
        }
        (None, Some(page)) => measure_page(&page, &opts),
        _ => {
            eprintln!("{usage}");
            return ExitCode::from(2);
        }
    };
    let measured = match result {
        Ok(m) => m,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    for n in &measured.notes {
        eprintln!("note: {n}");
    }
    let issues = tastir_core::validate::scene(&measured.scene);
    if let Err(e) = write_scene_budgeted(&measured.scene, out.as_deref(), max_bytes) {
        eprintln!("{e}");
        return ExitCode::from(2);
    }
    if !issues.is_empty() {
        eprintln!("the scene is not valid:");
        for i in &issues {
            eprintln!("  {i}");
        }
        return ExitCode::from(2);
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A measurement that cannot be made exits 2, never 1, which is a verdict elsewhere
    /// (MR, PR.1: it exited 1).
    #[test]
    fn a_failed_measurement_exits_2() {
        let args: Vec<String> = ["--fragment", "/nonexistent/tastir-pr1/fragment.json"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        assert_eq!(
            format!("{:?}", command(&args, "usage")),
            format!("{:?}", ExitCode::from(2))
        );
    }

    /// A fresh directory for one test.
    fn tree(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("tastir-find-probe-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn touch(p: &Path) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "").unwrap();
    }

    #[test]
    fn the_probe_is_found_in_the_documented_order() {
        let root = tree("order");
        let project = root.join("project");
        let deep = project.join("src").join("pages");
        std::fs::create_dir_all(&deep).unwrap();
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let path = Some(bin.clone().into_os_string());

        // Nothing installed: the message says how to install it.
        assert_eq!(
            find_probe(None, &deep, path.clone()).unwrap_err(),
            PROBE_NOT_FOUND
        );
        assert!(PROBE_NOT_FOUND.contains("npm install @tastir/probe"));
        assert!(PROBE_NOT_FOUND.contains("npx playwright-core install chromium-headless-shell"));

        // 4. A checkout of the repository, from its root.
        touch(&deep.join("probe/src/cli.ts"));
        assert_eq!(
            find_probe(None, &deep, path.clone()).unwrap(),
            deep.join("probe/src/cli.ts")
        );

        // 3. A global install: `tastir-probe` on PATH, beside the package (npm on Windows).
        touch(&bin.join("tastir-probe.cmd"));
        let global = package_script(&bin.join("node_modules"));
        touch(&global);
        assert_eq!(find_probe(None, &deep, path.clone()).unwrap(), global);

        // 2. The package in a node_modules above the working directory.
        let local = package_script(&project.join("node_modules"));
        touch(&local);
        assert_eq!(find_probe(None, &deep, path.clone()).unwrap(), local);

        // 1. TASTIR_PROBE first; a name that is not a file is said, not run.
        let explicit = root.join("elsewhere/cli.js");
        touch(&explicit);
        assert_eq!(
            find_probe(Some(explicit.clone().into_os_string()), &deep, path.clone()).unwrap(),
            explicit
        );
        let e = find_probe(Some(root.join("none.js").into_os_string()), &deep, path).unwrap_err();
        assert!(e.starts_with("TASTIR_PROBE is "), "{e}");
        assert!(
            e.contains("which is not a file: set it to the probe's script"),
            "{e}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// npm links a global `tastir-probe` to the package's `dist/cli.js` on macOS and Linux.
    #[cfg(unix)]
    #[test]
    fn a_tastir_probe_command_is_followed_to_the_script_it_links_to() {
        let root = tree("link");
        let script = package_script(&root.join("lib/node_modules"));
        touch(&script);
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::os::unix::fs::symlink(&script, bin.join("tastir-probe")).unwrap();
        let found = find_probe(None, &root.join("cwd"), Some(bin.into_os_string())).unwrap();
        assert_eq!(found, std::fs::canonicalize(&script).unwrap());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// npm's shim in a local `node_modules/.bin` on Windows: the package is its parent's.
    #[test]
    fn a_tastir_probe_shim_in_node_modules_bin_finds_the_package() {
        let root = tree("bin-shim");
        let modules = root.join("project/node_modules");
        touch(&modules.join(".bin/tastir-probe.cmd"));
        let script = package_script(&modules);
        touch(&script);
        let found = find_probe(None, &root, Some(modules.join(".bin").into_os_string())).unwrap();
        assert_eq!(found, package_script(&modules.join(".bin").join("..")));
        assert!(found.is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_tastir_probe_command_without_its_package_is_said() {
        let root = tree("stray");
        let bin = root.join("bin");
        touch(&bin.join("tastir-probe"));
        let e = find_probe(None, &root, Some(bin.into_os_string())).unwrap_err();
        assert!(
            e.contains("is on PATH, but the script of @tastir/probe is not beside it"),
            "{e}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
