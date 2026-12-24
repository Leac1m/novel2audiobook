//! Installing app updates (ADR-025). `n2a-app` finds and downloads the package; this module
//! verifies its signature, installs it and restarts.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use n2a_app::api_dto::{UpdateDto, UpdateInfoDto};
use n2a_app::core::ErrorCode;
use n2a_app::dto::AppErrorDto;
use n2a_app::service::AppService;
use n2a_app::update::{AvailableUpdate, MANIFEST_URL, RELEASES_URL};
use tauri::{AppHandle, Runtime, State};
use tauri_plugin_updater::{Error as UpdaterError, Update, UpdaterExt};

use crate::{AppState, Res, blocking};

/// What the last check found and what has been downloaded, for this run of the app.
#[derive(Default)]
pub struct UpdateState(Mutex<Progress>);

#[derive(Default)]
struct Progress {
    found: Option<AvailableUpdate>,
    /// A verified package and the release it belongs to.
    ready: Option<(AvailableUpdate, PathBuf)>,
}

impl UpdateState {
    fn lock(&self) -> std::sync::MutexGuard<'_, Progress> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

fn nothing_to_install() -> AppErrorDto {
    AppErrorDto::new(
        ErrorCode::UpdateFailed,
        "There is no update ready. Check for updates again.",
        None,
    )
}

fn describe(e: &UpdaterError) -> AppErrorDto {
    let detail = Some(e.to_string());
    let (code, message) = match e {
        UpdaterError::Minisign(_)
        | UpdaterError::Base64(_)
        | UpdaterError::SignatureUtf8(_)
        | UpdaterError::SignedVersionMismatch { .. }
        | UpdaterError::MissingSignedVersion => (
            ErrorCode::ChecksumMismatch,
            "The update could not be verified, so it was not installed. Your current version still works.",
        ),
        UpdaterError::TargetNotFound(_) | UpdaterError::TargetsNotFound(_) => (
            ErrorCode::UpdateFailed,
            "This release has no package for your computer. Your current version still works.",
        ),
        UpdaterError::AuthenticationFailed
        | UpdaterError::PackageInstallFailed
        | UpdaterError::DebInstallFailed => (
            ErrorCode::UpdateFailed,
            "The update was not installed because permission was not given. Your current version still works.",
        ),
        UpdaterError::Io(io) if io.kind() == std::io::ErrorKind::PermissionDenied => (
            ErrorCode::OutputNotWritable,
            "The app is in a folder it cannot change. Move it to a folder you own, or download the new version by hand.",
        ),
        _ => (
            ErrorCode::UpdateFailed,
            "The update could not be installed. Try again, or download the new version by hand.",
        ),
    };
    AppErrorDto::new(code, message, detail)
}

/// Turn a found release into an installable update for this computer. No request is made, and
/// the signature must name the announced version, so an old release cannot pose as a new one.
fn restore<R: Runtime>(
    app: &AppHandle<R>,
    found: &AvailableUpdate,
    executable: Option<&Path>,
    before_exit: impl Fn() + Send + Sync + 'static,
) -> Result<Update, UpdaterError> {
    let handle = app.clone();
    let mut builder = app
        .updater_builder()
        .endpoints(vec![MANIFEST_URL.parse()?])?
        // Windows only: the installer replaces the running program, so the plugin exits the
        // app right after starting it.
        .on_before_exit(move || {
            before_exit();
            handle.cleanup_before_exit();
        });
    if let Some(exe) = executable {
        builder = builder.executable_path(exe);
    }
    builder
        .build()?
        .restore_update(found.raw.clone())?
        .ok_or(UpdaterError::ReleaseNotFound)
}

fn read_package(path: &Path) -> Res<Vec<u8>> {
    std::fs::read(path).map_err(|e| {
        AppErrorDto::new(
            ErrorCode::UpdateFailed,
            "The downloaded update is missing. Download it again.",
            Some(e.to_string()),
        )
    })
}

#[tauri::command]
pub async fn update_info(state: State<'_, AppState>, app: AppHandle) -> Res<UpdateInfoDto> {
    Ok(UpdateInfoDto {
        current_version: app.package_info().version.to_string(),
        auto_check: state.0.update_auto_check()?,
        can_install: tauri::utils::platform::bundle_type().is_some(),
        releases_url: RELEASES_URL.into(),
    })
}

#[tauri::command]
pub async fn set_update_auto_check(state: State<'_, AppState>, on: bool) -> Res<()> {
    state.0.set_update_auto_check(on)
}

#[tauri::command]
pub async fn check_for_update(
    state: State<'_, AppState>,
    updates: State<'_, UpdateState>,
) -> Res<Option<UpdateDto>> {
    let found = blocking(&state, AppService::check_for_update).await?;
    let dto = found.as_ref().map(UpdateDto::from);
    updates.lock().found = found;
    Ok(dto)
}

/// Download and verify the package. Conversions keep running.
#[tauri::command]
pub async fn download_update(
    state: State<'_, AppState>,
    updates: State<'_, UpdateState>,
    app: AppHandle,
) -> Res<()> {
    let found = updates
        .lock()
        .found
        .clone()
        .ok_or_else(nothing_to_install)?;
    updates.lock().ready = None;
    let update = restore(&app, &found, None, || {}).map_err(|e| describe(&e))?;
    let path = blocking(&state, move |s| {
        let path = s.download_update(update.download_url.as_str())?;
        update.verify(&read_package(&path)?).map_err(|e| {
            s.clear_update_download();
            describe(&e)
        })?;
        Ok(path)
    })
    .await?;
    updates.lock().ready = Some((found, path));
    Ok(())
}

/// Install the downloaded package and restart. A running conversion is only interrupted when
/// `stop_conversion` says the user agreed; it can be resumed from the queue afterwards.
#[tauri::command]
pub async fn install_update(
    state: State<'_, AppState>,
    updates: State<'_, UpdateState>,
    app: AppHandle,
    stop_conversion: bool,
) -> Res<()> {
    let (found, path) = updates
        .lock()
        .ready
        .clone()
        .ok_or_else(nothing_to_install)?;
    let service: Arc<AppService> = state.0.clone();
    let update =
        restore(&app, &found, None, move || service.shutdown()).map_err(|e| describe(&e))?;
    blocking(&state, move |s| {
        if s.is_converting() && !stop_conversion {
            return Err(AppErrorDto::new(
                ErrorCode::JobInvalidState,
                "A book is being converted. Wait for it to finish, or stop it to update now.",
                None,
            ));
        }
        // On Windows this call does not return: the app exits and the installer starts it again.
        update
            .install(read_package(&path)?)
            .map_err(|e| describe(&e))?;
        s.clear_update_download();
        s.shutdown();
        Ok(())
    })
    .await?;
    app.request_restart();
    Ok(())
}

// Linux only: elsewhere `install` starts a real installer and exits the test process.
#[cfg(all(test, target_os = "linux"))]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};

    const PACKAGE: &[u8] = include_bytes!("../fixtures/update/package");
    /// Signs `PACKAGE` as version 9.0.0 with a throwaway key.
    const SIGNATURE: &str = include_str!("../fixtures/update/package.sig");
    const TEST_KEY: &str = include_str!("../fixtures/update/test.pub");

    fn app(pubkey: &str) -> tauri::App<MockRuntime> {
        let mut ctx = mock_context(noop_assets());
        ctx.config_mut().plugins.0.insert(
            "updater".into(),
            serde_json::json!({ "pubkey": pubkey.trim(), "requireSignedVersion": true }),
        );
        ctx.package_info_mut().version = "1.0.0".parse().expect("version");
        mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(ctx)
            .expect("app")
    }

    fn release(version: &str) -> AvailableUpdate {
        AvailableUpdate {
            version: version.parse().expect("version"),
            notes: None,
            published: None,
            platforms: vec![],
            raw: serde_json::json!({
                "version": version,
                "platforms": { format!("linux-{}", std::env::consts::ARCH): {
                    "url": "https://example.com/app.AppImage",
                    "signature": SIGNATURE.trim(),
                }},
            }),
        }
    }

    #[test]
    fn a_signed_package_replaces_the_app() {
        let app = app(TEST_KEY);
        let dir = tempfile::tempdir().expect("dir");
        let exe = dir.path().join("app.AppImage");
        std::fs::write(&exe, b"old version").expect("write");
        let u = restore(app.handle(), &release("9.0.0"), Some(&exe), || {}).expect("restore");
        u.install(PACKAGE).expect("install");
        assert_eq!(std::fs::read(&exe).expect("read"), PACKAGE);
    }

    #[test]
    fn a_changed_package_is_refused_and_the_app_is_untouched() {
        let app = app(TEST_KEY);
        let dir = tempfile::tempdir().expect("dir");
        let exe = dir.path().join("app.AppImage");
        std::fs::write(&exe, b"old version").expect("write");
        let u = restore(app.handle(), &release("9.0.0"), Some(&exe), || {}).expect("restore");
        let mut bad = PACKAGE.to_vec();
        bad[10] ^= 1;
        let e = describe(&u.install(&bad).expect_err("refused"));
        assert_eq!(e.code, "CHECKSUM_MISMATCH");
        assert_eq!(std::fs::read(&exe).expect("read"), b"old version");
    }

    #[test]
    fn an_older_package_cannot_pose_as_a_newer_version() {
        let app = app(TEST_KEY);
        let u = restore(app.handle(), &release("9.9.9"), None, || {}).expect("restore");
        let e = u.verify(PACKAGE).expect_err("refused");
        assert!(
            matches!(e, UpdaterError::SignedVersionMismatch { .. }),
            "{e}"
        );
    }

    #[test]
    fn a_package_signed_with_another_key_is_refused() {
        // The app's real key, as shipped.
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("conf");
        let key = conf["plugins"]["updater"]["pubkey"].as_str().expect("key");
        assert_eq!(conf["plugins"]["updater"]["requireSignedVersion"], true);
        let app = app(key);
        let u = restore(app.handle(), &release("9.0.0"), None, || {}).expect("restore");
        assert_eq!(
            describe(&u.verify(PACKAGE).expect_err("refused")).code,
            "CHECKSUM_MISMATCH"
        );
    }

    #[test]
    fn a_release_that_is_not_newer_or_not_for_this_computer_is_refused() {
        let app = app(TEST_KEY);
        assert!(restore(app.handle(), &release("1.0.0"), None, || {}).is_err());
        let mut other = release("9.0.0");
        other.raw["platforms"] = serde_json::json!({});
        let e = restore(app.handle(), &other, None, || {})
            .err()
            .expect("no package");
        assert!(
            describe(&e)
                .message
                .contains("no package for your computer")
        );
    }
}
