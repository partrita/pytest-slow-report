//! pytest-slow-report — summarize pytest JUnit XML: slow tests, regressions and
//! flaky candidates, pure Rust.

pub mod analyze;
pub mod cli;
pub mod helptext;
pub mod json;
pub mod junit;
pub mod model;
pub mod pyfmt;
pub mod render;
pub mod xml;

/// Crate version (kept in sync with `Cargo.toml`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// CLI tool name used in help, reports and error messages.
pub const TOOL_NAME: &str = "pytest-slow-report";
