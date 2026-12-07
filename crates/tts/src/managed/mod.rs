//! Managed and custom Piper runtimes (architecture §6.3). Both end as a `PiperEngine`.

pub mod install;
pub mod manifest;

pub use install::{
    CustomRuntime, RuntimeHealth, RuntimeStatus, Source, diagnose_runtime, install, installed_exe,
    status, uninstall, validate_custom,
};
