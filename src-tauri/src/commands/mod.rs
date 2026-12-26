//! Commands the UI invokes. Every one is `async`, so none of them runs on the UI
//! thread; downloads run on background tasks owned by the job manager.

pub mod jobs;
pub mod lookup;
pub mod settings;
pub mod system;
pub mod tools;

use std::fmt::Display;

use syphra_core::{ErrorCode, SyphraError};

type CmdResult<T> = Result<T, SyphraError>;

/// An error with no better code, such as a background task that could not finish.
fn internal(e: impl Display) -> SyphraError {
    SyphraError::new(ErrorCode::Unknown, e.to_string())
}

/// Shell calls can block (and initialise COM on Windows): keep them off async workers.
async fn run_blocking<F>(f: F) -> CmdResult<()>
where
    F: FnOnce() -> Result<(), tauri_plugin_opener::Error> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(internal)?
        .map_err(|e| SyphraError::new(ErrorCode::FileSystem, e.to_string()))
}

/// Open a web page in the default browser.
async fn open_in_browser(url: String) -> CmdResult<()> {
    run_blocking(move || tauri_plugin_opener::open_url(url, None::<&str>))
        .await
        .map_err(|e| {
            SyphraError::new(
                ErrorCode::Unknown,
                format!("couldn't open the browser: {}", e.message),
            )
        })
}
