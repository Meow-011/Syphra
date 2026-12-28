//! Settings and facts about the app.

use syphra_core::{AppInfo, ErrorCode, PasswordPlace, Settings, SyphraError};
use tauri::{AppHandle, Manager, State, WebviewWindow};

use super::CmdResult;
use crate::state::AppState;

/// The settings, once a proxy password in them has moved to the credential store.
#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> CmdResult<Settings> {
    state.proxy_ready().await;
    Ok(state.settings())
}

/// Save the settings. A new zoom is applied to the window right away.
#[tauri::command]
pub async fn save_settings(
    window: WebviewWindow,
    state: State<'_, AppState>,
    settings: Settings,
) -> CmdResult<Settings> {
    let (saved, previous) = state.save_settings(settings).await?;
    if saved.zoom != previous.zoom
        && let Err(e) = window.set_zoom(saved.zoom)
    {
        tracing::warn!(error = %e, "could not zoom the page");
    }
    Ok(saved)
}

/// Where the proxy's password is kept, if it has one.
#[tauri::command]
pub async fn proxy_password_place(state: State<'_, AppState>) -> CmdResult<PasswordPlace> {
    Ok(state.proxy_password_place().await)
}

/// Remove the proxy's password. Returns the settings, whose proxy address may have
/// held it.
#[tauri::command]
pub async fn forget_proxy_password(state: State<'_, AppState>) -> CmdResult<Settings> {
    state.forget_proxy_password().await
}

#[tauri::command]
pub async fn app_info(state: State<'_, AppState>) -> CmdResult<AppInfo> {
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        data_dir: state.data_dir.display().to_string(),
        log_dir: state.log_dir.display().to_string(),
        bin_dir: state.tools.bin_dir().display().to_string(),
        os: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
        history_problem: state.history_problem.clone(),
    })
}

#[tauri::command]
pub async fn default_download_dir(app: AppHandle) -> CmdResult<String> {
    let dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().home_dir())
        .map_err(|e| SyphraError::new(ErrorCode::FileSystem, format!("no download folder: {e}")))?;
    Ok(dir.display().to_string())
}
