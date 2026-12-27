//! Log files: one per day in the app's log folder, the last 7 kept.
//!
//! Override the level with `RUST_LOG`, e.g. `RUST_LOG=syphra_core=debug`.
//! Command lines are logged through `redact_for_log`, so cookies, passwords and
//! proxy credentials never reach these files. The updater plugin is held at info
//! whatever `RUST_LOG` says: its debug lines show the proxy address in full.

use std::{path::Path, sync::Mutex};

use tracing_appender::{
    non_blocking::WorkerGuard,
    rolling::{RollingFileAppender, Rotation},
};
use tracing_subscriber::{EnvFilter, fmt, layer::SubscriberExt, util::SubscriberInitExt};

const DEFAULT_FILTER: &str = if cfg!(debug_assertions) {
    "info,syphra_lib=debug,syphra_core=debug"
} else {
    "info"
};

/// Keeps the background log writer alive; dropping it flushes pending lines.
pub struct LogGuard(Mutex<Option<WorkerGuard>>);

impl LogGuard {
    /// Flush and stop file logging (called on exit).
    pub fn flush(&self) {
        if let Ok(mut guard) = self.0.lock() {
            guard.take();
        }
    }
}

pub fn init(log_dir: &Path) -> LogGuard {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER))
        .add_directive(
            "tauri_plugin_updater=info"
                .parse()
                .expect("a valid log directive"),
        );
    let appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("syphra")
        .filename_suffix("log")
        .max_log_files(7)
        .build(log_dir);
    let (file_layer, guard) = match appender {
        Ok(appender) => {
            let (writer, guard) = tracing_appender::non_blocking(appender);
            (
                Some(fmt::layer().with_ansi(false).with_writer(writer)),
                Some(guard),
            )
        }
        Err(e) => {
            eprintln!("Syphra: file logging disabled: {e}");
            (None, None)
        }
    };
    let console = cfg!(debug_assertions).then(|| fmt::layer().with_writer(std::io::stderr));
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(file_layer)
        .with(console)
        .try_init();

    // Release builds have no console: make panics visible in the log file.
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(%info, "panic");
        previous(info);
    }));

    LogGuard(Mutex::new(guard))
}
