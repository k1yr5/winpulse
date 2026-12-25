#![forbid(unsafe_code)]

//! winpulse — Windows Task Manager with a rewind buffer.
//!
//! The library is split into a platform-independent data layer
//! (model, tree, sorting, filtering, aggregation, ring history, sparklines,
//! formatters, hand-rolled JSON, summary, safety) and a thin OS layer
//! ([`collector`] and [`store`]).
//!
//! The binary in `src/main.rs` wires these modules to the CLI and TUI.

pub mod aggregate;
pub mod cli;
pub mod collector;
pub mod commands;
pub mod filter;
pub mod format;
pub mod history;
pub mod json;
pub mod model;
pub mod render;
pub mod ring;
pub mod safety;
pub mod sort;
pub mod sparkline;
pub mod store;
pub mod summary;
pub mod tree;
pub mod tui;
