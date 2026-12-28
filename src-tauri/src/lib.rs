//! Syphra desktop app: a Tauri shell over `syphra-core`.
//!
//! Work runs in async commands and background tasks, never on the UI thread.
//! Native actions (folder picker, reveal in file manager, clipboard, notifications)
//! are done here in Rust, so the webview needs no permissions beyond `core:default`.

mod awake;
mod commands;
mod desktop;
mod images;
mod logging;
mod report;
mod secrets;
mod state;
mod tray;
mod update;

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use syphra_core::fsutil;
use tauri::{AppHandle, Manager, RunEvent};

use crate::state::AppState;

/// How long quitting waits for running downloads to stop their yt-dlp processes.
const EXIT_GRACE: Duration = Duration::from_secs(3);
/// How long it waits instead while live recordings are saved: FFmpeg stops, and
/// yt-dlp turns the recording into an MP4 (seconds for an hour of video). One
/// cut short is saved as it is next time.
const RECORDING_SAVE_GRACE: Duration = Duration::from_secs(60);
/// How long the downloads still running after that get to stop where they are
/// and tidy up (a copy onto another drive takes back what it wrote).
const ABANDON_GRACE: Duration = Duration::from_secs(2);
/// How long the log's background writer gets to catch up before Windows' update
/// installer takes over, which ends the process without flushing it.
const LOG_CATCH_UP: Duration = Duration::from_millis(150);

/// Just before the process ends (quitting or a restart): downloads pause, and the
/// log is flushed.
pub(crate) fn shutdown(app: &AppHandle) {
    pause_downloads(app);
    if let Some(guard) = app.try_state::<logging::LogGuard>() {
        guard.flush();
    }
}

/// Just before Windows' update installer takes over: downloads pause, as on any
/// other exit, but nothing is stopped for good, since the installer may not start
/// (its permission prompt declined, say). Syphra then goes on: [`exit_called_off`].
pub(crate) fn ready_for_installer(app: &AppHandle) {
    desktop::save_window_state(app);
    pause_downloads(app);
    std::thread::sleep(LOG_CATCH_UP);
}

/// The installer didn't start after all: the downloads paused for it continue.
pub(crate) fn exit_called_off(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        state.manager.reopen();
    }
}

/// Running downloads become paused, keeping their partial files so they can
/// continue, and no others start. Waits briefly for their yt-dlp processes to
/// stop: on Windows a job object would end them with Syphra, elsewhere it wouldn't.
fn pause_downloads(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        let grace = if state.manager.recording_count() > 0 {
            RECORDING_SAVE_GRACE
        } else {
            EXIT_GRACE
        };
        state.manager.shutdown();
        let wait = |grace: Duration| {
            let deadline = Instant::now() + grace;
            while state.manager.running_count() > 0 && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        wait(grace);
        if state.manager.running_count() > 0 {
            // Out of time, as with a long recording still being copied onto
            // another drive: it stops cleanly and is saved next time instead.
            tracing::warn!(
                running = state.manager.running_count(),
                "downloads still running at exit; stopping them"
            );
            state.manager.abandon();
            wait(ABANDON_GRACE);
        }
    }
}

/// The scratch folder named by `SYPHRA_DATA_DIR`. Debug builds can run against
/// one (tests, trying things out) without touching the real history and tools;
/// release builds ignore it.
pub(crate) fn dev_data_dir() -> Option<PathBuf> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var_os("SYPHRA_DATA_DIR")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
}

/// Where the database, tools, job folders and logs live.
fn data_dirs(app: &tauri::App) -> tauri::Result<(PathBuf, PathBuf)> {
    if let Some(dir) = dev_data_dir() {
        return Ok((dir.clone(), dir.join("logs")));
    }
    Ok((app.path().app_local_data_dir()?, app.path().app_log_dir()?))
}

pub fn run() {
    let builder = tauri::Builder::default()
        // Registered first. A second launch focuses the running window instead:
        // two instances would share one queue and sweep each other's job folders.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            desktop::show_main_window(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        // Rust-side only (update.rs): the webview gets no updater permissions.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(desktop::window_state_plugin())
        // The window's pictures, through the proxy: images.rs.
        .register_asynchronous_uri_scheme_protocol(images::SCHEME, images::handle)
        .setup(|app| {
            let (data_dir, log_dir) = data_dirs(app)?;
            app.manage(logging::init(&log_dir));
            tracing::info!(version = env!("CARGO_PKG_VERSION"), data = %data_dir.display(), "Syphra starting");
            // Windows: live recordings end with Ctrl+C sent by a copy of Syphra
            // (main.rs).
            match std::env::current_exe() {
                Ok(exe) => syphra_core::process::set_interrupt_helper(exe),
                Err(e) => tracing::warn!(error = %e, "can't find Syphra's own program; live recordings will be saved as they are"),
            }
            let (state, finished) = AppState::new(data_dir, log_dir)?;
            // The window starts hidden: placed, zoomed, then shown.
            desktop::open_main_window(app.handle(), state.settings().zoom);

            // Downloads left unfinished last time: queued again or paused, per settings.
            match state.manager.restore(state.settings().resume_on_startup) {
                Ok(0) => {}
                Ok(n) => tracing::info!(jobs = n, "restored unfinished downloads"),
                Err(e) => tracing::error!(error = %e, "could not restore the queue"),
            }
            let manager = state.manager.clone();
            app.manage(state);
            // Downloads start once the proxy's password has been read.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                handle.state::<AppState>().proxy_ready().await;
                manager.run_scheduler().await;
            });
            desktop::start(app.handle(), finished);
            awake::start(app.handle());

            // Remove job folders nothing needs any more (a crash, a forced quit, or
            // jobs deleted from the history). Paused jobs keep theirs.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<AppState>();
                let removed =
                    fsutil::sweep_job_dirs(&state.jobs_dir, |name| state.keeps_dir(name)).await;
                if removed > 0 {
                    tracing::info!(removed, "removed leftover job folders");
                }
                let removed = state.tools.sweep_leftovers().await;
                if removed > 0 {
                    tracing::info!(removed, "removed what tool updates left behind");
                }
            });
            Ok(())
        })
        .on_window_event(desktop::on_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::settings::get_settings,
            commands::settings::save_settings,
            commands::settings::proxy_password_place,
            commands::settings::forget_proxy_password,
            commands::settings::app_info,
            commands::settings::default_download_dir,
            commands::tools::check_dependencies,
            commands::tools::check_tool_updates,
            commands::tools::check_app_update,
            commands::tools::install_app_update,
            commands::tools::cancel_app_update,
            commands::tools::install_tool,
            commands::tools::cancel_install,
            commands::lookup::fetch_info,
            commands::lookup::fetch_channel,
            commands::lookup::extract_links,
            commands::lookup::clipboard_links,
            commands::jobs::subscribe_jobs,
            commands::jobs::list_jobs,
            commands::jobs::enqueue_downloads,
            commands::jobs::previous_downloads,
            commands::jobs::pause_job,
            commands::jobs::resume_job,
            commands::jobs::cancel_job,
            commands::jobs::stop_recording,
            commands::jobs::retry_job,
            commands::jobs::retry_failed,
            commands::jobs::move_job_to_front,
            commands::jobs::remove_jobs,
            commands::jobs::undo_remove,
            commands::jobs::copy_job_link,
            commands::jobs::open_job_page,
            commands::jobs::clear_finished,
            commands::jobs::pause_all,
            commands::jobs::resume_all,
            commands::system::pick_folder,
            commands::system::pick_cookie_file,
            commands::system::reveal_path,
            commands::system::reveal_kept_download,
            commands::system::open_job_file,
            commands::system::drag_job_file,
            commands::system::folder_space,
            commands::system::check_recording_place,
            commands::system::open_folder,
            commands::system::open_github,
            commands::system::open_repository,
            commands::system::open_releases_page,
            commands::system::open_sponsor_page,
            commands::system::open_bug_report,
        ]);
    // Cmd+Q asks first too, as closing the window does.
    #[cfg(target_os = "macos")]
    let builder = builder
        .menu(desktop::app_menu)
        .on_menu_event(desktop::on_app_menu);
    let app = builder
        .build(tauri::generate_context!())
        .expect("failed to start Syphra");

    app.run(|app, event| match event {
        RunEvent::Exit => shutdown(app),
        // A click on the Dock icon brings back a window that's hidden, finishing
        // downloads in the background, or minimized.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen {
            has_visible_windows: false,
            ..
        } => desktop::show_main_window(app),
        _ => {}
    });
}
