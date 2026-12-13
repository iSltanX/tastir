//! `tastir repair`: apply an edit to a copy of an HTML page, measure the copy, compare the two
//! scenes, and accept the edit or reject it with its reasons (ADR-0007: no repair without
//! re-measurement).
//!
//! ```text
//! tastir repair <page.html> --element <id> --property <p> --value <v> [--out new.html]
//! tastir repair <page.html> --center <id> [--in <container-id>] --axis block|inline
//!              --target ink|box|baseline --tolerance <css-px> [--offset <css-px>] [--reason <text>]
//! tastir repair <page.html> --request <repair-request.json>
//!   [--out new.html | --in-place] [--via style|rule] [--report report.json] [--trials n]
//!   [--side-tolerance <css-px>] [--before-scene f] [--after-scene f] [--max-bytes n|agent]
//!   [--screenshot-before f.png] [--screenshot-after f.png]
//!   [--viewport WxH] [--dpr n] [--settle ms] [--chrome path] [--system-fonts]
//! ```
//!
//! `--element`, `--property` and `--value` repeat (one edit each); `--center` repeats, each with its
//! own `--in` (the container; default its parent element). The request file is a
//! `tastir.repair-request/0.1` document ([`tastir_core::repair::RepairRequest`]).
//!
//! **The loop.**
//! 1. Measure the page as it is (`tastir measure`): the scene before.
//! 2. Compute the edits: explicit ones verbatim; for an objective without one, the direct
//!    projection of its deviation onto a shift of the subject ([`tastir_core::repair::project`]),
//!    written as `position: relative` with `top` (block axis) or `left` (inline axis).
//! 3. Write them into a copy of the source: in the element's own `style` attribute (default) or as
//!    a rule for its selector (`--via rule`). The user's file is never written, except with
//!    `--in-place` and only once the edit is accepted.
//! 4. Measure the copy, and compare ([`tastir_core::verify::diff`]).
//! 5. While an objective is not met and nothing else went wrong, the response measured between the
//!    renders gives the next value (sensitivity by trial rendering, [`tastir_core::repair::secant`]),
//!    up to `--trials` renders.
//! 6. Accept, or reject because a sibling moved, a wrap changed, a clip appeared, an objective is
//!    not met, or the edit did not take effect.
//!
//! **Why `position: relative` with `top` moves the text alone.** A relatively positioned box is laid
//! out in the normal flow first, then shifted; the boxes after it are placed as if it had not moved
//! (CSS 2.1 §9.4.3), and it does not change the size of its parent. So the label moves and its
//! button, its neighbours and the line it sits on do not. It applies to inline boxes (a label's
//! `span`), where `transform` does not. What it does change: the element paints in the positioned
//! layer (above in-flow siblings it would overlap), and it becomes the containing block of
//! absolutely positioned descendants. The re-measurement checks the rest.
//!
//! The report (`tastir.repair-report/0.1`) goes to `--report` (whole) or standard output, where
//! `--max-bytes` cuts it to a size budget, explicitly (`tastir_surface::budget`). Exit 0 when the
//! edit is accepted, 1 when it is rejected, 2 on a usage or input error.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{Value, json};
use tastir_core::common::{Axis, ElementId, Measured, Quantity, Unit};
use tastir_core::contract::{CenterTarget, Tolerance};
use tastir_core::geom::frames::FrameTree;
use tastir_core::measure::SceneView;
use tastir_core::repair::{self, Edit, RepairRequest, Shift, Via};
use tastir_core::scene::{Scene, SourceAnchor};
use tastir_core::verify::{self, Objective, Reason, Verification, VerifyRequest};

use crate::html_edit;
use crate::measure::{self, ProbeOptions};
use crate::verify::{LAYOUT_UNIT, default_tolerance, summary};

/// Tag of a repair report.
pub const REPORT_FORMAT: &str = "tastir.repair-report/0.1";

/// Renders at most, by default: the projection and two corrections from the measured response.
pub const DEFAULT_TRIALS: u32 = 3;

/// A `--center` given on the command line, before its container is known.
struct CenterArg {
    subject: ElementId,
    container: Option<ElementId>,
}

struct Options {
    page: PathBuf,
    request: RepairRequest,
    centers: Vec<CenterArg>,
    axis: Option<Axis>,
    target: Option<CenterTarget>,
    tolerance: Option<f64>,
    offset: Option<f64>,
    reason: Option<String>,
    out: Option<PathBuf>,
    in_place: bool,
    report: Option<PathBuf>,
    trials: u32,
    side_tolerance: Option<f64>,
    before_scene: Option<PathBuf>,
    after_scene: Option<PathBuf>,
    screenshot_before: Option<PathBuf>,
    screenshot_after: Option<PathBuf>,
    probe: ProbeOptions,
    max_bytes: usize,
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        page: PathBuf::new(),
        request: RepairRequest {
            format: repair::REQUEST_FORMAT.into(),
            via: Via::Style,
            edits: Vec::new(),
            objectives: Vec::new(),
        },
        centers: Vec::new(),
        axis: None,
        target: None,
        tolerance: None,
        offset: None,
        reason: None,
        out: None,
        in_place: false,
        report: None,
        trials: DEFAULT_TRIALS,
        side_tolerance: None,
        before_scene: None,
        after_scene: None,
        screenshot_before: None,
        screenshot_after: None,
        probe: ProbeOptions::default(),
        max_bytes: 0,
    };
    let mut page = None;
    let mut via = None;
    let mut it = args.iter();
    let number = |flag: &str, v: Option<&String>| -> Result<f64, String> {
        v.and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("{flag} expects a number"))
    };
    while let Some(a) = it.next() {
        let flag = a.as_str();
        if o.probe.take(flag, &mut it) {
            if o.probe.screenshot.is_some() {
                return Err("use --screenshot-before and --screenshot-after".into());
            }
            continue;
        }
        let mut value = || it.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag {
            "--element" => o.request.edits.push(Edit {
                element: ElementId(value()?.clone()),
                property: String::new(),
                value: String::new(),
            }),
            "--property" | "--value" => {
                let v = value()?.clone();
                let edit = o
                    .request
                    .edits
                    .last_mut()
                    .ok_or_else(|| format!("{flag} before --element"))?;
                if flag == "--property" {
                    edit.property = v;
                } else {
                    edit.value = v;
                }
            }
            "--center" => o.centers.push(CenterArg {
                subject: ElementId(value()?.clone()),
                container: None,
            }),
            "--in" => {
                let v = value()?.clone();
                o.centers
                    .last_mut()
                    .ok_or("--in before --center")?
                    .container = Some(ElementId(v));
            }
            "--axis" => {
                o.axis = Some(match value()?.as_str() {
                    "block" => Axis::Block,
                    "inline" => Axis::Inline,
                    v => return Err(format!("--axis {v}: block or inline")),
                })
            }
            "--target" => {
                o.target = Some(match value()?.as_str() {
                    "ink" => CenterTarget::Ink,
                    "box" => CenterTarget::Box,
                    "baseline" => CenterTarget::Baseline,
                    v => return Err(format!("--target {v}: ink, box or baseline")),
                })
            }
            "--tolerance" => o.tolerance = Some(number(flag, it.next())?),
            "--offset" => o.offset = Some(number(flag, it.next())?),
            "--side-tolerance" => o.side_tolerance = Some(number(flag, it.next())?),
            "--reason" => o.reason = Some(value()?.clone()),
            "--request" => {
                let path = value()?;
                let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
                let r: RepairRequest = serde_json::from_str(&text)
                    .and_then(|v: Value| tastir_core::read(&v))
                    .map_err(|e| format!("{path}: {e}"))?;
                if r.format != repair::REQUEST_FORMAT {
                    return Err(format!("{path}: not a {} document", repair::REQUEST_FORMAT));
                }
                o.request.edits.extend(r.edits);
                o.request.objectives.extend(r.objectives);
                via.get_or_insert(r.via);
            }
            "--via" => {
                via = Some(match value()?.as_str() {
                    "style" => Via::Style,
                    "rule" => Via::Rule,
                    v => return Err(format!("--via {v}: style or rule")),
                })
            }
            "--out" => o.out = Some(PathBuf::from(value()?)),
            "--max-bytes" => o.max_bytes = tastir_surface::budget::parse_max_bytes(value()?)?,
            "--in-place" => o.in_place = true,
            "--report" => o.report = Some(PathBuf::from(value()?)),
            "--trials" => {
                o.trials = value()?
                    .parse()
                    .ok()
                    .filter(|n| *n >= 1)
                    .ok_or("--trials expects a whole number >= 1")?
            }
            "--before-scene" => o.before_scene = Some(PathBuf::from(value()?)),
            "--after-scene" => o.after_scene = Some(PathBuf::from(value()?)),
            "--screenshot-before" => o.screenshot_before = Some(PathBuf::from(value()?)),
            "--screenshot-after" => o.screenshot_after = Some(PathBuf::from(value()?)),
            s if !s.starts_with("--") && page.is_none() => page = Some(PathBuf::from(s)),
            s => return Err(format!("unexpected argument {s}")),
        }
    }
    o.page = page.ok_or("no page given")?;
    o.request.via = via.unwrap_or_default();
    if let Some(e) = o
        .request
        .edits
        .iter()
        .find(|e| e.property.is_empty() || e.value.is_empty())
    {
        return Err(format!(
            "the edit of `{}` needs --property and --value",
            e.element
        ));
    }
    for e in &o.request.edits {
        html_edit::one_declaration(&e.property, &e.value)
            .map_err(|why| format!("the edit of `{}`: {why}", e.element))?;
    }
    if !o.centers.is_empty() && (o.axis.is_none() || o.target.is_none() || o.tolerance.is_none()) {
        return Err("--center needs --axis, --target and --tolerance".into());
    }
    if o.request.edits.is_empty() && o.centers.is_empty() && o.request.objectives.is_empty() {
        return Err("nothing to repair: give an edit, a --center or a --request".into());
    }
    if o.in_place && o.out.is_some() {
        return Err("--in-place and --out exclude each other".into());
    }
    Ok(o)
}

/// The path a file would have once it exists, for comparing paths before writing.
fn resolved(p: &Path) -> PathBuf {
    let abs = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    match (abs.parent(), abs.file_name()) {
        (Some(dir), Some(name)) => dir
            .canonicalize()
            .map(|d| d.join(name))
            .unwrap_or(abs.clone()),
        _ => abs,
    }
}

/// The CSS selector of an element of the scene.
fn selector_of(scene: &Scene, id: &ElementId) -> Result<String, String> {
    let e = scene
        .elements
        .iter()
        .find(|e| &e.id == id)
        .ok_or_else(|| format!("no element `{id}` in the scene of the page"))?;
    match &e.anchor {
        SourceAnchor::CssSelector { selector } => Ok(selector.clone()),
        _ => Err(format!("element `{id}` has no CSS selector in its source")),
    }
}

/// The script that locates elements: beside the probe's command line script, with its extension
/// (`.ts` in a checkout, `.js` in the package `@tastir/probe`).
fn locate_script(probe: &Path) -> PathBuf {
    let extension = probe.extension().unwrap_or("ts".as_ref());
    probe.with_file_name("locate").with_extension(extension)
}

/// What `probe/src/locate.ts` says about one selector.
struct Location {
    tag: String,
    ordinal: usize,
    count: usize,
    attributes: Vec<String>,
}

/// Ask the browser where each selector's element is among the start tags of its tag.
fn locate(
    page: &Path,
    selectors: &[String],
    probe: &ProbeOptions,
) -> Result<Vec<Location>, String> {
    let script = locate_script(&measure::probe_script()?);
    let mut cmd = std::process::Command::new("node");
    cmd.arg(&script).arg(page).args(selectors);
    let mut pass = probe.passthrough.iter();
    while let Some(flag) = pass.next() {
        let v = pass.next();
        if (flag == "--viewport" || flag == "--chrome")
            && let Some(v) = v
        {
            cmd.arg(flag).arg(v);
        }
    }
    let out = cmd
        .output()
        .map_err(|e| format!("cannot run node {}: {e}", script.display()))?;
    if !out.status.success() {
        return Err(format!(
            "locating the elements failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let found: Vec<Value> =
        serde_json::from_slice(&out.stdout).map_err(|e| format!("locate.ts: {e}"))?;
    found
        .iter()
        .map(|f| {
            let sel = f["selector"].as_str().unwrap_or("?");
            if f["matches"].as_u64() != Some(1) {
                return Err(format!(
                    "the selector `{sel}` matches {} elements, not one",
                    f["matches"]
                ));
            }
            let mut attributes: Vec<String> = f["attributes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|a| a[0].as_str().map(str::to_ascii_lowercase))
                .collect();
            attributes.sort();
            Ok(Location {
                tag: f["tag"].as_str().unwrap_or_default().to_owned(),
                ordinal: f["ordinal"].as_u64().unwrap_or(0) as usize,
                count: f["count"].as_u64().unwrap_or(0) as usize,
                attributes,
            })
        })
        .collect()
}

/// The declarations of an element, by selector, in the order the edits gave them.
type Declarations = Vec<(String, Vec<(String, String)>)>;

/// Write `decls` into `src`, through each element's `style` attribute or as one rule each.
fn apply(
    src: &str,
    decls: &Declarations,
    via: Via,
    locations: &BTreeMap<String, Location>,
) -> Result<String, String> {
    match via {
        Via::Rule => {
            let css = decls
                .iter()
                .map(|(sel, d)| {
                    let body = d
                        .iter()
                        .map(|(p, v)| format!("{p}: {v} !important;"))
                        .collect::<Vec<_>>()
                        .join(" ");
                    format!("{sel} {{ {body} }}")
                })
                .collect::<Vec<_>>()
                .join("\n");
            html_edit::insert_rule(src, &css)
        }
        Via::Style => {
            let mut text = src.to_owned();
            for (sel, d) in decls {
                let loc = locations
                    .get(sel)
                    .ok_or_else(|| format!("`{sel}` was not located"))?;
                let tags = html_edit::tokenize(&text);
                let starts = html_edit::start_tags(&tags, &loc.tag);
                if starts.len() != loc.count {
                    return Err(format!(
                        "the source has {} <{}> start tags and the parsed document {} elements: \
                         the parser made some up or moved them, so `{sel}` cannot be found in the \
                         text (try --via rule)",
                        starts.len(),
                        loc.tag,
                        loc.count
                    ));
                }
                let tag = starts[loc.ordinal];
                let mut names: Vec<String> = tag.attrs.iter().map(|a| a.name.clone()).collect();
                names.sort();
                names.dedup();
                if names != loc.attributes {
                    return Err(format!(
                        "the start tag found for `{sel}` has the attributes {names:?}, the element \
                         {:?}: not the same element (try --via rule)",
                        loc.attributes
                    ));
                }
                text = html_edit::set_style(&text, tag, d);
            }
            Ok(text)
        }
    }
}

/// A trial copy that is removed when dropped (an empty path removes nothing).
struct TrialCopy(PathBuf);

impl Drop for TrialCopy {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty() {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}

/// An objective the repair solves by moving its subject: the property it writes and its trials.
struct Solved {
    index: usize,
    subject: ElementId,
    selector: String,
    property: &'static str,
    /// (value of the property in CSS px, deviation measured with it), starting at the page as is.
    history: Vec<(f64, f64)>,
    projection: Value,
}

fn px(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{}px", if s == "-0" { "0" } else { s })
}

/// Did the computed value become the declared one? `None` when the adapter does not report the
/// property or the two cannot be compared as written: a keyword compares with a keyword only, for
/// a browser computes many of them to something else (`red` to `rgb(255, 0, 0)`, `bold` to `700`,
/// and `inherit` to whatever the parent has). The re-measurement still judges such an edit, and
/// `no-effect` rejects one that changed nothing.
fn took_effect(declared: &str, computed: Option<&String>) -> Option<bool> {
    let computed = computed?;
    let keyword = |s: &str| {
        let s = s.trim();
        !s.is_empty() && s.chars().all(|c| c.is_ascii_alphabetic() || c == '-')
    };
    let resolved_elsewhere = ["inherit", "initial", "unset", "revert", "revert-layer"]
        .iter()
        .any(|k| declared.trim().eq_ignore_ascii_case(k));
    let num = |s: &str| {
        s.trim()
            .strip_suffix("px")
            .and_then(|n| n.trim().parse::<f64>().ok())
    };
    match (num(declared), num(computed)) {
        (Some(a), Some(b)) => Some((a - b).abs() <= LAYOUT_UNIT),
        _ if keyword(declared) && keyword(computed) && !resolved_elsewhere => {
            Some(declared.trim().eq_ignore_ascii_case(computed.trim()))
        }
        _ => None,
    }
}

fn reason_name(r: &Reason) -> String {
    serde_json::to_value(r)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Refuse, before any measurement, to centre an element in its own box by projection (MR,
/// PR.1). `position: relative` moves the element's box with its text, so the deviation of the
/// text inside the box never changes: every trial in the browser would end `objective-not-met`.
/// An explicit edit of the element (padding, line-height) is still checked against the
/// objective, so only the projection is refused. Centring by a padding shift is a proposal, not
/// this version (the PR.1 report).
fn refuse_self_centring(o: &Options) -> Result<(), String> {
    let edited: Vec<&ElementId> = o.request.edits.iter().map(|e| &e.element).collect();
    let from_request = o.request.objectives.iter().filter_map(|obj| match obj {
        Objective::Center {
            subject, container, ..
        } => Some((subject, container)),
        Objective::AlignEdge { .. } => None,
    });
    let from_flags = o
        .centers
        .iter()
        .filter_map(|c| c.container.as_ref().map(|k| (&c.subject, k)));
    for (subject, container) in from_request.chain(from_flags) {
        if subject == container && !edited.contains(&subject) {
            return Err(format!(
                "`{subject}` is to be centred in its own box (container: self), which moving the \
                 element cannot do: `position: relative` moves the box with its text, so the \
                 deviation inside the box stays as it is. Nothing was measured or written. Give an \
                 explicit edit that moves the text inside the box (padding, line-height), checked \
                 against the objective, or centre it in another element (--in)"
            ));
        }
    }
    Ok(())
}

/// The repair. Returns the report and whether the edit was accepted.
fn run(o: &Options) -> Result<(Value, bool), String> {
    refuse_self_centring(o)?;
    let source_text =
        std::fs::read_to_string(&o.page).map_err(|e| format!("{}: {e}", o.page.display()))?;
    let source = resolved(&o.page);
    let dir = source.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = source
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "page".into());
    let ext = source
        .extension()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "html".into());
    let final_path = if o.in_place {
        source.clone()
    } else {
        o.out
            .clone()
            .unwrap_or_else(|| dir.join(format!("{stem}.repaired.{ext}")))
    };
    if !o.in_place && resolved(&final_path) == source {
        return Err(
            "the output is the page itself: the user's file is written only with --in-place".into(),
        );
    }
    // A trial copy sits beside the page so its relative URLs (styles, fonts, images) still resolve.
    let trial_path = if o.in_place {
        dir.join(format!(".{stem}.tastir-trial-{}.{ext}", std::process::id()))
    } else {
        final_path.clone()
    };
    // In place, the trial copy is ours alone: it goes away on every path out, error included,
    // unless it becomes the page.
    let mut trial_guard = o.in_place.then(|| TrialCopy(trial_path.clone()));
    let mut notes: Vec<String> = Vec::new();
    if resolved(&trial_path).parent() != Some(dir.as_path()) {
        notes.push(format!(
            "the copy is not in the page's directory ({}): relative URLs in the page resolve \
             against the copy's directory",
            dir.display()
        ));
    }

    // 1. The page as it is.
    let mut probe = o.probe.clone();
    probe.screenshot = o.screenshot_before.clone();
    let page_arg = source.to_string_lossy().into_owned();
    let before = measure::measure_page(&page_arg, &probe)?;
    notes.extend(before.notes.iter().map(|n| format!("before: {n}")));
    let before = before.scene;
    if let Some(p) = &o.before_scene {
        measure::write_scene(&before, Some(p))?;
    }
    let view = SceneView::new(&before);
    let unit = view.unit().map_err(|e| e.to_string())?;
    if unit != Unit::CssPx {
        return Err(format!("the scene is in {unit:?}, not CSS px"));
    }

    // 2. Objectives from --center, then the ones to solve by projection.
    let mut objectives = o.request.objectives.clone();
    for c in &o.centers {
        let container = match &c.container {
            Some(id) => id.clone(),
            None => before
                .elements
                .iter()
                .find(|e| e.id == c.subject)
                .and_then(|e| e.parent.clone())
                .ok_or_else(|| format!("`{}` has no parent element: give --in", c.subject))?,
        };
        objectives.push(Objective::Center {
            subject: c.subject.clone(),
            container,
            axis: o.axis.expect("checked"),
            target: o.target.expect("checked"),
            offset: o.offset.map(|value| Quantity {
                value,
                unit: Unit::CssPx,
            }),
            tolerance: Tolerance {
                value: o.tolerance.expect("checked"),
                unit: Unit::CssPx,
                reason: o
                    .reason
                    .clone()
                    .unwrap_or_else(|| "given on the command line (--tolerance)".into()),
            },
        });
    }
    let edited: Vec<&ElementId> = o.request.edits.iter().map(|e| &e.element).collect();
    let tree = FrameTree::new(&before);
    let mut solved: Vec<Solved> = Vec::new();
    for (index, obj) in objectives.iter().enumerate() {
        let subject = obj.subject();
        if edited.contains(&subject) {
            continue; // checked, not solved: the edit is explicit
        }
        let deviation = match verify::deviation(&view, obj).map_err(|e| e.to_string())? {
            Measured::Known(d) => d,
            Measured::Unknown(u) => {
                return Err(format!(
                    "the objective on `{subject}` cannot be measured on the page ({:?}): nothing to project",
                    u.unknown
                ));
            }
        };
        let element = view.element(subject).map_err(|e| e.to_string())?;
        let position = element.computed.get("position").map(String::as_str);
        if position != Some("static") {
            return Err(format!(
                "`{subject}` is positioned (position: {}): its current offset is not measured, so \
                 the projection cannot add to it; give an explicit edit",
                position.unwrap_or("unknown")
            ));
        }
        let orientation = match obj {
            Objective::Center { container, .. } => view.content_orientation(container),
            Objective::AlignEdge { .. } => view.container_orientation(subject),
        }
        .map_err(|e| e.to_string())?;
        let shift: Shift = repair::project(obj, deviation, orientation);
        let [a, b, c, d, _, _] = tree
            .to_root(&element.frame)
            .map_err(|e| e.to_string())?
            .as_coeffs();
        if b.abs() > 1e-12 || c.abs() > 1e-12 || a == 0.0 || d == 0.0 {
            return Err(format!(
                "`{subject}` is in a rotated or skewed frame: no projection"
            ));
        }
        let (property, value) = if shift.dy != 0.0 || shift.dx == 0.0 {
            ("top", shift.dy / d)
        } else {
            ("left", shift.dx / a)
        };
        solved.push(Solved {
            index,
            subject: subject.clone(),
            selector: selector_of(&before, subject)?,
            property,
            history: vec![(0.0, deviation)],
            projection: json!({
                "objective": index,
                "subject": subject,
                "deviation": deviation,
                "unit": unit,
                "shift": shift,
                "property": property,
                "value": px(value),
                "why": format!(
                    "`position: relative` shifts the box after layout (CSS 2.1 §9.4.3): the boxes \
                     after it are placed as if it had not moved and its parent keeps its size, so \
                     `{property}` moves the text alone; `transform` would not apply to an inline box"
                ),
            }),
        });
        solved
            .last_mut()
            .expect("pushed")
            .history
            .push((value, f64::NAN));
    }

    // 3. Where each edited element sits in the source.
    let mut targets: Vec<ElementId> = Vec::new();
    let mut selectors: BTreeMap<ElementId, String> = BTreeMap::new();
    for id in edited
        .iter()
        .copied()
        .chain(solved.iter().map(|s| &s.subject))
    {
        if !selectors.contains_key(id) {
            selectors.insert(id.clone(), selector_of(&before, id)?);
            targets.push(id.clone());
        }
    }
    let locations: BTreeMap<String, Location> = if o.request.via == Via::Style {
        let sels: Vec<String> = targets.iter().map(|t| selectors[t].clone()).collect();
        sels.iter()
            .cloned()
            .zip(locate(&source, &sels, &o.probe)?)
            .collect()
    } else {
        BTreeMap::new()
    };

    let request = VerifyRequest {
        targets: targets.clone(),
        tolerance: default_tolerance(o.side_tolerance),
        objectives: objectives.clone(),
    };
    let mut trials: Vec<Value> = Vec::new();
    let mut last: Option<(Verification, Scene, Declarations)> = None;
    for trial in 1..=o.trials {
        // The declarations of this trial: explicit edits, then the solved shifts.
        let mut decls: Declarations = Vec::new();
        let mut add = |sel: &str, p: &str, v: &str| match decls.iter_mut().find(|(s, _)| s == sel) {
            Some((_, d)) => d.push((p.to_owned(), v.to_owned())),
            None => decls.push((sel.to_owned(), vec![(p.to_owned(), v.to_owned())])),
        };
        for e in &o.request.edits {
            add(&selectors[&e.element], &e.property, &e.value);
        }
        for s in &solved {
            let value = s.history.last().expect("a value to try").0;
            add(&s.selector, "position", "relative");
            add(&s.selector, s.property, &px(value));
        }
        let text = apply(&source_text, &decls, o.request.via, &locations)?;
        std::fs::write(&trial_path, &text).map_err(|e| format!("{}: {e}", trial_path.display()))?;
        let mut probe = o.probe.clone();
        probe.screenshot = o.screenshot_after.clone();
        let measured = measure::measure_page(&trial_path.to_string_lossy(), &probe)?;
        if trial == 1 {
            notes.extend(measured.notes.iter().map(|n| format!("after: {n}")));
        }
        let after = measured.scene;
        let v = verify::diff(&before, &after, &request).map_err(|e| e.to_string())?;
        // Record the measured deviation of each solved objective at the value it was tried with.
        let mut next = false;
        for s in &mut solved {
            let after_dev = v.objectives[s.index].after.known().copied();
            let point = s.history.last_mut().expect("tried");
            point.1 = after_dev.unwrap_or(f64::NAN);
            let met = v.objectives[s.index].met_after == Some(true);
            if !met && let Some(r1) = after_dev {
                let (v0, r0) = s.history[s.history.len() - 2];
                let v1 = s.history.last().expect("tried").0;
                if let Some(v2) = repair::secant(v0, r0, v1, r1)
                    && (v2 - v1).abs() > LAYOUT_UNIT / 2.0
                {
                    s.history.push((v2, f64::NAN));
                    next = true;
                }
            }
        }
        trials.push(json!({
            "trial": trial,
            "declarations": decls.iter().map(|(sel, d)| json!({
                "selector": sel,
                "declarations": d.iter().map(|(p, v)| json!({"property": p, "value": v})).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "deviations": v.objectives.iter().map(|x| json!({
                "subject": x.objective.subject(), "after": x.after, "met": x.met_after,
            })).collect::<Vec<_>>(),
            "verdict": v.verdict,
        }));
        let side_effect = v
            .verdict
            .reasons
            .iter()
            .any(|r| !matches!(r, Reason::ObjectiveNotMet | Reason::ObjectiveUnknown));
        let done = v.verdict.accepted || side_effect || !next || trial == o.trials;
        last = Some((v, after, decls));
        if done {
            break;
        }
    }
    let (verification, after, decls) = last.expect("at least one trial");
    if let Some(p) = &o.after_scene {
        measure::write_scene(&after, Some(p))?;
    }

    // 4. Did each declaration take effect on its element?
    let mut applied = Vec::new();
    let mut not_applied = false;
    for (sel, d) in &decls {
        let id = selectors
            .iter()
            .find(|(_, s)| *s == sel)
            .map(|(id, _)| id.clone())
            .expect("a selector of a target");
        let computed = after
            .elements
            .iter()
            .find(|e| e.id == id)
            .map(|e| &e.computed);
        for (p, v) in d {
            let got = computed.and_then(|c| c.get(p));
            let ok = took_effect(v, got);
            not_applied |= ok == Some(false);
            applied.push(json!({
                "element": id, "property": p, "declared": v,
                "computed": got, "took_effect": ok,
            }));
        }
    }
    let mut reasons: Vec<String> = verification
        .verdict
        .reasons
        .iter()
        .map(reason_name)
        .collect();
    if not_applied {
        reasons.push("edit-not-applied".into());
    }
    let accepted = reasons.is_empty();

    // 5. The output: the copy stays (accepted or not, the report says which); in place, the
    // user's file is replaced only now, and only when accepted, after a backup.
    let mut backup = None;
    if o.in_place && accepted {
        // An earlier backup is never overwritten: the first one is the page as the user wrote it.
        let b = (0..)
            .map(|n| match n {
                0 => dir.join(format!("{stem}.{ext}.orig")),
                n => dir.join(format!("{stem}.{ext}.orig.{n}")),
            })
            .find(|p| !p.exists())
            .expect("a free name");
        std::fs::copy(&source, &b).map_err(|e| format!("{}: {e}", b.display()))?;
        std::fs::rename(&trial_path, &source).map_err(|e| format!("{}: {e}", source.display()))?;
        if let Some(g) = trial_guard.as_mut() {
            g.0 = PathBuf::new(); // it is the page now
        }
        backup = Some(b);
    }
    drop(trial_guard);

    let edits: Vec<Value> = o
        .request
        .edits
        .iter()
        .map(|e| {
            json!({"element": e.element, "anchor": selectors[&e.element], "property": e.property,
                   "value": e.value, "origin": "explicit"})
        })
        .chain(solved.iter().map(|s| {
            let tried: Vec<&(f64, f64)> = s.history.iter().skip(1).collect();
            json!({"element": s.subject, "anchor": s.selector, "property": s.property,
                   "value": px(tried.last().map_or(0.0, |t| t.0)),
                   "also": [{"property": "position", "value": "relative"}],
                   "origin": if tried.len() > 1 { "projection, then sensitivity by trial rendering" } else { "projection" },
                   "projection": s.projection,
                   "trials": tried.iter().map(|(v, r)| json!({"value": px(*v), "deviation": r})).collect::<Vec<_>>()})
        }))
        .collect();
    let report = json!({
        "format": REPORT_FORMAT,
        "page": source,
        "page_sha256": before.source.sha256,
        "output": {
            "path": final_path,
            "in_place": o.in_place,
            "written": !o.in_place || accepted,
            "backup": backup,
            "is_a_repair": accepted,
        },
        "via": o.request.via,
        "edits": edits,
        "objectives": objectives,
        "trials": trials,
        "applied": applied,
        "verification": verification,
        "verdict": {"accepted": accepted, "reasons": reasons},
        "summary": summary(&verification),
        "notes": notes,
    });
    Ok((report, accepted))
}

/// The `tastir repair` command.
pub fn command(args: &[String], usage: &str) -> ExitCode {
    let o = match parse(args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}\n\n{usage}");
            return ExitCode::from(2);
        }
    };
    let (report, accepted) = match run(&o) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("repair: {e}");
            return ExitCode::from(2);
        }
    };
    let text = serde_json::to_string_pretty(&report).expect("a report serialises");
    match &o.report {
        Some(p) => {
            if let Err(e) = std::fs::write(p, text + "\n") {
                eprintln!("{}: {e}", p.display());
                return ExitCode::from(2);
            }
        }
        None => print!(
            "{}",
            tastir_surface::budget::finish(text + "\n", o.max_bytes)
        ),
    }
    let reasons = report["verdict"]["reasons"]
        .as_array()
        .map(|r| {
            r.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    eprintln!(
        "repair: {} -> {}{}",
        if accepted { "accepted" } else { "REJECTED" },
        report["output"]["path"].as_str().unwrap_or("?"),
        if accepted {
            String::new()
        } else {
            format!(" (not a repair: {reasons})")
        }
    );
    if accepted {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_locate_script_is_the_probe_scripts_sibling_with_its_extension() {
        for (probe, locate) in [
            // A checkout of the repository.
            ("probe/src/cli.ts", "probe/src/locate.ts"),
            // The package @tastir/probe, which ships JavaScript.
            (
                "node_modules/@tastir/probe/dist/cli.js",
                "node_modules/@tastir/probe/dist/locate.js",
            ),
        ] {
            assert_eq!(locate_script(Path::new(probe)), Path::new(locate));
        }
    }

    #[test]
    fn px_values_are_short_and_signed() {
        assert_eq!(px(-1.25), "-1.25px");
        assert_eq!(px(2.0), "2px");
        assert_eq!(px(-0.00001), "0px");
        assert_eq!(px(0.123456), "0.1235px");
    }

    #[test]
    fn a_declaration_took_effect_when_the_computed_value_matches() {
        let c = |s: &str| Some(s.to_owned());
        assert_eq!(took_effect("16px", c("16px").as_ref()), Some(true));
        assert_eq!(took_effect("16px", c("18px").as_ref()), Some(false));
        assert_eq!(took_effect("relative", c("relative").as_ref()), Some(true));
        assert_eq!(took_effect("relative", c("static").as_ref()), Some(false));
        assert_eq!(took_effect("1em", c("16px").as_ref()), None);
        // A keyword the browser computes to something else is not comparable as written: these
        // were applied, and used to be rejected as `edit-not-applied`.
        for (declared, computed) in [
            ("red", "rgb(255, 0, 0)"),
            ("transparent", "rgba(0, 0, 0, 0)"),
            ("bold", "700"),
            ("auto", "0px"),
            ("inherit", "relative"),
            ("REVERT-layer", "static"),
        ] {
            assert_eq!(took_effect(declared, c(computed).as_ref()), None);
        }
        assert_eq!(took_effect("Hidden", c("hidden").as_ref()), Some(true));
        assert_eq!(took_effect("hidden", c("visible").as_ref()), Some(false));
        assert_eq!(took_effect("16px", None), None);
    }

    #[test]
    fn edits_and_centres_parse() {
        let args: Vec<String> = [
            "p.html",
            "--element",
            "#a",
            "--property",
            "left",
            "--value",
            "8px",
            "--center",
            "#b > span",
            "--in",
            "#b",
            "--axis",
            "block",
            "--target",
            "ink",
            "--tolerance",
            "0.75",
            "--viewport",
            "720x440",
            "--via",
            "rule",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let o = parse(&args).unwrap();
        assert_eq!(o.request.edits.len(), 1);
        assert_eq!(o.request.via, Via::Rule);
        assert_eq!(o.centers[0].container.as_ref().unwrap().as_str(), "#b");
        assert_eq!(o.probe.passthrough, ["--viewport", "720x440"]);
        assert!(parse(&["p.html".to_string()]).is_err());
        let incomplete: Vec<String> = ["p.html", "--element", "#a", "--property", "left"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(parse(&incomplete).is_err());
    }

    /// Centring an element in its own box cannot be done by moving it: refused before any
    /// measurement, with its reason (MR, PR.1: it used to run its trials in the browser and end
    /// `objective-not-met`). An explicit edit of the element is still allowed.
    #[test]
    fn centring_in_its_own_box_is_refused_before_measuring() {
        let args = |extra: &[&str]| -> Vec<String> {
            [
                "p.html",
                "--center",
                "#badge",
                "--in",
                "#badge",
                "--axis",
                "block",
                "--target",
                "ink",
                "--tolerance",
                "0.5",
            ]
            .iter()
            .chain(extra)
            .map(|s| s.to_string())
            .collect()
        };
        let o = parse(&args(&[])).unwrap();
        let e = refuse_self_centring(&o).unwrap_err();
        assert!(e.contains("its own box (container: self)"), "{e}");
        assert!(e.contains("Nothing was measured or written"), "{e}");
        // `run` refuses it first: the page does not exist, and the error is not about the page.
        let e = run(&o).unwrap_err();
        assert!(e.contains("container: self"), "{e}");
        // An explicit edit of the element is checked, not refused.
        let o = parse(&args(&[
            "--element",
            "#badge",
            "--property",
            "padding-top",
            "--value",
            "3px",
        ]))
        .unwrap();
        assert!(refuse_self_centring(&o).is_ok());
        // Another container is projected as before.
        let mut o = parse(&args(&[])).unwrap();
        o.centers[0].container = Some(ElementId("#card".into()));
        assert!(refuse_self_centring(&o).is_ok());
    }

    /// A value that holds another declaration, or closes the rule and opens one for another
    /// element, is refused before anything is measured, from the flags (which the MCP server
    /// uses) and from a request file. `clip-path` on the neighbour used to be accepted as a repair.
    #[test]
    fn an_edit_of_more_than_its_property_is_refused_before_measuring() {
        let escape = "red !important} #cancel{clip-path:inset(50%)";
        let args = |rest: &[&str]| -> Vec<String> {
            ["absent.html", "--via", "rule"]
                .iter()
                .chain(rest)
                .map(|s| s.to_string())
                .collect()
        };
        let flags = args(&[
            "--element",
            "#save",
            "--property",
            "color",
            "--value",
            escape,
        ]);
        let e = parse(&flags).err().expect("refused");
        assert!(e.starts_with("the edit of `#save`: the value"), "{e}");
        assert!(e.contains("Nothing was measured or written"), "{e}");
        let file = std::env::temp_dir().join(format!("tastir-request-{}.json", std::process::id()));
        let request = |edit: Value| {
            let doc = json!({"format": repair::REQUEST_FORMAT, "edits": [edit]});
            std::fs::write(&file, doc.to_string()).unwrap();
            parse(&args(&["--request", &file.to_string_lossy()]))
                .map(|_| ())
                .map_err(|e| e.to_string())
        };
        let edit = |property: &str, value: &str| json!({"element": "#save", "property": property, "value": value});
        assert!(request(edit("color", "red")).is_ok());
        assert!(
            request(edit("color", escape))
                .unwrap_err()
                .contains("holds `}`")
        );
        assert!(
            request(edit("color: red; top", "0"))
                .unwrap_err()
                .contains("is not the name of a CSS property")
        );
        // A request is read as strictly as the formats: an edit is an object.
        let e = request(json!(["#save", "color", "red"])).unwrap_err();
        assert!(e.contains("an array at `/edits/0`"), "{e}");
        let _ = std::fs::remove_file(&file);
    }
}
