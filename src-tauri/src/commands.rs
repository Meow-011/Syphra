//! Commands the UI invokes. Every one is `async`, so none of them runs on the UI
//! thread; downloads run on background tasks owned by the job manager.

use std::path::{Path, PathBuf};

use syphra_core::{
    AppInfo, ChannelDetails, DependencyReport, DownloadRequest, ErrorCode, FetchResponse,
    InstallProgress, InstalledTool, JobPage, JobQuery, JobRecord, JobStatus, JobUpdate, JobView,
    NewJob, ProbeResult, Settings, SyphraError, Tool, ToolUpdate, fsutil, job, updater,
    url::{find_links, normalize_url},
    ytdlp,
    ytdlp::metadata::MAX_PLAYLIST_ENTRIES,
};
use tauri::{AppHandle, Manager, State, WebviewWindow, ipc::Channel};
use tauri_plugin_dialog::DialogExt;

use crate::state::AppState;

type CmdResult<T> = Result<T, SyphraError>;

// ---- settings and app info ----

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

// ---- tools ----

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
    let client = updater::http_client(state.network().proxy_url())?;
    let updates = updater::check_updates(&client, &report).await;
    state.remember_updates(&updates);
    Ok(updates)
}

/// Download, verify and install the latest `tool`. Refused while downloads or
/// lookups are using the tools (Windows can't replace a running program).
#[tauri::command]
pub async fn install_tool(
    state: State<'_, AppState>,
    tool: Tool,
    on_progress: Channel<InstallProgress>,
) -> CmdResult<InstalledTool> {
    let Some(cancel) = state.begin_install() else {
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
        let client = updater::http_client(state.network().proxy_url())?;
        let send = move |p: InstallProgress| {
            let _ = on_progress.send(p);
        };
        updater::install(&client, state.tools.bin_dir(), tool, &send, &cancel).await
    }
    .await;
    state.end_install();
    state.tools.refresh().await;
    result
}

#[tauri::command]
pub async fn cancel_install(state: State<'_, AppState>) -> CmdResult<bool> {
    Ok(state.cancel_install())
}

// ---- looking up a link ----

#[tauri::command]
pub async fn fetch_info(state: State<'_, AppState>, url: String) -> CmdResult<FetchResponse> {
    let url = normalize_url(&url)?;
    let (tools, _in_use) = state.tools.acquire().await?;
    let network = state.network();
    let dir_name = format!("probe-{}", job::new_job_id());
    state.probe_started(&dir_name);
    let probe = ytdlp::probe(&tools, &url, &network, &state.jobs_dir.join(&dir_name)).await;
    state.probe_finished(&dir_name);
    let probe = probe?;
    // A single video's JSON is kept so its download can skip a second extraction
    // (faster, and fewer requests to the site).
    let probe_id = match &probe.result {
        ProbeResult::Video(video) if !video.is_live_like() => {
            // The UI downloads `webpage_url`; normalize it the way enqueue will.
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
        used_cookies: probe.used_cookies,
    })
}

/// A YouTube channel's picture and badges, which its videos' information lacks.
/// Shown when it arrives; the UI treats a failure as "no picture".
#[tauri::command]
pub async fn fetch_channel(state: State<'_, AppState>, url: String) -> CmdResult<ChannelDetails> {
    let url = normalize_url(&url)?;
    let (tools, _in_use) = state.tools.acquire().await?;
    ytdlp::channel::fetch_channel(&tools, &url, &state.network()).await
}

/// The links in pasted or dropped text.
#[tauri::command]
pub async fn extract_links(text: String) -> CmdResult<Vec<String>> {
    Ok(find_links(&text))
}

/// The links in the clipboard's text. Nothing else from the clipboard reaches the
/// page, and none of it is logged.
#[tauri::command]
pub async fn clipboard_links() -> CmdResult<Vec<String>> {
    let text = tauri::async_runtime::spawn_blocking(|| arboard::Clipboard::new()?.get_text())
        .await
        .map_err(|e| SyphraError::new(ErrorCode::Unknown, e.to_string()))?;
    Ok(match text {
        Ok(text) => find_links(&text),
        Err(e) => {
            // Empty, an image, or held by another program: no links, then.
            tracing::debug!(error = %e, "no clipboard text");
            Vec::new()
        }
    })
}

// ---- the queue ----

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
        .map(|r| {
            // A playlist position needs the playlist itself, never a saved probe.
            let probe_id = r.probe_id.as_deref().filter(|_| r.playlist_item.is_none());
            let info_json = probe_id.and_then(|id| {
                let url = normalize_url(&r.url).ok()?;
                state.cached_probe(id, url.as_str())
            });
            // A playlist's own folder inside the chosen one, with a name that is
            // safe everywhere. Created when its first download starts.
            let dest_dir = match r.subfolder.as_deref().and_then(fsutil::folder_name) {
                Some(name) => Path::new(&r.dest_dir).join(name).display().to_string(),
                None => r.dest_dir,
            };
            NewJob {
                url: r.url,
                playlist_item: r.playlist_item,
                title: r.title,
                thumbnail: r.thumbnail,
                options: r.options,
                dest_dir,
                use_cookies: r.use_cookies,
                info_json,
            }
        })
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
    if urls.len() > 4 {
        return Err(SyphraError::invalid_options("too many links"));
    }
    state.manager.find_by_url(&urls)
}

#[tauri::command]
pub async fn pause_job(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    state.manager.pause(&id)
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

fn job_record(state: &AppState, id: &str) -> CmdResult<JobRecord> {
    state
        .store
        .get_job(id)?
        .ok_or_else(|| SyphraError::new(ErrorCode::InvalidState, "no such download"))
}

/// Put a download's link on the clipboard. Only that text is written.
#[tauri::command]
pub async fn copy_job_link(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let url = job_record(&state, &id)?.url;
    tauri::async_runtime::spawn_blocking(move || arboard::Clipboard::new()?.set_text(url))
        .await
        .map_err(|e| SyphraError::new(ErrorCode::Unknown, e.to_string()))?
        .map_err(|e| SyphraError::new(ErrorCode::Unknown, format!("couldn't copy the link: {e}")))
}

/// Open a download's web page in the default browser. Only the link recorded for
/// that download, and only if it is a web address.
#[tauri::command]
pub async fn open_job_page(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let url = normalize_url(&job_record(&state, &id)?.url)?;
    run_blocking(move || tauri_plugin_opener::open_url(url.as_str(), None::<&str>))
        .await
        .map_err(|e| {
            SyphraError::new(
                ErrorCode::Unknown,
                format!("couldn't open the browser: {}", e.message),
            )
        })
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

// ---- native dialogs and the file manager ----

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
        .set_title("Choose a download folder");
    if let Some(dir) = current.as_deref().map(Path::new).filter(|p| p.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    dialog.pick_folder(move |picked| {
        let _ = tx.send(picked);
    });
    let picked = rx.await.ok().flatten().and_then(|p| p.into_path().ok());
    Ok(picked.map(|p| p.display().to_string()))
}

/// Pick a cookies.txt file (Netscape format) exported by the user.
#[tauri::command]
pub async fn pick_cookie_file(window: WebviewWindow) -> CmdResult<Option<String>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose a cookies.txt file")
        .add_filter("cookies.txt", &["txt"])
        .pick_file(move |picked| {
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

/// Play a finished download with the system's default player. Only the file Syphra
/// recorded for that job, and only a video or audio file: nothing else is launched.
#[tauri::command]
pub async fn open_job_file(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let job = job_record(&state, &id)?;
    let path = match (job.status, job.file_path) {
        (JobStatus::Completed, Some(path)) => PathBuf::from(path),
        _ => {
            return Err(SyphraError::new(
                ErrorCode::InvalidState,
                "the download has not finished",
            ));
        }
    };
    if !path.is_file() {
        return Err(SyphraError::new(
            ErrorCode::FileSystem,
            "the file no longer exists",
        ));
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

/// The author's GitHub page: the one web page Syphra opens.
const GITHUB_PAGE: &str = "https://github.com/Meow-011";

/// Open the author's GitHub page in the default browser. The address is fixed
/// here, so the page can't ask Syphra to open any other.
#[tauri::command]
pub async fn open_github() -> CmdResult<()> {
    run_blocking(|| tauri_plugin_opener::open_url(GITHUB_PAGE, None::<&str>))
        .await
        .map_err(|e| {
            SyphraError::new(
                ErrorCode::Unknown,
                format!("couldn't open the browser: {}", e.message),
            )
        })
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
