//! The typesetting engine (milestone M1, phase P1.1): from font bytes and text to shaped runs and
//! analytic ink.
//!
//! Pure functions: fonts arrive as bytes, nothing is read or written, and the module builds for
//! `wasm32-unknown-unknown`, where its output is byte-identical to native (proved on the whole
//! conformance suite by `scripts/conformance.sh`).
//!
//! | step | module | what it gives |
//! |---|---|---|
//! | load | [`font`] | [`Font`]: SHA-256 fingerprint, units per em, variation location in user space, outlines, GDEF class |
//! | itemise | [`segment`] | [`Segment`]s: code point range, ISO 15924 script, direction, UAX #9 level; visual order (L2) |
//! | shape | [`shape`](mod@shape) | [`ShapedRun`]: harfrust glyphs, clusters in code points from the text start |
//! | ink | [`ink`] | tight ink and control box of glyphs, clusters, runs; marks apart from bases (GDEF class 3) |
//! | measure | [`metrics`] | measured metrics with named methods, and ink statistics of a script over a corpus |
//! | line | [`layout`] | [`typeset_line`]: runs placed from a pen origin, ink in the frame unit (CSS px) |
//!
//! Units: everything below [`layout`] is in font design units, y up, pen origin on the baseline;
//! [`layout`] converts to the frame unit with y down (`s = font_size / units_per_em`).

pub mod font;
pub mod ink;
pub mod layout;
pub mod metrics;
pub mod segment;
pub mod shape;

pub use font::{Axis, Font, FontError, GlyphInk, sha256_hex};
pub use ink::{ClusterInk, InkSummary, cluster_inks, font_units_to_css_px, run_ink};
pub use layout::{LineLayout, LineRequest, PlacedRun, TypesetError, font_face, typeset_line};
pub use metrics::{ScriptInkStats, measured_metrics, script_ink_stats};
pub use segment::{Segment, segment, segment_line, visual_order};
pub use shape::{RunProps, ShapedRun, shape, shape_text};
