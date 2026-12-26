//! Commands the UI invokes. Every one is `async`, so none of them runs on the UI
//! thread; downloads continue on background tasks after `start_download` returns.

use std::path::{Path, PathBuf};

use syphra_core::{
    DependencyReport, DownloadRequest, ErrorCode, FetchResponse, JobEvent, JobSpec, ProbeResult,
    ProgressSnapshot, SyphraError, job, url::normalize_url, ytdlp,
};
use tauri::{AppHandle, Manager, State, WebviewWindow, ipc::Channel};
use tauri_plugin_dialog::DialogExt;
use tokio_util::sync::CancellationToken;

use crate::state::AppState;

type CmdResult<T> = Result<T, SyphraError>;

#[tauri::command]
pub async fn check_dependencies(state: State<'_, AppState>) -> CmdResult<DependencyReport> {
    Ok(state.refresh_tools().await)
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

#[tauri::command]
pub async fn fetch_info(state: State<'_, AppState>, url: String) -> CmdResult<FetchResponse> {
    let url = normalize_url(&url)?;
    let tools = state.toolchain().await?;
    let probe = ytdlp::probe(&tools, &url).await?;
    // Only single videos can be downloaded for now. Their JSON is kept so the
    // download can skip a second extraction (faster, fewer requests to the site).
    let probe_id = match &probe.result {
        ProbeResult::Video(video) if !video.is_live_like() => {
            // The UI downloads `webpage_url`; normalize it the way start_download will.
            let canonical = normalize_url(&video.webpage_url)
                .map(String::from)
                .unwrap_or_else(|_| video.webpage_url.clone());
            Some(state.remember_probe([url.as_str(), &canonical], probe.raw_json))
        }
        _ => None,
    };
    Ok(FetchResponse {
        probe_id,
        result: probe.result,
    })
}

/// Queue a download; progress and the final result arrive on `on_event`.
#[tauri::command]
pub async fn start_download(
    app: AppHandle,
    state: State<'_, AppState>,
    request: DownloadRequest,
    on_event: Channel<JobEvent>,
) -> CmdResult<String> {
    let url = normalize_url(&request.url)?;
    let dest = PathBuf::from(request.dest_dir.trim());
    if !dest.is_absolute() {
        return Err(SyphraError::new(
            ErrorCode::FileSystem,
            "choose a destination folder first",
        ));
    }
    let tools = state.toolchain().await?;
    if tools.ffmpeg_dir.is_none() {
        // Every preset merges, extracts or converts with ffmpeg.
        return Err(SyphraError::new(
            ErrorCode::FfmpegMissing,
            "ffmpeg was not found",
        ));
    }
    let info_json = request
        .probe_id
        .as_deref()
        .and_then(|id| state.cached_probe(id, url.as_str()));

    let job_id = job::new_job_id();
    let cancel = CancellationToken::new();
    // Registered before the job creates its folder, so the startup sweep skips it.
    state.register_job(&job_id, cancel.clone());

    let worker = {
        let (app, job_id, channel) = (app.clone(), job_id.clone(), on_event.clone());
        tauri::async_runtime::spawn(async move {
            let state = app.state::<AppState>();
            let emit = move |event: JobEvent| {
                // Fails only if the window is gone; nothing left to tell then.
                let _ = channel.send(event);
            };
            let _slot = match state.slots.clone().try_acquire_owned() {
                Ok(slot) => slot,
                Err(_) => {
                    emit(JobEvent::Progress(ProgressSnapshot::queued()));
                    tokio::select! {
                        slot = state.slots.clone().acquire_owned() => {
                            slot.expect("download slots are never closed")
                        }
                        () = cancel.cancelled() => {
                            emit(JobEvent::Cancelled);
                            return;
                        }
                    }
                }
            };
            let spec = JobSpec {
                job_id: &job_id,
                url: url.as_str(),
                preset: request.preset,
                dest_dir: &dest,
                info_json: info_json.as_deref(),
            };
            job::run_download(&tools, &state.jobs_dir, spec, cancel, &emit).await;
        })
    };

    // If the job task ever panics, say so instead of leaving the UI waiting.
    {
        let job_id = job_id.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = worker.await {
                tracing::error!(job = %job_id, error = %e, "download task crashed");
                let _ = on_event.send(JobEvent::Failed(SyphraError::new(
                    ErrorCode::Unknown,
                    "the download stopped unexpectedly",
                )));
            }
            app.state::<AppState>().finish_job(&job_id);
        });
    }
    Ok(job_id)
}

#[tauri::command]
pub async fn cancel_download(state: State<'_, AppState>, job_id: String) -> CmdResult<bool> {
    Ok(state.cancel_job(&job_id))
}

/// Native folder picker, shown from Rust so the webview needs no dialog permission.
#[tauri::command]
pub async fn pick_folder(
    window: WebviewWindow,
    current: Option<String>,
) -> CmdResult<Option<String>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut dialog = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("เลือกโฟลเดอร์สำหรับบันทึกไฟล์");
    if let Some(dir) = current.as_deref().map(Path::new).filter(|p| p.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    dialog.pick_folder(move |picked| {
        let _ = tx.send(picked);
    });
    let picked = rx.await.ok().flatten().and_then(|p| p.into_path().ok());
    Ok(picked.map(|p| p.display().to_string()))
}

/// Show a finished file selected in the file manager. Never opens or runs it.
#[tauri::command]
pub async fn reveal_path(path: String) -> CmdResult<()> {
    let path = PathBuf::from(path);
    if !path.exists() {
        return Err(SyphraError::new(
            ErrorCode::FileSystem,
            "the file no longer exists",
        ));
    }
    run_blocking(move || tauri_plugin_opener::reveal_item_in_dir(&path)).await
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

/// Shell calls can block (and initialise COM on Windows): keep them off async workers.
async fn run_blocking<F>(f: F) -> CmdResult<()>
where
    F: FnOnce() -> Result<(), tauri_plugin_opener::Error> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| SyphraError::new(ErrorCode::Unknown, e.to_string()))?
        .map_err(|e| SyphraError::new(ErrorCode::FileSystem, e.to_string()))
}
