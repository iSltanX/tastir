//! `tastir mcp`: the Model Context Protocol server, JSON-RPC over standard input and output.
//!
//! ```text
//! tastir mcp [--conformance] [--timeout <seconds>]
//! ```
//!
//! **Why hand-written and not a library.** The server needs five methods (`initialize`, `ping`,
//! `server/discover`, `tools/list`, `tools/call`) and one framing (one JSON message per line).
//! The Rust SDK for MCP brings an async runtime and a large tree of dependencies, each with a
//! licence to review (ADR-0009) and a supply chain to trust, for what `serde_json` (already a
//! dependency) does in a few hundred lines. The wire contract is checked by the tests below
//! against the specification's own examples; a library would not remove that need.
//!
//! **Protocol versions.** `2025-11-25` and `2025-06-18` (stateful: `initialize` negotiates,
//! `notifications/initialized` follows) and `2026-07-28` (stateless: no handshake, the version
//! rides in each request's `_meta`, results carry `resultType`). A request without the stateless
//! `_meta` is answered in the stateful form, and a method may be called before `initialize`: the
//! server holds no per-connection state beyond the optional conformance endpoint.
//!
//! **Tools.** `validate`, `plan`, `check`, `verify`, `measure`, `repair`: the verbs of the loop,
//! with the same documents and the same answers as the command line. The pure ones
//! (`validate`, `plan`, `check`, `verify`) run in this process through `tastir-surface`, the layer
//! all surfaces share (`plan` reads the font files its intent names, relative to the intent file,
//! or for an intent given inline relative to the working directory and confined to it); `measure` and `repair` drive a browser through the probe, so they run this very
//! binary's `measure` and `repair` commands (`TASTIR_PROBE` and the working directory are those of
//! the server). Every result's first text block holds the document, cut to the call's
//! `max_bytes` (default 32768) by the explicit truncation of `tastir_surface::budget`.
//! `repair` writes `<page>.repaired.html` beside the page unless told otherwise, and overwrites
//! the page itself only with `in_place: true` (ADR-0007).
//!
//! **A time limit on every tool:** a call that has not answered in `--timeout`
//! seconds ([`DEFAULT_TIMEOUT_S`] by default, 0 for none) is answered with a tool error whose text
//! starts `timeout:` and names the tool and the limit, so that an agent is never left waiting. A
//! pure tool runs on a worker thread, which is abandoned (its result discarded) when the limit
//! passes; `measure` and `repair` run in a process group of their own, killed with the browser it
//! drives. The server answers the next request either way.
//!
//! `--conformance` adds a tool, `conformance`, that answers one line of the conformance protocol
//! (`conformance/README.md`) the way `tastir conformance-impl` does: the conformance runner's MCP
//! adapter (`tools/conformance-mcp.py`) uses it for the kinds that have no public tool, and the
//! public `check` and `plan` for the kinds that have one.
//!
//! Standard output carries protocol messages only; diagnostics go to standard error.

use std::io::{BufRead, Read, Write};
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use tastir_core::common::ElementId;
use tastir_surface::budget::{self, AGENT_MAX_BYTES};
use tastir_surface::check::{Format, Source};

/// Versions spoken in the stateful form, newest first.
const STATEFUL: &[&str] = &["2025-11-25", "2025-06-18"];
/// The stateless version.
const STATELESS: &str = "2026-07-28";
/// The `_meta` key that marks a stateless request.
const META_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
/// The `_meta` key of the server's identity in stateless results.
const META_SERVER: &str = "io.modelcontextprotocol/serverInfo";
/// The time a tool call may take, in seconds, unless `--timeout` says otherwise: room for
/// `repair`'s renders in a browser, far above what the pure tools take on any input the formats
/// allow (an intent's samples are bounded, `MAX_SAMPLE_CHARS`).
pub const DEFAULT_TIMEOUT_S: u64 = 120;
/// What a tool driving a subprocess is given beyond the limit to stop it and say so itself.
const KILL_GRACE: Duration = Duration::from_secs(2);
/// The most workers abandoned at their limit that may still be computing: past it a new call is
/// refused with a `busy:` error, rather than share the processor with them and time out in turn.
const MAX_ABANDONED: usize = 2;
/// Tool workers abandoned at their limit and still computing.
static ABANDONED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The meeting point of a worker and the call that waits for it: whichever of the two comes
/// second (the worker ending, or the call giving up on it) finds the flag set. A call that gives
/// up first counts the worker abandoned; the worker, ending after that, uncounts itself.
struct Handover(std::sync::Arc<std::sync::atomic::AtomicBool>);
impl Drop for Handover {
    fn drop(&mut self) {
        if self.0.swap(true, Ordering::SeqCst) {
            ABANDONED.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

const INSTRUCTIONS: &str = "Tastir measures what a page really draws and checks it against a contract, instead of trusting the box. \
The loop: `plan` the contract from an intent (or write it), build the page, `measure` it (a scene), `check` the scene against the contract (findings: violation, pass, abstain), \
`repair` the page for the violations the contract settles (it re-measures and refuses an edit that moves a sibling, changes a wrap or adds a clip), then `verify` two scenes. \
Never trust a repair without its re-measurement. Results are cut to `max_bytes` (default 32768); a `tastir.truncated/0.1` result says exactly what it left out, and `max_bytes: 0` returns the whole document. \
What is experimental (a default or a judgement not yet calibrated with people) says so in each tool's description; docs/capabilities.md lists it. A call over the server's time limit is a `timeout:` error.";

// ------------------------------------------------------------------------------ the tools' schemas

fn string(description: &str) -> Value {
    json!({"type": "string", "description": description})
}

fn string_enum(description: &str, values: &[&str]) -> Value {
    json!({"type": "string", "enum": values, "description": description})
}

fn number(description: &str) -> Value {
    json!({"type": "number", "description": description})
}

fn boolean(description: &str) -> Value {
    json!({"type": "boolean", "description": description})
}

fn object(description: &str) -> Value {
    json!({"type": "object", "description": description})
}

fn strings(description: &str) -> Value {
    json!({"type": "array", "items": {"type": "string"}, "description": description})
}

fn max_bytes() -> Value {
    json!({
        "type": "integer", "minimum": 0, "default": AGENT_MAX_BYTES,
        "description": "Size budget for the returned text, in bytes. Over it the result is a tastir.truncated/0.1 envelope: the summary and the most important items (violations first), and an explicit list of what was left out; the notes beside it are cut too, and say so. 0 returns everything."
    })
}

fn schema(properties: Vec<(&str, Value)>, required: &[&str]) -> Value {
    let props: Map<String, Value> = properties
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
    json!({"type": "object", "properties": props, "required": required, "additionalProperties": false})
}

fn tools(conformance: bool) -> Vec<Value> {
    let probe = |extra: &mut Vec<(&str, Value)>| {
        extra.push((
            "viewport",
            string("Viewport as WIDTHxHEIGHT in CSS px, for example 720x440."),
        ));
        extra.push(("dpr", number("Device pixel ratio.")));
        extra.push((
            "settle",
            number("Milliseconds to wait for the page to settle before measuring."),
        ));
        extra.push(("chrome", string("Path of the Chromium executable to use.")));
        extra.push(("system_fonts", boolean("Resolve system fonts to files (slower; needed for the ink of text in system fonts).")));
    };
    let mut measure = vec![
        (
            "page",
            string("Path or URL of the page to measure. Give this or `fragment`."),
        ),
        (
            "fragment",
            string(
                "Path of a probe fragment (tastir.probe-fragment/0.1) to convert instead of measuring a page.",
            ),
        ),
        (
            "fonts_dir",
            string(
                "With `fragment`: the directory holding the font files the probe saved (default: the fragment's name with .fonts).",
            ),
        ),
        (
            "out",
            string(
                "Also write the whole scene to this file (the result is cut to max_bytes; the file never is). The scene is what `check` and `verify` take.",
            ),
        ),
        (
            "screenshot",
            string("Write a PNG of the viewport to this path."),
        ),
        ("max_bytes", max_bytes()),
    ];
    probe(&mut measure);
    let mut repair = vec![
        (
            "page",
            string(
                "Path of the HTML page to repair. It is never written unless `in_place` is true.",
            ),
        ),
        (
            "edits",
            json!({"type": "array", "description": "Explicit edits, each one CSS declaration on one element.",
            "items": {"type": "object", "properties": {"element": {"type": "string", "description": "Element id, as in the scene."}, "property": {"type": "string"}, "value": {"type": "string"}},
                      "required": ["element", "property", "value"], "additionalProperties": false}}),
        ),
        (
            "centers",
            json!({"type": "array", "description": "Elements to centre; needs `axis`, `target` and `tolerance`.",
            "items": {"type": "object", "properties": {"element": {"type": "string", "description": "The element to centre (its id in the scene)."}, "container": {"type": "string", "description": "The element to centre it in (default: its parent). The element itself is refused: moving it moves its box with its text; give an explicit edit (padding) instead."}},
                      "required": ["element"], "additionalProperties": false}}),
        ),
        (
            "axis",
            string_enum("Axis of the centring.", &["block", "inline"]),
        ),
        (
            "target",
            string_enum(
                "What is centred: the ink of the text, its box, or its baseline. No default: for Arabic text the target is experimental, and the user's choice.",
                &["ink", "box", "baseline"],
            ),
        ),
        ("tolerance", number("Tolerance of the centring, in CSS px.")),
        ("offset", number("Offset from the centre, in CSS px.")),
        ("reason", string("Why, recorded with the objective.")),
        (
            "request",
            object(
                "A tastir.repair-request/0.1 document (edits and objectives), instead of or besides `edits` and `centers`.",
            ),
        ),
        (
            "via",
            string_enum(
                "Where the edit is written: the element's own style attribute, or a rule for its selector.",
                &["style", "rule"],
            ),
        ),
        (
            "out",
            string(
                "Where to write the repaired page (default: <page>.repaired.html beside it). Excludes `in_place`.",
            ),
        ),
        (
            "in_place",
            boolean(
                "Overwrite the page itself, only once the edit is accepted, leaving <page>.orig. Excludes `out`.",
            ),
        ),
        (
            "trials",
            json!({"type": "integer", "minimum": 1, "description": "Renders at most (default 3)."}),
        ),
        (
            "side_tolerance",
            number("Tolerance for side effects, in CSS px (default 1/64)."),
        ),
        (
            "before_scene",
            string("Write the whole scene before the repair to this file."),
        ),
        (
            "after_scene",
            string("Write the whole scene after the repair to this file."),
        ),
        (
            "screenshot_before",
            string("Write a PNG of the page before the repair to this path."),
        ),
        (
            "screenshot_after",
            string("Write a PNG of the page after the repair to this path."),
        ),
        ("max_bytes", max_bytes()),
    ];
    probe(&mut repair);
    let mut list = vec![
        json!({
            "name": "validate",
            "title": "Validate a Tastir document",
            "description": "Read a Tastir document (a scene, a contract (0.3 or 0.4), findings, an intent, a domain profile or a plan report) and check it against its format. Returns {format, valid, issues}. Give exactly one of `document` and `path`.",
            "inputSchema": schema(vec![
                ("document", object("The document itself.")),
                ("path", string("Path of a document file.")),
            ], &[]),
            "annotations": {"readOnlyHint": true, "idempotentHint": true, "openWorldHint": false}
        }),
        json!({
            "name": "check",
            "title": "Check a scene against a contract",
            "description": "Evaluate a contract on a scene: every finding is a violation, a pass or an abstention, with the geometry used, the measured and expected values, and the evidence. Returns the tastir.findings/0.2 document (or SARIF 2.1.0), cut to max_bytes with violations first. Experimental (docs/capabilities.md): the 0.5 px tolerance of the rules of the bundled profiles is an assumption, not yet calibrated (declare your own in the contract); the mechanism of the verdicts is stable, their precision on real templates is not yet measured. Give exactly one of `scene` and `scene_path`, and one of `contract` and `contract_path`.",
            "inputSchema": schema(vec![
                ("scene", object("A tastir.scene/0.2 document.")),
                ("scene_path", string("Path of a scene file (as `measure` wrote it).")),
                ("contract", object("A tastir.contract/0.3 or 0.4 document.")),
                ("contract_path", string("Path of a contract file.")),
                ("tokens", json!({"type": "array", "items": {"type": "object"}, "description": "DTCG 2025.10 token documents to import into the contract's tokens before checking."})),
                ("token_paths", strings("Paths of DTCG 2025.10 token files, imported the same way.")),
                ("format", json!({"type": "string", "enum": ["json", "sarif"], "default": "json", "description": "json: the Findings document; sarif: SARIF 2.1.0."})),
                ("max_bytes", max_bytes()),
            ], &[]),
            "annotations": {"readOnlyHint": true, "idempotentHint": true, "openWorldHint": false}
        }),
        json!({
            "name": "plan",
            "title": "Plan a contract from an intent",
            "description": "Plan the typographic and geometric system of a design from an intent under a domain profile (ADR-0016, ADR-0017): a tastir.contract/0.4 whose every value has a derivation (the inputs with where each was declared, the facts measured in the fonts, the named method), the feasibility of every constraint (feasible, infeasible with its reason, or an abstention with its reason), and what was not planned and why. Line heights come from the ink of the script's corpus, never from the declared metrics; a harmonization is computed only for the target the intent declares. Experimental (docs/capabilities.md): the harmonization (no default target, and its factor is not a recommendation), the aesthetic adequacy of the planned line heights (the collision-free guarantee is computed; the Arabic ratios of about 2.0-2.25 of the size are not yet calibrated), and the 0.5 px tolerance of the bundled profiles' rules (an assumption, not yet calibrated). A content sample over 4096 code points is not measured: what would measure it abstains with `sample-too-long`. Returns the tastir.plan/0.1 report, cut to max_bytes (infeasible items first; the contract is never cut, and `contract_out` writes it alone), then a summary. Give exactly one of `intent` and `intent_path`, and one of `profile` and `profile_path`. The intent's font files are read relative to the intent file, or, for an intent given inline, relative to the server's working directory (and must stay inside it). The contract's `intent` records the SHA-256 of the intent file's bytes; an intent given inline has no original bytes, and the digest is omitted.",
            "inputSchema": schema(vec![
                ("intent", object("A tastir.intent/0.1 document.")),
                ("intent_path", string("Path of an intent file; its font files are read relative to it.")),
                ("profile", object("A tastir.profile/0.1 document.")),
                ("profile_path", string("Path of a profile file.")),
                ("contract_out", string("Also write the planned contract alone to this file, ready for `check`: a relative path inside the server's working directory.")),
                ("max_bytes", max_bytes()),
            ], &[]),
            "annotations": {"readOnlyHint": false, "idempotentHint": true, "openWorldHint": false}
        }),
        json!({
            "name": "verify",
            "title": "Compare two scenes of one document",
            "description": "What changed between a scene before an edit and the scene after it: the objectives before and after, the elements that moved, and the side effects (a sibling moved, a wrap changed, a clip appeared) that reject an edit. Returns the tastir.verify/0.1 document with its verdict, cut to max_bytes. Give exactly one of `before` and `before_path`, and one of `after` and `after_path`.",
            "inputSchema": schema(vec![
                ("before", object("The scene before.")),
                ("before_path", string("Path of the scene before.")),
                ("after", object("The scene after.")),
                ("after_path", string("Path of the scene after.")),
                ("targets", strings("Element ids the edit was meant to move; moving anything else is a side effect.")),
                ("objectives", json!({"type": "array", "items": {"type": "object"}, "description": "Objectives (center or align-edge) to compare before and after."})),
                ("tolerance", number("Below this, in CSS px, a geometry has not moved (default 1/64).")),
                ("max_bytes", max_bytes()),
            ], &[]),
            "annotations": {"readOnlyHint": true, "idempotentHint": true, "openWorldHint": false}
        }),
        json!({
            "name": "measure",
            "title": "Measure a page into a scene",
            "description": "Render a page in a browser (the probe) and build its scene: boxes, lines, clusters, baselines, the faces that drew the text, and the analytic ink of every glyph. What cannot be computed is an explicit unknown with its reason. Returns the tastir.scene/0.2 document, cut to max_bytes; pass `out` to keep the whole scene in a file for `check`. A `page` needs Node, the probe (@tastir/probe, found as `tastir measure` finds it: TASTIR_PROBE, then node_modules, then PATH) and Chromium; a `fragment` the probe already wrote is converted here, without them.",
            "inputSchema": schema(measure, &[]),
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": true}
        }),
        json!({
            "name": "repair",
            "title": "Repair a page and prove it by re-measuring",
            "description": "Apply an edit to a copy of an HTML page, measure the copy, compare the two scenes, and accept the edit or reject it with its reasons: no repair without re-measurement. Edits are explicit (`edits`), or computed to centre elements (`centers`), or both in a `request`. A rejected edit (a sibling moved, a wrap changed, a clip appeared, an objective not met) never touches the page: the rejected copy is left at `out` (default `<page>.repaired.html`) for inspection, and the report says `output.is_a_repair: false`; with `in_place: true` nothing is written. Experimental (docs/capabilities.md): which target centres Arabic text (`ink`, `box` or `baseline`) is the user's choice, with no default. Returns the tastir.repair-report/0.1 document, cut to max_bytes. The page itself is overwritten only with `in_place: true`.",
            "inputSchema": schema(repair, &["page"]),
            "annotations": {"readOnlyHint": false, "idempotentHint": false, "openWorldHint": true}
        }),
    ];
    if conformance {
        list.push(json!({
            "name": "conformance",
            "title": "Answer one line of the conformance protocol",
            "description": "Internal. Answers a request line of the conformance suite (conformance/README.md) the way `tastir conformance-impl` does and returns the response line verbatim.",
            "inputSchema": schema(vec![("line", string("One request line, a JSON object."))], &["line"]),
            "annotations": {"readOnlyHint": true, "idempotentHint": true, "openWorldHint": false}
        }));
    }
    list
}

// ------------------------------------------------------------------------- argument validation

/// Check `value` against the part of JSON Schema the tools use: `type`, `enum`, `minimum`,
/// `properties` with `required` and `additionalProperties: false`, and `items`.
fn conforms(schema: &Value, value: &Value, at: &str) -> Result<(), String> {
    if let Some(t) = schema.get("type").and_then(Value::as_str) {
        let ok = match t {
            "string" => value.is_string(),
            "number" => value.is_number(),
            "integer" => value.as_i64().is_some() || value.as_u64().is_some(),
            "boolean" => value.is_boolean(),
            "object" => value.is_object(),
            "array" => value.is_array(),
            _ => true,
        };
        if !ok {
            return Err(format!("`{at}` must be of type {t}"));
        }
    }
    if let Some(values) = schema.get("enum").and_then(Value::as_array)
        && !values.contains(value)
    {
        let names: Vec<String> = values.iter().map(ToString::to_string).collect();
        return Err(format!("`{at}` must be one of {}", names.join(", ")));
    }
    if let Some(min) = schema.get("minimum").and_then(Value::as_f64)
        && value.as_f64().is_some_and(|v| v < min)
    {
        return Err(format!("`{at}` must be at least {min}"));
    }
    if let (Some(items), Some(list)) = (schema.get("items"), value.as_array()) {
        for (i, v) in list.iter().enumerate() {
            conforms(items, v, &format!("{at}[{i}]"))?;
        }
    }
    if let (Some(props), Some(obj)) = (
        schema.get("properties").and_then(Value::as_object),
        value.as_object(),
    ) {
        if let Some(required) = schema.get("required").and_then(Value::as_array) {
            for r in required.iter().filter_map(Value::as_str) {
                if !obj.contains_key(r) {
                    return Err(format!("`{at}` needs `{r}`"));
                }
            }
        }
        for (k, v) in obj {
            match props.get(k) {
                Some(s) => conforms(s, v, &format!("{at}.{k}"))?,
                None if schema.get("additionalProperties") == Some(&json!(false)) => {
                    return Err(format!("`{at}` has no `{k}`"));
                }
                None => {}
            }
        }
    }
    Ok(())
}

// ----------------------------------------------------------------------------------- the tools

/// What a tool answered: the blocks of text, or the reason it failed.
type Answer = Result<Vec<String>, String>;

fn args_of<'a>(args: &'a Map<String, Value>) -> Args<'a> {
    Args(args)
}

struct Args<'a>(&'a Map<String, Value>);

impl Args<'_> {
    fn str(&self, k: &str) -> Option<&str> {
        self.0.get(k).and_then(Value::as_str)
    }
    fn f64(&self, k: &str) -> Option<f64> {
        self.0.get(k).and_then(Value::as_f64)
    }
    fn flag(&self, k: &str) -> bool {
        self.0.get(k).and_then(Value::as_bool).unwrap_or(false)
    }
    fn max_bytes(&self) -> usize {
        self.0
            .get("max_bytes")
            .and_then(Value::as_u64)
            .map_or(AGENT_MAX_BYTES, |n| {
                usize::try_from(n).unwrap_or(usize::MAX)
            })
    }
    fn list(&self, k: &str) -> &[Value] {
        self.0
            .get(k)
            .and_then(Value::as_array)
            .map_or(&[], Vec::as_slice)
    }
    /// A document given inline (`key`) or by path (`path_key`), exactly one: its label, origin
    /// and text.
    fn document(
        &self,
        key: &str,
        path_key: &str,
    ) -> Result<(String, Option<String>, String), String> {
        match (self.0.get(key), self.str(path_key)) {
            (Some(_), Some(_)) => Err(format!("give `{key}` or `{path_key}`, not both")),
            (None, None) => Err(format!("give `{key}` or `{path_key}`")),
            (Some(v), None) => Ok((key.to_owned(), None, v.to_string())),
            (None, Some(p)) => {
                let bytes = std::fs::read(p).map_err(|e| format!("{p}: {e}"))?;
                let text = String::from_utf8(bytes).map_err(|_| format!("{p}: not UTF-8"))?;
                Ok((p.to_owned(), Some(p.to_owned()), text))
            }
        }
    }
}

fn with_newline(mut s: String) -> String {
    if !s.ends_with('\n') {
        s.push('\n');
    }
    s
}

fn validate_tool(a: &Args) -> Answer {
    let (_, _, text) = a.document("document", "path")?;
    Ok(vec![with_newline(
        serde_json::to_string_pretty(&tastir_surface::validate::report(&text)).expect("serialises"),
    )])
}

fn check_tool(a: &Args) -> Answer {
    let (sl, su, st) = a.document("scene", "scene_path")?;
    let (cl, cu, ct) = a.document("contract", "contract_path")?;
    let format =
        Format::parse(a.str("format").unwrap_or("json")).ok_or("`format` is json or sarif")?;
    let mut tokens = Vec::new();
    for (i, t) in a.list("tokens").iter().enumerate() {
        tokens.push((format!("tokens[{i}]"), t.clone()));
    }
    for p in a.list("token_paths").iter().filter_map(Value::as_str) {
        let v = std::fs::read_to_string(p)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()))
            .map_err(|e| format!("{p}: {e}"))?;
        tokens.push((p.to_owned(), v));
    }
    let run = tastir_surface::check::run(
        Source {
            label: &sl,
            uri: su.as_deref(),
            text: &st,
        },
        Source {
            label: &cl,
            uri: cu.as_deref(),
            text: &ct,
        },
        &tokens,
    )?;
    // The check's own notes are in the findings' `diagnostics`; the tokens' are only here.
    let from_tokens = run.notes.len() - run.checked.notes.len();
    Ok(budget::finish_with_notes(
        tastir_surface::check::render(&run, format),
        &note_lines(&run.notes[..from_tokens]),
        a.max_bytes(),
    ))
}

fn plan_tool(a: &Args) -> Answer {
    let (il, iu, it) = a.document("intent", "intent_path")?;
    let (pl, pu, pt) = a.document("profile", "profile_path")?;
    // Fonts are read relative to the intent file, or to the working directory for an intent given
    // inline, where they must stay.
    let (base, confine) = match &iu {
        Some(p) => (
            std::path::Path::new(p)
                .parent()
                .unwrap_or(std::path::Path::new(""))
                .to_path_buf(),
            false,
        ),
        None => (PathBuf::new(), true),
    };
    // An intent read from `intent_path` keeps its bytes, and the contract records their SHA-256;
    // one given inline arrives already parsed, with no original bytes, and the digest is omitted.
    let intent_original = iu.is_some();
    let (report, notes) = tastir_surface::plan::plan_reading_fonts(
        Source {
            label: &il,
            uri: iu.as_deref(),
            text: &it,
        },
        Source {
            label: &pl,
            uri: pu.as_deref(),
            text: &pt,
        },
        &base,
        confine,
        intent_original,
    )?;
    if let Some(p) = a.str("contract_out") {
        tastir_surface::plan::confined(p)?;
        std::fs::write(p, tastir_surface::plan::render_contract(&report))
            .map_err(|e| format!("{p}: {e}"))?;
    }
    let mut tail = note_lines(&notes);
    tail.push(tastir_surface::plan::summary_line(&report));
    Ok(budget::finish_with_notes(
        tastir_surface::plan::render(&report),
        &tail,
        a.max_bytes(),
    ))
}

fn verify_tool(a: &Args) -> Answer {
    let (bl, _, bt) = a.document("before", "before_path")?;
    let (al, _, at) = a.document("after", "after_path")?;
    let before = tastir_surface::check::read_scene(&bl, &bt)?;
    let after = tastir_surface::check::read_scene(&al, &at)?;
    let targets: Vec<ElementId> = a
        .list("targets")
        .iter()
        .filter_map(Value::as_str)
        .map(|s| ElementId(s.to_owned()))
        .collect();
    let objectives =
        tastir_surface::verify::read_objectives(&Value::Array(a.list("objectives").to_vec()))
            .map_err(|e| format!("objectives: {e}"))?;
    let v = tastir_surface::verify::diff(&before, &after, targets, objectives, a.f64("tolerance"))?;
    Ok(vec![budget::finish(
        with_newline(tastir_surface::verify::render(&v)),
        a.max_bytes(),
    )])
}

static SCRATCH: AtomicU32 = AtomicU32::new(0);

/// A fresh path in the temporary directory, for a file a subprocess writes or reads.
fn scratch(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "tastir-mcp-{}-{}-{name}",
        std::process::id(),
        SCRATCH.fetch_add(1, Ordering::Relaxed)
    ))
}

/// Remove files when done, on every path out.
struct Cleanup(Vec<PathBuf>);
impl Drop for Cleanup {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// This binary, run with `args`: standard input closed (it is the protocol's), standard error
/// captured, stopped at `limit`.
fn run_self(args: &[String], tool: &str, limit: Option<Duration>) -> Result<(i32, String), String> {
    let exe =
        std::env::current_exe().map_err(|e| format!("cannot find the tastir executable: {e}"))?;
    let mut cmd = Command::new(exe);
    cmd.args(args);
    run_limited(cmd, tool, limit)
}

/// Kill the process `pid`, its process group and every descendant (Unix): the group is the
/// child's own (`process_group(0)`), and the descendants are listed with `pgrep -P` first, in case
/// one (a browser) runs in a group of its own. `kill` and `pgrep` are the system's; when they are
/// missing, the caller's `Child::kill` still stops the child.
#[cfg(unix)]
fn kill_tree(pid: u32) {
    let mut all = vec![pid];
    let mut i = 0;
    while i < all.len() && all.len() < 4096 {
        if let Ok(out) = Command::new("pgrep")
            .args(["-P", &all[i].to_string()])
            .stderr(Stdio::null())
            .output()
        {
            all.extend(
                String::from_utf8_lossy(&out.stdout)
                    .split_whitespace()
                    .filter_map(|p| p.parse::<u32>().ok()),
            );
        }
        i += 1;
    }
    let mut args = vec!["-KILL".to_owned(), format!("-{pid}")];
    args.extend(all.iter().map(u32::to_string));
    let _ = Command::new("kill")
        .args(&args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// The error of a call that outlived its limit: the same words on every path.
fn timeout_error(tool: &str, limit: Duration, what: &str) -> String {
    format!(
        "timeout: the `{tool}` tool did not finish in {} s, the server's limit (`tastir mcp --timeout <seconds>`, 0 for none); {what}",
        limit.as_secs_f64()
    )
}

/// Run `cmd` to its end, or to `limit`: standard input closed, standard output discarded,
/// standard error captured. On Unix the child leads a process group of its own, and the whole
/// group (the probe's node and its browser with it) is killed at the limit.
fn run_limited(
    mut cmd: Command,
    tool: &str,
    limit: Option<Duration>,
) -> Result<(i32, String), String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().map_err(|e| format!("cannot run tastir: {e}"))?;
    let mut pipe = child.stderr.take().expect("standard error is piped");
    // Read standard error on its own thread, so that a full pipe never blocks the child.
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = pipe.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });
    let deadline = limit.map(|l| Instant::now() + l);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(e) => return Err(format!("cannot wait for tastir: {e}")),
        }
        if deadline.is_some_and(|d| Instant::now() >= d) {
            #[cfg(unix)]
            kill_tree(child.id());
            let _ = child.kill();
            let _ = child.wait();
            return Err(timeout_error(
                tool,
                limit.expect("a deadline has a limit"),
                "the process it ran was stopped, with the browser it drove",
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let stderr = reader.join().unwrap_or_default();
    Ok((status.code().unwrap_or(-1), stderr))
}

fn probe_args(a: &Args, args: &mut Vec<String>) {
    for (key, flag) in [
        ("viewport", "--viewport"),
        ("dpr", "--dpr"),
        ("settle", "--settle"),
        ("chrome", "--chrome"),
    ] {
        if let Some(v) = a.0.get(key) {
            args.push(flag.into());
            args.push(v.as_str().map_or_else(|| v.to_string(), str::to_owned));
        }
    }
    if a.flag("system_fonts") {
        args.push("--system-fonts".into());
    }
}

/// What a command said on standard error, line by line.
fn stderr_notes(stderr: &str) -> Vec<String> {
    stderr.trim().lines().map(str::to_owned).collect()
}

/// Notes as the command line writes them.
fn note_lines(notes: &[String]) -> Vec<String> {
    notes.iter().map(|n| format!("note: {n}")).collect()
}

/// `measure` of a fragment the probe wrote: the shared conversion, in this process, with the fonts
/// read from the files the fragment names (`tastir_surface::measure::convert_with_files`), so the
/// scene is the one `tastir measure --fragment` writes. Its notes are the second text block, as
/// the command line's `note:` lines.
fn measure_fragment_tool(a: &Args, fragment: &str) -> Answer {
    if a.str("screenshot").is_some() {
        return Err("`screenshot` needs `page`: a fragment is converted without a browser".into());
    }
    let path = PathBuf::from(fragment);
    let fonts_dir = a
        .str("fonts_dir")
        .map_or_else(|| path.with_extension("fonts"), PathBuf::from);
    let measured = crate::measure::measure_fragment(&path, &fonts_dir)?;
    let notes: String = measured
        .notes
        .iter()
        .map(|n| format!("note: {n}\n"))
        .collect();
    // As `tastir measure --out`: the file is written whole, then the scene is judged valid or not.
    if let Some(out) = a.str("out") {
        crate::measure::write_scene(&measured.scene, Some(PathBuf::from(out).as_path()))?;
    }
    let measured = tastir_surface::measure::valid(measured)
        .map_err(|e| format!("measure failed:\n{notes}{e}"))?;
    Ok(budget::finish_with_notes(
        tastir_surface::measure::scene_text(&measured.scene),
        &note_lines(&measured.notes),
        a.max_bytes(),
    ))
}

fn measure_tool(a: &Args, limit: Option<Duration>) -> Answer {
    let page = match (a.str("page"), a.str("fragment")) {
        (Some(p), None) => p,
        (None, Some(f)) => return measure_fragment_tool(a, f),
        _ => return Err("give `page` or `fragment`".into()),
    };
    let mut cleanup = Cleanup(Vec::new());
    let out = match a.str("out") {
        Some(p) => PathBuf::from(p),
        None => {
            let p = scratch("scene.json");
            cleanup.0.push(p.clone());
            p
        }
    };
    let mut args = vec!["measure".to_owned(), page.to_owned()];
    args.push("--out".into());
    args.push(out.to_string_lossy().into_owned());
    if let Some(s) = a.str("screenshot") {
        args.push("--screenshot".into());
        args.push(s.to_owned());
    }
    probe_args(a, &mut args);
    let (code, stderr) = run_self(&args, "measure", limit)?;
    if code != 0 {
        return Err(format!("measure failed (exit {code}):\n{}", stderr.trim()));
    }
    let text = std::fs::read_to_string(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(budget::finish_with_notes(
        text,
        &stderr_notes(&stderr),
        a.max_bytes(),
    ))
}

fn repair_tool(a: &Args, limit: Option<Duration>) -> Answer {
    let page = a.str("page").ok_or("give `page`")?;
    let mut cleanup = Cleanup(Vec::new());
    let report = scratch("report.json");
    cleanup.0.push(report.clone());
    let mut args = vec!["repair".to_owned(), page.to_owned()];
    for e in a.list("edits") {
        for (flag, key) in [
            ("--element", "element"),
            ("--property", "property"),
            ("--value", "value"),
        ] {
            args.push(flag.into());
            args.push(e[key].as_str().unwrap_or_default().to_owned());
        }
    }
    for c in a.list("centers") {
        args.push("--center".into());
        args.push(c["element"].as_str().unwrap_or_default().to_owned());
        if let Some(container) = c["container"].as_str() {
            args.push("--in".into());
            args.push(container.to_owned());
        }
    }
    for (flag, key) in [
        ("--axis", "axis"),
        ("--target", "target"),
        ("--reason", "reason"),
        ("--via", "via"),
        ("--out", "out"),
    ] {
        if let Some(v) = a.str(key) {
            args.push(flag.into());
            args.push(v.to_owned());
        }
    }
    for (flag, key) in [
        ("--tolerance", "tolerance"),
        ("--offset", "offset"),
        ("--side-tolerance", "side_tolerance"),
        ("--trials", "trials"),
    ] {
        if let Some(v) = a.0.get(key) {
            args.push(flag.into());
            args.push(v.to_string());
        }
    }
    for (flag, key) in [
        ("--before-scene", "before_scene"),
        ("--after-scene", "after_scene"),
        ("--screenshot-before", "screenshot_before"),
        ("--screenshot-after", "screenshot_after"),
    ] {
        if let Some(v) = a.str(key) {
            args.push(flag.into());
            args.push(v.to_owned());
        }
    }
    if a.flag("in_place") {
        args.push("--in-place".into());
    }
    if let Some(request) = a.0.get("request") {
        let p = scratch("request.json");
        std::fs::write(&p, request.to_string()).map_err(|e| format!("{}: {e}", p.display()))?;
        cleanup.0.push(p.clone());
        args.push("--request".into());
        args.push(p.to_string_lossy().into_owned());
    }
    args.push("--report".into());
    args.push(report.to_string_lossy().into_owned());
    probe_args(a, &mut args);
    let (code, stderr) = run_self(&args, "repair", limit)?;
    // 0: accepted, 1: rejected (the report says why, and nothing was written); anything else: not run.
    if code != 0 && code != 1 {
        return Err(format!("repair failed (exit {code}):\n{}", stderr.trim()));
    }
    let text =
        std::fs::read_to_string(&report).map_err(|e| format!("{}: {e}", report.display()))?;
    Ok(budget::finish_with_notes(
        text,
        &stderr_notes(&stderr),
        a.max_bytes(),
    ))
}

// ------------------------------------------------------------------------------------- the server

/// The MCP server's state: whether it answers conformance lines, and its endpoint for them.
struct Server {
    conformance: Option<tastir_surface::fonts::Conformance>,
    /// The time a tool call may take; `None` for no limit.
    timeout: Option<Duration>,
}

/// Run the public tool `name` (every tool but `conformance`).
fn run_tool(name: &str, a: &Args, limit: Option<Duration>) -> Answer {
    match name {
        "validate" => validate_tool(a),
        "check" => check_tool(a),
        "plan" => plan_tool(a),
        "verify" => verify_tool(a),
        "measure" => measure_tool(a, limit),
        "repair" => repair_tool(a, limit),
        _ => unreachable!("listed tools are all handled"),
    }
}

/// The `busy:` error when `abandoned` workers, past their limit, are still computing.
fn refuse_if_busy(abandoned: usize) -> Result<(), String> {
    if abandoned >= MAX_ABANDONED {
        return Err(format!(
            "busy: {abandoned} earlier calls that outlived the time limit are still computing; try again when they end (their results are discarded)"
        ));
    }
    Ok(())
}

/// Run the public tool `name` on a worker thread and wait for it at most `limit` (beyond it, a
/// tool that drives a subprocess gets [`KILL_GRACE`] to stop it and answer itself). A call over
/// the limit is answered with the `timeout:` error, and the worker is abandoned: its result, when
/// it comes, is discarded.
fn run_tool_limited(name: &str, args: Map<String, Value>, limit: Option<Duration>) -> Answer {
    let Some(limit) = limit else {
        return run_tool(name, &args_of(&args), None);
    };
    refuse_if_busy(ABANDONED.load(Ordering::SeqCst))?;
    let (tx, rx) = std::sync::mpsc::channel();
    let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let handover = Handover(flag.clone());
    let owned = name.to_owned();
    std::thread::Builder::new()
        .name(format!("tastir-mcp-{name}"))
        .spawn(move || {
            let _handover = handover;
            let _ = tx.send(run_tool(&owned, &args_of(&args), Some(limit)));
        })
        .map_err(|e| format!("cannot start the `{name}` tool: {e}"))?;
    let wait = if matches!(name, "measure" | "repair") {
        limit + KILL_GRACE
    } else {
        limit
    };
    match rx.recv_timeout(wait) {
        Ok(answer) => answer,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            if !flag.swap(true, Ordering::SeqCst) {
                ABANDONED.fetch_add(1, Ordering::SeqCst);
            }
            Err(timeout_error(
                name,
                limit,
                "the computation was abandoned, and its result will be discarded",
            ))
        }
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            Err(format!("the `{name}` tool stopped without an answer"))
        }
    }
}

fn error(id: &Value, code: i64, message: &str, data: Option<Value>) -> Value {
    let mut e = json!({"code": code, "message": message});
    if let Some(d) = data {
        e["data"] = d;
    }
    json!({"jsonrpc": "2.0", "id": id, "error": e})
}

fn ok(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn server_info() -> Value {
    json!({"name": "tastir", "title": "Tastir", "version": tastir_surface::VERSION})
}

impl Server {
    /// Answer one JSON-RPC message; `None` for notifications and responses. What is none of the
    /// three is an invalid request, answered so that its sender does not wait for ever.
    fn handle(&mut self, msg: &Value) -> Option<Value> {
        let invalid = |id: &Value, why: &str| Some(error(id, -32600, why, None));
        let Some(obj) = msg.as_object() else {
            return invalid(&Value::Null, "a JSON-RPC message is an object");
        };
        let id = obj.get("id");
        if id.is_some_and(|id| !(id.is_string() || id.is_number() || id.is_null())) {
            return invalid(&Value::Null, "an `id` is a string or a number");
        }
        let method = match obj.get("method") {
            Some(Value::String(method)) => method.as_str(),
            // A response to a request we never made.
            None if obj.contains_key("result") || obj.contains_key("error") => return None,
            _ => {
                return invalid(
                    id.unwrap_or(&Value::Null),
                    "a request names its `method`, a string",
                );
            }
        };
        let id = id?; // no id: a notification, never answered
        let params = obj.get("params").cloned().unwrap_or(Value::Null);
        // The stateless form: the version rides in the request's `_meta`.
        let stateless = match params
            .pointer(&format!("/_meta/{}", META_VERSION.replace('/', "~1")))
            .and_then(Value::as_str)
        {
            Some(STATELESS) => true,
            Some(v) if STATEFUL.contains(&v) => false,
            Some(v) => {
                let supported: Vec<&str> = std::iter::once(STATELESS)
                    .chain(STATEFUL.iter().copied())
                    .collect();
                return Some(error(
                    id,
                    -32022,
                    "Unsupported protocol version",
                    Some(json!({"supported": supported, "requested": v})),
                ));
            }
            None => false,
        };
        let mut result = match method {
            "initialize" => {
                let asked = params.get("protocolVersion").and_then(Value::as_str);
                let version = asked
                    .filter(|v| STATEFUL.contains(v))
                    .unwrap_or(STATEFUL[0]);
                json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {"listChanged": false}},
                    "serverInfo": server_info(),
                    "instructions": INSTRUCTIONS,
                })
            }
            "ping" => json!({}),
            "server/discover" => json!({
                "supportedVersions": std::iter::once(STATELESS).chain(STATEFUL.iter().copied()).collect::<Vec<_>>(),
                "capabilities": {"tools": {}},
                "instructions": INSTRUCTIONS,
                "ttlMs": 3_600_000,
                "cacheScope": "public",
            }),
            "tools/list" => {
                let mut r = json!({"tools": tools(self.conformance.is_some())});
                if stateless {
                    r["ttlMs"] = json!(3_600_000);
                    r["cacheScope"] = json!("public");
                }
                r
            }
            "tools/call" => match self.call(&params) {
                Ok(r) => r,
                Err(e) => return Some(error(id, -32602, &e, None)),
            },
            other => {
                return Some(error(
                    id,
                    -32601,
                    &format!("Method not found: {other}"),
                    None,
                ));
            }
        };
        if stateless {
            result["resultType"] = json!("complete");
            result["_meta"] = json!({META_SERVER: server_info()});
        }
        Some(ok(id, result))
    }

    /// `tools/call`: the result, or a protocol error for a tool that does not exist. A tool that
    /// fails is a result with `isError`, so that the agent sees it.
    fn call(&mut self, params: &Value) -> Result<Value, String> {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .ok_or("tools/call needs a `name`")?;
        let listed = tools(self.conformance.is_some());
        let tool = listed
            .iter()
            .find(|t| t["name"] == name)
            .ok_or_else(|| format!("Unknown tool: {name}"))?;
        let empty = json!({});
        let arguments = params.get("arguments").unwrap_or(&empty);
        let answer = match conforms(&tool["inputSchema"], arguments, "arguments") {
            Err(e) => Err(format!("Invalid arguments for tool {name}: {e}")),
            Ok(()) => {
                let args = arguments.as_object().expect("the schema says object");
                if name == "conformance" {
                    self.conformance_tool(&args_of(args))
                } else {
                    run_tool_limited(name, args.clone(), self.timeout)
                }
            }
        };
        Ok(match answer {
            Ok(blocks) => json!({
                "content": blocks.iter().map(|t| json!({"type": "text", "text": t})).collect::<Vec<_>>(),
                "isError": false,
            }),
            Err(message) => {
                json!({"content": [{"type": "text", "text": message}], "isError": true})
            }
        })
    }

    fn conformance_tool(&mut self, a: &Args) -> Answer {
        let line = a.str("line").ok_or("give `line`")?;
        let imp = self
            .conformance
            .as_mut()
            .ok_or("the conformance tool is off")?;
        Ok(vec![imp.handle_line(line)])
    }
}

/// `tastir mcp`.
pub fn run(args: &[String]) -> ExitCode {
    const USAGE: &str = "usage: tastir mcp [--conformance] [--timeout <seconds>]";
    let mut conformance = false;
    let mut timeout_s = DEFAULT_TIMEOUT_S;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--conformance" => conformance = true,
            "--timeout" => match it.next().and_then(|v| v.parse::<u64>().ok()) {
                Some(n) => timeout_s = n,
                None => {
                    eprintln!("{USAGE}\n  --timeout: a whole number of seconds, 0 for none");
                    return ExitCode::from(2);
                }
            },
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    let mut server = Server {
        conformance: conformance.then(tastir_surface::fonts::conformance),
        timeout: (timeout_s > 0).then(|| Duration::from_secs(timeout_s)),
    };
    serve(
        &mut server,
        std::io::stdin().lock(),
        std::io::stdout().lock(),
    )
}

/// Answer the messages of `input`, one a line, on `output`, until `input` ends. A line that is not
/// JSON (or not UTF-8) is answered as the parse error it is, and the next one is read.
fn serve(server: &mut Server, mut input: impl BufRead, mut output: impl Write) -> ExitCode {
    let mut line = Vec::new();
    loop {
        line.clear();
        match input.read_until(b'\n', &mut line) {
            Ok(0) => return ExitCode::SUCCESS,
            Ok(_) => {}
            Err(e) => {
                eprintln!("stdin: {e}");
                return ExitCode::from(2);
            }
        }
        if line.trim_ascii().is_empty() {
            continue;
        }
        let reply = match serde_json::from_slice::<Value>(&line) {
            Err(e) => Some(error(
                &Value::Null,
                -32700,
                &format!("Parse error: {e}"),
                None,
            )),
            Ok(Value::Array(batch)) if batch.is_empty() => {
                Some(error(&Value::Null, -32600, "an empty batch", None))
            }
            Ok(Value::Array(batch)) => {
                let replies: Vec<Value> = batch.iter().filter_map(|m| server.handle(m)).collect();
                (!replies.is_empty()).then_some(Value::Array(replies))
            }
            Ok(msg) => server.handle(&msg),
        };
        if let Some(r) = reply
            && writeln!(output, "{r}")
                .and_then(|()| output.flush())
                .is_err()
        {
            return ExitCode::from(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server() -> Server {
        Server {
            conformance: None,
            timeout: Some(Duration::from_secs(DEFAULT_TIMEOUT_S)),
        }
    }

    fn call(s: &mut Server, msg: Value) -> Value {
        s.handle(&msg).expect("a request is answered")
    }

    fn tool(s: &mut Server, name: &str, arguments: Value) -> Value {
        call(
            s,
            json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": name, "arguments": arguments}}),
        )
    }

    fn text(r: &Value) -> &str {
        r["result"]["content"][0]["text"]
            .as_str()
            .expect("a text block")
    }

    const SCENE: &str = "../../examples/research/drift.scene.json";
    const CONTRACT: &str = "../../examples/research/template.contract.json";

    /// A call over the server's limit is a tool error named `timeout:` (MR, PR.1), and the server
    /// answers the next call. A plan reads fonts and shapes the corpora: never under a
    /// microsecond.
    #[test]
    fn a_call_over_the_limit_is_a_named_timeout_and_the_server_goes_on() {
        let mut s = Server {
            conformance: None,
            timeout: Some(Duration::from_micros(1)),
        };
        let args = json!({
            "intent_path": "../../examples/intent/ui-bilingual.intent.json",
            "profile_path": "../../examples/profiles/ui.profile.json"
        });
        let r = tool(&mut s, "plan", args.clone());
        assert_eq!(r["result"]["isError"], true, "{r}");
        let t = text(&r);
        assert!(
            t.starts_with("timeout: the `plan` tool did not finish in"),
            "{t}"
        );
        assert!(t.contains("--timeout"), "{t}");
        // The same server, with room, answers.
        s.timeout = Some(Duration::from_secs(DEFAULT_TIMEOUT_S));
        let r = tool(&mut s, "plan", args);
        assert_eq!(r["result"]["isError"], false, "{r}");
    }

    /// Workers abandoned at their limit are bounded: past `MAX_ABANDONED` a call is refused
    /// with a named `busy:` error rather than compete with them (MR, PR.1, review).
    #[test]
    fn abandoned_workers_are_bounded() {
        assert!(refuse_if_busy(0).is_ok());
        assert!(refuse_if_busy(MAX_ABANDONED - 1).is_ok());
        let e = refuse_if_busy(MAX_ABANDONED).unwrap_err();
        assert!(e.starts_with("busy: 2 earlier calls"), "{e}");
    }

    /// A subprocess over the limit is killed with its process group, and the error says so.
    #[cfg(unix)]
    #[test]
    fn a_subprocess_over_the_limit_is_killed() {
        let mut cmd = Command::new("sh");
        // A child of the child: killed with the group, or `sleep 30` would outlive the test.
        cmd.args(["-c", "sleep 30 & wait"]);
        let t0 = Instant::now();
        let e = run_limited(cmd, "measure", Some(Duration::from_millis(200))).unwrap_err();
        assert!(t0.elapsed() < Duration::from_secs(5), "{:?}", t0.elapsed());
        assert!(
            e.starts_with("timeout: the `measure` tool did not finish in 0.2 s"),
            "{e}"
        );
        assert!(e.contains("stopped"), "{e}");
        // Within the limit, the exit code and standard error come back.
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "echo note >&2; exit 3"]);
        let (code, err) = run_limited(cmd, "measure", Some(Duration::from_secs(10))).unwrap();
        assert_eq!((code, err.as_str()), (3, "note\n"));
    }

    /// `validate` reads every document format, and its description says so (MR, PR.1: it named
    /// scenes, contracts and findings only).
    #[test]
    fn validate_reads_and_names_every_format() {
        let listed = tools(false);
        let d = listed.iter().find(|t| t["name"] == "validate").unwrap()["description"]
            .as_str()
            .unwrap()
            .to_owned();
        for name in [
            "scene",
            "contract",
            "findings",
            "intent",
            "profile",
            "plan report",
        ] {
            assert!(d.contains(name), "{name}: {d}");
        }
        let mut s = server();
        for (path, format) in [
            (
                "../../examples/intent/ui-bilingual.intent.json",
                "tastir.intent/0.1",
            ),
            (
                "../../examples/profiles/ui.profile.json",
                "tastir.profile/0.1",
            ),
            (
                "../../examples/planned/ui-bilingual.plan.json",
                "tastir.plan/0.1",
            ),
        ] {
            let r = tool(&mut s, "validate", json!({"path": path}));
            let v: Value = serde_json::from_str(text(&r)).unwrap();
            assert_eq!(
                (v["format"].as_str(), v["valid"].as_bool()),
                (Some(format), Some(true)),
                "{v}"
            );
        }
    }

    /// The experimental capabilities of docs/capabilities.md are labelled where an agent reads
    /// them (MR, PR.1): the descriptions of `check`, `plan` and `repair`, and the instructions.
    #[test]
    fn experimental_capabilities_are_labelled() {
        let listed = tools(false);
        let description = |name: &str| {
            listed.iter().find(|t| t["name"] == name).unwrap()["description"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        for name in ["check", "plan", "repair"] {
            let d = description(name);
            assert!(
                d.contains("Experimental (docs/capabilities.md)"),
                "{name}: {d}"
            );
        }
        let plan = description("plan");
        assert!(
            plan.contains("harmonization (no default target, and its factor"),
            "{plan}"
        );
        assert!(
            plan.contains("aesthetic adequacy of the planned line heights"),
            "{plan}"
        );
        assert!(description("check").contains("is an assumption, not yet calibrated"));
        // The profiles that come with Tastir are "bundled", as in the help and the documentation.
        assert!(description("check").contains("the rules of the bundled profiles"));
        assert!(plan.contains("the bundled profiles' rules (an assumption, not yet calibrated)"));
        for t in &listed {
            assert!(!t.to_string().contains("shipped"), "{t}");
        }
        assert!(INSTRUCTIONS.contains("docs/capabilities.md"));
        // No code of the research plan (R1, V0, A-2...) in what an agent reads.
        let research = ["R1", "R2", "R3", "VP", "V0", "A-2"];
        let mut texts = vec![INSTRUCTIONS.to_owned()];
        for t in &listed {
            texts.push(t.to_string());
        }
        for text in &texts {
            let codes: Vec<&str> = text
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
                .filter(|w| research.contains(w))
                .collect();
            assert!(codes.is_empty(), "{codes:?} in {text}");
        }
    }

    /// The plan report is cut to `max_bytes` like every other document (MR, PR.1): before, the
    /// budget had no sections for `tastir.plan`, so the agent default (32768) returned the whole
    /// 37 KB report of the example, over its budget. The contract is never cut (a contract
    /// without some of its derivations is not valid): under the agent default the example's
    /// contract and summary leave no room for an item, and the envelope counts what it left out
    /// by class; a little more room keeps the infeasible items first.
    #[test]
    fn plan_is_cut_to_the_budget_with_infeasible_items_first() {
        let mut s = server();
        let args = |max: usize| {
            json!({
                "intent_path": "../../examples/intent/ui-bilingual.intent.json",
                "profile_path": "../../examples/profiles/ui.profile.json",
                "max_bytes": max
            })
        };
        let whole = tool(&mut s, "plan", args(0));
        let full: Value = serde_json::from_str(text(&whole)).unwrap();
        let full_len = text(&whole).len();
        // The agent default: the contract whole, every item left out and counted by class.
        let r = tool(&mut s, "plan", args(AGENT_MAX_BYTES));
        assert_eq!(r["result"]["isError"], false, "{r}");
        assert!(text(&r).len() <= AGENT_MAX_BYTES);
        let v: Value = serde_json::from_str(text(&r)).unwrap();
        assert_eq!(v["format"], budget::TRUNCATED_FORMAT);
        assert_eq!(v["document"]["contract"], full["contract"]);
        assert_eq!(
            v["budget"]["omitted"][0]["omitted_by_class"]["infeasible"],
            2
        );
        // Some room: both infeasible items of the example are kept, before any feasible one.
        let max = full_len - 1500;
        let r = tool(&mut s, "plan", args(max));
        let t = text(&r);
        assert!(t.len() <= max, "{} bytes", t.len());
        let v: Value = serde_json::from_str(t).unwrap();
        assert_eq!(v["format"], budget::TRUNCATED_FORMAT);
        assert!(
            v["budget"].get("below_minimum").is_none(),
            "{}",
            v["budget"]
        );
        assert_eq!(v["document"]["contract"], full["contract"]);
        let kept = v["document"]["feasibility"].as_array().unwrap();
        assert_eq!(
            kept.iter().filter(|f| f["status"] == "infeasible").count(),
            2
        );
        assert!(kept.len() < full["feasibility"].as_array().unwrap().len());
        assert_eq!(v["document"]["summary"]["infeasible"], 2);
    }

    /// `measure` of a fragment runs the shared conversion in this process: the scene is the one
    /// `tastir measure --fragment` writes, its notes are the second block, and a screenshot
    /// (which needs a browser) is refused.
    #[test]
    fn measure_converts_a_fragment_as_the_command_line_does() {
        let dir = std::env::temp_dir().join(format!("tastir-mcp-fragment-{}", std::process::id()));
        let fonts = dir.join("fragment.fonts");
        std::fs::create_dir_all(&fonts).unwrap();
        std::fs::copy(
            "../../conformance/fonts/IBMPlexSansArabic-Regular.otf",
            fonts.join("plex.otf"),
        )
        .unwrap();
        let cluster = |a: u32, x0: f64, x1: f64| {
            json!({"range": {"start": a, "end": a + 1, "unit": "codepoint"},
                   "rect": {"x0": x0, "y0": 27.5, "x1": x1, "y1": 48.5}, "line": 0})
        };
        let sha = tastir_core::typeset::sha256_hex(&std::fs::read(fonts.join("plex.otf")).unwrap());
        let fragment = json!({
            "format": "tastir.probe-fragment/0.1",
            "source": {"uri": "file:///page.html", "sha256": "00"},
            "adapter": {"name": "tastir-probe", "version": "0.1.0", "engine": "Chromium"},
            "page": {"viewport": {"extent": {"x0": 0, "y0": 0, "x1": 200, "y1": 100}},
                     "device_pixel_ratio": 1, "direction": "rtl"},
            "frames": [{"id": "page", "parent": null, "unit": "css-px", "y_axis": "down",
                        "direction": "rtl", "transform": [1, 0, 0, 1, 0, 0]}],
            "fonts": [{"id": "font-0", "family": "IBM Plex Sans Arabic", "weight": 400, "variations": {},
                       "file": {"kind": "web", "uri": "file:///plex.otf"}, "sha256": sha,
                       "units_per_em": 1000, "bytes_path": "plex.otf"},
                      {"id": "font-1", "family": "Missing", "file": {"kind": "unresolved"},
                       "sha256": {"unknown": "font-file-unavailable", "detail": "system fonts not resolved"}}],
            "elements": [{
                "id": "#save", "anchor": {"kind": "css-selector", "selector": "#save", "unique": true},
                "tag": "span", "kind": "text", "parent": null, "frame": "page", "paint_order": 1,
                "direction": "rtl", "language": "ar",
                "geometry": {"layout": {"rect": {"x0": 34, "y0": 27.5, "x1": 60.09375, "y1": 48.5}, "source": "adapter"}},
                "clip": null, "paint": {"color": "rgb(0, 0, 0)", "background": null, "opacity": 1},
                "computed": {"font-size": "14px", "direction": "rtl"},
                "text": {"content": "حفظ", "nodes": [{
                    "range": {"start": 0, "end": 3, "unit": "codepoint"}, "font": "font-0",
                    "lines": [{"range": {"start": 0, "end": 3, "unit": "codepoint"},
                               "box": {"x0": 34, "y0": 27.5, "x1": 60.09375, "y1": 48.5}, "baseline": 42.5}],
                    "clusters": [cluster(0, 51.203125, 60.09375), cluster(1, 45.015625, 51.21875),
                                 cluster(2, 34.0, 45.03125)]
                }]}
            }],
            "diagnostics": {}
        });
        let path = dir.join("fragment.json");
        std::fs::write(&path, fragment.to_string()).unwrap();
        let out = dir.join("scene.json");
        let mut s = server();
        let r = tool(
            &mut s,
            "measure",
            json!({"fragment": path.to_string_lossy(), "out": out.to_string_lossy(), "max_bytes": 0}),
        );
        assert_eq!(r["result"]["isError"], false, "{r}");
        let by_cli = crate::measure::measure_fragment(&path, &fonts).unwrap();
        let expected = tastir_surface::measure::scene_text(&by_cli.scene);
        assert_eq!(text(&r), expected);
        assert_eq!(std::fs::read_to_string(&out).unwrap(), expected);
        let notes = r["result"]["content"][1]["text"].as_str().unwrap();
        assert!(
            notes.starts_with("note: font font-1: font-file-unavailable"),
            "{notes}"
        );
        let r = tool(
            &mut s,
            "measure",
            json!({"fragment": path.to_string_lossy(), "screenshot": "x.png"}),
        );
        assert_eq!(r["result"]["isError"], true);
        assert!(
            text(&r).contains("`screenshot` needs `page`"),
            "{}",
            text(&r)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plan_answers_the_report_the_command_line_writes() {
        let mut s = server();
        let r = tool(
            &mut s,
            "plan",
            json!({
                "intent_path": "../../examples/intent/ui-bilingual.intent.json",
                "profile_path": "../../examples/profiles/ui.profile.json",
                "max_bytes": 0
            }),
        );
        assert_eq!(r["result"]["isError"], false, "{r}");
        let report: Value = serde_json::from_str(text(&r)).unwrap();
        assert_eq!(report["format"], "tastir.plan/0.1");
        let committed: Value = serde_json::from_str(
            &std::fs::read_to_string("../../examples/planned/ui-bilingual.plan.json").unwrap(),
        )
        .unwrap();
        // The same plan; only the documents' origins differ (the paths it was given).
        assert_eq!(report["contract"], committed["contract"]);
        assert_eq!(report["feasibility"], committed["feasibility"]);
        // The intent read from its path is bound by the SHA-256 of the file's bytes.
        let bytes = std::fs::read("../../examples/intent/ui-bilingual.intent.json").unwrap();
        assert_eq!(
            report["contract"]["intent"]["sha256"],
            tastir_core::typeset::sha256_hex(&bytes)
        );
        let summary = r["result"]["content"][1]["text"].as_str().unwrap();
        assert!(summary.starts_with("plan: 20 planned"), "{summary}");
        // An intent given inline may not name a font outside the working directory.
        let mut intent: Value = serde_json::from_str(
            &std::fs::read_to_string("../../examples/intent/ui-bilingual.intent.json").unwrap(),
        )
        .unwrap();
        let profile: Value = serde_json::from_str(
            &std::fs::read_to_string("../../examples/profiles/ui.profile.json").unwrap(),
        )
        .unwrap();
        let r = tool(
            &mut s,
            "plan",
            json!({"intent": intent.clone(), "profile": profile.clone()}),
        );
        assert_eq!(r["result"]["isError"], true);
        assert!(text(&r).contains("without `..`"), "{}", text(&r));
        // Without font files, what measures ink abstains and says which files it lacks.
        for f in intent["fonts"].as_array_mut().unwrap() {
            f.as_object_mut().unwrap().remove("file");
        }
        let r = tool(
            &mut s,
            "plan",
            json!({"intent": intent, "profile": profile, "max_bytes": 0}),
        );
        assert_eq!(r["result"]["isError"], false, "{r}");
        let report: Value = serde_json::from_str(text(&r)).unwrap();
        assert!(
            report["unplanned"]
                .as_array()
                .unwrap()
                .iter()
                .any(|u| u["id"] == "harmonization" && u["reason"] == "input-missing")
        );
        // An intent given inline arrives parsed, with no original bytes: no digest is recorded.
        assert_eq!(report["contract"]["intent"]["id"], "ui-bilingual");
        assert!(
            report["contract"]["intent"].get("sha256").is_none(),
            "{report}"
        );
    }

    #[test]
    fn the_stateful_handshake_negotiates_a_version() {
        let mut s = server();
        let r = call(
            &mut s,
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}}),
        );
        assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
        assert!(r["result"]["capabilities"]["tools"].is_object());
        assert_eq!(r["result"]["serverInfo"]["name"], "tastir");
        let r = call(
            &mut s,
            json!({"jsonrpc": "2.0", "id": 2, "method": "initialize",
            "params": {"protocolVersion": "1999-01-01", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}}),
        );
        assert_eq!(r["result"]["protocolVersion"], "2025-11-25");
        // A notification is never answered; a response is ignored.
        assert!(
            s.handle(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
                .is_none()
        );
        assert!(
            s.handle(&json!({"jsonrpc": "2.0", "id": 9, "result": {}}))
                .is_none()
        );
    }

    #[test]
    fn the_stateless_form_carries_its_version_in_meta() {
        let mut s = server();
        let meta = json!({"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientCapabilities": {}});
        let r = call(
            &mut s,
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {"_meta": meta}}),
        );
        assert_eq!(r["result"]["resultType"], "complete");
        assert_eq!(r["result"]["cacheScope"], "public");
        assert_eq!(r["result"]["_meta"][META_SERVER]["name"], "tastir");
        let r = call(
            &mut s,
            json!({"jsonrpc": "2.0", "id": 2, "method": "server/discover", "params": {"_meta": meta}}),
        );
        assert_eq!(r["result"]["supportedVersions"][0], "2026-07-28");
        let r = call(
            &mut s,
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list",
            "params": {"_meta": {"io.modelcontextprotocol/protocolVersion": "1900-01-01"}}}),
        );
        assert_eq!(r["error"]["code"], -32022);
        assert_eq!(r["error"]["data"]["requested"], "1900-01-01");
    }

    #[test]
    fn the_tools_are_listed_with_closed_input_schemas() {
        let mut s = server();
        let r = call(
            &mut s,
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
        );
        let names: Vec<&str> = r["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            ["validate", "check", "plan", "verify", "measure", "repair"]
        );
        for t in r["result"]["tools"].as_array().unwrap() {
            assert_eq!(t["inputSchema"]["type"], "object");
            assert_eq!(
                t["inputSchema"]["additionalProperties"], false,
                "{}",
                t["name"]
            );
            assert!(t["description"].as_str().unwrap().len() > 40);
        }
        assert_eq!(
            r["result"]["tools"][5]["inputSchema"]["required"],
            json!(["page"])
        );
        // The conformance tool exists only when asked for.
        let mut c = Server {
            conformance: Some(tastir_surface::fonts::conformance()),
            timeout: None,
        };
        let r = call(
            &mut c,
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}),
        );
        assert_eq!(r["result"]["tools"].as_array().unwrap().len(), 7);
    }

    #[test]
    fn unknown_methods_and_tools_are_protocol_errors_and_bad_arguments_are_tool_errors() {
        let mut s = server();
        let r = call(&mut s, json!({"jsonrpc": "2.0", "id": 1, "method": "nope"}));
        assert_eq!(r["error"]["code"], -32601);
        let r = tool(&mut s, "nope", json!({}));
        assert_eq!(r["error"]["code"], -32602);
        let r = tool(&mut s, "check", json!({"scene_path": SCENE, "extra": 1}));
        assert_eq!(r["result"]["isError"], true);
        assert!(text(&r).contains("has no `extra`"), "{}", text(&r));
        let r = tool(
            &mut s,
            "check",
            json!({"scene_path": SCENE, "contract_path": CONTRACT, "max_bytes": -1}),
        );
        assert!(text(&r).contains("max_bytes"), "{}", text(&r));
        let r = tool(&mut s, "check", json!({"scene_path": SCENE}));
        assert!(
            text(&r).contains("`contract` or `contract_path`"),
            "{}",
            text(&r)
        );
        let r = tool(
            &mut s,
            "check",
            json!({"scene_path": SCENE, "scene": {}, "contract_path": CONTRACT}),
        );
        assert!(text(&r).contains("not both"), "{}", text(&r));
    }

    #[test]
    fn check_answers_as_the_command_line_does_and_cuts_to_the_budget() {
        let mut s = server();
        let whole = tool(
            &mut s,
            "check",
            json!({"scene_path": SCENE, "contract_path": CONTRACT, "max_bytes": 0}),
        );
        assert_eq!(whole["result"]["isError"], false);
        let full = text(&whole);
        let doc: Value = serde_json::from_str(full).unwrap();
        assert_eq!(doc["format"], "tastir.findings/0.2");
        assert_eq!(doc["summary"]["violation"], 3);
        assert_eq!(doc["scene"]["uri"], SCENE);
        // The same bytes as the library gives, which is what the command line prints.
        let (sl, st) = (SCENE, std::fs::read_to_string(SCENE).unwrap());
        let (cl, ct) = (CONTRACT, std::fs::read_to_string(CONTRACT).unwrap());
        let run = tastir_surface::check::run(
            Source {
                label: sl,
                uri: Some(sl),
                text: &st,
            },
            Source {
                label: cl,
                uri: Some(cl),
                text: &ct,
            },
            &[],
        )
        .unwrap();
        assert_eq!(full, tastir_surface::check::render(&run, Format::Json));
        // A budget cuts it, explicitly, violations first.
        let cut = tool(
            &mut s,
            "check",
            json!({"scene_path": SCENE, "contract_path": CONTRACT, "max_bytes": 9000}),
        );
        let cut: Value = serde_json::from_str(text(&cut)).unwrap();
        assert_eq!(cut["format"], budget::TRUNCATED_FORMAT);
        assert_eq!(cut["document"]["summary"]["violation"], 3);
        let kept = cut["document"]["findings"].as_array().unwrap();
        assert!(kept.len() < 20);
        assert_eq!(
            kept.iter()
                .filter(|f| f["outcome"]["status"] == "violation")
                .count(),
            3
        );
        assert_eq!(
            cut["budget"]["omitted"][0]["omitted"].as_u64().unwrap() as usize,
            20 - kept.len()
        );
    }

    #[test]
    fn inline_documents_and_the_other_tools_work() {
        let mut s = server();
        let scene: Value = serde_json::from_str(&std::fs::read_to_string(SCENE).unwrap()).unwrap();
        let contract: Value =
            serde_json::from_str(&std::fs::read_to_string(CONTRACT).unwrap()).unwrap();
        let r = tool(
            &mut s,
            "check",
            json!({"scene": scene, "contract": contract, "max_bytes": 0}),
        );
        let doc: Value = serde_json::from_str(text(&r)).unwrap();
        assert_eq!(doc["summary"]["violation"], 3);
        assert!(doc["scene"].get("uri").is_none());
        let r = tool(&mut s, "validate", json!({"path": SCENE}));
        let v: Value = serde_json::from_str(text(&r)).unwrap();
        assert_eq!(
            v,
            json!({"format": "tastir.scene/0.2", "valid": true, "issues": []})
        );
        let r = tool(
            &mut s,
            "validate",
            json!({"document": {"format": "tastir.scene/9"}}),
        );
        assert_eq!(
            serde_json::from_str::<Value>(text(&r)).unwrap()["valid"],
            false
        );
        let r = tool(
            &mut s,
            "verify",
            json!({"before_path": SCENE, "after_path": "../../examples/research/clean.scene.json", "max_bytes": 0}),
        );
        let v: Value = serde_json::from_str(text(&r)).unwrap();
        assert_eq!(v["format"], "tastir.verify/0.1");
        assert_eq!(v["verdict"]["accepted"], false);
    }

    #[test]
    fn a_missing_file_is_a_tool_error_naming_it() {
        let mut s = server();
        let r = tool(&mut s, "validate", json!({"path": "no/such/file.json"}));
        assert_eq!(r["result"]["isError"], true);
        assert!(text(&r).starts_with("no/such/file.json:"), "{}", text(&r));
    }

    #[test]
    fn the_conformance_tool_answers_lines_verbatim() {
        let mut s = Server {
            conformance: Some(tastir_surface::fonts::conformance()),
            timeout: None,
        };
        let r = tool(
            &mut s,
            "conformance",
            json!({"line": "{\"kind\":\"capabilities\"}"}),
        );
        let reply = text(&r);
        assert!(reply.starts_with("{\"kinds\":["), "{reply}");
        assert!(!reply.contains('\n'));
    }

    /// What `serve` answers to these lines, one value a reply.
    fn served(lines: &[&[u8]]) -> Vec<Value> {
        let mut out = Vec::new();
        let input = lines.join(&b'\n');
        serve(&mut server(), input.as_slice(), &mut out);
        String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    /// A byte that is not UTF-8 is a parse error like any other, and the next line is answered:
    /// it used to end the server.
    #[test]
    fn a_line_that_is_not_utf8_is_a_parse_error_and_the_server_goes_on() {
        let replies = served(&[
            b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"params\":{\"x\":\"\xff\"}}",
            b"\xff\xfe",
            b"",
            b"  \r",
            b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\r",
        ]);
        assert_eq!(replies.len(), 3, "{replies:?}");
        assert_eq!(replies[0]["error"]["code"], -32700);
        assert_eq!(replies[0]["id"], Value::Null);
        assert_eq!(replies[1]["error"]["code"], -32700);
        assert_eq!(replies[2]["id"], 2);
        assert_eq!(replies[2]["result"], json!({}));
    }

    /// What is neither a request, a notification nor a response is answered as invalid: its
    /// sender used to wait for ever.
    #[test]
    fn an_invalid_request_is_answered() {
        for (line, id) in [
            (r#"{"jsonrpc":"2.0","id":1}"#, json!(1)),
            (r#"{"jsonrpc":"2.0","id":"ب","method":5}"#, json!("ب")),
            (r#"{"jsonrpc":"2.0","method":null}"#, Value::Null),
            (r#"{}"#, Value::Null),
            (r#"5"#, Value::Null),
            (r#"[]"#, Value::Null),
            (
                r#"{"jsonrpc":"2.0","id":{"a":1},"method":"ping"}"#,
                Value::Null,
            ),
            (r#"{"jsonrpc":"2.0","id":[1],"method":"ping"}"#, Value::Null),
        ] {
            let replies = served(&[line.as_bytes()]);
            assert_eq!(replies.len(), 1, "{line}: {replies:?}");
            assert_eq!(replies[0]["error"]["code"], -32600, "{line}");
            assert_eq!(replies[0]["id"], id, "{line}");
        }
        // In a batch, beside what is valid.
        let replies = served(&[br#"[1,{"jsonrpc":"2.0","id":3,"method":"ping"}]"#]);
        assert_eq!(replies[0][0]["error"]["code"], -32600);
        assert_eq!(replies[0][1]["id"], 3);
        // Notifications and responses are not answered.
        for silent in [
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r#"{"jsonrpc":"2.0","id":9,"result":{}}"#,
            r#"{"jsonrpc":"2.0","id":9,"error":{"code":1,"message":"x"}}"#,
            r#"[{"jsonrpc":"2.0","method":"notifications/initialized"}]"#,
        ] {
            assert_eq!(
                served(&[silent.as_bytes()]),
                Vec::<Value>::new(),
                "{silent}"
            );
        }
    }

    /// `max_bytes` bounds everything a tool returns: the notes beside the document are in it.
    #[test]
    fn the_notes_beside_a_document_are_inside_max_bytes() {
        let size = |r: &Value| -> usize {
            r["result"]["content"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| b["text"].as_str().unwrap().len())
                .sum()
        };
        // One token a file: a note for each, which nothing groups.
        let mut tokens = Vec::new();
        for i in 0..60 {
            let path = format!("{}{i}", "colour-of-a-long-name-".repeat(4));
            tokens.push(json!({path: {"$type": "color", "$value": "#fff"}}));
        }
        let mut s = server();
        let args = |max: u64| json!({"scene_path": SCENE, "contract_path": CONTRACT, "tokens": tokens, "max_bytes": max});
        let whole = tool(&mut s, "check", args(0));
        let notes = whole["result"]["content"][1]["text"].as_str().unwrap();
        assert_eq!(notes.lines().count(), 60);
        let cut = tool(&mut s, "check", args(3000));
        assert!(size(&cut) <= 3000, "{} bytes", size(&cut));
        let v: Value = serde_json::from_str(text(&cut)).unwrap();
        assert_eq!(v["document"]["summary"]["violation"], 3);
        assert_eq!(v["budget"]["max_bytes"], 3000);
        let notes = cut["result"]["content"][1]["text"].as_str().unwrap();
        assert!(notes.contains("left out by max_bytes"), "{notes}");
        // A file of colours is one note, whatever their number.
        let many: Map<String, Value> = (0..10_000)
            .map(|i| (format!("c{i}"), json!({"$type": "color", "$value": "#fff"})))
            .collect();
        let r = tool(
            &mut s,
            "check",
            json!({"scene_path": SCENE, "contract_path": CONTRACT, "tokens": [many]}),
        );
        let notes = r["result"]["content"][1]["text"].as_str().unwrap();
        assert!(notes.contains("10000 tokens not imported"), "{notes}");
        assert!(size(&r) <= AGENT_MAX_BYTES);
    }

    /// A token file that asks for endless work, and a contract that does, are tool errors: the
    /// first used to abort the server, the second to leave it `busy:` for good.
    #[test]
    fn a_document_cannot_take_the_server_down() {
        let mut s = server();
        let mut contract: Value =
            serde_json::from_str(&std::fs::read_to_string(CONTRACT).unwrap()).unwrap();
        contract["system"]["scales"][0]["definition"]["max_step"] = json!(i32::MAX);
        let r = tool(
            &mut s,
            "check",
            json!({"scene_path": SCENE, "contract": contract}),
        );
        assert_eq!(r["result"]["isError"], true);
        assert!(text(&r).contains("[over-limit]"), "{}", text(&r));
        let tokens = json!({"a": {"b": {"$extends": "{a}"}}});
        let r = tool(
            &mut s,
            "check",
            json!({"scene_path": SCENE, "contract_path": CONTRACT, "tokens": [tokens]}),
        );
        assert_eq!(r["result"]["isError"], true);
        assert!(
            text(&r).contains("`$extends` cycle through `a`"),
            "{}",
            text(&r)
        );
    }
}
