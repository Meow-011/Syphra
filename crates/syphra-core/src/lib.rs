//! Syphra core: everything that talks to yt-dlp, with no UI dependency.
//!
//! The Tauri app (`src-tauri`) and the dev CLI (`examples/cli.rs`) are thin
//! shells over this crate, so the logic here can be tested on its own.
//!
//! Types that cross the IPC boundary derive [`ts_rs::TS`]; running
//! `cargo test -p syphra-core export_bindings` (or `npm run bindings`)
//! regenerates `src/lib/bindings/*.ts` for the Svelte UI.

pub mod deps;
pub mod error;
pub mod fsutil;
pub mod job;
pub mod preset;
pub mod process;
pub mod url;
pub mod ytdlp;

pub use deps::{DependencyReport, ToolSource, ToolStatus, Toolchain};
pub use error::{ErrorCode, SyphraError};
pub use job::{CompletedInfo, DownloadRequest, JobEvent, JobOutcome, JobSpec};
pub use preset::Preset;
pub use ytdlp::metadata::{FetchResponse, PlaylistSummary, ProbeResult, VideoInfo};
pub use ytdlp::progress::{ProgressSnapshot, Stage};

/// Folder name for app data; matches the Tauri bundle identifier so the CLI
/// and the app share the same `bin/` and `jobs/` directories.
pub const APP_IDENTIFIER: &str = "com.syphra.desktop";

/// Where `cargo test` writes the generated TypeScript bindings.
pub(crate) const BINDINGS_DIR: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/../../src/lib/bindings/");
