//! A probe fragment (`tastir.probe-fragment/0.1`, see `probe/README.md`) plus the font bytes it
//! names become a Tastir scene.
//!
//! The probe reports what the browser knows (boxes, lines, clusters, baselines, the faces that
//! drew each piece of text); the core adds what only the font files know (bidi runs, shaping,
//! analytic ink). Every number the core adds is `core-analytic`; every number the probe gave is
//! `adapter`. What cannot be computed stays an explicit unknown with its reason, never a guess.
//!
//! [`scene_from_fragment`] is pure: font bytes arrive through a callback, so the conversion runs
//! wherever the core runs (natively, in wasm32, under Python) and is tested without a browser.
//! Where the bytes come from is the surface's business: files the probe saved (`tastir measure`,
//! the MCP server), or bytes the host hands over, matched to a face by its SHA-256
//! ([`face_fingerprint`]; `tastir-surface::measure`).
//!
//! Decisions taken here, each recorded in the scene or the notes it returns:
//! - **The ink of a text is reported only where the core's shaping puts every cluster where the
//!   browser put it**, within [`CLUSTER_TOLERANCE`]. The fragment carries the browser's rectangle
//!   of every cluster; the core compares each with its own pen positions ([`deviation`]). What
//!   CSS does to a text that the conversion does not model (`letter-spacing`, `text-transform`,
//!   `font-size-adjust`, a size the page scales, a word joined to the text of an inline element)
//!   moves the clusters, and the ink is then unknown with its reason, not a number off by as much.
//! - A line is set piece by piece: a piece is a stretch of clusters the browser rendered, drawn by
//!   one face. White space at either end of a piece is left out (it draws nothing, and the
//!   browser hangs or collapses it at the ends of a line); white space the browser collapsed ends
//!   a piece. The pen origin of a piece is the left edge of its leftmost cluster on the baseline.
//! - A piece the browser set with other gaps than the font's (`text-align: justify`,
//!   `word-spacing`, a tab), or whose words another face's text separates on the line (a number
//!   after an Arabic word in a Latin font), is set again **word by word**, each word of one
//!   direction from its own leftmost cluster, under the same comparison.
//! - White space that CSS collapses (`white-space: normal` or `nowrap`) is a space to the shaper,
//!   whatever the source has: a line feed in the source of a paragraph ends no paragraph.
//! - What leaves the clusters alone and changes the ink is asked of the fragment: a bold or an
//!   italic the browser synthesised, font features other than the ones every shaper applies by
//!   default, and a line whose end gives way to an ellipsis make the ink unknown (`not-computed`).
//! - The base direction of a line is the text element's computed `direction`; under
//!   `unicode-bidi: plaintext`, that of each paragraph's first strong character.
//! - A piece is shaped, and its bidi resolved, within the text of its node, extended over the
//!   neighbouring nodes it joins. `content` merges the element's direct text nodes, but what lies
//!   between two of them on the page is not in it: shaped as one text, `مِيمِ<br>فَلا` would join
//!   the last letter of one line to the first of the next, which the browser, ending the text at
//!   the forced break, does not. The probe says when nothing but comments lies between two nodes
//!   (`joins_previous`, as in `مِيمِ<!-- -->فَلا`), and then the browser shapes across them, and so
//!   does the conversion. A known limit: across an inline element the browser shapes with that
//!   element's text, which the fragment does not carry in `content`, so `ف<b>ي</b>` is joined by
//!   the browser and not here, and likewise kerning, ligatures and bidi across the element. Two
//!   joined nodes give joining forms their context, but each node's clusters are set apart, so a
//!   ligature across them (`ل<!-- -->ا`) is not formed. A
//!   fragment written before `joins_previous` shapes every node on its own. A line outside its node
//!   is not set (`unsupported-by-adapter`). Where the difference shows, the comparison above says so.
//! - A variable font with a `wght` axis and no explicit `wght` in `font-variation-settings` is set
//!   at `wght` = the computed `font-weight` within the range its `@font-face` rule declares (what
//!   Chromium does for a variable face).
//! - The size of a text is its computed `font-size` times the `zoom` in force on it (`zoom`, which
//!   the probe reports when it is not 1): the size it is drawn at.
//! - `TextLine.layout` is the probe's line box: the union of the line's Range rectangles, i.e.
//!   the content area of the font (ascent + descent), not the CSS line box.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Map, Value, json};

use crate::common::{Direction, FontId, Measured, Point, Rect, UnknownReason};
use crate::scene::{FontFile, Scene};
use crate::text::TextRange;
use crate::typeset::metrics::ARABIC_STACKING_CORPUS;
use crate::typeset::{Font, LineLayout, LineRequest, font_face, segment_line, typeset_line};

/// The fragment format this conversion reads.
pub const FRAGMENT_FORMAT: &str = "tastir.probe-fragment/0.1";

/// How far a cluster may lie from where the core's shaping puts it, in the unit of the element's
/// frame (CSS px), for the ink of its piece to be reported. The browser's rectangles are in
/// 1/64 px and a line accumulates a few of them (measured: 0.05 px on most lines, 0.31 px at most
/// on a long one at a fractional size); the smallest effect of a property that is not modelled was
/// 0.46 px. An ink reported here is within this of the browser's own placement.
pub const CLUSTER_TOLERANCE: f64 = 0.5;

/// A scene and what the conversion could not compute (one line per element or face).
#[derive(Debug, Clone)]
pub struct Converted {
    /// The scene.
    pub scene: Scene,
    /// Human-readable notes: what the probe warned of, fonts not loaded, lines whose ink is
    /// unknown, and why.
    pub notes: Vec<String>,
}

/// The name of an unknown reason, as the formats write it.
pub fn reason_str(r: UnknownReason) -> &'static str {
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

/// Why the bytes of a fragment face cannot be had whatever the surface holds, or `None` when
/// they can: the probe could not tell which file drew with the face (its own reason, when it
/// gave one), or the face sits inside a font collection (the core takes one face per file).
pub fn face_unavailable(face: &Value) -> Option<String> {
    match face["file"]["kind"].as_str() {
        Some("web" | "system") => {}
        _ => {
            return Some(match face["sha256"]["detail"].as_str() {
                Some(why) => format!("the probe has no file for it: {why}"),
                None => "the probe could not tell which file drew the text".into(),
            });
        }
    }
    (face["file"]["collection"].as_bool() == Some(true))
        .then(|| "a face inside a font collection".to_owned())
}

/// The SHA-256 that names the bytes of a fragment face (hexadecimal, as the probe wrote it), or
/// why there is none ([`face_unavailable`], or a file the probe found but did not fingerprint).
pub fn face_fingerprint(face: &Value) -> Result<&str, String> {
    if let Some(why) = face_unavailable(face) {
        return Err(why);
    }
    face["sha256"]
        .as_str()
        .ok_or_else(|| match face["sha256"]["detail"].as_str() {
            Some(why) => format!("the probe recorded no SHA-256 for its file: {why}"),
            None => "the probe recorded no SHA-256 for its file".into(),
        })
}

/// The face of the fragment, loaded (at its variation location) or the reason it is not.
type LoadedFont = Result<Font, (UnknownReason, String)>;

/// A face of the fragment: its font, or why there is none, and what the browser synthesised of it.
struct LoadedFace {
    font: LoadedFont,
    synthesised: Option<&'static str>,
}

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
        let w = match declared_weights(face) {
            Some((lo, hi)) => w.max(lo).min(hi),
            None => w,
        };
        loc.insert("wght".into(), w.clamp(axis.min, axis.max));
    }
    loc
}

/// The range of weights the `@font-face` rule of a face declares (`font_face.weight`: one weight,
/// or two in order): a browser asks the face for no weight outside it. `None` when the rule
/// declares none (`auto`) or is not known.
fn declared_weights(face: &Value) -> Option<(f64, f64)> {
    let mut weights = face["font_face"]["weight"]
        .as_str()?
        .split_whitespace()
        .map(|w| match w {
            "normal" => Some(400.0),
            "bold" => Some(700.0),
            w => w.parse::<f64>().ok().filter(|w| w.is_finite()),
        });
    let first = weights.next()??;
    let second = match weights.next() {
        Some(w) => w?,
        None => first,
    };
    (first <= second).then_some((first, second))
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

/// A cluster the browser rendered: its code points of `content`, and its left and right edges.
#[derive(Debug, Clone, Copy)]
struct Cluster {
    start: u32,
    end: u32,
    x0: f64,
    x1: f64,
}

/// One piece of a line: contiguous rendered clusters drawn by one face, neither the first nor the
/// last of them white space. `words` are the stretches between its white space, in order.
struct Piece {
    font: Option<String>,
    clusters: Vec<Cluster>,
    words: Vec<std::ops::Range<usize>>,
}

impl Piece {
    fn start(&self) -> u32 {
        self.clusters[0].start
    }
    fn end(&self) -> u32 {
        self.clusters[self.clusters.len() - 1].end
    }
}

/// The white space CSS collapses (CSS Text 3 §4.1.1), which also draws nothing when preserved. A
/// no-break space, or a typographic space with a width of its own, is a character like any other.
fn is_white_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}')
}

/// The left edge of the leftmost of `clusters`.
fn leftmost(clusters: &[Cluster]) -> f64 {
    clusters.iter().fold(f64::INFINITY, |m, c| m.min(c.x0))
}

/// The pieces of line `local` of a text node. A cluster is rendered when it has a rectangle;
/// white space must have a width too (a space collapsed at the end of a line has a rectangle of
/// none).
fn pieces(node: &Value, local: u64, line_range: (u32, u32), content: &[char]) -> Vec<Piece> {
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
    let white = |c: &Cluster| {
        content
            .get(c.start as usize..c.end as usize)
            .is_some_and(|t| t.iter().all(|c| is_white_space(*c)))
    };
    let mut stretches: Vec<(Option<String>, Vec<Cluster>)> = Vec::new();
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
        let cluster = Cluster {
            start: a as u32,
            end: b as u32,
            x0: rect.x0,
            x1: rect.x1,
        };
        if cluster.start < line_range.0
            || cluster.end > line_range.1
            || (white(&cluster) && rect.x1 <= rect.x0)
        {
            continue;
        }
        let face = face_at(cluster.start);
        match stretches.last_mut() {
            Some((font, clusters))
                if *font == face && clusters.last().is_some_and(|l| l.end == cluster.start) =>
            {
                clusters.push(cluster);
            }
            _ => stretches.push((face, vec![cluster])),
        }
    }
    stretches
        .into_iter()
        .filter_map(|(font, clusters)| {
            let first = clusters.iter().position(|c| !white(c))?;
            let last = clusters.iter().rposition(|c| !white(c))?;
            let clusters = clusters[first..=last].to_vec();
            let mut words = Vec::new();
            let mut from = 0;
            for (i, c) in clusters.iter().enumerate() {
                if white(c) {
                    if from < i {
                        words.push(from..i);
                    }
                    from = i + 1;
                }
            }
            words.push(from..clusters.len());
            Some(Piece {
                font,
                clusters,
                words,
            })
        })
        .collect()
}

/// How far the browser put the clusters of a set line from where the core's pen puts them: the
/// largest distance, over the clusters both start one at the same code point, between the edges a
/// reader meets first (left in a left-to-right run, right in a right-to-left one); and, at the end
/// of every run, between the far edges. `clusters` count code points of `content`, the line's
/// glyphs from `context`. The far edge of the last run is left out when `open`: the text goes on
/// in the next node without a break, and the browser may kern across.
fn deviation(
    set: &LineLayout,
    clusters: &[Cluster],
    context: u32,
    units_per_em: u16,
    font_size: f64,
    open: bool,
) -> f64 {
    let scale = font_size / f64::from(units_per_em);
    let mut worst = 0.0_f64;
    for run in &set.runs {
        let rtl = run.segment.direction == Direction::Rtl;
        // The left and right pen edges of every glyph cluster, by its first code point.
        let mut pen = 0i64;
        let mut edges: BTreeMap<u32, (i64, i64)> = BTreeMap::new();
        for g in &run.shaped.glyphs {
            let left = pen;
            pen += i64::from(g.x_advance);
            let e = edges.entry(g.cluster + context).or_insert((left, pen));
            *e = (e.0.min(left), e.1.max(pen));
        }
        let at = |units: i64| run.origin.x + units as f64 * scale;
        let (start, end) = (
            run.segment.range.start + context,
            run.segment.range.end + context,
        );
        for c in clusters
            .iter()
            .filter(|c| start <= c.start && c.end <= end && c.x1 > c.x0)
        {
            if let Some((left, right)) = edges.get(&c.start) {
                let off = if rtl {
                    at(*right) - c.x1
                } else {
                    at(*left) - c.x0
                };
                worst = worst.max(off.abs());
            }
            if c.end == end && !(open && clusters.last().is_some_and(|l| l.end == end)) {
                let off = if rtl { at(0) - c.x0 } else { at(pen) - c.x1 };
                worst = worst.max(off.abs());
            }
        }
    }
    worst
}

/// The properties of an element that may set its text otherwise than its font does, with their
/// values: what a note names when the clusters are not where the font puts them.
fn unmodelled(computed: &Value) -> String {
    let named: Vec<String> = [
        ("letter-spacing", "normal"),
        ("text-transform", "none"),
        ("font-size-adjust", "none"),
        ("font-kerning", "auto"),
        ("text-align", "start"),
        ("word-spacing", "0px"),
        ("text-rendering", "auto"),
        ("unicode-bidi", "isolate"),
    ]
    .iter()
    .filter_map(|(property, initial)| {
        let v = computed[*property].as_str()?;
        (v != *initial && !(*property == "unicode-bidi" && v == "normal"))
            .then(|| format!("{property}: {v}"))
    })
    .collect();
    if named.is_empty() {
        "no property of the element says why: the font's descriptors, or the text of an inline \
         element it joins"
            .into()
    } else {
        named.join("; ")
    }
}

/// The font features every shaper applies on its own (OpenType's default features for running
/// text): asking for one by name changes nothing.
const DEFAULT_FEATURES: [&str; 14] = [
    "calt", "ccmp", "clig", "curs", "fina", "init", "isol", "kern", "liga", "locl", "mark", "medi",
    "mkmk", "rlig",
];

/// The computed property that asks for glyphs the core does not shape (it applies the default
/// features and no other), or `None`. `font-feature-settings` may name default features as on, and
/// others as off, which is what the core does.
fn features_not_applied(computed: &Value) -> Option<String> {
    for property in [
        "font-variant-caps",
        "font-variant-ligatures",
        "font-variant-numeric",
        "font-variant-east-asian",
        "font-language-override",
    ] {
        if let Some(v) = computed[property].as_str()
            && !matches!(v, "normal" | "")
        {
            return Some(format!("{property}: {v}"));
        }
    }
    let settings = computed["font-feature-settings"].as_str()?;
    if matches!(settings, "normal" | "") {
        return None;
    }
    let as_by_default = settings.split(',').all(|s| {
        let mut words = s.split_whitespace();
        let tag = words
            .next()
            .unwrap_or("")
            .trim_matches(|c| c == '"' || c == '\'');
        let on = !matches!(words.next(), Some("0" | "off"));
        on == DEFAULT_FEATURES.contains(&tag)
    });
    (!as_by_default).then(|| format!("font-feature-settings: {settings}"))
}

/// The element whose box holds the lines of `e`: itself, or for an inline element (or one without
/// a box) the nearest ancestor that is neither.
fn line_holder<'a>(e: &'a Value, by_id: &HashMap<&str, &'a Value>) -> &'a Value {
    let mut at = e;
    for _ in 0..by_id.len() {
        if !matches!(
            at["computed"]["display"].as_str(),
            Some("inline" | "contents")
        ) {
            break;
        }
        match at["parent"].as_str().and_then(|p| by_id.get(p)) {
            Some(parent) => at = parent,
            None => break,
        }
    }
    at
}

/// True when the browser draws an ellipsis (or a string) in place of the end of a line held by `e`
/// ([`line_holder`]): the element asks for one, clips its inline overflow, and the line is longer
/// than its box. The clusters are where the whole text would have gone.
fn ends_in_an_ellipsis(e: &Value, line: &Rect) -> bool {
    let computed = &e["computed"];
    let is = |k: &str, initial: &str| computed[k].as_str().is_none_or(|v| v == initial);
    if is("text-overflow", "clip") || is("overflow-x", "visible") {
        return false;
    }
    rect_of(&e["geometry"]["layout"]["rect"])
        .is_some_and(|r| line.x0 < r.x0 - CLUSTER_TOLERANCE || line.x1 > r.x1 + CLUSTER_TOLERANCE)
}

/// What the browser synthesised of a face (`synthesis` of the fragment's face), when it did: the
/// outlines it drew are not the file's.
fn synthesised(face: &Value) -> Option<&'static str> {
    let is = |k: &str| face["synthesis"][k].as_bool() == Some(true);
    match (is("bold"), is("italic")) {
        (true, true) => Some("bold and italic"),
        (true, false) => Some("bold"),
        (false, true) => Some("italic"),
        (false, false) => None,
    }
}

/// What the pieces of a line are set with.
struct Setting<'a> {
    font: &'a Font,
    /// The text the pieces are shaped in, and where it starts in `content`.
    own: &'a str,
    context: u32,
    base: Option<Direction>,
    language: Option<&'a str>,
    font_size: f64,
    baseline: f64,
    /// Where the text of the node ends and goes on, unbroken, in the next one.
    open_at: Option<u32>,
}

/// Why a piece has no ink to report.
enum NotSet {
    /// The browser put a cluster `off` px from where the font puts it. The runs are what the
    /// text is, not where it went.
    Elsewhere { set: Vec<LineLayout>, off: f64 },
    /// The piece could not be shaped at all.
    Error(String),
}

/// The CSS `zoom` in force on an element, when the probe says it is not 1.
fn zoom_of(e: &Value) -> Option<f64> {
    e["zoom"].as_f64().filter(|z| z.is_finite() && *z > 0.0)
}

/// True when the code point at `i` of the text is white space.
fn own_space(chars: &[char], i: u32) -> bool {
    chars.get(i as usize).is_none_or(|c| is_white_space(*c))
}

impl Setting<'_> {
    /// Set contiguous clusters from their left edge, and compare.
    fn line(&self, clusters: &[Cluster]) -> Result<(LineLayout, f64), NotSet> {
        let (first, last) = (&clusters[0], &clusters[clusters.len() - 1]);
        let set = typeset_line(
            self.font,
            &LineRequest {
                text: self.own,
                line: TextRange::codepoints(first.start - self.context, last.end - self.context),
                base_direction: self.base,
                language: self.language,
                font_size: self.font_size,
                origin: Point {
                    x: leftmost(clusters),
                    y: self.baseline,
                },
            },
        )
        .map_err(|e| NotSet::Error(e.to_string()))?;
        let off = deviation(
            &set,
            clusters,
            self.context,
            self.font.units_per_em(),
            self.font_size,
            self.open_at == Some(last.end),
        );
        Ok((set, off))
    }

    /// Set a piece as one line, or else word by word (see the module documentation).
    fn set(&self, piece: &Piece) -> Result<Vec<LineLayout>, NotSet> {
        let (whole, off) = self.line(&piece.clusters)?;
        if off <= CLUSTER_TOLERANCE {
            return Ok(vec![whole]);
        }
        let range = TextRange::codepoints(piece.start() - self.context, piece.end() - self.context);
        let segments =
            segment_line(self.own, range, self.base).map_err(|e| NotSet::Error(e.to_string()))?;
        let mut set = Vec::new();
        let mut worst = 0.0_f64;
        for word in &piece.words {
            let clusters = &piece.clusters[word.clone()];
            // The word, cut where the direction or the script changes.
            let mut from = 0;
            for s in &segments {
                let end = s.range.end + self.context;
                let to = from
                    + clusters[from..]
                        .iter()
                        .take_while(|c| c.start < end)
                        .count();
                if to == from {
                    continue;
                }
                let (line, off) = self.line(&clusters[from..to])?;
                worst = worst.max(off);
                set.push(line);
                from = to;
                if from == clusters.len() {
                    break;
                }
            }
        }
        if worst <= CLUSTER_TOLERANCE {
            return Ok(set);
        }
        Err(NotSet::Elsewhere {
            set: vec![whole],
            off: worst,
        })
    }
}

/// Convert a probe fragment into a scene. `bytes` returns the bytes of a fragment face (its
/// `fonts[]` entry), or why they are unavailable; such a face stays in the scene with what the
/// probe knew of it, and the ink of the text it drew is unknown (`font-file-unavailable`).
pub fn scene_from_fragment(
    fragment: &Value,
    bytes: &mut dyn FnMut(&Value) -> Result<Vec<u8>, String>,
) -> Result<Converted, String> {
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
    let mut loaded: HashMap<String, LoadedFace> = HashMap::new();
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
        loaded.insert(
            id,
            LoadedFace {
                font,
                synthesised: synthesised(face),
            },
        );
    }

    let by_id: HashMap<&str, &Value> = fragment["elements"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| Some((e["id"].as_str()?, e)))
        .collect();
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
        let mut computed: Map<String, Value> = e["computed"]
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(_, v)| v.is_string())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        // The lengths in `computed` are without it, and the sizes of the runs with it.
        if let Some(zoom) = zoom_of(e) {
            computed.insert("zoom".into(), json!(zoom.to_string()));
        }
        m.insert("computed".into(), Value::Object(computed));

        let mut geometry = Map::new();
        if rect_of(&e["geometry"]["layout"]["rect"]).is_some() {
            geometry.insert(
                "layout".into(),
                json!({"rect": e["geometry"]["layout"]["rect"], "source": "adapter"}),
            );
        }

        if let Some(text) = e.get("text").filter(|t| !t.is_null()) {
            let holder = line_holder(e, &by_id);
            let (block, ink, control) = text_block(e, holder, text, &loaded, &mut notes)?;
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
    Ok(Converted { scene, notes })
}

/// For each text node, its code point range in `content` and the range of the text it is shaped
/// in: its own, extended over the neighbours it joins (`joins_previous`, which the probe sets when
/// only comments lie between two nodes). A node without a valid range is the whole content, as a
/// fragment of one node is.
fn node_contexts(nodes: &[&Value], length: u64) -> Vec<((u32, u32), (u32, u32))> {
    let ranges: Vec<(u32, u32)> = nodes
        .iter()
        .map(
            |n| match (n["range"]["start"].as_u64(), n["range"]["end"].as_u64()) {
                (Some(s), Some(e)) if s <= e && e <= length => (s as u32, e as u32),
                _ => (0, length as u32),
            },
        )
        .collect();
    let joins = |k: usize| {
        k > 0
            && nodes[k]["joins_previous"].as_bool() == Some(true)
            && ranges[k - 1].1 == ranges[k].0
    };
    let mut out = Vec::with_capacity(nodes.len());
    let mut k = 0;
    while k < nodes.len() {
        let mut end = k + 1;
        while end < nodes.len() && joins(end) {
            end += 1;
        }
        let context = (ranges[k].0, ranges[end - 1].1);
        out.extend(ranges[k..end].iter().map(|&r| (r, context)));
        k = end;
    }
    out
}

/// Text block, element ink and element control box of a text element.
fn text_block(
    e: &Value,
    holder: &Value,
    text: &Value,
    loaded: &HashMap<String, LoadedFace>,
    notes: &mut Vec<String>,
) -> Result<(Value, Option<Value>, Option<Value>), String> {
    let id = e["id"].as_str().unwrap_or("?");
    let content = text["content"].as_str().ok_or("text without content")?;
    let computed = &e["computed"];
    let size = px(computed.get("font-size")).map(|s| s * zoom_of(e).unwrap_or(1.0));
    let lang = e["language"].as_str().map(str::to_owned);
    let base = match computed["unicode-bidi"].as_str() {
        Some("plaintext") => None,
        _ => Some(direction(e.get("direction"))),
    };
    let features = features_not_applied(computed);
    // The text as the browser hands it to its shaper: white space that collapses is a space.
    let white_space = computed["white-space"].as_str().unwrap_or("normal");
    let keeps = |c: char| match c {
        '\n' | '\r' => white_space.contains("pre") || white_space == "break-spaces",
        _ => {
            white_space.contains("pre") && white_space != "pre-line"
                || white_space == "break-spaces"
        }
    };
    let chars: Vec<char> = content
        .chars()
        .map(|c| {
            if is_white_space(c) && !keeps(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let mut lines = Vec::new();
    let mut runs = Vec::new();
    let (mut ink, mut control): (Option<Rect>, Option<Rect>) = (None, None);
    let mut ink_unknown: Option<UnknownReason> = None;
    let mut fail = |reason: UnknownReason, why: String, notes: &mut Vec<String>| {
        notes.push(format!("{id}: ink {} ({why})", reason_str(reason)));
        ink_unknown.get_or_insert(reason);
    };
    let nodes: Vec<&Value> = text["nodes"].as_array().into_iter().flatten().collect();
    let contexts = node_contexts(&nodes, chars.len() as u64);
    for (node, &((ns, ne), (cs, ce))) in nodes.iter().copied().zip(&contexts) {
        // The text the browser shapes the node's lines in (see the module documentation).
        let own: String = chars[cs as usize..ce as usize].iter().collect();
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
            // A line of white space alone draws nothing, and has no baseline to mark.
            if chars
                .get(a as usize..b as usize)
                .is_some_and(|t| t.iter().all(|c| is_white_space(*c)))
            {
                continue;
            }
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
            if a < u64::from(ns) || b > u64::from(ne) {
                fail(
                    UnknownReason::UnsupportedByAdapter,
                    format!("line {index}: outside its text node"),
                    notes,
                );
                continue;
            }
            if ends_in_an_ellipsis(holder, &layout) {
                fail(
                    UnknownReason::NotComputed,
                    format!(
                        "line {index}: longer than its box, whose end the browser replaces (text-overflow: {})",
                        holder["computed"]["text-overflow"]
                            .as_str()
                            .unwrap_or_default()
                    ),
                    notes,
                );
            }
            for piece in pieces(node, local as u64, (a as u32, b as u32), &chars) {
                let Some(face) = piece.font.as_deref() else {
                    fail(
                        UnknownReason::NotComputed,
                        format!("line {index}: a cluster drawn by several faces"),
                        notes,
                    );
                    continue;
                };
                let (font, synthesised) = match loaded.get(face) {
                    Some(LoadedFace {
                        font: Ok(f),
                        synthesised,
                    }) => (f, *synthesised),
                    Some(LoadedFace {
                        font: Err((reason, _)),
                        ..
                    }) => {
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
                let setting = Setting {
                    font,
                    own: &own,
                    context: cs,
                    base,
                    language: lang.as_deref(),
                    font_size: size,
                    baseline,
                    // The browser shapes on into the next node, when the two join.
                    open_at: (ne < ce && !own_space(&chars, ne)).then_some(ne),
                };
                let (set, why) = match setting.set(&piece) {
                    Ok(set) => {
                        let why = if let Some(what) = synthesised {
                            Some(format!(
                                "line {index}: the browser synthesised the {what} of face {face}, whose file has no such outlines"
                            ))
                        } else {
                            features.as_ref().map(|f| {
                                format!("line {index}: font features the core does not apply ({f})")
                            })
                        };
                        (set, why)
                    }
                    Err(NotSet::Elsewhere { set, off }) => (
                        set,
                        Some(format!(
                            "line {index}: the browser put a cluster {off:.2} px from where the font puts it ({})",
                            unmodelled(computed)
                        )),
                    ),
                    Err(NotSet::Error(e)) => {
                        fail(
                            UnknownReason::NotComputed,
                            format!("line {index}: {e}"),
                            notes,
                        );
                        continue;
                    }
                };
                let known = why.is_none();
                if let Some(why) = why {
                    fail(UnknownReason::NotComputed, why, notes);
                }
                for set in &set {
                    if known && set.outlines_missing {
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
                        let mut r =
                            run.to_scene(FontId::from(face), size, Some(index), lang.clone());
                        // Back to code points of the block's content.
                        r.range.start += cs;
                        r.range.end += cs;
                        if known {
                            for g in r.shaping.iter_mut().flat_map(|s| s.glyphs.iter_mut()) {
                                g.cluster += cs;
                            }
                        } else {
                            // What the run is (its text, script, face and size) is known; where
                            // its glyphs went is not.
                            let unknown = || Measured::unknown(UnknownReason::NotComputed);
                            r.origin = Measured::unknown(UnknownReason::NotComputed);
                            r.shaping = None;
                            (r.ink, r.base_ink, r.marks_ink) =
                                (Some(unknown()), Some(unknown()), Some(unknown()));
                        }
                        runs.push(serde_json::to_value(r).map_err(|e| e.to_string())?);
                    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::Measured as M;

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
        let doc = crate::Document::Scene(Box::new(m.scene.clone()));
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
        let m = scene_from_fragment(&f, &mut |face| match face_fingerprint(face) {
            Ok(_) => Err("not expected".into()),
            Err(why) => Err(why),
        })
        .unwrap();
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

    #[test]
    fn a_fingerprint_names_only_a_single_face_file_the_probe_found() {
        let f = fragment("web");
        assert_eq!(face_fingerprint(&f["fonts"][0]), Ok("43e4"));
        let mut system = f["fonts"][0].clone();
        system["file"] = json!({"kind": "system", "path": "/f.ttc", "collection": true});
        assert_eq!(
            face_fingerprint(&system),
            Err("a face inside a font collection".to_owned())
        );
        let mut unresolved = f["fonts"][0].clone();
        unresolved["file"] = json!({"kind": "unresolved"});
        assert!(face_fingerprint(&unresolved).is_err());
        let mut unhashed = f["fonts"][0].clone();
        unhashed["sha256"] = json!({"unknown": "not-computed"});
        assert_eq!(
            face_fingerprint(&unhashed),
            Err("the probe recorded no SHA-256 for its file".to_owned())
        );
    }

    /// The clusters of code points `start..end` of `content` as a browser gives them that shapes
    /// `within` (a range of `content` holding them) as one text, in Plex Arabic at 14 px, its
    /// right edge at 100: one per code point, a ligature shared evenly among its own.
    fn browser(content: &str, within: (u32, u32), start: u32, end: u32) -> Vec<Value> {
        let font = Font::from_bytes(std::fs::read(PLEX_AR).unwrap()).unwrap();
        let own: String = content
            .chars()
            .skip(within.0 as usize)
            .take((within.1 - within.0) as usize)
            .collect();
        let props = crate::typeset::RunProps {
            direction: Some(Direction::Rtl),
            script: Some("Arab".into()),
            language: Some("ar".into()),
        };
        let range = TextRange::codepoints(start - within.0, end - within.0);
        let run = crate::typeset::shape(&font, &own, range, &props).unwrap();
        let mut widths: BTreeMap<u32, f64> = BTreeMap::new();
        for g in &run.glyphs {
            *widths.entry(g.cluster + within.0).or_default() +=
                f64::from(g.x_advance) * 14.0 / f64::from(font.units_per_em());
        }
        let starts: Vec<u32> = widths.keys().copied().chain([end]).collect();
        let mut x = 100.0;
        let mut out = Vec::new();
        for w in starts.windows(2) {
            let each = widths[&w[0]] / f64::from(w[1] - w[0]);
            for a in w[0]..w[1] {
                out.push(
                    json!({"range": {"start": a, "end": a + 1, "unit": "codepoint"}, "line": 0,
                           "rect": {"x0": x - each, "y0": 10.0, "x1": x, "y1": 40.0}}),
                );
                x -= each;
            }
        }
        out
    }

    /// A text node of `start..end` on one line at `baseline`, shaped by the browser in `within`.
    fn node_in(content: &str, within: (u32, u32), start: u32, end: u32, baseline: f64) -> Value {
        json!({"range": {"start": start, "end": end, "unit": "codepoint"}, "font": "font-0",
               "lines": [{"range": {"start": start, "end": end, "unit": "codepoint"},
                          "box": {"x0": 0, "y0": baseline - 30.0, "x1": 100, "y1": baseline + 8.0},
                          "baseline": baseline}],
               "clusters": browser(content, within, start, end)})
    }

    fn converted(content: &str, nodes: Vec<Value>) -> Converted {
        let mut f = fragment("web");
        f["elements"][0]["text"] = json!({"content": content, "nodes": nodes});
        scene_from_fragment(&f, &mut read_plex).unwrap()
    }

    fn runs_of(m: &Converted) -> &[crate::scene::TextRun] {
        &m.scene.elements[0].text.as_ref().unwrap().runs
    }

    /// The glyphs of a run; none when its place is unknown.
    fn glyph_ids(r: &crate::scene::TextRun) -> Vec<u32> {
        r.shaping
            .iter()
            .flat_map(|s| s.glyphs.iter().map(|g| g.glyph_id))
            .collect()
    }

    fn ink_of(m: &Converted) -> &M<crate::scene::Geometry> {
        m.scene.elements[0].geometry.ink.as_ref().unwrap()
    }

    /// `مِيمِ<br>فَلا`: two text nodes of one element, merged in `content`. Each line is shaped
    /// within its own node, as the browser shapes it: the first line's glyphs are those of «مِيمِ»
    /// alone, not those of a word joined to the «ف» of the next line.
    #[test]
    fn a_forced_break_between_text_nodes_is_a_shaping_boundary() {
        const TEXT: &str = "مِيمِفَلا";
        let alone = converted("مِيمِ", vec![node_in("مِيمِ", (0, 5), 0, 5, 30.0)]);
        let second = converted("فَلا", vec![node_in("فَلا", (0, 4), 0, 4, 70.0)]);
        let two = converted(
            TEXT,
            vec![
                node_in(TEXT, (0, 5), 0, 5, 30.0),
                node_in(TEXT, (5, 9), 5, 9, 70.0),
            ],
        );
        assert!(matches!(ink_of(&two), M::Known(_)), "{:?}", two.notes);
        assert_eq!(glyph_ids(&runs_of(&two)[0]), glyph_ids(&runs_of(&alone)[0]));
        assert_eq!(
            glyph_ids(&runs_of(&two)[1]),
            glyph_ids(&runs_of(&second)[0])
        );
        // The ranges and clusters still count from the start of the block's content.
        let run = &runs_of(&two)[1];
        assert_eq!((run.range.start, run.range.end), (5, 9));
        let shaping = run.shaping.as_ref().unwrap();
        assert!(shaping.glyphs.iter().all(|g| (5..9).contains(&g.cluster)));
        // Shaped as one text, as before the fix, the first line's glyphs differ.
        let mut whole = node_in(TEXT, (0, 9), 0, 5, 30.0);
        whole["range"]["end"] = json!(9);
        let joined = converted(TEXT, vec![whole]);
        assert!(matches!(ink_of(&joined), M::Known(_)), "{:?}", joined.notes);
        assert_ne!(
            glyph_ids(&runs_of(&joined)[0]),
            glyph_ids(&runs_of(&alone)[0])
        );
    }

    /// `مِيمِ<!-- -->فَلا`: only a comment between the two nodes, which the probe says
    /// (`joins_previous`): the browser shapes across it, and so does the conversion.
    #[test]
    fn nodes_the_probe_says_join_are_shaped_together() {
        const TEXT: &str = "مِيمِفَلا";
        let node = |within: (u32, u32), start: u32, end: u32, joins: Option<bool>| {
            let mut n = node_in(TEXT, within, start, end, 30.0);
            if let Some(j) = joins {
                n["joins_previous"] = json!(j);
            }
            n
        };
        let known = |m: Converted| {
            assert!(matches!(ink_of(&m), M::Known(_)), "{:?}", m.notes);
            m
        };
        let joined = known(converted(
            TEXT,
            vec![
                node((0, 9), 0, 5, Some(false)),
                node((0, 9), 5, 9, Some(true)),
            ],
        ));
        let apart = known(converted(
            TEXT,
            vec![
                node((0, 5), 0, 5, Some(false)),
                node((5, 9), 5, 9, Some(false)),
            ],
        ));
        let unsaid = known(converted(
            TEXT,
            vec![node((0, 5), 0, 5, None), node((5, 9), 5, 9, None)],
        ));
        // The whole text as one node, a line of each half of it.
        let half = |start: u32, end: u32| {
            let mut n = node((0, 9), start, end, None);
            n["range"] = json!({"start": 0, "end": 9, "unit": "codepoint"});
            known(converted(TEXT, vec![n]))
        };
        let (first, last) = (half(0, 5), half(5, 9));
        assert_eq!(
            glyph_ids(&runs_of(&joined)[0]),
            glyph_ids(&runs_of(&first)[0])
        );
        assert_ne!(
            glyph_ids(&runs_of(&joined)[0]),
            glyph_ids(&runs_of(&apart)[0])
        );
        assert_eq!(
            glyph_ids(&runs_of(&unsaid)[0]),
            glyph_ids(&runs_of(&apart)[0])
        );

        // The second node of the chain: shaped with the first as context, its range and clusters
        // in code points of `content`. And a chain of three nodes («مِيمِ» «فَ» «لا»).
        let second = &runs_of(&joined)[1];
        assert_eq!(glyph_ids(second), glyph_ids(&runs_of(&last)[0]));
        assert_eq!((second.range.start, second.range.end), (5, 9));
        let shaping = second.shaping.as_ref().unwrap();
        assert!(shaping.glyphs.iter().all(|g| (5..9).contains(&g.cluster)));
        let three = known(converted(
            TEXT,
            vec![
                node((0, 9), 0, 5, Some(false)),
                node((0, 9), 5, 7, Some(true)),
                node((0, 9), 7, 9, Some(true)),
            ],
        ));
        assert_eq!(
            glyph_ids(&runs_of(&three)[0]),
            glyph_ids(&runs_of(&first)[0])
        );
        let third = &runs_of(&three)[2];
        assert_eq!((third.range.start, third.range.end), (7, 9));
        // A node that says it joins but does not follow the previous one in `content` is shaped on
        // its own: the text between them is not what the browser drew there.
        const GAP: &str = "مِيمِ فَلا";
        let mut after = node_in(GAP, (6, 10), 6, 10, 30.0);
        after["joins_previous"] = json!(true);
        let gap = known(converted(
            GAP,
            vec![node_in(GAP, (0, 5), 0, 5, 30.0), after],
        ));
        let alone = converted("فَلا", vec![node_in("فَلا", (0, 4), 0, 4, 70.0)]);
        assert_eq!(glyph_ids(&runs_of(&gap)[1]), glyph_ids(&runs_of(&alone)[0]));
    }

    /// The text of an inline element joins the last letter of this one (`بيت<wbr>بيت`, `ف<b>ي</b>`):
    /// the browser drew a medial form, the core shapes a final one. The clusters say so, and the
    /// ink is unknown instead of 2 px short.
    #[test]
    fn a_word_joined_to_text_the_fragment_does_not_carry_has_no_ink() {
        let joined = browser("بيتبيت", (0, 6), 0, 3);
        let mut node = node_in("بيت", (0, 3), 0, 3, 30.0);
        assert!(matches!(
            ink_of(&converted("بيت", vec![node.clone()])),
            M::Known(_)
        ));
        node["clusters"] = json!(joined);
        let m = converted("بيت", vec![node]);
        assert_eq!(ink_of(&m), &M::unknown(UnknownReason::NotComputed));
        // What the run is stays known: its text, script and face. Where it went does not.
        let run = &runs_of(&m)[0];
        assert_eq!((run.range.start, run.range.end), (0, 3));
        assert_eq!((run.script.as_str(), run.font.as_str()), ("Arab", "font-0"));
        assert_eq!(run.origin, M::unknown(UnknownReason::NotComputed));
        assert!(run.shaping.is_none());
        assert!(
            m.notes[0].contains("px from where the font puts it"),
            "{:?}",
            m.notes
        );
        let doc = crate::Document::Scene(Box::new(m.scene.clone()));
        assert!(doc.validate().is_empty(), "{:?}", doc.validate());
    }

    /// A number after an Arabic word, drawn by the Latin font around it, stands on the other side of
    /// the word: `Total المجموع 250 SAR` is one stretch of the Latin face after the Arabic, whose two
    /// words the Arabic separates on the line. Each word is set where the browser put it.
    #[test]
    fn words_another_face_separates_are_set_one_by_one() {
        let latin = || std::fs::read("../../conformance/fonts/IBMPlexSans-Regular.otf").unwrap();
        let font = Font::from_bytes(latin()).unwrap();
        let text = "مجموع 250 SAR";
        let advance = |range: (u32, u32)| {
            let run = crate::typeset::shape(
                &font,
                text,
                TextRange::codepoints(range.0, range.1),
                &Default::default(),
            )
            .unwrap();
            run.advance as f64 * 14.0 / f64::from(font.units_per_em())
        };
        // In a left-to-right line: «250» at 40, then the Arabic (80 px wide), then «SAR».
        let mut clusters = Vec::new();
        let mut put = |range: std::ops::Range<u32>, mut x: f64| {
            for a in range {
                let w = advance((a, a + 1));
                clusters.push(
                    json!({"range": {"start": a, "end": a + 1, "unit": "codepoint"}, "line": 0,
                           "rect": {"x0": x, "y0": 10.0, "x1": x + w, "y1": 40.0}}),
                );
                x += w;
            }
        };
        let number = advance((6, 9));
        put(5..6, 40.0 + number);
        put(6..9, 40.0);
        put(9..10, 120.0 + number);
        put(10..13, 120.0 + number + advance((9, 10)));
        let mut f = fragment("web");
        f["elements"][0]["direction"] = json!("ltr");
        f["elements"][0]["text"] = json!({"content": text, "nodes": [{
            "range": {"start": 0, "end": 13, "unit": "codepoint"}, "font": "font-0",
            "segments": [{"range": {"start": 5, "end": 13, "unit": "codepoint"}, "font": "font-0"}],
            "lines": [{"range": {"start": 0, "end": 13, "unit": "codepoint"},
                       "box": {"x0": 40, "y0": 10, "x1": 300, "y1": 40}, "baseline": 30.0}],
            "clusters": clusters}]});
        let m = scene_from_fragment(&f, &mut |_| Ok(latin())).unwrap();
        let M::Known(ink) = ink_of(&m) else {
            panic!("{:?}", m.notes)
        };
        assert!(ink.rect.x0 > 40.0 && ink.rect.x0 < 42.0, "{ink:?}");
        assert!(ink.rect.x1 > 120.0 + number + 20.0, "{ink:?}");
        let origins: Vec<(u32, f64)> = runs_of(&m)
            .iter()
            .map(|r| (r.range.start, r.origin.known().unwrap().x))
            .collect();
        assert_eq!(origins[0], (6, 40.0));
        assert_eq!(origins[1].0, 10);
    }

    /// A line of white space alone (a blank line of a `pre`) draws nothing and has no baseline: it
    /// leaves the ink of the other lines known.
    #[test]
    fn a_blank_line_does_not_make_the_ink_unknown() {
        let mut f = fragment("web");
        let blank = json!({"range": {"start": 0, "end": 1, "unit": "codepoint"},
            "box": {"x0": 34, "y0": 0, "x1": 34, "y1": 20},
            "baseline": {"unknown": "not-applicable", "detail": "no visible character"}});
        let node = &mut f["elements"][0]["text"]["nodes"][0];
        let mut line = node["lines"][0].clone();
        line["range"]["start"] = json!(1);
        node["lines"] = json!([blank, line]);
        for c in node["clusters"].as_array_mut().unwrap().iter_mut().skip(1) {
            c["line"] = json!(1);
        }
        let m = scene_from_fragment(&f, &mut read_plex).unwrap();
        assert!(matches!(ink_of(&m), M::Known(_)), "{:?}", m.notes);
        assert_eq!(m.scene.elements[0].text.as_ref().unwrap().lines.len(), 2);
    }

    #[test]
    fn only_default_features_are_applied() {
        let with = |k: &str, v: &str| features_not_applied(&json!({ k: v }));
        for (k, v) in [
            ("font-feature-settings", "normal"),
            ("font-feature-settings", "\"kern\""),
            (
                "font-feature-settings",
                "\"liga\" 1, \"smcp\" 0, \"calt\" on",
            ),
            ("font-variant-numeric", "normal"),
        ] {
            assert_eq!(with(k, v), None, "{k}: {v}");
        }
        for (k, v) in [
            ("font-feature-settings", "\"tnum\""),
            ("font-feature-settings", "\"kern\" 1, \"liga\" 0"),
            ("font-variant-numeric", "tabular-nums"),
            ("font-variant-caps", "small-caps"),
        ] {
            assert_eq!(with(k, v), Some(format!("{k}: {v}")));
        }
    }

    #[test]
    fn a_face_is_drawn_within_the_weights_its_rule_declares() {
        let weights = |w: &str| declared_weights(&json!({"font_face": {"weight": w}}));
        assert_eq!(weights("400 600"), Some((400.0, 600.0)));
        assert_eq!(weights("bold"), Some((700.0, 700.0)));
        assert_eq!(weights("normal"), Some((400.0, 400.0)));
        for none in ["auto", "", "600 400", "400 x"] {
            assert_eq!(weights(none), None, "{none}");
        }
        assert_eq!(
            declared_weights(&json!({"font_face": {"unknown": "not-computed"}})),
            None
        );
    }

    /// A line the probe places outside its node is not set: its ink is unknown, said.
    #[test]
    fn a_line_outside_its_text_node_is_not_set() {
        let mut f = fragment("web");
        f["elements"][0]["text"]["nodes"][0]["range"] =
            json!({"start": 0, "end": 4, "unit": "codepoint"});
        let m = scene_from_fragment(&f, &mut read_plex).unwrap();
        assert_eq!(
            m.scene.elements[0].geometry.ink,
            Some(M::unknown(UnknownReason::UnsupportedByAdapter))
        );
        assert!(
            m.notes
                .iter()
                .any(|n| n.ends_with("(line 0: outside its text node)")),
            "{:?}",
            m.notes
        );
    }

    #[test]
    fn a_fragment_of_another_format_is_refused() {
        let mut f = fragment("web");
        f["format"] = json!("something-else");
        assert!(scene_from_fragment(&f, &mut read_plex).is_err());
    }
}
