//! Use-case facade, DTOs and the event sink trait shared by the CLI and the desktop app. Rule: may depend on every other n2a crate.

// `AppErrorDto` carries user text and diagnostics; errors are rare, so its size is irrelevant.
#![allow(clippy::result_large_err)]

pub use n2a_audio as audio;
pub use n2a_core as core;
pub use n2a_fetch as fetch;
pub use n2a_jobs as jobs;
pub use n2a_tts as tts;

pub mod analyze;
pub mod api;
pub mod api_dto;
pub mod convert;
pub mod dto;
pub mod events;
pub mod library;
pub mod m4b;
pub mod service;
pub mod speech;
pub mod update;
