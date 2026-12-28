//! Syphra's own updates.
//!
//! GitHub's latest release says whether a newer Syphra is out
//! (`syphra_core::app_update`); this module installs it, and only when the user
//! chooses Update. Each release has a `latest.json` naming a signed update file
//! for every kind of install: the .exe and .msi installers on Windows, the app on
//! macOS, and the AppImage, .deb and .rpm on Linux. The file is downloaded and
//! checked against the public key in tauri.conf.json before anything runs, and it
//! must be signed for the very version announced, so an old release can't be
//! passed off as a new one. Windows' installer then replaces Syphra and opens it
//! again; elsewhere the files are replaced and Syphra restarts.

use std::{
    ffi::OsStr,
    path::Path,
    time::{Duration, Instant},
};

use syphra_core::{ErrorCode, InstallProgress, SyphraError};
use tauri::{
    AppHandle, Url,
    utils::{config::BundleType, platform::bundle_type},
};
use tauri_plugin_updater::{Error as UpdaterError, Update, UpdaterExt};

/// Connecting, and each wait for more data, give up after these. The download
/// as a whole has no limit, so a slow connection can take its time.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const READ_TIMEOUT: Duration = Duration::from_secs(60);
/// How often the window hears how far the download has got.
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

/// Whether this copy was installed from a package that releases have an update
/// file for. Builds from source get new versions from the release page.
pub fn can_install() -> bool {
    match bundle_type() {
        Some(
            BundleType::Nsis
            | BundleType::Msi
            | BundleType::AppImage
            | BundleType::Deb
            | BundleType::Rpm,
        ) => true,
        // Tauri says App for every macOS build, one run from source included.
        Some(BundleType::App) => std::env::current_exe().is_ok_and(|exe| in_app_bundle(&exe)),
        _ => false,
    }
}

/// A program inside an app bundle: `…/Syphra.app/Contents/MacOS/syphra`.
fn in_app_bundle(exe: &Path) -> bool {
    let mut dirs = exe.ancestors().skip(1);
    let (Some(macos), Some(contents), Some(app)) = (dirs.next(), dirs.next(), dirs.next()) else {
        return false;
    };
    macos.file_name() == Some(OsStr::new("MacOS"))
        && contents.file_name() == Some(OsStr::new("Contents"))
        && app.extension() == Some(OsStr::new("app"))
}

/// The newer version's update file for this kind of install, from the latest
/// release's `latest.json`. `proxy` is the user's proxy with its password: it is
/// handed to the HTTP client only, never logged.
pub async fn find(app: &AppHandle, proxy: Option<&str>) -> Result<Update, SyphraError> {
    let mut builder = app.updater_builder().configure_client(|client| {
        client
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
    });
    if let Some(proxy) = proxy {
        let proxy = Url::parse(proxy)
            .map_err(|e| SyphraError::invalid_options(format!("invalid proxy: {e}")))?;
        builder = builder.proxy(proxy);
    }
    // Windows only: runs just before the installer starts and Syphra exits, so
    // downloads pause as on any other exit. The window stays and the log keeps
    // going until the process ends, in case the installer doesn't start.
    let handle = app.clone();
    builder = builder.on_before_exit(move || {
        tracing::info!("update checked, closing for the installer");
        crate::ready_for_installer(&handle);
    });
    let updater = builder.build().map_err(updater_error)?;
    updater
        .check()
        .await
        .map_err(updater_error)?
        .ok_or_else(|| {
            SyphraError::new(
                ErrorCode::UnsupportedPlatform,
                "the latest release's latest.json doesn't offer a newer version",
            )
        })
}

/// Download the update file, telling `on_progress` how far it has got. The file
/// has passed the signature check when this returns.
pub async fn download(
    update: &Update,
    on_progress: &(dyn Fn(InstallProgress) + Send + Sync),
) -> Result<Vec<u8>, SyphraError> {
    let mut received = 0u64;
    let mut told = Instant::now();
    update
        .download(
            |chunk, total| {
                received += chunk as u64;
                let done = total.is_some_and(|t| received >= t);
                if done || told.elapsed() >= PROGRESS_EVERY {
                    told = Instant::now();
                    on_progress(InstallProgress::Downloading {
                        received: received as f64,
                        total: total.map(|t| t as f64),
                    });
                }
            },
            || on_progress(InstallProgress::Verifying),
        )
        .await
        .map_err(updater_error)
}

/// Install the downloaded update, then open the new version. On Windows the
/// installer takes over and the process ends inside this call. Elsewhere the
/// files are replaced and Syphra restarts, pausing downloads on the way out.
pub async fn install(app: &AppHandle, update: Update, bytes: Vec<u8>) -> Result<(), SyphraError> {
    // Linux packages wait for the system's password prompt: off the async threads.
    let installed = tauri::async_runtime::spawn_blocking(move || update.install(bytes))
        .await
        .map_err(|e| SyphraError::new(ErrorCode::Unknown, format!("the install stopped: {e}")))
        .and_then(|result| result.map_err(updater_error));
    if installed.is_err() {
        // On Windows the downloads were paused for an installer that didn't start.
        crate::exit_called_off(app);
    }
    installed?;
    tracing::info!("update installed, restarting");
    app.request_restart();
    Ok(())
}

/// The updater's error as one the window can explain.
fn updater_error(e: UpdaterError) -> SyphraError {
    use UpdaterError as E;
    let code = match &e {
        E::Reqwest(err) if err.is_timeout() => ErrorCode::Timeout,
        E::Reqwest(_) | E::Network(_) => ErrorCode::Network,
        // No latest.json, or none of its files is for this kind of install.
        E::ReleaseNotFound
        | E::TargetNotFound(_)
        | E::TargetsNotFound(_)
        | E::UnsupportedOs
        | E::UnsupportedArch => ErrorCode::UnsupportedPlatform,
        E::Minisign(_)
        | E::Base64(_)
        | E::SignatureUtf8(_)
        | E::SignedVersionMismatch { .. }
        | E::MissingSignedVersion => ErrorCode::ChecksumMismatch,
        E::Io(_)
        | E::TempDirNotFound
        | E::TempDirNotOnSameMountPoint
        | E::PreviousAppNotRestored(_) => ErrorCode::FileSystem,
        // Linux: the password prompt for installing the package was dismissed.
        E::AuthenticationFailed => ErrorCode::Cancelled,
        _ => ErrorCode::Unknown,
    };
    tracing::warn!(error = %e, "updating Syphra failed");
    SyphraError::new(code, format!("updating Syphra failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_program_inside_an_app_bundle_counts() {
        assert!(in_app_bundle(Path::new(
            "/Applications/Syphra.app/Contents/MacOS/syphra"
        )));
        assert!(!in_app_bundle(Path::new(
            "/Users/me/Syphra/target/release/syphra"
        )));
        assert!(!in_app_bundle(Path::new("/Contents/MacOS/syphra")));
        assert!(!in_app_bundle(Path::new("syphra")));
    }
}
