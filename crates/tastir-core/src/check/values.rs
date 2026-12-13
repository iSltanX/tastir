//! Units and allowed values: what a contract's numbers mean in the scene's root unit, and the
//! verdict of a measured value against a set of allowed values within a tolerance.

use crate::common::{Origin, Unit, within_tolerance};
use crate::contract::{
    AllowedValues, Contract, RoundingMode, ScaleDefinition, TokenUnit, TokenValue,
};

/// Length of one unit in inches, for the units that are lengths of the page. Device pixels need
/// the device pixel ratio of the root frame.
fn inches(unit: Unit, dpr: Option<f64>) -> Option<f64> {
    match unit {
        Unit::CssPx => Some(1.0 / 96.0),
        Unit::Pt => Some(1.0 / 72.0),
        Unit::Mm => Some(1.0 / 25.4),
        Unit::DevicePx => dpr
            .filter(|d| d.is_finite() && *d > 0.0)
            .map(|d| 1.0 / (96.0 * d)),
        Unit::FontUnit | Unit::Ratio => None,
    }
}

/// `value` given in `from`, expressed in `to`. `None` when one of the units is not a length
/// (a ratio, a font unit) or device pixels are asked for without a device pixel ratio. Equal
/// units return the value untouched, so no rounding enters a comparison in the scene's own unit.
pub fn convert(value: f64, from: Unit, to: Unit, dpr: Option<f64>) -> Option<f64> {
    if from == to {
        return Some(value);
    }
    Some(value * inches(from, dpr)? / inches(to, dpr)?)
}

/// The unit of the contract that a token unit stands for. `rem` has none: it needs the root font
/// size of the document, which the scene does not carry.
pub fn token_unit(u: TokenUnit) -> Option<Unit> {
    match u {
        TokenUnit::Px => Some(Unit::CssPx),
        TokenUnit::Pt => Some(Unit::Pt),
        TokenUnit::Mm => Some(Unit::Mm),
        TokenUnit::Rem => None,
    }
}

/// The values of a scale, in the scale's unit, after its declared rounding. A modular scale is
/// computed by repeated multiplication from step 0 (no `pow`), so native and wasm32 builds give
/// the same bits.
pub fn scale_values(
    definition: &ScaleDefinition,
    rounding: Option<&crate::contract::Rounding>,
) -> Vec<f64> {
    let mut values = match definition {
        ScaleDefinition::Explicit { values } => values.clone(),
        ScaleDefinition::Modular {
            base,
            ratio,
            min_step,
            max_step,
        } => {
            // One pass each way from step 0, each step from the one before it.
            let mut out = Vec::new();
            let mut v = *base;
            for k in (*min_step..0).rev() {
                v /= ratio;
                if k <= *max_step {
                    out.push(v);
                }
            }
            out.reverse();
            let mut v = *base;
            for k in 0..=*max_step {
                if k > 0 {
                    v *= ratio;
                }
                if k >= *min_step {
                    out.push(v);
                }
            }
            out
        }
    };
    if let Some(r) = rounding
        && r.step > 0.0
    {
        for v in &mut values {
            let q = *v / r.step;
            let n = match r.mode {
                RoundingMode::Nearest => (q + 0.5).floor(),
                RoundingMode::Floor => q.floor(),
                RoundingMode::Ceil => q.ceil(),
            };
            *v = n * r.step;
        }
    }
    values
}

/// One allowed value with where it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct AllowedValue {
    /// The value, in the root unit.
    pub value: f64,
    /// The token path or system id it came from.
    pub source: String,
    /// Whether the value is adopted (`declared` or `planned`) or only `proposed`.
    pub adopted: bool,
}

/// The allowed values of a rule, in the root unit, and what could not be used.
#[derive(Debug, Clone, Default)]
pub struct Allowed {
    /// Every usable value.
    pub values: Vec<AllowedValue>,
    /// Why some named values could not be used (a `rem` token, a ratio without a font size).
    pub problems: Vec<String>,
}

impl Allowed {
    /// The adopted values, ascending and without repeats.
    pub fn adopted(&self) -> Vec<f64> {
        sorted_unique(self.values.iter().filter(|v| v.adopted).map(|v| v.value))
    }
}

/// Ascending, without exact repeats.
pub fn sorted_unique(values: impl Iterator<Item = f64>) -> Vec<f64> {
    let mut v: Vec<f64> = values.filter(|v| v.is_finite()).collect();
    v.sort_by(f64::total_cmp);
    v.dedup();
    v
}

/// What a ratio (a unitless line height, a scale in `ratio`) is multiplied by to become a length.
pub type RatioBase = Option<f64>;

/// The allowed values named by `allowed`, converted to `root` (with `dpr` for device pixels).
/// Scales are looked up in `system.scales` and then in `system.spacing` (a spacing scale is a
/// scale of lengths). A `number` token or a `ratio` scale is a ratio: it is multiplied by
/// `ratio_base` (the element's font size, for line heights) and is unusable without one.
pub fn allowed_values(
    contract: &Contract,
    allowed: &AllowedValues,
    root: Unit,
    dpr: Option<f64>,
    ratio_base: RatioBase,
) -> Allowed {
    let mut out = Allowed::default();
    let as_length = |out: &mut Allowed, v: f64, unit: Unit, source: &str, adopted: bool| {
        let converted = if unit == Unit::Ratio {
            ratio_base.map(|b| v * b)
        } else {
            convert(v, unit, root, dpr)
        };
        match converted {
            Some(value) => out.values.push(AllowedValue {
                value,
                source: source.to_owned(),
                adopted,
            }),
            None => out.problems.push(format!(
                "`{source}` ({v} {}) cannot be expressed in {}",
                unit_name(unit),
                unit_name(root)
            )),
        }
    };
    for path in &allowed.tokens {
        let Some(token) = contract.tokens.get(path) else {
            out.problems.push(format!("no token `{path}`"));
            continue;
        };
        let adopted = token.provenance().origin != Origin::Proposed;
        match &token.value {
            TokenValue::Dimension(d) => match token_unit(d.unit) {
                Some(unit) => as_length(&mut out, d.value, unit, path, adopted),
                None => out.problems.push(format!(
                    "token `{path}` is in rem, which needs the document's root font size; the scene does not carry it"
                )),
            },
            TokenValue::Number(n) => as_length(&mut out, *n, Unit::Ratio, path, adopted),
            _ => out
                .problems
                .push(format!("token `{path}` is not a dimension or a number")),
        }
    }
    for id in &allowed.scales {
        if let Some(scale) = contract.system.scales.iter().find(|s| &s.id == id) {
            let adopted = scale.provenance.origin != Origin::Proposed;
            for v in scale_values(&scale.definition, scale.rounding.as_ref()) {
                as_length(&mut out, v, scale.unit, id.as_str(), adopted);
            }
        } else if let Some(sp) = contract.system.spacing.iter().find(|s| &s.id == id) {
            let adopted = sp.provenance.origin != Origin::Proposed;
            for m in &sp.multiples {
                as_length(&mut out, sp.base * m, sp.unit, id.as_str(), adopted);
            }
        } else {
            out.problems.push(format!("no scale `{id}`"));
        }
    }
    out
}

/// The serialized name of a unit (`css-px`…), for messages.
pub fn unit_name(u: Unit) -> &'static str {
    match u {
        Unit::CssPx => "css-px",
        Unit::DevicePx => "device-px",
        Unit::Pt => "pt",
        Unit::Mm => "mm",
        Unit::FontUnit => "font-unit",
        Unit::Ratio => "ratio",
    }
}

/// Two distances are tied when they differ by no more than this share of the measured value:
/// float noise in a sum, not a design difference.
const TIE: f64 = 1e-9;

/// The allowed value a measurement is judged against: the nearest one; on a tie (a value halfway
/// between two allowed values) the one most of the rule's other members sit on (within the
/// tolerance), then the smaller. Returns the value and whether a tie was broken.
pub fn nearest(
    measured: f64,
    values: &[f64],
    peers: &[f64],
    tolerance: f64,
) -> Option<(f64, bool)> {
    let best = values
        .iter()
        .map(|v| (measured - v).abs())
        .fold(f64::INFINITY, f64::min);
    if !best.is_finite() {
        return None;
    }
    let eps = TIE * measured.abs().max(1.0);
    let tied: Vec<f64> = values
        .iter()
        .copied()
        .filter(|v| ((measured - v).abs() - best).abs() <= eps)
        .collect();
    if tied.len() == 1 {
        return Some((tied[0], false));
    }
    let support = |v: f64| {
        peers
            .iter()
            .filter(|p| within_tolerance(**p, v, tolerance))
            .count()
    };
    let mut choice = tied[0];
    for &v in &tied[1..] {
        if support(v) > support(choice) {
            choice = v;
        }
    }
    Some((choice, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_convert_through_inches_and_equal_units_are_untouched() {
        assert_eq!(convert(0.1, Unit::CssPx, Unit::CssPx, None), Some(0.1));
        assert!((convert(72.0, Unit::Pt, Unit::CssPx, None).unwrap() - 96.0).abs() < 1e-12);
        assert!((convert(25.4, Unit::Mm, Unit::CssPx, None).unwrap() - 96.0).abs() < 1e-12);
        assert_eq!(convert(2.0, Unit::DevicePx, Unit::CssPx, None), None);
        assert!(
            (convert(2.0, Unit::DevicePx, Unit::CssPx, Some(2.0)).unwrap() - 1.0).abs() < 1e-12
        );
        assert_eq!(convert(1.0, Unit::Ratio, Unit::CssPx, None), None);
    }

    #[test]
    fn modular_scale_with_rounding() {
        let d = ScaleDefinition::Modular {
            base: 16.0,
            ratio: 1.25,
            min_step: -1,
            max_step: 4,
        };
        assert_eq!(
            scale_values(&d, None),
            vec![12.8, 16.0, 20.0, 25.0, 31.25, 39.0625]
        );
        let r = crate::contract::Rounding {
            step: 1.0,
            mode: RoundingMode::Nearest,
        };
        assert_eq!(
            scale_values(&d, Some(&r)),
            vec![13.0, 16.0, 20.0, 25.0, 31.0, 39.0]
        );
    }

    /// Each step is computed from the one before it, and is the value that repeated
    /// multiplication from step 0 gives, to the bit: the definition every build shares.
    #[test]
    fn a_modular_scale_is_the_repeated_product_to_the_bit() {
        let by_definition = |base: f64, ratio: f64, k: i32| {
            let mut v = base;
            for _ in 0..k.unsigned_abs() {
                if k > 0 { v *= ratio } else { v /= ratio }
            }
            v
        };
        for base in [1.0, 16.0, 0.1, 13.37] {
            for ratio in [1.25, 1.2, 1.618033988749895, 1.0001, 3.0] {
                for (min_step, max_step) in [
                    (0, 0),
                    (-3, 4),
                    (2, 9),
                    (-9, -2),
                    (-60, 60),
                    (300, 302),
                    (3, 2),
                ] {
                    let d = ScaleDefinition::Modular {
                        base,
                        ratio,
                        min_step,
                        max_step,
                    };
                    let want: Vec<u64> = (min_step..=max_step)
                        .map(|k| by_definition(base, ratio, k).to_bits())
                        .collect();
                    let got: Vec<u64> =
                        scale_values(&d, None).iter().map(|v| v.to_bits()).collect();
                    assert_eq!(got, want, "{base} × {ratio}^[{min_step}, {max_step}]");
                }
            }
        }
    }

    #[test]
    fn ties_go_to_the_value_peers_use_then_the_smaller() {
        let values = [16.0, 20.0];
        assert_eq!(
            nearest(18.0, &values, &[16.0, 16.0], 0.01),
            Some((16.0, true))
        );
        assert_eq!(nearest(18.0, &values, &[20.0], 0.01), Some((20.0, true)));
        assert_eq!(nearest(18.0, &values, &[], 0.01), Some((16.0, true)));
        assert_eq!(nearest(19.0, &values, &[16.0], 0.01), Some((20.0, false)));
        assert_eq!(nearest(19.0, &[], &[], 0.01), None);
    }
}
