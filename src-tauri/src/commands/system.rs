//! Native dialogs, the file manager, the default player and the browser.

use std::path::{Path, PathBuf};

use syphra_core::{ErrorCode, JobStatus, SyphraError, fsutil};
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FilePath};

use super::{CmdResult, open_in_browser, run_blocking};
use crate::state::AppState;

/// The author's GitHub page. Like a download's own page, it opens in the browser.
const GITHUB_PAGE: &str = "https://github.com/Meow-011";

/// Show a native picker and wait for the choice. `show` opens it, handing the
/// choice to the callback it is given.
async fn pick(show: impl FnOnce(Box<dyn FnOnce(Option<FilePath>) + Send>)) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    show(Box::new(move |picked| {
        let _ = tx.send(picked);
    }));
    let picked = rx.await.ok().flatten().and_then(|p| p.into_path().ok());
    picked.map(|p| p.display().to_string())
}

fn missing_file() -> SyphraError {
    SyphraError::new(ErrorCode::FileSystem, "the file no longer exists")
}

/// Native folder picker, shown from Rust so the webview needs no dialog permission.
#[tauri::command]
pub async fn pick_folder(
    window: WebviewWindow,
    current: Option<String>,
) -> CmdResult<Option<String>> {
    let mut dialog = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose a download folder");
    if let Some(dir) = current.as_deref().map(Path::new).filter(|p| p.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    Ok(pick(|done| dialog.pick_folder(done)).await)
}

/// Pick a cookies.txt file (Netscape format) exported by the user.
#[tauri::command]
pub async fn pick_cookie_file(window: WebviewWindow) -> CmdResult<Option<String>> {
    let dialog = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose a cookies.txt file")
        .add_filter("cookies.txt", &["txt"]);
    Ok(pick(|done| dialog.pick_file(done)).await)
}

/// Show a finished file selected in the file manager. Never opens or runs it.
#[tauri::command]
pub async fn reveal_path(path: String) -> CmdResult<()> {
    let path = PathBuf::from(path);
    if !path.exists() {
        return Err(missing_file());
    }
    run_blocking(move || tauri_plugin_opener::reveal_item_in_dir(&path)).await
}

/// Play a finished download with the system's default player. Only the file Syphra
/// recorded for that job, and only a video or audio file: nothing else is launched.
#[tauri::command]
pub async fn open_job_file(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let job = state.manager.get(&id)?;
    let path = match (job.status, job.file_path) {
        (JobStatus::Completed, Some(path)) => PathBuf::from(path),
        _ => return Err(SyphraError::invalid_state("the download has not finished")),
    };
    if !path.is_file() {
        return Err(missing_file());
    }
    if !fsutil::is_media_file(&path) {
        return Err(SyphraError::new(
            ErrorCode::FileSystem,
            "not a video or audio file",
        ));
    }
    run_blocking(move || tauri_plugin_opener::open_path(&path, None::<&str>)).await
}

/// Open a folder in the file manager. Folders only: opening a file would launch it.
#[tauri::command]
pub async fn open_folder(path: String) -> CmdResult<()> {
    let path = PathBuf::from(path);
    if !path.is_dir() {
        return Err(SyphraError::new(
            ErrorCode::FileSystem,
            "the folder does not exist",
        ));
    }
    run_blocking(move || tauri_plugin_opener::open_path(&path, None::<&str>)).await
}

/// Open the author's GitHub page in the default browser. The address is fixed
/// here, so the page can't ask Syphra to open any other.
#[tauri::command]
pub async fn open_github() -> CmdResult<()> {
    open_in_browser(GITHUB_PAGE.to_owned()).await
}
