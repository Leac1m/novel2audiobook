//! Use-case facade, DTOs and the event sink trait shared by the CLI and the desktop app. Rule: may depend on every other n2a crate.

pub use n2a_core as core;

pub mod analyze;
pub mod library;
