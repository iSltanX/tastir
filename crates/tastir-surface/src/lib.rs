//! What the gateway surfaces share (charter §8, roadmap P2.3).
//!
//! The command line, the MCP server and the Python binding are three ways to call the same pure
//! functions. This crate is where those functions live, so that the three answer alike by
//! construction rather than by care:
//!
//! - [`budget`]: the output-size budget, with its explicit, deterministic truncation;
//! - [`check`], [`verify`], [`validate`], [`plan`]: the tools that take documents (as text) and
//!   answer;
//! - [`fonts`]: the conformance protocol and `measure-text`, with fonts read from files;
//! - [`measure`]: a probe fragment to a scene, with fonts read from the files the probe names or
//!   handed over as bytes and matched to the fragment's faces by their SHA-256.
//!
//! The core stays free of file system access; this crate reads files only in [`fonts`] and
//! [`measure`], where a font is named by a path.

pub mod budget;
pub mod check;
pub mod fonts;
pub mod measure;
pub mod plan;
pub mod validate;
pub mod verify;

/// The version the surfaces report: the workspace's.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
