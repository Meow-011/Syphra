//! The queue and the history.

use syphra_core::{
    DownloadRequest, ErrorCode, JobPage, JobQuery, JobUpdate, JobView, SyphraError,
    url::normalize_url, ytdlp::metadata::MAX_PLAYLIST_ENTRIES,
};
use tauri::{State, ipc::Channel};

use super::{CmdResult, internal, open_in_browser};
use crate::state::AppState;

/// The most links one repeat check may send. The UI sends two: the one entered
/// and the one the site reports.
const MAX_LOOKUP_URLS: usize = 4;

/// Live job updates go to `channel` (one per window; a reload replaces it).
#[tauri::command]
pub async fn subscribe_jobs(
    state: State<'_, AppState>,
    channel: Channel<JobUpdate>,
) -> CmdResult<()> {
    state.subscribe(channel);
    Ok(())
}

#[tauri::command]
pub async fn list_jobs(state: State<'_, AppState>, query: JobQuery) -> CmdResult<JobPage> {
    state.manager.list(&query)
}

/// Add downloads to the queue (one video, or the chosen entries of a playlist).
#[tauri::command]
pub async fn enqueue_downloads(
    state: State<'_, AppState>,
    requests: Vec<DownloadRequest>,
) -> CmdResult<Vec<String>> {
    if requests.is_empty() || requests.len() > MAX_PLAYLIST_ENTRIES {
        return Err(SyphraError::invalid_options(format!(
            "between 1 and {MAX_PLAYLIST_ENTRIES} downloads can be added at once"
        )));
    }
    let jobs = requests
        .into_iter()
        .map(|r| r.into_new_job(|id, url| state.cached_probe(id, url)))
        .collect();
    let records = state.manager.enqueue(jobs)?;
    Ok(records.into_iter().map(|r| r.id).collect())
}

/// Earlier downloads of a link (the one entered, and the one the site reports),
/// newest first, so the UI can mention a repeat before it is queued.
#[tauri::command]
pub async fn previous_downloads(
    state: State<'_, AppState>,
    urls: Vec<String>,
) -> CmdResult<Vec<JobView>> {
    if urls.len() > MAX_LOOKUP_URLS {
        return Err(SyphraError::invalid_options("too many links"));
    }
    state.manager.find_by_url(&urls)
}

#[tauri::command]
pub async fn pause_job(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.manager.pause(&id)
}

/// End a live recording and save what it holds.
#[tauri::command]
pub async fn stop_recording(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.manager.stop_recording(&id)
}

#[tauri::command]
pub async fn resume_job(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.manager.resume(&id)
}

#[tauri::command]
pub async fn cancel_job(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.manager.cancel(&id).await
}

#[tauri::command]
pub async fn retry_job(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.manager.retry(&id)
}

/// Queue every failed download again; returns how many.
#[tauri::command]
pub async fn retry_failed(state: State<'_, AppState>) -> CmdResult<usize> {
    state.manager.retry_failed()
}

/// Make a waiting download the next one to start.
#[tauri::command]
pub async fn move_job_to_front(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.manager.move_to_front(&id)
}

/// Delete from the history; returns the ids actually removed.
#[tauri::command]
pub async fn remove_jobs(state: State<'_, AppState>, ids: Vec<String>) -> CmdResult<Vec<String>> {
    state.manager.remove(&ids).await
}

/// Put back downloads removed in the last few minutes ("Undo"); returns their ids.
#[tauri::command]
pub async fn undo_remove(state: State<'_, AppState>, ids: Vec<String>) -> CmdResult<Vec<String>> {
    state.manager.restore_removed(&ids)
}

/// Put a download's link on the clipboard. Only that text is written.
#[tauri::command]
pub async fn copy_job_link(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let url = state.manager.get(&id)?.url;
    tauri::async_runtime::spawn_blocking(move || arboard::Clipboard::new()?.set_text(url))
        .await
        .map_err(internal)?
        .map_err(|e| SyphraError::new(ErrorCode::Unknown, format!("couldn't copy the link: {e}")))
}

/// Open a download's web page in the default browser. Only the link recorded for
/// that download, and only if it is a web address.
#[tauri::command]
pub async fn open_job_page(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let url = normalize_url(&state.manager.get(&id)?.url)?;
    open_in_browser(url.into()).await
}

#[tauri::command]
pub async fn clear_finished(state: State<'_, AppState>) -> CmdResult<Vec<String>> {
    state.manager.clear_finished().await
}

#[tauri::command]
pub async fn pause_all(state: State<'_, AppState>) -> CmdResult<()> {
    state.manager.pause_all()
}

#[tauri::command]
pub async fn resume_all(state: State<'_, AppState>) -> CmdResult<()> {
    state.manager.resume_all()
}
