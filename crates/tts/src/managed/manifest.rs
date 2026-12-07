//! Pinned legacy `rhasspy/piper` release assets (ADR-002).
//!
//! Recorded in spike T0.2 (see `docs/spikes/piper.md`). Each archive extracts to a
//! top-level `piper/` directory containing the executable.

/// The pinned release tag.
pub const PIPER_VERSION: &str = "2023.11.14-2";

/// One downloadable runtime archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PiperAsset {
    pub os: &'static str,
    pub arch: &'static str,
    pub file_name: &'static str,
    pub url: &'static str,
    pub size_bytes: u64,
    pub sha256: &'static str,
    /// Executable path relative to the extracted `piper/` directory.
    pub executable: &'static str,
}

pub const ASSETS: &[PiperAsset] = &[
    PiperAsset {
        os: "linux",
        arch: "x86_64",
        file_name: "piper_linux_x86_64.tar.gz",
        url: "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_linux_x86_64.tar.gz",
        size_bytes: 26_460_462,
        sha256: "a50cb45f355b7af1f6d758c1b360717877ba0a398cc8cbe6d2a7a3a26e225992",
        executable: "piper",
    },
    PiperAsset {
        os: "linux",
        arch: "aarch64",
        file_name: "piper_linux_aarch64.tar.gz",
        url: "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_linux_aarch64.tar.gz",
        size_bytes: 26_004_717,
        sha256: "fea0fd2d87c54dbc7078d0f878289f404bd4d6eea6e7444a77835d1537ab88eb",
        executable: "piper",
    },
    PiperAsset {
        os: "windows",
        arch: "x86_64",
        file_name: "piper_windows_amd64.zip",
        url: "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_windows_amd64.zip",
        size_bytes: 22_477_236,
        sha256: "f3c58906402b24f3a96d92145f58acba6d86c9b5db896d207f78dc80811efcea",
        executable: "piper.exe",
    },
];

/// The asset for a platform, or `None` if the pinned release does not cover it.
pub fn asset_for(os: &str, arch: &str) -> Option<&'static PiperAsset> {
    ASSETS.iter().find(|a| a.os == os && a.arch == arch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_asset_has_a_well_formed_checksum() {
        for a in ASSETS {
            assert_eq!(a.sha256.len(), 64, "{}", a.file_name);
            assert!(
                a.sha256.chars().all(|c| c.is_ascii_hexdigit()),
                "{}",
                a.file_name
            );
            assert!(a.url.contains(PIPER_VERSION) && a.url.ends_with(a.file_name));
        }
    }

    #[test]
    fn platform_lookup() {
        assert_eq!(
            asset_for("linux", "x86_64").map(|a| a.executable),
            Some("piper")
        );
        assert_eq!(
            asset_for("windows", "x86_64").map(|a| a.executable),
            Some("piper.exe")
        );
        assert!(asset_for("macos", "aarch64").is_none());
    }
}
