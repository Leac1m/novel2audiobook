//! TTS engine trait, Piper adapter, voice catalog and Piper runtime management. Rule: depends on n2a-core and n2a-fetch only.

pub mod catalog;
pub mod engine;
pub mod managed;
pub mod model;
pub mod piper;
pub mod voices;

pub use engine::*;
pub use piper::{Dialect, PiperEngine};
