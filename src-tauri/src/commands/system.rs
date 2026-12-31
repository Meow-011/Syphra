//! Native dialogs, the file manager, the default player, dragging a finished
//! download out of the window, free space, and the browser: pages opened in it,
//! and links sent from it.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use syphra_core::{ErrorCode, JobStatus, SyphraError, fsutil, job};
use tauri::{AppHandle, State, WebviewWindow, ipc::Channel};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tokio::sync::oneshot;

use super::{CmdResult, internal, open_in_browser, run_blocking};
use crate::{links::Inbox, state::AppState};

/// The author's GitHub page. Like a download's own page, it opens in the browser.
const GITHUB_PAGE: &str = "https://github.com/Meow-011";
/// Syphra's source code.
const REPOSITORY_PAGE: &str = "https://github.com/Meow-011/Syphra";
/// The author's GitHub Sponsors page, for anyone who wants to support Syphra.
const SPONSOR_PAGE: &str = "https://github.com/sponsors/Meow-011";
/// Send to Syphra, the Firefox add-on that sends links from the browser
/// (extension/firefox), on Firefox Add-ons.
const FIREFOX_ADDON_PAGE: &str = "https://addons.mozilla.org/firefox/addon/send-to-syphra/";
/// The picture under the pointer while a finished download is dragged: the app's icon.
const DRAG_IMAGE: &[u8] = include_bytes!("../../icons/Square71x71Logo.png");
/// How long a drag may take before Syphra stops waiting for its end.
const DRAG_TIMEOUT: Duration = Duration::from_secs(120);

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

/// Show a download that couldn't be moved into its folder, selected in the file
/// manager where Syphra keeps it, so it can be copied elsewhere by hand. Only the
/// files that job's folder lists, never a path from the page.
#[tauri::command]
pub async fn reveal_kept_download(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    if !state.manager.holds_kept(&state.manager.get(&id)?) {
        return Err(SyphraError::invalid_state(
            "this download isn't waiting to be saved",
        ));
    }
    let path = job::kept_download_path(&state.jobs_dir, &id).ok_or_else(missing_file)?;
    run_blocking(move || tauri_plugin_opener::reveal_item_in_dir(&path)).await
}

/// Where a finished download was saved, as Syphra recorded it (never a path from
/// the page), if it's still there: its file, or its folder of chapter files.
fn finished_path(state: &AppState, id: &str) -> CmdResult<PathBuf> {
    let job = state.manager.get(id)?;
    let path = match (job.status, job.file_path) {
        (JobStatus::Completed, Some(path)) => PathBuf::from(path),
        _ => return Err(SyphraError::invalid_state("the download has not finished")),
    };
    if !path.exists() {
        return Err(missing_file());
    }
    Ok(path)
}

/// Play a finished download with the system's default player. Only the file Syphra
/// recorded for that job, and only a video or audio file: nothing else is launched.
/// A download saved as one file per chapter opens its folder in the file manager.
#[tauri::command]
pub async fn open_job_file(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let path = finished_path(&state, &id)?;
    if !path.is_dir() && !fsutil::is_media_file(&path) {
        return Err(SyphraError::new(
            ErrorCode::FileSystem,
            "not a video or audio file",
        ));
    }
    run_blocking(move || tauri_plugin_opener::open_path(&path, None::<&str>)).await
}

/// Hands a drag's end to the command waiting for it, once.
struct DragEnd(Mutex<Option<oneshot::Sender<Result<(), String>>>>);

impl DragEnd {
    fn send(&self, result: Result<(), String>) {
        let sender = self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(sender) = sender {
            let _ = sender.send(result);
        }
    }
}

/// Drag a finished download out of the window (the page starts it as the pointer
/// moves), to copy it into a folder or another app. Only the path Syphra recorded
/// for that job is dragged, and as a copy: the download stays where it is. Returns
/// once it's dropped or let go.
#[tauri::command]
pub async fn drag_job_file(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: String,
) -> CmdResult<()> {
    let path = finished_path(&state, &id)?;
    let (sender, ended) = oneshot::channel();
    let end = Arc::new(DragEnd(Mutex::new(Some(sender))));
    // The system's drag runs on the UI thread (on Windows it holds it until the drop).
    app.run_on_main_thread(move || {
        let on_end = end.clone();
        let started = start_drag(&window, path, move |_, _| on_end.send(Ok(())));
        if let Err(e) = started {
            end.send(Err(e));
        }
    })
    .map_err(internal)?;
    match tokio::time::timeout(DRAG_TIMEOUT, ended).await {
        Ok(Ok(Err(e))) => Err(SyphraError::new(
            ErrorCode::FileSystem,
            format!("couldn't drag the file: {e}"),
        )),
        // Dropped or let go; or, past the time allowed, no longer waited for.
        _ => Ok(()),
    }
}

#[cfg(any(
    target_os = "linux",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd"
))]
fn start_drag(
    window: &WebviewWindow,
    path: PathBuf,
    on_end: impl Fn(drag::DragResult, drag::CursorPosition) + Send + 'static,
) -> Result<(), String> {
    let gtk_window = window.gtk_window().map_err(|e| e.to_string())?;
    drag::start_drag(
        &gtk_window,
        drag::DragItem::Files(vec![path]),
        drag::Image::Raw(DRAG_IMAGE.to_vec()),
        on_end,
        drag::Options::default(),
    )
    .map_err(|e| e.to_string())
}

#[cfg(not(any(
    target_os = "linux",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd"
)))]
fn start_drag(
    window: &WebviewWindow,
    path: PathBuf,
    on_end: impl Fn(drag::DragResult, drag::CursorPosition) + Send + 'static,
) -> Result<(), String> {
    drag::start_drag(
        window,
        drag::DragItem::Files(vec![path]),
        drag::Image::Raw(DRAG_IMAGE.to_vec()),
        on_end,
        drag::Options::default(),
    )
    .map_err(|e| e.to_string())
}

/// Whether a download folder can be used, and the free space for it (and for the
/// job folders downloads are put together in, when they're on another drive).
#[tauri::command]
pub async fn folder_space(
    state: State<'_, AppState>,
    path: String,
) -> CmdResult<fsutil::FolderSpace> {
    let jobs_dir = state.jobs_dir.clone();
    tauri::async_runtime::spawn_blocking(move || fsutil::folder_space(Path::new(&path), &jobs_dir))
        .await
        .map_err(internal)
}

/// Before a live recording: whether the download folder can take it, and what
/// to warn about (see `fsutil::recording_place`). Makes the folder, as the
/// recording would, and a file in it, deleted at once.
#[tauri::command]
pub async fn check_recording_place(
    state: State<'_, AppState>,
    path: String,
) -> CmdResult<fsutil::RecordingPlace> {
    let jobs_dir = state.jobs_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        fsutil::recording_place(Path::new(&path), &jobs_dir)
    })
    .await
    .map_err(internal)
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

/// Open Syphra's source code on GitHub. The address is fixed in the same way.
#[tauri::command]
pub async fn open_repository() -> CmdResult<()> {
    open_in_browser(REPOSITORY_PAGE.to_owned()).await
}

/// Open the page of Syphra's newest release, to get a new version. The address
/// is fixed in the same way.
#[tauri::command]
pub async fn open_releases_page() -> CmdResult<()> {
    open_in_browser(syphra_core::app_update::RELEASES_PAGE.to_owned()).await
}

/// Open the author's GitHub Sponsors page. The address is fixed in the same way.
#[tauri::command]
pub async fn open_sponsor_page() -> CmdResult<()> {
    open_in_browser(SPONSOR_PAGE.to_owned()).await
}

/// Open the Firefox add-on's page on Firefox Add-ons. The address is fixed in
/// the same way.
#[tauri::command]
pub async fn open_firefox_addon() -> CmdResult<()> {
    open_in_browser(FIREFOX_ADDON_PAGE.to_owned()).await
}

/// Links sent from the browser (`syphra://`, links.rs) go to `channel`, one
/// window's; a reload replaces it. The link that came first, before the window
/// listened, goes there at once.
#[tauri::command]
pub async fn subscribe_links(state: State<'_, Inbox>, channel: Channel<String>) -> CmdResult<()> {
    state.subscribe(channel);
    Ok(())
}

/// Open GitHub's bug report form, filled in with Syphra's version, yt-dlp's (as
/// the window last saw it) and the system. The address is made here, from a
/// fixed one.
#[tauri::command]
pub async fn open_bug_report(yt_dlp_version: Option<String>) -> CmdResult<()> {
    let system = tauri::async_runtime::spawn_blocking(crate::report::system_name)
        .await
        .ok()
        .flatten();
    let url = syphra_core::report::bug_report_url(&syphra_core::report::ReportFacts {
        version: env!("CARGO_PKG_VERSION"),
        yt_dlp: yt_dlp_version.as_deref(),
        system: system.as_deref(),
    });
    open_in_browser(url).await
}
