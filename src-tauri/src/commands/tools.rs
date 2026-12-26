//! yt-dlp and ffmpeg: what is installed, newer releases, and installing them.
//! Also whether a newer Syphra has been published.

use syphra_core::{
    AppUpdate, DependencyReport, ErrorCode, InstallProgress, InstalledTool, SyphraError, Tool,
    ToolUpdate, app_update, updater,
};
use tauri::{State, ipc::Channel};

use super::CmdResult;
use crate::state::AppState;

#[tauri::command]
pub async fn check_dependencies(state: State<'_, AppState>) -> CmdResult<DependencyReport> {
    Ok(state.tools.refresh().await)
}

/// Compare the tools with their latest releases (cached for an hour unless `force`).
#[tauri::command]
pub async fn check_tool_updates(
    state: State<'_, AppState>,
    force: bool,
) -> CmdResult<Vec<ToolUpdate>> {
    if !force && let Some(cached) = state.cached_updates() {
        return Ok(cached);
    }
    let report = state.tools.report().await;
    let client = state.http_client().await?;
    let updates = updater::check_updates(&client, &report).await;
    state.remember_updates(&updates);
    Ok(updates)
}

/// Whether GitHub has a newer Syphra than this one (cached for an hour unless
/// `force`). Nothing is downloaded: the user gets it from the release page.
#[tauri::command]
pub async fn check_app_update(
    state: State<'_, AppState>,
    force: bool,
) -> CmdResult<Option<AppUpdate>> {
    if !force && let Some(cached) = state.cached_app_update() {
        return Ok(cached);
    }
    let client = state.http_client().await?;
    let update = app_update::check(&client, env!("CARGO_PKG_VERSION")).await?;
    if let Some(found) = &update {
        tracing::info!(version = %found.version, "a newer Syphra is available");
    }
    state.remember_app_update(update.clone());
    Ok(update)
}

/// Download, verify and install the latest `tool`. Refused while downloads or
/// lookups are using the tools (Windows can't replace a running program).
#[tauri::command]
pub async fn install_tool(
    state: State<'_, AppState>,
    tool: Tool,
    on_progress: Channel<InstallProgress>,
) -> CmdResult<InstalledTool> {
    let Some(install) = state.begin_install() else {
        return Err(SyphraError::new(
            ErrorCode::Busy,
            "another tool is being installed",
        ));
    };
    let result = async {
        let Some(_exclusive) = state.tools.try_exclusive() else {
            return Err(SyphraError::new(
                ErrorCode::Busy,
                "the tools are in use by a download or a lookup",
            ));
        };
        let client = state.http_client().await?;
        let send = move |p: InstallProgress| {
            let _ = on_progress.send(p);
        };
        updater::install(&client, state.tools.bin_dir(), tool, &send, &install.cancel).await
    }
    .await;
    drop(install);
    state.tools.refresh().await;
    result
}

#[tauri::command]
pub async fn cancel_install(state: State<'_, AppState>) -> CmdResult<bool> {
    Ok(state.cancel_install())
}
