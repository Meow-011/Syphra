//! Desktop integration: the window's size and zoom, progress on the taskbar
//! button, a notification when the queue finishes, and a question before closing
//! while downloads run (or, if chosen, finishing them in the background: tray.rs).
//!
//! All of it is driven from Rust, so the webview needs no extra permissions.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use tauri::{
    AppHandle, LogicalSize, Manager, Runtime, WebviewWindow, Window, WindowEvent,
    plugin::TauriPlugin,
    window::{ProgressBarState, ProgressBarStatus},
};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_window_state::StateFlags;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::state::{AppState, Finished};

/// The main window's label, as in `tauri.conf.json`.
const MAIN_WINDOW: &str = "main";
/// How often the taskbar progress is brought up to date.
const TASKBAR_TICK: Duration = Duration::from_secs(1);
/// While finished downloads wait to be announced, how often to look whether the
/// queue is done (a batch is announced once, at the end).
const IDLE_CHECK: Duration = Duration::from_secs(2);

pub fn start(app: &AppHandle, finished: UnboundedReceiver<Finished>) {
    app.manage(CloseGuard::default());
    app.manage(crate::tray::Background::default());

    // A click on the notification brings Syphra to the front.
    let handle = app.clone();
    let _ = app.notification().on_action(move |action| {
        if action.action_id() == "tap" {
            show_main_window(&handle);
        }
    });

    tauri::async_runtime::spawn(taskbar_progress(app.clone()));
    tauri::async_runtime::spawn(finish_notifications(app.clone(), finished));
}

/// Bring the window to the front: from a notification, a second launch, the
/// Dock icon on macOS, or the tray icon while downloads finish in the background
/// (which then ends).
pub fn show_main_window(app: &AppHandle) {
    crate::tray::leave(app);
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

// ---- macOS: Cmd+Q ----

/// The id of the application menu's own Quit item.
#[cfg(target_os = "macos")]
const QUIT_ITEM: &str = "syphra-quit";

/// Tauri's standard menu, whose Edit menu makes copy and paste work in the page,
/// with Syphra's own Quit item in place of the system's: that one ends Syphra at
/// once, without the question closing the window asks while downloads run, and
/// without "Finish downloads in the background".
#[cfg(target_os = "macos")]
pub fn app_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItem, MenuItemKind};
    let menu = Menu::default(app)?;
    // The application menu comes first, and ends with Quit.
    if let Some(MenuItemKind::Submenu(first)) = menu.items()?.into_iter().next() {
        let items = first.items()?;
        if let Some(MenuItemKind::Predefined(_)) = items.last() {
            first.remove_at(items.len() - 1)?;
            first.append(&MenuItem::with_id(
                app,
                QUIT_ITEM,
                "Quit Syphra",
                true,
                Some("CmdOrCtrl+Q"),
            )?)?;
        }
    }
    Ok(menu)
}

/// Quit from the application menu (Cmd+Q) does what closing the window does,
/// even with the window minimized to the Dock. With the window hidden already,
/// finishing downloads in the background, it quits, as the icon's Quit does.
#[cfg(target_os = "macos")]
pub fn on_app_menu(app: &AppHandle, event: tauri::menu::MenuEvent) {
    if event.id() != QUIT_ITEM {
        return;
    }
    // A minimized window isn't "visible" either: what tells is the background.
    let window = app
        .get_webview_window(MAIN_WINDOW)
        .filter(|_| !crate::tray::in_background(app));
    match window {
        Some(window) => {
            // The question closing asks while downloads run needs the window.
            if app.state::<AppState>().manager.running_count() > 0 {
                show_main_window(app);
            }
            if let Err(e) = window.close() {
                tracing::warn!(error = %e, "could not close the window");
                app.exit(0);
            }
        }
        None => app.exit(0),
    }
}

// ---- window size, position and zoom ----

const WINDOW_STATE_FILE: &str = "window-state.json";
/// The first window: wide enough for the two-column layout (1200 px and up)...
const FIRST_SIZE: (f64, f64) = (1360.0, 860.0);
/// ...but no more of the screen than this...
const SCREEN_SHARE: f64 = 0.92;
/// ...and no less than the window's minimum size in tauri.conf.json.
const MIN_SIZE: (f64, f64) = (760.0, 620.0);

/// Remembers the window's size, position and whether it was maximized, from one
/// run to the next. The plugin restores them as the window is created (it starts
/// hidden) and saves them when Syphra quits.
pub fn window_state_plugin<R: Runtime>() -> TauriPlugin<R> {
    tauri_plugin_window_state::Builder::new()
        .with_state_flags(window_state_flags())
        .with_filename(window_state_file())
        .build()
}

/// What's remembered of the window between runs.
fn window_state_flags() -> StateFlags {
    StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED
}

/// Save the window's size and place now. The plugin saves them as Syphra exits,
/// but Windows' update installer ends Syphra without that exit.
///
/// Done on the main thread, and waited for a moment at most. From any other
/// thread the plugin would hold its lock while it asks the window, an answer
/// that comes from the main thread, which may be waiting for that same lock to
/// note the window being moved: then neither goes on, and Syphra freezes.
pub fn save_window_state(app: &AppHandle) {
    use tauri_plugin_window_state::AppHandleExt;
    let (done, saved) = std::sync::mpsc::channel();
    let handle = app.clone();
    let asked = app.run_on_main_thread(move || {
        if let Err(e) = handle.save_window_state(window_state_flags()) {
            tracing::warn!(error = %e, "could not save the window's size and place");
        }
        let _ = done.send(());
    });
    if let Err(e) = asked {
        tracing::warn!(error = %e, "could not save the window's size and place");
    } else if saved.recv_timeout(WINDOW_SAVE_WAIT).is_err() {
        tracing::warn!("the window's size and place weren't saved in time");
    }
}

/// How long [`save_window_state`] waits for the main thread.
const WINDOW_SAVE_WAIT: Duration = Duration::from_secs(2);

/// The file's name in the app's config folder. A debug build run with
/// `SYPHRA_DATA_DIR` keeps it in that folder instead (an absolute path replaces the
/// config folder), so trying things out doesn't move the real window.
fn window_state_file() -> String {
    match crate::dev_data_dir() {
        Some(dir) => dir.join(WINDOW_STATE_FILE).display().to_string(),
        None => WINDOW_STATE_FILE.to_owned(),
    }
}

fn has_saved_window(app: &AppHandle) -> bool {
    let Ok(dir) = app.path().app_config_dir() else {
        return false;
    };
    std::fs::read(dir.join(window_state_file()))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .is_some_and(|states| states.get(MAIN_WINDOW).is_some())
}

/// Size, zoom and show the main window, which starts hidden so none of this is
/// seen. The first time it gets a size for the two-column layout, kept within
/// the screen; later it opens as it was left, shrunk if the screen got smaller.
pub fn open_main_window(app: &AppHandle, zoom: f64) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };
    if let Err(e) = place_main_window(app, &window) {
        tracing::debug!(error = %e, "could not size the window");
    }
    if zoom != 1.0
        && let Err(e) = window.set_zoom(zoom)
    {
        tracing::debug!(error = %e, "could not zoom the page");
    }
    let _ = window.show();
    let _ = window.set_focus();
}

fn place_main_window(app: &AppHandle, window: &WebviewWindow) -> tauri::Result<()> {
    if window.is_maximized()? {
        return Ok(());
    }
    let Some(monitor) = window.current_monitor()?.or(window.primary_monitor()?) else {
        return Ok(());
    };
    let scale = monitor.scale_factor();
    let area = monitor.work_area().size.to_logical::<f64>(scale);
    let outer = window.outer_size()?.to_logical::<f64>(scale);
    let inner = window.inner_size()?.to_logical::<f64>(scale);
    // The title bar and borders around the page.
    let frame = (outer.width - inner.width, outer.height - inner.height);
    let fit =
        |want: f64, room: f64, frame: f64, min: f64| want.min(room * SCREEN_SHARE - frame).max(min);
    let wanted = if !has_saved_window(app) {
        FIRST_SIZE
    } else if outer.width > area.width || outer.height > area.height {
        (inner.width, inner.height)
    } else {
        return Ok(());
    };
    window.set_size(LogicalSize::new(
        fit(wanted.0, area.width, frame.0, MIN_SIZE.0),
        fit(wanted.1, area.height, frame.1, MIN_SIZE.1),
    ))?;
    window.center()
}

// ---- taskbar ----

#[derive(Debug, Clone, Copy, PartialEq)]
enum Taskbar {
    Idle,
    /// Downloads run but none reports a percentage yet.
    Busy,
    Percent(u64),
}

async fn taskbar_progress(app: AppHandle) {
    let mut shown = Taskbar::Idle;
    let mut tick = tokio::time::interval(TASKBAR_TICK);
    loop {
        tick.tick().await;
        let activity = app.state::<AppState>().manager.activity();
        let next = match (activity.running, activity.percent) {
            (0, _) => Taskbar::Idle,
            (_, Some(percent)) => Taskbar::Percent(percent.clamp(0.0, 100.0).round() as u64),
            (_, None) => Taskbar::Busy,
        };
        if next == shown {
            continue;
        }
        let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
            continue;
        };
        let (status, progress) = match next {
            Taskbar::Idle => (ProgressBarStatus::None, None),
            Taskbar::Busy => (ProgressBarStatus::Indeterminate, None),
            Taskbar::Percent(p) => (ProgressBarStatus::Normal, Some(p)),
        };
        let state = ProgressBarState {
            status: Some(status),
            progress,
        };
        match window.set_progress_bar(state) {
            Ok(()) => shown = next,
            Err(e) => tracing::debug!(error = %e, "taskbar progress unavailable"),
        }
    }
}

// ---- notifications ----

async fn finish_notifications(app: AppHandle, mut finished: UnboundedReceiver<Finished>) {
    let mut pending: Vec<Finished> = Vec::new();
    loop {
        tokio::select! {
            next = finished.recv() => match next {
                Some(job) => pending.push(job),
                None => return,
            },
            () = tokio::time::sleep(IDLE_CHECK), if !pending.is_empty() => {}
        }
        let state = app.state::<AppState>();
        // A live recording can go on for hours: downloads finished meanwhile
        // are told about without waiting for it.
        if pending.is_empty() || !state.manager.downloads_idle() {
            continue;
        }
        let batch = std::mem::take(&mut pending);
        // Someone looking at the window sees the list already.
        if state.settings().notify_on_finish && !window_active(&app) {
            notify(&app, &batch);
        }
    }
}

fn window_active(app: &AppHandle) -> bool {
    app.get_webview_window(MAIN_WINDOW)
        .is_some_and(|w| w.is_focused().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
}

fn notify(app: &AppHandle, batch: &[Finished]) {
    let (title, body) = notification_text(batch);
    match app.notification().builder().title(title).body(body).show() {
        Ok(()) => tracing::info!(finished = batch.len(), "showed a finish notification"),
        Err(e) => tracing::warn!(error = %e, "could not show a notification"),
    }
}

fn notification_text(batch: &[Finished]) -> (String, String) {
    let ok = batch.iter().filter(|f| f.ok).count();
    let failed = batch.len() - ok;
    let others = || match batch {
        [] => String::new(),
        [first] => first.title.clone(),
        [first, rest @ ..] => format!("{} and {} more", first.title, rest.len()),
    };
    // Past the single-download cases a batch has two or more of each count it names.
    match (batch, ok, failed) {
        ([one], _, _) if one.kept => {
            let what = if one.recording {
                "Recording"
            } else {
                "Download"
            };
            (
                format!("{what} not moved into its folder"),
                one.title.clone(),
            )
        }
        ([one], _, _) if one.recording && one.ok => {
            ("Recording saved".to_owned(), one.title.clone())
        }
        ([one], _, _) if one.recording => ("Recording failed".to_owned(), one.title.clone()),
        ([one], _, _) if one.ok => ("Download finished".to_owned(), one.title.clone()),
        ([one], _, _) => ("Download failed".to_owned(), one.title.clone()),
        (_, _, 0) => (format!("{ok} downloads finished"), others()),
        (_, 0, _) => (format!("{failed} downloads failed"), others()),
        _ => (
            "Downloads finished".to_owned(),
            format!("{ok} succeeded · {failed} failed"),
        ),
    }
}

// ---- closing while downloading ----

#[derive(Default)]
pub struct CloseGuard {
    /// The user chose to close anyway.
    confirmed: AtomicBool,
    /// The question is on screen already.
    asking: AtomicBool,
}

/// Closing the window while downloads run asks first. They would pause and
/// continue next time (live recordings end and are saved), but closing by
/// accident shouldn't stop them. With "Finish downloads in the background" on,
/// the window hides instead (tray.rs).
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    let state = window.state::<AppState>();
    let running = state.manager.running_count();
    let guard = window.state::<CloseGuard>();
    if running == 0 || guard.confirmed.load(Ordering::SeqCst) {
        return;
    }
    api.prevent_close();
    if state.settings().finish_in_background && crate::tray::enter(window) {
        return;
    }
    if guard.asking.swap(true, Ordering::SeqCst) {
        return;
    }
    let target = window.clone();
    let question = close_question(running, state.manager.recording_count());
    window
        .dialog()
        .message(question.message)
        .title("Close Syphra now?")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            question.close.to_owned(),
            question.keep.to_owned(),
        ))
        .parent(window)
        .show(move |close| {
            let guard = target.state::<CloseGuard>();
            guard.asking.store(false, Ordering::SeqCst);
            if close {
                guard.confirmed.store(true, Ordering::SeqCst);
                if let Err(e) = target.close() {
                    tracing::warn!(error = %e, "could not close the window");
                }
            }
        });
}

struct CloseQuestion {
    message: String,
    close: &'static str,
    keep: &'static str,
}

/// What closing would do to `running` jobs, `recording` of them live recordings.
fn close_question(running: usize, recording: usize) -> CloseQuestion {
    let downloads = running.saturating_sub(recording);
    let plural = |n: usize, one: &str, many: &str| {
        if n == 1 {
            format!("1 {one}")
        } else {
            format!("{n} {many}")
        }
    };
    match (recording, downloads) {
        (0, _) => CloseQuestion {
            message: format!(
                "{} still running. If you close Syphra now, they'll pause and keep what's \
                 already downloaded. Open Syphra again to continue.",
                plural(downloads, "download is", "downloads are")
            ),
            close: "Close and pause",
            keep: "Keep downloading",
        },
        (_, 0) => CloseQuestion {
            message: format!(
                "{} still going. If you close Syphra now, {}, and what's been recorded so far \
                 is saved.",
                plural(recording, "live recording is", "live recordings are"),
                if recording == 1 {
                    "it stops"
                } else {
                    "they stop"
                }
            ),
            close: "Close and save",
            keep: "Keep recording",
        },
        _ => CloseQuestion {
            message: format!(
                "{} and {} are still going. If you close Syphra now, recordings stop and \
                 what they hold is saved, and downloads pause and keep what's already \
                 downloaded. Open Syphra again to continue them.",
                plural(recording, "live recording", "live recordings"),
                plural(downloads, "download", "downloads")
            ),
            close: "Close Syphra",
            keep: "Keep going",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(title: &str, ok: bool) -> Finished {
        Finished {
            title: title.to_owned(),
            ok,
            recording: false,
            kept: false,
        }
    }

    #[test]
    fn a_recording_is_saved_not_downloaded() {
        let rec = |ok| Finished {
            recording: true,
            ..job("Stream", ok)
        };
        let (title, body) = notification_text(&[rec(true)]);
        assert_eq!(
            (title.as_str(), body.as_str()),
            ("Recording saved", "Stream")
        );
        assert_eq!(notification_text(&[rec(false)]).0, "Recording failed");
        let kept = Finished {
            kept: true,
            ..rec(false)
        };
        assert_eq!(
            notification_text(&[kept]).0,
            "Recording not moved into its folder"
        );
        assert_eq!(
            notification_text(&[rec(true), job("A", true)]).0,
            "2 downloads finished"
        );
    }

    #[test]
    fn closing_says_what_happens_to_each() {
        let q = close_question(2, 0);
        assert!(
            q.message.starts_with("2 downloads are still running."),
            "{}",
            q.message
        );
        assert_eq!((q.close, q.keep), ("Close and pause", "Keep downloading"));
        let q = close_question(1, 1);
        assert!(
            q.message
                .starts_with("1 live recording is still going. If you close Syphra now, it stops,"),
            "{}",
            q.message
        );
        assert_eq!((q.close, q.keep), ("Close and save", "Keep recording"));
        assert!(close_question(2, 2).message.contains("now, they stop,"));
        let q = close_question(3, 1);
        assert!(
            q.message
                .starts_with("1 live recording and 2 downloads are still going."),
            "{}",
            q.message
        );
        assert_eq!((q.close, q.keep), ("Close Syphra", "Keep going"));
        for q in [
            close_question(1, 0),
            close_question(1, 1),
            close_question(2, 1),
        ] {
            assert!(
                !q.message.contains('\u{2014}'),
                "no em dashes: {}",
                q.message
            );
        }
    }

    #[test]
    fn one_notification_per_batch() {
        let (title, body) = notification_text(&[job("A", true)]);
        assert_eq!((title.as_str(), body.as_str()), ("Download finished", "A"));
        let (title, _) = notification_text(&[job("A", false)]);
        assert_eq!(title, "Download failed");
        let (title, body) = notification_text(&[job("A", true), job("B", true), job("C", true)]);
        assert_eq!(title, "3 downloads finished");
        assert_eq!(body, "A and 2 more");
        let (title, _) = notification_text(&[job("A", false), job("B", false)]);
        assert_eq!(title, "2 downloads failed");
        let (title, body) = notification_text(&[job("A", true), job("B", false)]);
        assert_eq!(title, "Downloads finished");
        assert_eq!(body, "1 succeeded · 1 failed");
    }
}
