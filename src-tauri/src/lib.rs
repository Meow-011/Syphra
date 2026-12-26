//! Syphra desktop app: a Tauri shell over `syphra-core`.
//!
//! Work runs in async commands and background tasks, never on the UI thread.
//! Native actions (folder picker, reveal in file manager, clipboard, notifications)
//! are done here in Rust, so the webview needs no permissions beyond `core:default`.

mod awake;
mod commands;
mod desktop;
mod logging;
mod state;

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use syphra_core::fsutil;
use tauri::{Manager, RunEvent};

use crate::state::AppState;

/// How long quitting waits for running downloads to stop their yt-dlp processes.
const EXIT_GRACE: Duration = Duration::from_secs(3);

/// Where the database, tools, job folders and logs live.
fn data_dirs(app: &tauri::App) -> tauri::Result<(PathBuf, PathBuf)> {
    // Debug builds can run against a scratch folder (tests, trying things out)
    // without touching the real history and tools.
    #[cfg(debug_assertions)]
    if let Some(dir) = std::env::var_os("SYPHRA_DATA_DIR").filter(|d| !d.is_empty()) {
        let dir = PathBuf::from(dir);
        return Ok((dir.clone(), dir.join("logs")));
    }
    Ok((app.path().app_local_data_dir()?, app.path().app_log_dir()?))
}

pub fn run() {
    let app = tauri::Builder::default()
        // Registered first. A second launch focuses the running window instead:
        // two instances would share one queue and sweep each other's job folders.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            desktop::show_main_window(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(desktop::window_state_plugin())
        .setup(|app| {
            let (data_dir, log_dir) = data_dirs(app)?;
            app.manage(logging::init(&log_dir));
            tracing::info!(version = env!("CARGO_PKG_VERSION"), data = %data_dir.display(), "Syphra starting");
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
            tauri::async_runtime::spawn(manager.run_scheduler());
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
            });
            Ok(())
        })
        .on_window_event(desktop::on_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::app_info,
            commands::default_download_dir,
            commands::check_dependencies,
            commands::check_tool_updates,
            commands::install_tool,
            commands::cancel_install,
            commands::fetch_info,
            commands::fetch_channel,
            commands::extract_links,
            commands::clipboard_links,
            commands::subscribe_jobs,
            commands::list_jobs,
            commands::enqueue_downloads,
            commands::previous_downloads,
            commands::pause_job,
            commands::resume_job,
            commands::cancel_job,
            commands::retry_job,
            commands::retry_failed,
            commands::move_job_to_front,
            commands::remove_jobs,
            commands::undo_remove,
            commands::copy_job_link,
            commands::open_job_page,
            commands::clear_finished,
            commands::pause_all,
            commands::resume_all,
            commands::pick_folder,
            commands::pick_cookie_file,
            commands::reveal_path,
            commands::open_job_file,
            commands::open_folder,
            commands::open_github,
        ])
        .build(tauri::generate_context!())
        .expect("failed to start Syphra");

    app.run(|app, event| {
        if let RunEvent::Exit = event {
            if let Some(state) = app.try_state::<AppState>() {
                // Running downloads become paused (partial files kept) so they can
                // continue next time. Wait briefly for their yt-dlp processes to stop:
                // on Windows a job object would end them anyway, elsewhere it wouldn't.
                state.manager.shutdown();
                let deadline = Instant::now() + EXIT_GRACE;
                while state.manager.running_count() > 0 && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
            if let Some(guard) = app.try_state::<logging::LogGuard>() {
                guard.flush();
            }
        }
    });
}
