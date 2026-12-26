//! Settings and facts about the app.

use syphra_core::{AppInfo, ErrorCode, Settings, SyphraError};
use tauri::{AppHandle, Manager, State, WebviewWindow};

use super::CmdResult;
use crate::state::AppState;

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> CmdResult<Settings> {
    Ok(state.settings())
}

/// Save the settings. A new zoom is applied to the window right away.
#[tauri::command]
pub async fn save_settings(
    window: WebviewWindow,
    state: State<'_, AppState>,
    settings: Settings,
) -> CmdResult<Settings> {
    let (saved, previous) = state.save_settings(settings)?;
    if saved.zoom != previous.zoom
        && let Err(e) = window.set_zoom(saved.zoom)
    {
        tracing::warn!(error = %e, "could not zoom the page");
    }
    Ok(saved)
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
