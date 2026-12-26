//! Syphra desktop app: a Tauri shell over `syphra-core`.
//!
//! Work runs in async commands and background tasks, never on the UI thread.
//! Native actions (folder picker, reveal in file manager) are done here in Rust,
//! so the webview needs no permissions beyond `core:default`.

mod commands;
mod logging;
mod state;

use syphra_core::fsutil;
use tauri::{Manager, RunEvent};

use crate::state::AppState;

pub fn run() {
    let app = tauri::Builder::default()
        // Registered first. A second launch focuses the running window instead:
        // two instances would sweep each other's job folders and double the limit.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            app.manage(logging::init(&app.path().app_log_dir()?));
            let data_dir = app.path().app_local_data_dir()?;
            tracing::info!(version = env!("CARGO_PKG_VERSION"), data = %data_dir.display(), "Syphra starting");
            app.manage(AppState::new(data_dir.join("bin"), data_dir.join("jobs")));

            // Remove job folders left by a crash or forced quit. A job registers
            // before creating its folder, so downloads may start during the sweep.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<AppState>();
                let removed =
                    fsutil::sweep_job_dirs(&state.jobs_dir, |id| state.has_job(id)).await;
                if removed > 0 {
                    tracing::info!(removed, "removed leftover job folders");
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::check_dependencies,
            commands::default_download_dir,
            commands::fetch_info,
            commands::start_download,
            commands::cancel_download,
            commands::pick_folder,
            commands::reveal_path,
            commands::open_folder,
        ])
        .build(tauri::generate_context!())
        .expect("failed to start Syphra");

    app.run(|app, event| {
        if let RunEvent::Exit = event {
            // yt-dlp children die with their job object anyway; this is the polite path.
            if let Some(state) = app.try_state::<AppState>() {
                state.cancel_all();
            }
            if let Some(guard) = app.try_state::<logging::LogGuard>() {
                guard.flush();
            }
        }
    });
}
