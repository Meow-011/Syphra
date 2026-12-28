//! Finishing downloads in the background. With "Finish downloads in the
//! background" on (General settings), closing the window while downloads run
//! hides it instead of asking, and an icon in the notification area (the menu bar
//! on macOS, the system tray on Linux) stands in for it: it brings the window
//! back, pauses or resumes the downloads, or quits. Once the queue is done,
//! Syphra quits by itself, as closing the window would have.

use std::{
    panic::AssertUnwindSafe,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use tauri::{
    AppHandle, Manager, Window,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
};

use syphra_core::queue::Activity;

use crate::state::AppState;

const TRAY_ID: &str = "syphra-background";
const SHOW: &str = "show";
const PAUSE: &str = "pause";
const QUIT: &str = "quit";
/// How often the icon's tooltip follows the queue, and the queue is checked.
const TICK: Duration = Duration::from_secs(1);
/// How long the queue stays done before Syphra quits. The next download in line
/// starts well within it, and the notification that the queue is done (looked for
/// every two seconds, see desktop.rs) goes out first.
const QUIT_AFTER: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Background {
    /// The window is hidden and the icon stands in for it.
    active: AtomicBool,
    /// Counts the times the icon was shown, so a watch left over from an earlier
    /// time stops instead of running beside the new one.
    generation: AtomicU64,
    /// "Pause all" was chosen from the icon: the queue isn't done, only waiting, so
    /// Syphra stays until "Resume all" or Quit.
    held: AtomicBool,
    /// The menu's "Pause all" item, which becomes "Resume all" and back.
    pause_item: Mutex<Option<MenuItem<tauri::Wry>>>,
}

/// Hide the window and show the icon. False when the icon can't be shown (on
/// Linux it needs an AppIndicator library): then the window stays, and the caller
/// asks before closing instead.
pub fn enter(window: &Window) -> bool {
    let app = window.app_handle();
    let background = app.state::<Background>();
    if background.active.load(Ordering::SeqCst) {
        return window.hide().is_ok();
    }
    let shown = match app.tray_by_id(TRAY_ID) {
        // Built the first time, then shown and hidden: an icon's menu handler
        // stays after the icon is removed, so one built each time ran "Pause
        // all" once for every time before, and an even count undid itself.
        Some(tray) => tray
            .set_tooltip(Some("Syphra"))
            .and_then(|()| tray.set_visible(true))
            .map_err(|e| e.to_string()),
        // On Linux the first icon loads the AppIndicator library, and without one
        // that panics instead of failing (the panic itself goes to the log).
        None => match std::panic::catch_unwind(AssertUnwindSafe(|| build(app))) {
            Ok(Ok(item)) => {
                *background
                    .pause_item
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = Some(item);
                Ok(())
            }
            Ok(Err(e)) => Err(e.to_string()),
            Err(_) => Err("no AppIndicator library".to_owned()),
        },
    };
    if let Err(e) = shown {
        tracing::warn!(error = %e, "could not show the tray icon");
        return false;
    }
    if let Err(e) = window.hide() {
        tracing::warn!(error = %e, "could not hide the window");
        hide_icon(app);
        return false;
    }
    // Each time in the background starts with the downloads going.
    background.held.store(false, Ordering::SeqCst);
    if let Some(item) = background
        .pause_item
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
    {
        let _ = item.set_text("Pause all");
    }
    background.active.store(true, Ordering::SeqCst);
    let generation = background.generation.fetch_add(1, Ordering::SeqCst) + 1;
    tracing::info!("finishing downloads in the background");
    tauri::async_runtime::spawn(follow(app.clone(), generation));
    true
}

/// The window is hidden, finishing downloads in the background.
#[cfg(target_os = "macos")]
pub fn in_background(app: &AppHandle) -> bool {
    app.try_state::<Background>()
        .is_some_and(|background| background.active.load(Ordering::SeqCst))
}

/// Back from the background: the window is being shown (desktop.rs), so the icon goes.
pub fn leave(app: &AppHandle) {
    let Some(background) = app.try_state::<Background>() else {
        return;
    };
    if background.active.swap(false, Ordering::SeqCst) {
        hide_icon(app);
    }
}

fn hide_icon(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id(TRAY_ID)
        && let Err(e) = tray.set_visible(false)
    {
        tracing::warn!(error = %e, "could not hide the tray icon");
    }
}

/// The icon and its menu, made once. Returns the "Pause all" item, to rename later.
fn build(app: &AppHandle) -> tauri::Result<MenuItem<tauri::Wry>> {
    let show = MenuItem::with_id(app, SHOW, "Show Syphra", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, PAUSE, "Pause all", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, QUIT, "Quit Syphra", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &show,
            &PredefinedMenuItem::separator(app)?,
            &pause,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    let mut icon = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Syphra")
        .menu(&menu)
        // Left click brings the window back; the menu is on the right button.
        .show_menu_on_left_click(false)
        .on_menu_event(on_menu)
        .on_tray_icon_event(on_icon);
    if let Some(image) = app.default_window_icon() {
        icon = icon.icon(image.clone());
    }
    icon.build(app)?;
    Ok(pause)
}

fn on_menu(app: &AppHandle, event: MenuEvent) {
    match event.id().as_ref() {
        SHOW => crate::desktop::show_main_window(app),
        PAUSE => toggle_pause(app),
        // Running downloads pause and continue next time, as with "Close and pause".
        QUIT => app.exit(0),
        _ => {}
    }
}

/// A left click brings the window back. (Linux reports no clicks: the menu does it there.)
fn on_icon(tray: &TrayIcon, event: TrayIconEvent) {
    if let TrayIconEvent::Click {
        button: MouseButton::Left,
        button_state: MouseButtonState::Up,
        ..
    } = event
    {
        crate::desktop::show_main_window(tray.app_handle());
    }
}

fn toggle_pause(app: &AppHandle) {
    let background = app.state::<Background>();
    let resume = background.held.load(Ordering::SeqCst);
    background.held.store(!resume, Ordering::SeqCst);
    if let Some(item) = background
        .pause_item
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
    {
        let _ = item.set_text(if resume { "Pause all" } else { "Resume all" });
    }
    // The queue's database work stays off the UI thread.
    let manager = app.state::<AppState>().manager.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let result = if resume {
            manager.resume_all()
        } else {
            manager.pause_all()
        };
        if let Err(e) = result {
            tracing::warn!(error = %e, resume, "could not change the downloads from the tray");
        }
    });
}

/// Keeps the tooltip up to date, and quits once the queue has been done for a moment.
async fn follow(app: AppHandle, generation: u64) {
    let mut done_since: Option<Instant> = None;
    let mut shown = String::new();
    let mut tick = tokio::time::interval(TICK);
    loop {
        tick.tick().await;
        let background = app.state::<Background>();
        if !background.active.load(Ordering::SeqCst)
            || background.generation.load(Ordering::SeqCst) != generation
        {
            return;
        }
        let held = background.held.load(Ordering::SeqCst);
        let manager = &app.state::<AppState>().manager;
        let activity = manager.activity();
        let idle = manager.is_idle();
        let text = tooltip(activity, held, idle);
        if text != shown {
            if let Some(tray) = app.tray_by_id(TRAY_ID) {
                let _ = tray.set_tooltip(Some(&text));
            }
            shown = text;
        }
        if held || !idle {
            done_since = None;
            continue;
        }
        if done_since.get_or_insert_with(Instant::now).elapsed() >= QUIT_AFTER {
            tracing::info!("the queue is done, quitting from the background");
            app.exit(0);
            return;
        }
    }
}

/// "Syphra · 2 downloads, 45%", "Syphra · Recording, 1 download, 45%".
fn tooltip(activity: Activity, held: bool, idle: bool) -> String {
    let recordings = match activity.recordings {
        0 => None,
        1 => Some("Recording".to_owned()),
        n => Some(format!("{n} recordings")),
    };
    let downloads = activity.running.saturating_sub(activity.recordings);
    let percent = activity
        .percent
        .map(|p| format!(", {}%", p.clamp(0.0, 100.0).round()))
        .unwrap_or_default();
    let what = match (recordings, downloads) {
        // Pausing everything leaves live recordings going.
        (Some(rec), _) if held => format!("{rec}, downloads paused"),
        _ if held => "Paused".to_owned(),
        (None, 0) if idle => "All done".to_owned(),
        (None, 0) => "Starting the next download".to_owned(),
        (None, 1) => format!("Downloading{percent}"),
        (None, n) => format!("{n} downloads{percent}"),
        (Some(rec), 0) => rec,
        (Some(rec), 1) => format!("{rec}, 1 download{percent}"),
        (Some(rec), n) => format!("{rec}, {n} downloads{percent}"),
    };
    format!("Syphra · {what}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltip_says_what_runs() {
        let running = |running, recordings, percent| Activity {
            running,
            recordings,
            percent,
        };
        let tip = |activity, held, idle| tooltip(activity, held, idle);
        assert_eq!(
            tip(running(1, 0, Some(44.6)), false, false),
            "Syphra · Downloading, 45%"
        );
        assert_eq!(
            tip(running(2, 0, None), false, false),
            "Syphra · 2 downloads"
        );
        assert_eq!(
            tip(running(3, 0, Some(10.0)), false, false),
            "Syphra · 3 downloads, 10%"
        );
        assert_eq!(
            tip(running(0, 0, None), false, false),
            "Syphra · Starting the next download"
        );
        assert_eq!(tip(running(0, 0, None), false, true), "Syphra · All done");
        assert_eq!(tip(running(0, 0, None), true, true), "Syphra · Paused");
        assert_eq!(tip(running(1, 1, None), false, false), "Syphra · Recording");
        assert_eq!(
            tip(running(3, 1, Some(45.0)), false, false),
            "Syphra · Recording, 2 downloads, 45%"
        );
        assert_eq!(
            tip(running(2, 2, None), true, false),
            "Syphra · 2 recordings, downloads paused"
        );
    }
}
