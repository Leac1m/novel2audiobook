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
/// (`target/<profile>/fake-piper`). If it has not been built (cargo only builds a package's
/// binaries for that package's own tests), build it once and look again.
pub fn fake_piper_path() -> Option<std::path::PathBuf> {
    find_fake_piper().or_else(|| {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let ok = std::process::Command::new(cargo)
            .args(["build", "-p", "n2a-testkit", "--bins"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .status()
            .is_ok_and(|s| s.success());
        if !ok {
            eprintln!("fake_piper_path: building n2a-testkit failed");
        }
        find_fake_piper()
    })
}

fn find_fake_piper() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let name = if cfg!(windows) {
        "fake-piper.exe"
    } else {
        "fake-piper"
    };
    let found = exe
        .ancestors()
        .skip(1)
        .take(3)
        .map(|d| d.join(name))
        .find(|p| p.is_file());
    if found.is_none() {
        eprintln!("fake_piper_path: {name} not found above {}", exe.display());
    }
    found
}
