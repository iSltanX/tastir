//! `measure` on every surface: a probe fragment (`tastir.probe-fragment/0.1`) and the bytes of the
//! fonts it names become a scene, by the core's conversion ([`tastir_core::fragment`]).
//!
//! Two ways to hand the font bytes over, one conversion:
//!
//! - **Files** ([`convert_with_files`]), for the surfaces that read the disk (`tastir measure`,
//!   the MCP server): a web font from the directory the probe saved it in (`bytes_path`), a system
//!   font from its path. A file that cannot be read leaves its text's ink unknown
//!   (`font-file-unavailable`), as it always has.
//! - **Bytes matched by fingerprint** ([`convert_with_fonts`]), for the hosts that read no file
//!   (`@tastir/core` in Node and in the browser) or are handed fonts (Python): every font given is
//!   named by the SHA-256 of its bytes, and a face of the fragment takes the font whose SHA-256 is
//!   the one the probe recorded for it. A face whose fingerprint names no font given is refused
//!   by name ([`Missing::Refuse`], the default), or, when the caller allows it
//!   ([`Missing::Abstain`]), measured as unavailable exactly as a missing file is.
//!
//! Either way the scene is the same, byte for byte, for the same fragment and the same font bytes;
//! [`render`] writes it as the command line prints it.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;
use tastir_core::fragment::{FRAGMENT_FORMAT, face_fingerprint, face_unavailable};
use tastir_core::scene::Scene;

pub use tastir_core::fragment::Converted;

/// Fonts named by the SHA-256 of their bytes, in lowercase hexadecimal (a fingerprint a fragment
/// writes in capitals is looked up in lowercase).
pub trait FontsBySha {
    /// The bytes of the font whose SHA-256 is `sha256`, when one was given.
    fn by_sha256(&self, sha256: &str) -> Option<&[u8]>;
}

/// Fonts handed over as bytes, each named by its SHA-256.
#[derive(Default, Debug, Clone)]
pub struct GivenFonts(BTreeMap<String, Vec<u8>>);

impl GivenFonts {
    /// No font.
    pub fn new() -> Self {
        GivenFonts::default()
    }

    /// Add the bytes of a font; returns their SHA-256. The same bytes given twice are kept once.
    pub fn add(&mut self, bytes: Vec<u8>) -> String {
        let sha = tastir_core::typeset::sha256_hex(&bytes);
        self.0.entry(sha.clone()).or_insert(bytes);
        sha
    }
}

impl FontsBySha for GivenFonts {
    fn by_sha256(&self, sha256: &str) -> Option<&[u8]> {
        self.0.get(sha256).map(Vec::as_slice)
    }
}

/// What to do with a face whose fingerprint names no font that was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Missing {
    /// Refuse the conversion, naming every such face: no scene is better than a scene whose ink
    /// is unknown because a font was forgotten.
    #[default]
    Refuse,
    /// Measure without it: the face stays in the scene with what the probe knew of it, and the ink
    /// of the text it drew is unknown (`font-file-unavailable`), as when a file is missing.
    Abstain,
}

/// Read a fragment from its JSON text; `label` names it in messages.
pub fn read_fragment(label: &str, text: &str) -> Result<Value, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("{label}: {e}"))?;
    if value["format"].as_str() != Some(FRAGMENT_FORMAT) {
        return Err(format!("{label}: not a {FRAGMENT_FORMAT} document"));
    }
    Ok(value)
}

/// How a missing face is named: its id, family, fingerprint, and where the probe found its bytes.
fn describe(face: &Value, sha: &str) -> String {
    let id = face["id"].as_str().unwrap_or("?");
    let family = face["family"]
        .as_str()
        .map_or_else(String::new, |f| format!(" \"{f}\""));
    let place = match (face["bytes_path"].as_str(), face["file"]["path"].as_str()) {
        (Some(saved), _) => format!(", saved by the probe as {saved}"),
        (None, Some(path)) => format!(", at {path}"),
        (None, None) => String::new(),
    };
    format!("{id}{family} (sha256 {sha}{place})")
}

/// The faces of `fragment` whose bytes are named by a fingerprint that no font in `fonts` has,
/// described for a message. Faces without a fingerprint (the probe found no single-face file for
/// them) are not listed: nothing can be given for them, and they are measured as unavailable.
pub fn missing_fonts(fragment: &Value, fonts: &dyn FontsBySha) -> Vec<String> {
    fragment["fonts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|face| {
            let sha = face_fingerprint(face).ok()?;
            fonts
                .by_sha256(&sha.to_ascii_lowercase())
                .is_none()
                .then(|| describe(face, sha))
        })
        .collect()
}

/// Convert `fragment` with fonts matched by fingerprint (see the module documentation).
pub fn convert_with_fonts(
    fragment: &Value,
    fonts: &dyn FontsBySha,
    missing: Missing,
) -> Result<Converted, String> {
    if fragment["format"].as_str() != Some(FRAGMENT_FORMAT) {
        return Err(format!("not a {FRAGMENT_FORMAT} document"));
    }
    if missing == Missing::Refuse {
        let absent = missing_fonts(fragment, fonts);
        if !absent.is_empty() {
            return Err(format!(
                "fonts not given: {}. Give every font the fragment names, or allow missing fonts (the ink of their text is then unknown)",
                absent.join("; ")
            ));
        }
    }
    tastir_core::fragment::scene_from_fragment(fragment, &mut |face| {
        let sha = face_fingerprint(face)?;
        fonts
            .by_sha256(&sha.to_ascii_lowercase())
            .map(<[u8]>::to_vec)
            .ok_or_else(|| format!("no font with SHA-256 {sha} was given"))
    })
}

/// Read the bytes of a fragment face from files: a web font from the directory the probe saved
/// it in (by fingerprint), a system font from its path. When the probe fingerprinted the face, the
/// file must still be that one: a font file changed since (a system font updated, another fonts
/// directory) is unavailable, said, never measured in place of the one that drew the page.
pub fn face_file_bytes(fonts_dir: &Path, face: &Value) -> Result<Vec<u8>, String> {
    if let Some(why) = face_unavailable(face) {
        return Err(why);
    }
    let (place, bytes) = match face["file"]["kind"].as_str() {
        Some("web") => {
            let name = face["bytes_path"]
                .as_str()
                .ok_or("the probe did not save its bytes")?;
            let bytes = std::fs::read(fonts_dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
            (name, bytes)
        }
        _ => {
            let path = face["file"]["path"].as_str().ok_or("no path")?;
            (
                path,
                std::fs::read(path).map_err(|e| format!("{path}: {e}"))?,
            )
        }
    };
    if let Some(recorded) = face["sha256"].as_str() {
        let actual = tastir_core::typeset::sha256_hex(&bytes);
        if !actual.eq_ignore_ascii_case(recorded) {
            return Err(format!(
                "{place} has SHA-256 {actual}, not the {recorded} the probe recorded for the face"
            ));
        }
    }
    Ok(bytes)
}

/// Convert `fragment` reading its fonts from files (see the module documentation).
pub fn convert_with_files(fragment: &Value, fonts_dir: &Path) -> Result<Converted, String> {
    tastir_core::fragment::scene_from_fragment(fragment, &mut |face| {
        face_file_bytes(fonts_dir, face)
    })
}

/// The conversion refused when the scene it built is not valid, with every issue.
pub fn valid(converted: Converted) -> Result<Converted, String> {
    let issues = tastir_core::validate::scene(&converted.scene);
    if issues.is_empty() {
        return Ok(converted);
    }
    let mut m = String::from("the scene is not valid:");
    for i in &issues {
        m.push_str(&format!("\n  {i}"));
    }
    Err(m)
}

/// The whole scene as the command line writes it: pretty JSON with a final newline.
pub fn scene_text(scene: &Scene) -> String {
    serde_json::to_string_pretty(scene).expect("a scene serialises") + "\n"
}

/// The scene as a surface answers it: [`scene_text`], cut to `max_bytes` by the size budget when
/// that is not 0.
pub fn render(scene: &Scene, max_bytes: usize) -> String {
    crate::budget::finish(scene_text(scene), max_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PLEX_AR: &str = "../../conformance/fonts/IBMPlexSansArabic-Regular.otf";
    const PLEX_LA: &str = "../../conformance/fonts/IBMPlexSans-Regular.otf";

    fn sha_of(path: &str) -> String {
        tastir_core::typeset::sha256_hex(&std::fs::read(path).unwrap())
    }

    /// «حفظ Save»: an Arabic word in Plex Arabic, then a Latin one in Plex (two faces on one line),
    /// each cluster as wide as its glyph at 16 px.
    fn fragment() -> Value {
        let cluster = |a: u32, x0: f64, x1: f64| {
            json!({"range": {"start": a, "end": a + 1, "unit": "codepoint"},
                   "rect": {"x0": x0, "y0": 10.0, "x1": x1, "y1": 30.0}, "line": 0})
        };
        json!({
            "format": FRAGMENT_FORMAT,
            "source": {"uri": "file:///page.html", "sha256": "00"},
            "adapter": {"name": "tastir-probe", "version": "0.1.0", "engine": "Chromium"},
            "page": {"viewport": {"extent": {"x0": 0, "y0": 0, "x1": 200, "y1": 100}},
                     "device_pixel_ratio": 1, "direction": "rtl"},
            "frames": [{"id": "page", "parent": null, "unit": "css-px", "y_axis": "down",
                        "direction": "rtl", "transform": [1, 0, 0, 1, 0, 0]}],
            "fonts": [
                {"id": "font-0", "family": "IBM Plex Sans Arabic", "weight": 400, "variations": {},
                 "file": {"kind": "web", "uri": "file:///a.otf"}, "sha256": sha_of(PLEX_AR),
                 "units_per_em": 1000, "bytes_path": "a.otf"},
                {"id": "font-1", "family": "IBM Plex Sans", "weight": 400, "variations": {},
                 "file": {"kind": "web", "uri": "file:///l.otf"}, "sha256": sha_of(PLEX_LA),
                 "units_per_em": 1000, "bytes_path": "l.otf"}
            ],
            "elements": [{
                "id": "#t", "anchor": {"kind": "css-selector", "selector": "#t", "unique": true},
                "tag": "p", "kind": "text", "parent": null, "frame": "page", "paint_order": 1,
                "direction": "rtl", "language": "ar",
                "geometry": {"layout": {"rect": {"x0": 10, "y0": 10, "x1": 100, "y1": 30}, "source": "adapter"}},
                "clip": null, "paint": {"color": "rgb(0, 0, 0)", "background": null, "opacity": 1},
                "computed": {"font-size": "16px", "direction": "rtl"},
                "text": {"content": "حفظ Save", "nodes": [{
                    "range": {"start": 0, "end": 8, "unit": "codepoint"}, "font": "font-0",
                    "segments": [{"range": {"start": 0, "end": 4, "unit": "codepoint"}, "font": "font-0"},
                                 {"range": {"start": 4, "end": 8, "unit": "codepoint"}, "font": "font-1"}],
                    "lines": [{"range": {"start": 0, "end": 8, "unit": "codepoint"},
                               "box": {"x0": 10, "y0": 10, "x1": 100, "y1": 30}, "baseline": 25}],
                    "clusters": [cluster(0, 89.856, 100.0), cluster(1, 82.784, 89.856), cluster(2, 70.192, 82.784),
                                 cluster(3, 66.416, 70.192), cluster(4, 32.176, 41.472), cluster(5, 41.472, 49.888),
                                 cluster(6, 49.888, 57.632), cluster(7, 57.632, 66.416)]
                }]}
            }],
            "diagnostics": {}
        })
    }

    fn both() -> GivenFonts {
        let mut fonts = GivenFonts::new();
        fonts.add(std::fs::read(PLEX_AR).unwrap());
        fonts.add(std::fs::read(PLEX_LA).unwrap());
        fonts
    }

    #[test]
    fn fonts_given_as_bytes_and_read_from_files_give_the_same_scene() {
        let f = fragment();
        let by_sha = valid(convert_with_fonts(&f, &both(), Missing::Refuse).unwrap()).unwrap();
        // The files under the names the probe gave them.
        let dir =
            std::env::temp_dir().join(format!("tastir-surface-measure-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(PLEX_AR, dir.join("a.otf")).unwrap();
        std::fs::copy(PLEX_LA, dir.join("l.otf")).unwrap();
        let by_file = convert_with_files(&f, &dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(scene_text(&by_sha.scene), scene_text(&by_file.scene));
        assert_eq!(by_sha.notes, by_file.notes);
        // Two faces, two runs: the Arabic word (RTL) and the Latin one (LTR).
        let runs = &by_sha.scene.elements[0].text.as_ref().unwrap().runs;
        let scripts: Vec<&str> = runs.iter().map(|r| r.script.as_str()).collect();
        assert_eq!(scripts, ["Arab", "Latn"]);
        assert!(matches!(
            by_sha.scene.elements[0].geometry.ink,
            Some(tastir_core::common::Measured::Known(_))
        ));
    }

    #[test]
    fn a_font_not_given_is_refused_by_name_or_measured_as_unavailable_when_allowed() {
        let f = fragment();
        let mut only_arabic = GivenFonts::new();
        only_arabic.add(std::fs::read(PLEX_AR).unwrap());
        let e = convert_with_fonts(&f, &only_arabic, Missing::Refuse).unwrap_err();
        assert!(
            e.starts_with("fonts not given: font-1 \"IBM Plex Sans\" (sha256 "),
            "{e}"
        );
        assert!(e.contains("saved by the probe as l.otf"), "{e}");
        assert!(
            e.contains(". Give every font the fragment names, or allow missing fonts"),
            "{e}"
        );
        assert!(!e.contains("font-0"), "{e}");
        let m = convert_with_fonts(&f, &only_arabic, Missing::Abstain).unwrap();
        assert_eq!(
            m.scene.elements[0].geometry.ink,
            Some(tastir_core::common::Measured::unknown(
                tastir_core::common::UnknownReason::FontFileUnavailable
            ))
        );
        assert!(
            m.notes.iter().any(|n| n.contains("no font with SHA-256")),
            "{:?}",
            m.notes
        );
    }

    #[test]
    fn bytes_that_are_not_the_named_font_are_not_taken_for_it() {
        // A font under a wrong fingerprint is simply another font: the face's own is still missing.
        let mut f = fragment();
        f["fonts"][1]["sha256"] = json!("0".repeat(64));
        let e = convert_with_fonts(&f, &both(), Missing::Refuse).unwrap_err();
        assert!(e.contains(&"0".repeat(64)), "{e}");
    }

    #[test]
    fn a_file_that_is_not_the_one_the_probe_fingerprinted_is_unavailable() {
        let dir = std::env::temp_dir().join(format!("tastir-surface-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // The Latin face's file replaced by the Arabic font.
        std::fs::copy(PLEX_AR, dir.join("a.otf")).unwrap();
        std::fs::copy(PLEX_AR, dir.join("l.otf")).unwrap();
        let m = convert_with_files(&fragment(), &dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            m.notes
                .iter()
                .any(|n| n.starts_with("font font-1: font-file-unavailable (l.otf has SHA-256 ")),
            "{:?}",
            m.notes
        );
        // A fingerprint written in capitals still names the font.
        let mut f = fragment();
        let upper = f["fonts"][0]["sha256"]
            .as_str()
            .unwrap()
            .to_ascii_uppercase();
        f["fonts"][0]["sha256"] = json!(upper);
        assert!(convert_with_fonts(&f, &both(), Missing::Refuse).is_ok());
    }

    #[test]
    fn a_fragment_is_read_and_its_format_checked() {
        assert!(
            read_fragment("f", "{}")
                .unwrap_err()
                .contains(FRAGMENT_FORMAT)
        );
        assert!(read_fragment("f", "[").unwrap_err().starts_with("f: "));
        assert!(read_fragment("f", &fragment().to_string()).is_ok());
    }

    #[test]
    fn a_budget_cuts_the_scene_explicitly() {
        let m = convert_with_fonts(&fragment(), &both(), Missing::Refuse).unwrap();
        let whole = render(&m.scene, 0);
        assert_eq!(whole, scene_text(&m.scene));
        let cut = render(&m.scene, 600);
        assert!(cut.len() < whole.len());
        assert!(cut.contains("tastir.truncated/0.1"), "{cut}");
    }
}
