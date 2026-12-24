//! App updates (ADR-025, architecture §15): finding a newer release and downloading its
//! package. The desktop app verifies the signature and installs; nothing here trusts the
//! downloaded bytes.

use std::path::PathBuf;

use n2a_core::ErrorCode;
use n2a_fetch::{CancelToken, DownloadOptions, FetchError, Fetched, Progress};
pub use n2a_store::setting_keys::UPDATE_AUTO_CHECK;
use semver::Version;
use serde::Deserialize;

use crate::api_dto::UpdateDto;
use crate::dto::AppErrorDto;
use crate::service::AppService;

/// The manifest of the newest *published* release. GitHub leaves drafts and pre-releases out
/// of `latest`, so publishing the draft is what makes an update visible.
pub const MANIFEST_URL: &str =
    "https://github.com/Leac1m/novel2audiobook/releases/latest/download/latest.json";
/// Where people can download an installer by hand.
pub const RELEASES_URL: &str = "https://github.com/Leac1m/novel2audiobook/releases/latest";
/// Progress and cancel name of the package download.
pub const DOWNLOAD_TASK: &str = "app-update";

const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

/// A release newer than the running app.
#[derive(Debug, Clone, PartialEq)]
pub struct AvailableUpdate {
    pub version: Version,
    pub notes: Option<String>,
    /// Publication time as written in the manifest (RFC 3339).
    pub published: Option<String>,
    /// Platform names the release has packages for.
    pub platforms: Vec<String>,
    /// The manifest as received, for the installer.
    pub raw: serde_json::Value,
}

impl From<&AvailableUpdate> for UpdateDto {
    fn from(u: &AvailableUpdate) -> Self {
        UpdateDto {
            version: u.version.to_string(),
            notes: u.notes.clone().filter(|n| !n.trim().is_empty()),
            published: u.published.clone(),
        }
    }
}

#[derive(Deserialize)]
struct Manifest {
    version: String,
    notes: Option<String>,
    pub_date: Option<String>,
    #[serde(default)]
    platforms: std::collections::BTreeMap<String, serde_json::Value>,
}

/// The manifest address; `N2A_UPDATE_URL` replaces it for testing a release before it is
/// published. A replaced address cannot weaken anything: packages must still be signed.
pub fn manifest_url() -> String {
    std::env::var("N2A_UPDATE_URL")
        .ok()
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| MANIFEST_URL.to_string())
}

/// Plain http is only ever used for a loopback test server (`n2a-fetch` enforces the host).
fn is_test_url(url: &str) -> bool {
    url.starts_with("http://")
}

/// Read a manifest and return it if it announces something newer than `current`.
fn parse_manifest(bytes: &[u8], current: &Version) -> Result<Option<AvailableUpdate>, String> {
    let raw: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let m: Manifest = serde_json::from_value(raw.clone()).map_err(|e| e.to_string())?;
    let version = Version::parse(m.version.trim_start_matches('v')).map_err(|e| e.to_string())?;
    if version <= *current {
        return Ok(None);
    }
    Ok(Some(AvailableUpdate {
        version,
        notes: m.notes,
        published: m.pub_date,
        platforms: m.platforms.into_keys().collect(),
        raw,
    }))
}

/// Ask `url` whether there is a release newer than `current`.
pub fn check(url: &str, current: &str) -> Result<Option<AvailableUpdate>, AppErrorDto> {
    let failed = |detail: String| {
        AppErrorDto::new(
            ErrorCode::DownloadFailed,
            "Could not check for updates. Check your internet connection and try again.",
            Some(detail),
        )
    };
    let unreadable = |detail: String| {
        AppErrorDto::new(
            ErrorCode::UpdateFailed,
            "The update information could not be read. Try again later.",
            Some(detail),
        )
    };
    let current = Version::parse(current).map_err(|e| unreadable(e.to_string()))?;
    let bytes = match n2a_fetch::get_if_changed(url, None, MAX_MANIFEST_BYTES, is_test_url(url)) {
        Ok(Fetched::Body { bytes, .. }) => bytes,
        Ok(Fetched::NotModified) => return Ok(None),
        // The connection works, so do not blame it.
        Err(e @ FetchError::Status(_)) => {
            return Err(AppErrorDto::new(
                ErrorCode::DownloadFailed,
                "The update information is not available right now. Try again later.",
                Some(e.to_string()),
            ));
        }
        Err(e) => return Err(failed(e.to_string())),
    };
    parse_manifest(&bytes, &current).map_err(unreadable)
}

impl AppService {
    /// Whether the app looks for updates by itself. On until the user turns it off.
    pub fn update_auto_check(&self) -> Result<bool, AppErrorDto> {
        Ok(self
            .store_ref()
            .get_setting(UPDATE_AUTO_CHECK)
            .map_err(crate::service::store_err)?
            .unwrap_or(true))
    }

    pub fn set_update_auto_check(&self, on: bool) -> Result<(), AppErrorDto> {
        self.store_ref()
            .set_setting(UPDATE_AUTO_CHECK, &on)
            .map_err(crate::service::store_err)
    }

    pub fn check_for_update(&self) -> Result<Option<AvailableUpdate>, AppErrorDto> {
        check(&manifest_url(), env!("CARGO_PKG_VERSION"))
    }

    fn update_dir(&self) -> PathBuf {
        self.store_ref().dirs().tmp().join("update")
    }

    /// Download a release package, resuming after stalls. Progress and cancel use
    /// [`DOWNLOAD_TASK`]. The caller must verify the file's signature before using it.
    pub fn download_update(&self, package_url: &str) -> Result<PathBuf, AppErrorDto> {
        self.clear_update_download();
        // A fixed name: nothing from the manifest ends up in a path.
        let dest = self.update_dir().join("package");
        let opts = DownloadOptions {
            allow_loopback_http: is_test_url(&manifest_url()),
            ..Default::default()
        };
        let token: CancelToken = self.tasks().start(DOWNLOAD_TASK);
        let result = {
            let mut progress = self.progress_cb(DOWNLOAD_TASK);
            n2a_fetch::download(package_url, &dest, &opts, &token, &mut |p: Progress| {
                progress(p)
            })
        };
        self.tasks().finish(DOWNLOAD_TASK);
        result.map_err(|e| {
            let detail = Some(e.to_string());
            match e {
                FetchError::Cancelled => {
                    AppErrorDto::new(ErrorCode::Cancelled, "The download was cancelled.", detail)
                }
                FetchError::Io { .. } => AppErrorDto::new(
                    ErrorCode::OutputNotWritable,
                    "The update could not be saved. Check that there is free disk space.",
                    detail,
                ),
                _ => AppErrorDto::new(
                    ErrorCode::DownloadFailed,
                    "The update could not be downloaded. Your current version still works.",
                    detail,
                ),
            }
        })?;
        Ok(dest)
    }

    /// Delete a downloaded package (after installing it, or left over from an earlier run).
    pub fn clear_update_download(&self) {
        let _ = std::fs::remove_dir_all(self.update_dir());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{AppEvent, RecordingSink};
    use n2a_store::{AppDirs, Store};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;

    fn manifest(version: &str) -> String {
        format!(
            r#"{{"version":"{version}","notes":"Fixes.","pub_date":"2026-12-24T00:00:00Z",
                "platforms":{{"linux-x86_64-appimage":{{"url":"https://e.test/a","signature":"s"}}}}}}"#
        )
    }

    /// Serve one response on loopback and return its address.
    fn serve(status: &'static str, body: Vec<u8>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = l.local_addr().expect("addr");
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().expect("accept");
            let _ = s.read(&mut [0u8; 4096]);
            let _ = write!(
                s,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(&body);
        });
        format!("http://{addr}/latest.json")
    }

    #[test]
    fn only_a_newer_version_is_an_update() {
        let at = |v: &str, cur: &str| {
            parse_manifest(
                manifest(v).as_bytes(),
                &Version::parse(cur).expect("version"),
            )
            .expect("manifest")
            .map(|u| u.version.to_string())
        };
        assert_eq!(at("0.2.0", "0.1.0").as_deref(), Some("0.2.0"));
        assert_eq!(at("v0.10.0", "0.9.0").as_deref(), Some("0.10.0"));
        assert_eq!(at("0.1.0", "0.1.0"), None);
        assert_eq!(at("0.1.0", "0.2.0"), None);
        // A pre-release of the installed version is older than it.
        assert_eq!(at("0.2.0-beta.1", "0.2.0"), None);
    }

    #[test]
    fn check_reads_a_served_manifest() {
        let u = check(&serve("200 OK", manifest("9.0.0").into_bytes()), "0.1.0")
            .expect("check")
            .expect("update");
        assert_eq!(u.platforms, ["linux-x86_64-appimage"]);
        let dto = UpdateDto::from(&u);
        assert_eq!(dto.version, "9.0.0");
        assert_eq!(dto.notes.as_deref(), Some("Fixes."));
        assert_eq!(dto.published.as_deref(), Some("2026-12-24T00:00:00Z"));
    }

    #[test]
    fn a_missing_or_broken_manifest_is_a_readable_error() {
        let missing = check(&serve("404 Not Found", vec![]), "0.1.0").expect_err("404");
        assert_eq!(missing.code, "DOWNLOAD_FAILED");
        assert!(missing.recoverable);
        assert!(!missing.message.contains("connection"), "{missing:?}");
        for body in ["<html>", r#"{"version":"soon"}"#, "{}"] {
            let e = check(&serve("200 OK", body.into()), "0.1.0").expect_err(body);
            assert_eq!(e.code, "UPDATE_FAILED", "{body}");
        }
    }

    #[test]
    fn plain_http_is_refused_except_on_loopback() {
        let e = check("http://example.com/latest.json", "0.1.0").expect_err("insecure");
        assert!(e.detail.is_some_and(|d| d.contains("https")));
    }

    fn service() -> (tempfile::TempDir, Arc<RecordingSink>, AppService) {
        let t = tempfile::tempdir().expect("dir");
        let sink = Arc::new(RecordingSink::default());
        let store = Store::open(AppDirs::at(t.path().join("data"))).expect("store");
        let s = AppService::new(store, sink.clone());
        (t, sink, s)
    }

    #[test]
    fn automatic_checks_are_on_until_turned_off() {
        let (_t, _, s) = service();
        assert!(s.update_auto_check().expect("get"));
        s.set_update_auto_check(false).expect("set");
        assert!(!s.update_auto_check().expect("get"));
    }

    #[test]
    fn a_failed_download_leaves_no_package_and_the_leftovers_are_cleared() {
        let (_t, sink, s) = service();
        let old = s.update_dir().join("package");
        std::fs::create_dir_all(s.update_dir()).expect("dir");
        std::fs::write(&old, b"from an earlier run").expect("write");
        // Plain http to a server that is not loopback is refused before any request.
        let e = s
            .download_update("http://example.com/app")
            .expect_err("refused");
        assert_eq!(e.code, "DOWNLOAD_FAILED");
        assert!(!old.exists());
        let events = sink.0.lock().expect("lock");
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, AppEvent::TaskProgress { .. }))
        );
    }
}
