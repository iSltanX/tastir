//! `tastir measure`: a probe fragment (`tastir.probe-fragment/0.1`, see `probe/README.md`) plus the
//! font bytes it names become a Tastir scene.
//!
//! The probe reports what the browser knows (boxes, lines, clusters, baselines, the faces that
//! drew each piece of text); the core adds what only the font files know (bidi runs, shaping,
//! analytic ink). Every number the core adds is `core-analytic`; every number the probe gave is
//! `adapter`. What cannot be computed stays an explicit unknown with its reason, never a guess.
//!
//! [`scene_from_fragment`] is pure: font bytes arrive through a callback, so the conversion is
//! tested without a browser. The command around it runs the probe and reads the files.
//!
//! Decisions taken here (M1 integration), each recorded in the scene or the notes it returns:
//! - The pen origin of a line piece is the left edge of its leftmost rendered cluster on the
//!   line's baseline (`probe/README.md`: clusters are reported per code point range with the
//!   browser's own rectangles). Collapsed white space (clusters without a rectangle) at either end
//!   of a line is left out of the shaped range.
//! - A line drawn with several faces is set piece by piece, one call per face, each piece from its
//!   own leftmost cluster.
//! - The base direction of a line is the text element's computed `direction`.
//! - A variable font with a `wght` axis and no explicit `wght` in `font-variation-settings` is set
//!   at `wght` = the computed `font-weight` (what Chromium does for a variable face).
//! - `TextLine.layout` is the probe's line box: the union of the line's Range rectangles, i.e.
//!   the content area of the font (ascent + descent), not the CSS line box.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::{Map, Value, json};
use tastir_core::common::{Direction, FontId, Point, Rect, UnknownReason};
use tastir_core::scene::{FontFile, Scene};
use tastir_core::text::TextRange;
use tastir_core::typeset::metrics::ARABIC_STACKING_CORPUS;
use tastir_core::typeset::{Font, LineRequest, font_face, typeset_line};

/// The fragment format this conversion reads.
pub const FRAGMENT_FORMAT: &str = "tastir.probe-fragment/0.1";

/// A scene and what the conversion could not compute (one line per element or face).
pub struct Measured {
    /// The scene.
    pub scene: Scene,
    /// Human-readable notes: fonts not loaded, lines whose ink is unknown, and why.
    pub notes: Vec<String>,
}

fn reason_str(r: UnknownReason) -> &'static str {
    match r {
        UnknownReason::NotComputed => "not-computed",
        UnknownReason::FontFileUnavailable => "font-file-unavailable",
        UnknownReason::GlyphOutlineMissing => "glyph-outline-missing",
        UnknownReason::UnsupportedByAdapter => "unsupported-by-adapter",
        UnknownReason::NotApplicable => "not-applicable",
        UnknownReason::AdapterPerturbed => "adapter-perturbed",
    }
}

fn unknown(r: UnknownReason) -> Value {
    json!({"unknown": reason_str(r)})
}

/// The probe writes `{"unknown": reason, "detail": text}`; the scene keeps the reason only.
fn is_unknown(v: &Value) -> bool {
    v.get("unknown").is_some()
}

fn strip_detail(v: &Value) -> Value {
    if is_unknown(v) {
        json!({"unknown": v["unknown"]})
    } else {
        v.clone()
    }
}

fn rect_of(v: &Value) -> Option<Rect> {
    if v.is_null() || is_unknown(v) {
        return None;
    }
    Some(Rect {
        x0: v.get("x0")?.as_f64()?,
        y0: v.get("y0")?.as_f64()?,
        x1: v.get("x1")?.as_f64()?,
        y1: v.get("y1")?.as_f64()?,
    })
}

fn union(a: Option<Rect>, b: Rect) -> Rect {
    match a {
        None => b,
        Some(a) => Rect {
            x0: a.x0.min(b.x0),
            y0: a.y0.min(b.y0),
            x1: a.x1.max(b.x1),
            y1: a.y1.max(b.y1),
        },
    }
}

fn px(v: Option<&Value>) -> Option<f64> {
    v?.as_str()?.strip_suffix("px")?.trim().parse().ok()
}

fn direction(v: Option<&Value>) -> Direction {
    match v.and_then(Value::as_str) {
        Some("rtl") => Direction::Rtl,
        _ => Direction::Ltr,
    }
}

fn copy(src: &Value, dst: &mut Map<String, Value>, keys: &[&str]) {
    for k in keys {
        if let Some(v) = src.get(*k)
            && !v.is_null()
        {
            dst.insert((*k).to_owned(), strip_detail(v));
        }
    }
}

/// The face of the fragment, loaded (at its variation location) or the reason it is not.
type LoadedFont = Result<Font, (UnknownReason, String)>;

/// User-space variation location: explicit `font-variation-settings` from the probe, and `wght`
/// from the computed weight when the face is variable and the page did not set `wght` itself.
fn location(face: &Value, font: &Font) -> BTreeMap<String, f64> {
    let mut loc: BTreeMap<String, f64> = face
        .get("variations")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_f64()?)))
                .collect()
        })
        .unwrap_or_default();
    let axes = font.axes();
    if let Some(w) = face.get("weight").and_then(Value::as_f64)
        && !loc.contains_key("wght")
        && let Some(axis) = axes.iter().find(|a| a.tag == "wght")
    {
        loc.insert("wght".into(), w.clamp(axis.min, axis.max));
    }
    loc
}

fn load_face(face: &Value, bytes: &mut dyn FnMut(&Value) -> Result<Vec<u8>, String>) -> LoadedFont {
    let data = bytes(face).map_err(|e| (UnknownReason::FontFileUnavailable, e))?;
    let font = Font::from_bytes(data).map_err(|e| {
        (
            UnknownReason::FontFileUnavailable,
            format!("not a font the core reads: {e}"),
        )
    })?;
    let loc = location(face, &font);
    if loc.is_empty() {
        return Ok(font);
    }
    font.with_variations(&loc).map_err(|e| {
        (
            UnknownReason::NotComputed,
            format!("variation location {loc:?}: {e}"),
        )
    })
}

fn font_file(face: &Value) -> Value {
    let f = &face["file"];
    match f.get("kind").and_then(Value::as_str) {
        Some("web") => json!({"kind": "web", "uri": f["uri"]}),
        Some("system") => json!({"kind": "system", "path": f["path"]}),
        _ => json!({"kind": "unresolved"}),
    }
}

/// One piece of a line: a code point range drawn by one face, and its leftmost rendered x.
struct Piece {
    start: u32,
    end: u32,
    font: Option<String>,
    left: f64,
}

/// The pieces of line `local` of a text node: rendered clusters (with a rectangle) only, split
/// where the face changes.
fn pieces(node: &Value, local: u64, line_range: (u32, u32)) -> Vec<Piece> {
    let segments: Vec<(u32, u32, Option<String>)> =
        match node.get("segments").and_then(Value::as_array) {
            Some(segs) if !segs.is_empty() => segs
                .iter()
                .filter_map(|s| {
                    let r = &s["range"];
                    Some((
                        r["start"].as_u64()? as u32,
                        r["end"].as_u64()? as u32,
                        s["font"].as_str().map(str::to_owned),
                    ))
                })
                .collect(),
            _ => vec![(
                line_range.0,
                line_range.1,
                node["font"].as_str().map(str::to_owned),
            )],
        };
    let face_at = |cp: u32| {
        segments
            .iter()
            .find(|(a, b, _)| *a <= cp && cp < *b)
            .and_then(|(_, _, f)| f.clone())
    };
    let mut out: Vec<Piece> = Vec::new();
    for c in node["clusters"].as_array().into_iter().flatten() {
        if c["line"].as_u64() != Some(local) {
            continue;
        }
        let Some(rect) = rect_of(&c["rect"]) else {
            continue;
        };
        let (Some(a), Some(b)) = (c["range"]["start"].as_u64(), c["range"]["end"].as_u64()) else {
            continue;
        };
        let (a, b) = (a as u32, b as u32);
        if a < line_range.0 || b > line_range.1 {
            continue;
        }
        let face = face_at(a);
        match out.last_mut() {
            Some(p) if p.font == face && p.end == a => {
                p.end = b;
                p.left = p.left.min(rect.x0);
            }
            _ => out.push(Piece {
                start: a,
                end: b,
                font: face,
                left: rect.x0,
            }),
        }
    }
    out
}

/// Convert a probe fragment into a scene. `bytes` returns the bytes of a fragment face (its
/// `fonts[]` entry), or why they are unavailable.
pub fn scene_from_fragment(
    fragment: &Value,
    bytes: &mut dyn FnMut(&Value) -> Result<Vec<u8>, String>,
) -> Result<Measured, String> {
    if fragment["format"].as_str() != Some(FRAGMENT_FORMAT) {
        return Err(format!("not a {FRAGMENT_FORMAT} document"));
    }
    let mut notes = Vec::new();
    // What the probe warned of (a web font face whose load failed, a style sheet it could not
    // read, a running animation) is said, never dropped (MR, PR.1): a page whose web fonts did not
    // load is drawn, and measured, in its fallback fonts.
    for w in fragment["diagnostics"]["warnings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        notes.push(format!("probe: {w}"));
    }
    let page = &fragment["page"];

    // Frames: the first is the page (the root), with the viewport and device pixel ratio.
    let mut frames = Vec::new();
    let mut root = None;
    for (i, f) in fragment["frames"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let mut m = Map::new();
        copy(
            f,
            &mut m,
            &["id", "parent", "unit", "y_axis", "direction", "transform"],
        );
        if i == 0 {
            root = f["id"].as_str().map(str::to_owned);
            m.insert("extent".into(), page["viewport"]["extent"].clone());
            m.insert(
                "device_pixel_ratio".into(),
                page["device_pixel_ratio"].clone(),
            );
            m.entry("direction")
                .or_insert_with(|| page["direction"].clone());
        }
        frames.push(Value::Object(m));
    }
    let root = root.ok_or("the fragment has no frame")?;

    // Fonts: load each face the browser drew with; the scene face carries what was measured.
    let mut loaded: HashMap<String, LoadedFont> = HashMap::new();
    let mut fonts = Vec::new();
    for face in fragment["fonts"].as_array().into_iter().flatten() {
        let id = face["id"].as_str().ok_or("a font without id")?.to_owned();
        let requested = face["requested"].as_str().map(str::to_owned);
        let font = load_face(face, bytes);
        let scene_face = match &font {
            Ok(f) => {
                let file: FontFile =
                    serde_json::from_value(font_file(face)).map_err(|e| e.to_string())?;
                serde_json::to_value(font_face(
                    f,
                    FontId::from(id.as_str()),
                    file,
                    requested,
                    Some(ARABIC_STACKING_CORPUS),
                ))
                .map_err(|e| e.to_string())?
            }
            Err((reason, why)) => {
                notes.push(format!("font {id}: {} ({why})", reason_str(*reason)));
                let mut m = Map::new();
                m.insert("id".into(), json!(id));
                if let Some(r) = &requested {
                    m.insert("requested".into(), json!(r));
                }
                m.insert(
                    "family".into(),
                    face["family"]
                        .as_str()
                        .map_or(unknown(UnknownReason::NotComputed), |f| json!(f)),
                );
                m.insert("file".into(), font_file(face));
                m.insert(
                    "sha256".into(),
                    face["sha256"]
                        .as_str()
                        .map_or(unknown(*reason), |s| json!(s)),
                );
                m.insert(
                    "units_per_em".into(),
                    face["units_per_em"]
                        .as_u64()
                        .map_or(unknown(*reason), |u| json!(u)),
                );
                Value::Object(m)
            }
        };
        fonts.push(scene_face);
        loaded.insert(id, font);
    }

    let mut elements = Vec::new();
    for e in fragment["elements"].as_array().into_iter().flatten() {
        let mut m = Map::new();
        copy(
            e,
            &mut m,
            &[
                "id",
                "kind",
                "frame",
                "parent",
                "paint_order",
                "tag",
                "direction",
            ],
        );
        m.insert(
            "anchor".into(),
            json!({"kind": "css-selector", "selector": e["anchor"]["selector"]}),
        );
        if let Some(clip) = rect_of(&e["clip"]) {
            m.insert("clip".into(), json!(clip));
        }
        let p = &e["paint"];
        let mut paint = Map::new();
        copy(p, &mut paint, &["color", "background", "opacity"]);
        if !paint.is_empty() {
            m.insert("paint".into(), Value::Object(paint));
        }
        let computed: Map<String, Value> = e["computed"]
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(_, v)| v.is_string())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        m.insert("computed".into(), Value::Object(computed));

        let mut geometry = Map::new();
        if rect_of(&e["geometry"]["layout"]["rect"]).is_some() {
            geometry.insert(
                "layout".into(),
                json!({"rect": e["geometry"]["layout"]["rect"], "source": "adapter"}),
            );
        }

        if let Some(text) = e.get("text").filter(|t| !t.is_null()) {
            let (block, ink, control) = text_block(e, text, &loaded, &mut notes)?;
            m.insert("text".into(), block);
            if let Some(ink) = ink {
                geometry.insert("ink".into(), ink);
            }
            if let Some(control) = control {
                geometry.insert("control".into(), control);
            }
        }
        m.insert("geometry".into(), Value::Object(geometry));
        elements.push(Value::Object(m));
    }

    let a = &fragment["adapter"];
    let mut adapter = Map::new();
    copy(a, &mut adapter, &["name", "version", "engine", "platform"]);
    let mut source = Map::new();
    source.insert("media".into(), json!("html"));
    copy(&fragment["source"], &mut source, &["uri", "sha256"]);

    let scene = json!({
        "format": "tastir.scene/0.2",
        "source": source,
        "adapter": adapter,
        "root_frame": root,
        "frames": frames,
        "fonts": fonts,
        "elements": elements,
    });
    let scene: Scene = serde_json::from_value(scene).map_err(|e| format!("scene: {e}"))?;
    Ok(Measured { scene, notes })
}

/// Text block, element ink and element control box of a text element.
fn text_block(
    e: &Value,
    text: &Value,
    loaded: &HashMap<String, LoadedFont>,
    notes: &mut Vec<String>,
) -> Result<(Value, Option<Value>, Option<Value>), String> {
    let id = e["id"].as_str().unwrap_or("?");
    let content = text["content"].as_str().ok_or("text without content")?;
    let size = px(e["computed"].get("font-size"));
    let lang = e["language"].as_str().map(str::to_owned);
    let dir = direction(e.get("direction"));
    let mut lines = Vec::new();
    let mut runs = Vec::new();
    let (mut ink, mut control): (Option<Rect>, Option<Rect>) = (None, None);
    let mut ink_unknown: Option<UnknownReason> = None;
    let mut fail = |reason: UnknownReason, why: String, notes: &mut Vec<String>| {
        notes.push(format!("{id}: ink {} ({why})", reason_str(reason)));
        ink_unknown.get_or_insert(reason);
    };
    for node in text["nodes"].as_array().into_iter().flatten() {
        let Some(node_lines) = node["lines"].as_array() else {
            fail(
                UnknownReason::UnsupportedByAdapter,
                "lines unknown".into(),
                notes,
            );
            continue;
        };
        for (local, line) in node_lines.iter().enumerate() {
            let (Some(a), Some(b)) = (
                line["range"]["start"].as_u64(),
                line["range"]["end"].as_u64(),
            ) else {
                continue;
            };
            let Some(layout) = rect_of(&line["box"]) else {
                fail(
                    UnknownReason::UnsupportedByAdapter,
                    "line box unknown".into(),
                    notes,
                );
                continue;
            };
            let index = lines.len() as u32;
            lines.push(json!({
                "range": {"start": a, "end": b, "unit": "codepoint"},
                "layout": layout,
                "baseline": strip_detail(&line["baseline"]),
            }));
            let Some(baseline) = line["baseline"].as_f64() else {
                // The probe's own reason (for example `adapter-perturbed`), when it gave one.
                let reason =
                    serde_json::from_value::<UnknownReason>(line["baseline"]["unknown"].clone())
                        .unwrap_or(UnknownReason::UnsupportedByAdapter);
                fail(reason, format!("line {index}: no baseline"), notes);
                continue;
            };
            let Some(size) = size else {
                fail(
                    UnknownReason::NotComputed,
                    "font-size is not in px".into(),
                    notes,
                );
                continue;
            };
            for piece in pieces(node, local as u64, (a as u32, b as u32)) {
                let Some(face) = piece.font.as_deref() else {
                    fail(
                        UnknownReason::NotComputed,
                        format!("line {index}: a cluster drawn by several faces"),
                        notes,
                    );
                    continue;
                };
                let font = match loaded.get(face) {
                    Some(Ok(f)) => f,
                    Some(Err((reason, _))) => {
                        fail(*reason, format!("line {index}: face {face}"), notes);
                        continue;
                    }
                    None => {
                        fail(
                            UnknownReason::NotComputed,
                            format!("line {index}: unknown face {face}"),
                            notes,
                        );
                        continue;
                    }
                };
                let req = LineRequest {
                    text: content,
                    line: TextRange::codepoints(piece.start, piece.end),
                    base_direction: Some(dir),
                    language: lang.as_deref(),
                    font_size: size,
                    origin: Point {
                        x: piece.left,
                        y: baseline,
                    },
                };
                let set = typeset_line(font, &req).map_err(|e| format!("{id}: {e}"))?;
                if set.outlines_missing {
                    fail(
                        UnknownReason::GlyphOutlineMissing,
                        format!("line {index}"),
                        notes,
                    );
                }
                if let Some(r) = set.ink {
                    ink = Some(union(ink, r));
                }
                if let Some(r) = set.control {
                    control = Some(union(control, r));
                }
                for run in &set.runs {
                    let r = run.to_scene(FontId::from(face), size, Some(index), lang.clone());
                    runs.push(serde_json::to_value(r).map_err(|e| e.to_string())?);
                }
            }
        }
    }
    let geometry = |r: Option<Rect>| match (ink_unknown, r) {
        (Some(reason), _) => Some(unknown(reason)),
        (None, Some(rect)) => Some(json!({"rect": rect, "source": "core-analytic"})),
        (None, None) => None,
    };
    let block = json!({"content": content, "lines": lines, "runs": runs});
    Ok((block, geometry(ink), geometry(control)))
}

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

/// The probe's command line script: `TASTIR_PROBE`, or `probe/src/cli.ts` from the working
/// directory.
pub fn probe_script() -> PathBuf {
    std::env::var_os("TASTIR_PROBE")
        .map_or_else(|| PathBuf::from("probe/src/cli.ts"), PathBuf::from)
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

/// Read the bytes of a fragment face: web fonts from the directory the probe saved them in (by
/// fingerprint), system fonts from their path. A collection is read only when it is a single face
/// (the core takes one face per file in M1).
fn face_bytes(fonts_dir: &Path, face: &Value) -> Result<Vec<u8>, String> {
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
        // The probe's own reason when it gave one (a web font that did not load, system fonts
        // not resolved), so that the note says why and not only that.
        _ => Err(match face["sha256"]["detail"].as_str() {
            Some(why) => format!("the probe has no file for it: {why}"),
            None => "the probe could not tell which file drew the text".into(),
        }),
    }
}

/// Build the scene of a fragment file, reading font bytes from `fonts_dir`.
pub fn measure_fragment(fragment_path: &Path, fonts_dir: &Path) -> Result<Measured, String> {
    let fragment: Value = std::fs::read_to_string(fragment_path)
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
        .map_err(|e| format!("{}: {e}", fragment_path.display()))?;
    scene_from_fragment(&fragment, &mut |face| face_bytes(fonts_dir, face))
}

/// Run the probe on `page` (a path or URL) and build its scene: what `tastir measure` does.
pub fn measure_page(page: &str, opts: &ProbeOptions) -> Result<Measured, String> {
    let work = scratch_dir("measure");
    let fragment = work.join("fragment.json");
    let fonts_dir = work.join("fonts");
    let script = probe_script();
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
    let text = serde_json::to_string_pretty(scene).expect("a scene serialises") + "\n";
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
/// scene with the core. The probe is `node probe/src/cli.ts` from the working directory, or the
/// script named by `TASTIR_PROBE`; it needs `npm --prefix probe install` once.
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
    use tastir_core::common::Measured as M;

    const PLEX_AR: &str = "../../conformance/fonts/IBMPlexSansArabic-Regular.otf";

    /// A one-button page as the probe reports it: «حفظ» in IBM Plex Sans Arabic at 14px, RTL,
    /// with collapsed white space around the word (DOM text "\n  حفظ  "), as in D2's first button.
    fn fragment(font_kind: &str) -> Value {
        let cluster = |a: u32, x0: f64, x1: f64| {
            json!({"range": {"start": a, "end": a + 1, "unit": "codepoint"},
                   "rect": {"x0": x0, "y0": 27.5, "x1": x1, "y1": 48.5}, "line": 0})
        };
        let collapsed = |a: u32| json!({"range": {"start": a, "end": a + 1, "unit": "codepoint"}, "rect": null, "line": 0});
        json!({
            "format": FRAGMENT_FORMAT,
            "source": {"uri": "file:///page.html", "sha256": "00"},
            "adapter": {"name": "tastir-probe", "version": "0.1.0", "engine": "Chromium 159.0.8154.6"},
            "page": {"viewport": {"extent": {"x0": 0, "y0": 0, "x1": 200, "y1": 100}},
                     "device_pixel_ratio": 1, "direction": "ltr"},
            "frames": [{"id": "page", "parent": null, "unit": "css-px", "y_axis": "down",
                        "direction": "ltr", "transform": [1, 0, 0, 1, 0, 0]}],
            "fonts": [{"id": "font-0", "requested": "plex_ar", "family": "IBM Plex Sans Arabic",
                       "weight": 400, "variations": {},
                       "file": {"kind": font_kind, "uri": "file:///plex.otf"},
                       "sha256": "43e4", "units_per_em": 1000, "bytes_path": "plex.otf"}],
            "elements": [{
                "id": "#save", "anchor": {"kind": "css-selector", "selector": "#save", "unique": true},
                "tag": "span", "kind": "text", "parent": null, "frame": "page", "paint_order": 1,
                "direction": "rtl", "language": "ar",
                "geometry": {"layout": {"rect": {"x0": 34, "y0": 27.5, "x1": 60.09375, "y1": 48.5}, "source": "adapter"}},
                "clip": null, "paint": {"color": "rgb(0, 0, 0)", "background": null, "opacity": 1},
                "computed": {"font-size": "14px", "direction": "rtl"},
                "text": {"content": "\n  حفظ  ", "nodes": [{
                    "range": {"start": 0, "end": 8, "unit": "codepoint"}, "font": "font-0",
                    "segments": [{"range": {"start": 0, "end": 8, "unit": "codepoint"}, "font": "font-0"}],
                    "lines": [{"range": {"start": 0, "end": 8, "unit": "codepoint"},
                               "box": {"x0": 34, "y0": 27.5, "x1": 60.09375, "y1": 48.5}, "baseline": 42.5}],
                    "clusters": [collapsed(0), collapsed(1), collapsed(2),
                                 cluster(3, 51.203125, 60.09375), cluster(4, 45.015625, 51.21875),
                                 cluster(5, 34.0, 45.03125), collapsed(6), collapsed(7)]
                }]}
            }],
            "diagnostics": {}
        })
    }

    fn read_plex(_: &Value) -> Result<Vec<u8>, String> {
        std::fs::read(PLEX_AR).map_err(|e| e.to_string())
    }

    #[test]
    fn a_button_becomes_a_valid_scene_with_analytic_ink() {
        let m = scene_from_fragment(&fragment("web"), &mut read_plex).unwrap();
        assert!(m.notes.is_empty(), "{:?}", m.notes);
        let doc = tastir_core::Document::Scene(Box::new(m.scene.clone()));
        assert!(doc.validate().is_empty(), "{:?}", doc.validate());
        let el = &m.scene.elements[0];
        let text = el.text.as_ref().unwrap();
        // Collapsed white space is not shaped: one Arabic RTL run over «حفظ» (code points 3..6).
        assert_eq!(text.runs.len(), 1);
        let run = &text.runs[0];
        assert_eq!((run.range.start, run.range.end), (3, 6));
        assert_eq!(run.script, "Arab");
        assert_eq!(run.direction, Direction::Rtl);
        assert_eq!(run.origin, M::Known(Point { x: 34.0, y: 42.5 }));
        // The ink D2 predicted for this button (results/d2-summary.json, plex_ar-14-0), from the
        // glyph outlines: [34.70, 32.14, 59.80, 42.50] CSS px.
        let M::Known(ink) = el.geometry.ink.as_ref().unwrap() else {
            panic!("ink unknown")
        };
        for (a, b) in [
            (ink.rect.x0, 34.7),
            (ink.rect.y0, 32.14),
            (ink.rect.x1, 59.802),
            (ink.rect.y1, 42.5),
        ] {
            assert!((a - b).abs() < 1e-3, "{a} vs {b}");
        }
        assert_eq!(m.scene.fonts[0].units_per_em, M::Known(1000));
    }

    #[test]
    fn an_unreadable_font_leaves_the_ink_explicitly_unknown() {
        let mut none = |_: &Value| -> Result<Vec<u8>, String> { Err("absent".into()) };
        let m = scene_from_fragment(&fragment("web"), &mut none).unwrap();
        let el = &m.scene.elements[0];
        assert_eq!(
            el.geometry.ink,
            Some(M::unknown(UnknownReason::FontFileUnavailable))
        );
        assert!(el.text.as_ref().unwrap().runs.is_empty());
        assert!(!m.notes.is_empty());
        // The face keeps what the probe knew.
        assert_eq!(m.scene.fonts[0].units_per_em, M::Known(1000));
    }

    /// What the probe warned of reaches the notes, and an unresolved face carries the probe's own
    /// reason (MR, PR.1): a page whose web fonts did not load (a `<base>` after its style sheet)
    /// used to say only that the probe could not tell which file drew the text.
    #[test]
    fn the_probe_warnings_and_its_reasons_are_said() {
        let mut f = fragment("unresolved");
        f["diagnostics"] = json!({"warnings": ["font face \"w2\" has status \"error\""]});
        f["fonts"][0]["sha256"] = json!({"unknown": "font-file-unavailable", "detail": "no downloaded web font has the PostScript name X"});
        let m =
            scene_from_fragment(&f, &mut |face| face_bytes(Path::new("/nowhere"), face)).unwrap();
        assert!(
            m.notes
                .iter()
                .any(|n| n == "probe: font face \"w2\" has status \"error\""),
            "{:?}",
            m.notes
        );
        assert!(
            m.notes
                .iter()
                .any(|n| n.contains("the probe has no file for it: no downloaded web font")),
            "{:?}",
            m.notes
        );
    }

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

    #[test]
    fn a_fragment_of_another_format_is_refused() {
        let mut f = fragment("web");
        f["format"] = json!("something-else");
        assert!(scene_from_fragment(&f, &mut read_plex).is_err());
    }
}
