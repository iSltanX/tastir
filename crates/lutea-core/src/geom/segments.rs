//! The explicit-segment path format of the conformance suite, and the adapter for the
//! `outline-moments` case kind.
//!
//! A path is a JSON array of segments, each an array whose first element names the segment:
//!
//! ```json
//! [["M", x, y], ["L", x, y], ["Q", x1, y1, x, y], ["C", x1, y1, x2, y2, x, y], ["Z"]]
//! ```
//!
//! `M` starts a contour, `L` draws a line, `Q` a quadratic Bézier (control point, end point),
//! `C` a cubic (two control points, end point) and `Z` closes the contour. Every curve is
//! explicit: there are no implied on-curve points, so the format reads the same everywhere.

use kurbo::{BezPath, PathEl};
use serde_json::{Value, json};

use crate::common::Measured;
use crate::geom::moments::path_moments;

/// Why a path or a case input could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathFormatError(pub String);

impl std::fmt::Display for PathFormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PathFormatError {}

fn err<T>(message: impl Into<String>) -> Result<T, PathFormatError> {
    Err(PathFormatError(message.into()))
}

/// Read a path from its JSON segments.
pub fn path_from_json(value: &Value) -> Result<BezPath, PathFormatError> {
    let Some(segments) = value.as_array() else {
        return err("a path is an array of segments");
    };
    let mut path = BezPath::new();
    let mut started = false;
    for (i, segment) in segments.iter().enumerate() {
        let Some(parts) = segment.as_array() else {
            return err(format!("segment {i} is not an array"));
        };
        let Some(tag) = parts.first().and_then(Value::as_str) else {
            return err(format!("segment {i} does not start with a letter"));
        };
        let numbers = parts[1..]
            .iter()
            .map(|n| n.as_f64().filter(|v| v.is_finite()))
            .collect::<Option<Vec<f64>>>();
        let Some(n) = numbers else {
            return err(format!(
                "segment {i} has a coordinate that is not a finite number"
            ));
        };
        let want = match tag {
            "M" | "L" => 2,
            "Q" => 4,
            "C" => 6,
            "Z" => 0,
            other => return err(format!("segment {i}: unknown segment `{other}`")),
        };
        if n.len() != want {
            return err(format!(
                "segment {i} (`{tag}`) needs {want} numbers, has {}",
                n.len()
            ));
        }
        // kurbo refuses a path that does not begin with a MoveTo (it panics): say so instead.
        if tag != "M" && !started {
            return err(format!("segment {i} (`{tag}`) comes before any `M`"));
        }
        started = true;
        match tag {
            "M" => path.move_to((n[0], n[1])),
            "L" => path.line_to((n[0], n[1])),
            "Q" => path.quad_to((n[0], n[1]), (n[2], n[3])),
            "C" => path.curve_to((n[0], n[1]), (n[2], n[3]), (n[4], n[5])),
            _ => path.close_path(),
        }
    }
    Ok(path)
}

/// Write a path as JSON segments (the inverse of [`path_from_json`]).
pub fn path_to_json(path: &BezPath) -> Value {
    let segments: Vec<Value> = path
        .elements()
        .iter()
        .map(|el| match *el {
            PathEl::MoveTo(p) => json!(["M", p.x, p.y]),
            PathEl::LineTo(p) => json!(["L", p.x, p.y]),
            PathEl::QuadTo(a, p) => json!(["Q", a.x, a.y, p.x, p.y]),
            PathEl::CurveTo(a, b, p) => json!(["C", a.x, a.y, b.x, b.y, p.x, p.y]),
            PathEl::ClosePath => json!(["Z"]),
        })
        .collect();
    Value::Array(segments)
}

/// The `outline-moments` case of the conformance suite: input `{path, units_per_em}`, output
/// `{area, centroid, covariance}`, all measured in em (lengths divided by `units_per_em`, so the
/// area and the covariance by its square):
///
/// - `area`: the signed area, em² (positive for a counter-clockwise contour in a y-up frame);
/// - `centroid`: `[x, y]` in em, or `null` when the area is zero;
/// - `covariance`: `[xx, yy, xy]`, the second central moments divided by the area, em², or `null`
///   when the area is zero.
///
/// The unit is the em so that a single absolute tolerance means the same thing in every font
/// (`1e-9` em is `3e-8` px at 32 px) and so that the values are of order one whatever the
/// font's design grid.
pub fn outline_moments_output(input: &Value) -> Result<Value, PathFormatError> {
    let Some(path) = input.get("path") else {
        return err("the input has no `path`");
    };
    let upem = input
        .get("units_per_em")
        .and_then(Value::as_f64)
        .filter(|u| *u > 0.0 && u.is_finite());
    let Some(upem) = upem else {
        return err("the input needs a positive `units_per_em`");
    };
    let m = path_moments(&path_from_json(path)?);
    let (centroid, covariance) = match m.distribution {
        Measured::Known(d) => (
            json!([d.centroid.x / upem, d.centroid.y / upem]),
            json!([
                d.covariance.xx / (upem * upem),
                d.covariance.yy / (upem * upem),
                d.covariance.xy / (upem * upem)
            ]),
        ),
        Measured::Unknown(_) => (Value::Null, Value::Null),
    };
    Ok(json!({
        "area": m.area / (upem * upem),
        "centroid": centroid,
        "covariance": covariance,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let v = json!([
            ["M", 0.0, 0.0],
            ["L", 4.0, 0.0],
            ["Q", 6.0, 2.0, 4.0, 4.0],
            ["C", 3.0, 5.0, 1.0, 5.0, 0.0, 4.0],
            ["Z"]
        ]);
        let p = path_from_json(&v).unwrap();
        assert_eq!(path_to_json(&p), v);
    }

    #[test]
    fn malformed_paths_are_errors() {
        for bad in [
            json!("M"),
            json!([["M", 0.0]]),
            json!([["M", 0.0, "x"]]),
            json!([["Z", 1.0]]),
            json!([["X", 1.0, 2.0]]),
            json!([[1.0, 2.0]]),
            json!([5]),
            json!([["L", 1.0, 2.0]]),
            json!([["Z"]]),
        ] {
            assert!(path_from_json(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn output_is_in_em() {
        // A 500 x 250 rectangle on a 1000-unit em: area 0.125 em², centroid (0.25, 0.125),
        // xx = 0.5² / 12, yy = 0.25² / 12.
        let out = outline_moments_output(&json!({
            "path": [["M", 0, 0], ["L", 500, 0], ["L", 500, 250], ["L", 0, 250], ["Z"]],
            "units_per_em": 1000
        }))
        .unwrap();
        assert!((out["area"].as_f64().unwrap() - 0.125).abs() < 1e-15);
        assert!((out["centroid"][1].as_f64().unwrap() - 0.125).abs() < 1e-15);
        assert!((out["covariance"][0].as_f64().unwrap() - 0.5 * 0.5 / 12.0).abs() < 1e-15);
        assert!((out["covariance"][1].as_f64().unwrap() - 0.25 * 0.25 / 12.0).abs() < 1e-15);
    }

    #[test]
    fn zero_area_gives_nulls_and_bad_input_an_error() {
        let out = outline_moments_output(&json!({
            "path": [["M", 0, 0], ["L", 5, 0], ["Z"]], "units_per_em": 1000
        }))
        .unwrap();
        assert_eq!(out["area"], json!(0.0));
        assert!(out["centroid"].is_null() && out["covariance"].is_null());
        assert!(outline_moments_output(&json!({"path": []})).is_err());
        assert!(outline_moments_output(&json!({"path": [], "units_per_em": 0})).is_err());
    }
}
