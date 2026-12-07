//! Pinned LGPL static FFmpeg builds (ADR-006), from the immutable
//! `BtbN/FFmpeg-Builds` release `autobuild-2026-12-03-12-48` (FFmpeg n8.1.4).
//!
//! Recorded in spike T0.3 (see `docs/spikes/ffmpeg.md`). The rolling `latest` tag is
//! deliberately not used because its contents change under a fixed URL.

pub const FFMPEG_VERSION: &str = "n8.1.4";
pub const FFMPEG_RELEASE_TAG: &str = "autobuild-2026-12-03-12-48";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FfmpegAsset {
    pub os: &'static str,
    pub arch: &'static str,
    pub file_name: &'static str,
    pub url: &'static str,
    pub size_bytes: u64,
    pub sha256: &'static str,
    /// Directory (inside the archive) that holds `ffmpeg` and `ffprobe`: `<top>/bin`.
    pub bin_dir: &'static str,
}

pub const ASSETS: &[FfmpegAsset] = &[
    FfmpegAsset {
        os: "linux",
        arch: "x86_64",
        file_name: "ffmpeg-n8.1.4-linux64-lgpl-8.1.tar.xz",
        url: "https://github.com/BtbN/FFmpeg-Builds/releases/download/autobuild-2026-12-03-12-48/ffmpeg-n8.1.4-linux64-lgpl-8.1.tar.xz",
        size_bytes: 56_624_184,
        sha256: "2dbce42648845a3c2f6907208a95b85e2e53eb1665ecd3fce2af1bcf8f7ca19f",
        bin_dir: "ffmpeg-n8.1.4-linux64-lgpl-8.1/bin",
    },
    FfmpegAsset {
        os: "linux",
        arch: "aarch64",
        file_name: "ffmpeg-n8.1.4-linuxarm64-lgpl-8.1.tar.xz",
        url: "https://github.com/BtbN/FFmpeg-Builds/releases/download/autobuild-2026-12-03-12-48/ffmpeg-n8.1.4-linuxarm64-lgpl-8.1.tar.xz",
        size_bytes: 48_501_036,
        sha256: "bc5fb8d961125fa7644125619a868c4c4462655c62b1f4387003c614692b69aa",
        bin_dir: "ffmpeg-n8.1.4-linuxarm64-lgpl-8.1/bin",
    },
    FfmpegAsset {
        os: "windows",
        arch: "x86_64",
        file_name: "ffmpeg-n8.1.4-win64-lgpl-8.1.zip",
        url: "https://github.com/BtbN/FFmpeg-Builds/releases/download/autobuild-2026-12-03-12-48/ffmpeg-n8.1.4-win64-lgpl-8.1.zip",
        size_bytes: 171_084_773,
        sha256: "d81f1df9a5a09e246d64e8b92e9f674bb05bde97765f7a2e4c138c0c1f6d003b",
        bin_dir: "ffmpeg-n8.1.4-win64-lgpl-8.1/bin",
    },
];

pub fn asset_for(os: &str, arch: &str) -> Option<&'static FfmpegAsset> {
    ASSETS.iter().find(|a| a.os == os && a.arch == arch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assets_are_well_formed() {
        for a in ASSETS {
            assert_eq!(a.sha256.len(), 64, "{}", a.file_name);
            assert!(a.sha256.chars().all(|c| c.is_ascii_hexdigit()));
            assert!(a.url.contains(FFMPEG_RELEASE_TAG) && a.url.ends_with(a.file_name));
            assert!(a.bin_dir.ends_with("/bin"));
        }
    }

    #[test]
    fn platform_lookup() {
        assert!(asset_for("windows", "x86_64").is_some());
        assert!(asset_for("macos", "aarch64").is_none());
    }
}
