//! yt-dlp and ffmpeg: what is installed, newer releases, and installing them.
//! Also whether a newer Syphra has been published, and installing it.

use syphra_core::{
    AppUpdate, DependencyReport, ErrorCode, InstallProgress, InstalledTool, SyphraError, Tool,
    ToolUpdate, app_update, updater,
};
use tauri::{AppHandle, State, ipc::Channel};

use super::CmdResult;
use crate::{state::AppState, update};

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
/// `force`), and whether this copy can install it itself. Nothing is downloaded.
#[tauri::command]
pub async fn check_app_update(
    state: State<'_, AppState>,
    force: bool,
) -> CmdResult<Option<AppUpdate>> {
    if !force && let Some(cached) = state.cached_app_update() {
        return Ok(cached);
    }
    let client = state.http_client().await?;
    let update = app_update::check(&client, env!("CARGO_PKG_VERSION"))
        .await?
        .map(|found| AppUpdate {
            installable: update::can_install(),
            ..found
        });
    if let Some(found) = &update {
        tracing::info!(version = %found.version, "a newer Syphra is available");
    }
    state.remember_app_update(update.clone());
    Ok(update)
}

/// Download the newer Syphra, check its signature and install it, then open the
/// new version. Progress goes to `on_progress`. On Windows a successful install
/// ends the process inside this call; elsewhere it returns as Syphra restarts.
#[tauri::command]
pub async fn install_app_update(
    app: AppHandle,
    state: State<'_, AppState>,
    on_progress: Channel<InstallProgress>,
) -> CmdResult<()> {
    if !update::can_install() {
        return Err(SyphraError::new(
            ErrorCode::UnsupportedPlatform,
            "this copy of Syphra can't install updates itself",
        ));
    }
    let Some(run) = state.begin_self_update() else {
        return Err(SyphraError::new(
            ErrorCode::Busy,
            "Syphra is already being updated",
        ));
    };
    let proxy = state.network().await.proxy_url().map(str::to_owned);
    let send = move |p: InstallProgress| {
        let _ = on_progress.send(p);
    };
    let fetch = async {
        let found = update::find(&app, proxy.as_deref()).await?;
        tracing::info!(version = %found.version, "downloading the update");
        let bytes = update::download(&found, &send).await?;
        Ok::<_, SyphraError>((found, bytes))
    };
    let (found, bytes) = tokio::select! {
        fetched = fetch => fetched?,
        () = run.cancel.cancelled() => {
            return Err(SyphraError::new(ErrorCode::Cancelled, "the update was cancelled"));
        }
    };
    // Past this point it can't be cancelled: the installer is about to run.
    send(InstallProgress::Installing);
    update::install(&app, found, bytes).await
}

#[tauri::command]
pub async fn cancel_app_update(state: State<'_, AppState>) -> CmdResult<bool> {
    Ok(state.cancel_self_update())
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
