//! Geometry: frames and their transforms, logical edges of rectangles, and the area moments of
//! Bézier outlines (charter §5.2, layer `geom`).
//!
//! Pure functions, no I/O (the crate builds for `wasm32`). Four parts:
//!
//! - [`frames`]: composing `Frame.transform` up to the root frame, and mapping rectangles there.
//! - [`edges`]: a rectangle seen in logical terms (`inline-start`… `block-end`) for the
//!   containing block's direction and the frame's y axis, and the centre of a box.
//! - [`moments`]: area, centroid and second moments of a [`kurbo::BezPath`] by Green's theorem,
//!   in closed form (no flattening, no subdivision).
//! - [`segments`]: the explicit-segment path format the conformance suite uses.

pub mod edges;
pub mod frames;
pub mod moments;
pub mod segments;

pub use edges::{LogicalRect, Orientation, Sides, center};
pub use frames::{FrameError, FrameTree};
pub use moments::{Covariance, Distribution, Moments, path_moments};
