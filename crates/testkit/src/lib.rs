//! Test support: `EpubBuilder` fixtures, the corpus, the `fake-piper` binary logic and a
//! tone generator. Rule: used from `[dev-dependencies]` only; never linked into the app.

pub mod corpus;
pub mod epub;
pub mod fake_piper;
pub mod tone;
pub mod voice;

pub use corpus::{Fixture, FixtureKind, corpus};
pub use epub::{EpubBuilder, EpubVersion, NavPoint, NavSpec};

/// Locate the `fake-piper` binary built next to the running test executable
/// (`target/<profile>/fake-piper`). Run `cargo build -p n2a-testkit --bins` first if it is
/// missing; `cargo test --workspace` builds it automatically.
pub fn fake_piper_path() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let name = if cfg!(windows) {
        "fake-piper.exe"
    } else {
        "fake-piper"
    };
    exe.ancestors()
        .skip(1)
        .take(3)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}
