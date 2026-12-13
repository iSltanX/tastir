//! An annotated SVG of a check, drawn from the scene's own geometry (no screenshot needed).
//!
//! The canvas is the root frame's extent (or, without one, the union of the elements' layout
//! boxes), in root frame units. On it: every element's layout box as a faint outline, then for
//! each finding the boxes of its elements, the expected line (dashed) and the measured one
//! (solid), the part that overflows, and a label with the rule and the deviation. Violations are
//! red, abstentions grey and dashed, passes a thin green outline without a label. A PNG the
//! caller passes (a screenshot of the same page at the same extent, taken elsewhere) is embedded
//! underneath, scaled to the extent.

use crate::check::{Checked, Mark, MarkRole};
use crate::common::{GeometryKind, Measured, Point, Rect};
use crate::findings::Outcome;
use crate::measure::SceneView;
use crate::report::num;
use crate::scene::{Scene, YAxis};

/// Why an annotated image could not be drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnnotateError {
    /// The background is not a PNG file.
    NotPng,
    /// The scene has no root frame or no geometry to set the canvas by.
    NoCanvas,
}

impl std::fmt::Display for AnnotateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AnnotateError::NotPng => write!(f, "the background is not a PNG file"),
            AnnotateError::NoCanvas => {
                write!(f, "the scene has no extent and no layout box to draw on")
            }
        }
    }
}

impl std::error::Error for AnnotateError {}

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Width and height of a PNG from its IHDR chunk.
pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || bytes[..8] != PNG_SIGNATURE || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((w, h))
}

/// Standard base64 with padding (RFC 4648 §4).
pub fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(A[(n >> 18) as usize & 63] as char);
        out.push(A[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            A[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            A[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Text for an attribute or an element of the SVG. A character XML 1.0 has no place for, even
/// escaped (a control character, U+FFFE, U+FFFF), is written U+FFFD: an id may hold one, and the
/// drawing must still open.
fn esc(s: &str) -> String {
    let allowed = |c: char| matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}');
    s.replace(|c: char| !allowed(c), "\u{FFFD}")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn f(v: f64) -> String {
    // Two decimals are enough on a canvas in CSS px; trailing zeros dropped.
    let r = (v * 100.0).round() / 100.0;
    num(if r == 0.0 { 0.0 } else { r })
}

/// Draw the annotated image of `checked` on `scene`, over an optional PNG background.
pub fn annotate_svg(
    scene: &Scene,
    checked: &Checked,
    background_png: Option<&[u8]>,
) -> Result<String, AnnotateError> {
    let root = scene
        .frames
        .iter()
        .find(|fr| fr.id == scene.root_frame)
        .ok_or(AnnotateError::NoCanvas)?;
    let view = SceneView::new(scene);
    let boxes: Vec<Rect> = scene
        .elements
        .iter()
        .filter_map(|e| match view.rect(&e.id, GeometryKind::Layout) {
            Ok(Measured::Known(r)) => Some(r),
            _ => None,
        })
        .collect();
    let canvas = match root
        .extent
        .filter(|r| r.is_well_formed() && r.width() > 0.0 && r.height() > 0.0)
    {
        Some(r) => r,
        None => boxes
            .iter()
            .copied()
            .reduce(|a, b| Rect {
                x0: a.x0.min(b.x0),
                y0: a.y0.min(b.y0),
                x1: a.x1.max(b.x1),
                y1: a.y1.max(b.y1),
            })
            .ok_or(AnnotateError::NoCanvas)?,
    };
    // SVG is y-down: a y-up root frame is flipped about the canvas.
    let flip = root.y_axis == YAxis::Up;
    let y = |v: f64| if flip { canvas.y0 + canvas.y1 - v } else { v };
    let rect_attrs = |r: &Rect| {
        let (y0, y1) = if flip {
            (y(r.y1), y(r.y0))
        } else {
            (r.y0, r.y1)
        };
        format!(
            r#"x="{}" y="{}" width="{}" height="{}""#,
            f(r.x0),
            f(y0),
            f(r.width().max(0.0)),
            f((y1 - y0).max(0.0))
        )
    };
    let p = |pt: &Point| (f(pt.x), f(y(pt.y)));
    let unit = crate::check::values::unit_name(root.unit);
    let mut s = String::new();
    s.push_str(&format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{} {} {} {}" width="{}" height="{}" font-family="system-ui, sans-serif" font-size="11">"#,
        f(canvas.x0),
        f(canvas.y0),
        f(canvas.width()),
        f(canvas.height()),
        f(canvas.width()),
        f(canvas.height())
    ));
    s.push('\n');
    s.push_str(&format!(
        "<desc>Tastir check: {} findings ({} violation, {} pass, {} abstain), in {unit} of the root frame `{}`.</desc>\n",
        checked.findings.len(),
        checked.findings.iter().filter(|x| x.outcome.status() == "violation").count(),
        checked.findings.iter().filter(|x| x.outcome.status() == "pass").count(),
        checked.findings.iter().filter(|x| x.outcome.status() == "abstain").count(),
        esc(root.id.as_str())
    ));
    s.push_str(
        "<style>.ctx{fill:none;stroke:#9aa3ad;stroke-width:0.5;stroke-opacity:.6}\
.violation{--c:#c8102e}.pass{--c:#2a9d8f}.abstain{--c:#6c757d}\
.subject{fill:var(--c);fill-opacity:.08;stroke:var(--c);stroke-width:1.2}\
.pass .subject{fill:none;stroke-width:.6}\
.abstain .subject{stroke-dasharray:3 2}\
.reference,.container{fill:none;stroke:var(--c);stroke-width:.8;stroke-dasharray:1 2}\
.overflow{fill:var(--c);fill-opacity:.35;stroke:none}\
.expected{stroke:#1d4ed8;stroke-width:1.2;stroke-dasharray:4 3}\
.measured{stroke:var(--c);stroke-width:1.5}\
.label{fill:var(--c);font-weight:600;paint-order:stroke;stroke:#fff;stroke-width:3px}</style>\n",
    );
    if let Some(png) = background_png {
        if png_size(png).is_none() {
            return Err(AnnotateError::NotPng);
        }
        s.push_str(&format!(
            "<image {} preserveAspectRatio=\"none\" href=\"data:image/png;base64,{}\"/>\n",
            rect_attrs(&canvas),
            base64(png)
        ));
    }
    s.push_str("<g class=\"context\">\n");
    for r in &boxes {
        s.push_str(&format!("<rect class=\"ctx\" {}/>\n", rect_attrs(r)));
    }
    s.push_str("</g>\n");
    let mut labelled: Vec<[u64; 4]> = Vec::new();
    for (finding, marks) in checked.findings.iter().zip(&checked.marks) {
        let status = finding.outcome.status();
        s.push_str(&format!(
            "<g class=\"finding {status}\" data-rule=\"{}\" data-elements=\"{}\">\n<title>{}</title>\n",
            esc(finding.rule.as_str()),
            esc(&finding.elements.iter().map(|e| e.as_str()).collect::<Vec<_>>().join(" ")),
            esc(&crate::report::sarif::message(finding))
        ));
        let mut anchor: Option<Rect> = None;
        for m in marks {
            match m {
                Mark::Box { rect, role } => {
                    let class = match role {
                        MarkRole::Subject => "subject",
                        MarkRole::Reference => "reference",
                        MarkRole::Container => "container",
                        MarkRole::Overflow => "overflow",
                        MarkRole::Expected => "expected",
                        MarkRole::Measured => "measured",
                    };
                    if *role == MarkRole::Subject && anchor.is_none() {
                        anchor = Some(*rect);
                    }
                    s.push_str(&format!("<rect class=\"{class}\" {}/>\n", rect_attrs(rect)));
                }
                Mark::Line { from, to, role } if status != "pass" => {
                    let class = if *role == MarkRole::Expected {
                        "expected"
                    } else {
                        "measured"
                    };
                    let (x1, y1) = p(from);
                    let (x2, y2) = p(to);
                    s.push_str(&format!("<line class=\"{class}\" x1=\"{x1}\" y1=\"{y1}\" x2=\"{x2}\" y2=\"{y2}\"/>\n"));
                }
                Mark::Line { .. } => {}
            }
        }
        let label = match &finding.outcome {
            Outcome::Violation { delta, .. } => Some(format!(
                "{} Δ {} {}",
                finding.rule,
                num(delta.value),
                crate::check::values::unit_name(delta.unit)
            )),
            Outcome::Abstain { .. } if anchor.is_some() => Some(format!("{} ?", finding.rule)),
            _ => None,
        };
        if let (Some(text), Some(r)) = (label, anchor) {
            // Several findings on one element stack their labels upward instead of overlapping.
            let key = [r.x0, r.y0, r.x1, r.y1].map(f64::to_bits);
            let stacked = labelled.iter().filter(|k| **k == key).count();
            labelled.push(key);
            let top = if flip { y(r.y1) } else { r.y0 };
            s.push_str(&format!(
                "<text class=\"label\" x=\"{}\" y=\"{}\">{}</text>\n",
                f(r.x0),
                f((top - 3.0 - 13.0 * stacked as f64).max(canvas.y0 + 10.0)),
                esc(&text)
            ));
        }
        s.push_str("</g>\n");
    }
    s.push_str("</svg>\n");
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc4648_vectors() {
        for (input, out) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(input.as_bytes()), out);
        }
    }

    #[test]
    fn png_size_reads_ihdr_and_rejects_other_bytes() {
        let mut png = PNG_SIGNATURE.to_vec();
        png.extend([0, 0, 0, 13]);
        png.extend(b"IHDR");
        png.extend(720u32.to_be_bytes());
        png.extend(440u32.to_be_bytes());
        assert_eq!(png_size(&png), Some((720, 440)));
        assert_eq!(png_size(b"GIF89a................."), None);
    }

    /// XML 1.0 has no place for most control characters, even escaped: a drawing that held one did
    /// not open.
    #[test]
    fn text_holds_only_what_xml_may_hold() {
        assert_eq!(esc("a<b>&\"c\""), "a&lt;b&gt;&amp;&quot;c&quot;");
        assert_eq!(
            esc("x\u{0}\u{1}\u{b}\u{1f}\u{fffe}\u{ffff}y"),
            "x\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}\u{fffd}y"
        );
        assert_eq!(esc("حَفِظَ\t\n\r 😀\u{202e}"), "حَفِظَ\t\n\r 😀\u{202e}");
    }
}
