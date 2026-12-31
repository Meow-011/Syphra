//! Syphra core: everything that talks to yt-dlp, with no UI dependency.
//!
//! The Tauri app (`src-tauri`) and the dev CLI (`examples/cli.rs`) are thin
//! shells over this crate, so the logic here can be tested on its own.
//!
//! Types that cross the IPC boundary derive [`ts_rs::TS`]; running
//! `cargo test -p syphra-core export_bindings` (or `npm run bindings`)
//! regenerates `src/lib/bindings/*.ts` for the Svelte UI.

pub mod app_update;
pub mod deps;
pub mod error;
pub mod fsutil;
pub mod images;
pub mod job;
pub mod network;
pub mod options;
pub mod preset;
pub mod process;
pub mod proxy_auth;
pub mod queue;
pub mod report;
pub mod settings;
pub mod store;
pub mod sync;
pub mod time;
pub mod updater;
pub mod url;
pub mod ytdlp;

use std::time::Duration;

pub use app_update::AppUpdate;
pub use deps::{DependencyReport, ToolBox, ToolSource, ToolStatus, Toolchain};
pub use error::{ErrorCode, SyphraError};
pub use fsutil::FolderSpace;
pub use job::{CompletedInfo, JobOutcome, JobSpec, StopReason, StopSignal};
pub use network::{Browser, CookieMode, CookieSource, NetworkOptions};
pub use options::{
    AudioChoice, DownloadOptions, DownloadPrefs, FileNameStyle, FileNumber, SponsorBlock, TrimRange,
};
pub use preset::{Preset, VideoCodec};
pub use proxy_auth::{PasswordPlace, PasswordStore, ProxyAuth};
pub use queue::{
    Activity, DownloadRequest, JobManager, JobPage, JobProgress, JobUpdate, JobView, NewJob,
    YtDlpRunner,
};
pub use settings::{AppInfo, HistoryProblem, Settings};
pub use store::{
    JobQuery, JobRecord, JobStatus, OpenFailure, SavedFiles, StatusCounts, StatusFilter, Store,
};
pub use updater::{InstallProgress, InstalledTool, Tool, ToolUpdate};
pub use ytdlp::channel::ChannelDetails;
pub use ytdlp::estimate::{
    AudioLanguage, AudioOffer, AudioStream, FormatPick, LanguageTrack, VideoOffer, VideoOnly,
    VideoStream,
};
pub use ytdlp::metadata::{
    Chapter, FetchResponse, HeatPoint, License, Music, PlaylistEntry, PlaylistSummary, ProbeResult,
    VideoInfo,
};
pub use ytdlp::progress::{ProgressSnapshot, Stage};

/// Folder name for app data; matches the Tauri bundle identifier so the CLI
/// and the app share the same `bin/` and `jobs/` directories.
pub const APP_IDENTIFIER: &str = "com.syphra.desktop";

/// Shortest time between two progress reports to the UI, for downloads and tool
/// installs alike (a download's change of stage is always reported).
pub(crate) const PROGRESS_INTERVAL: Duration = Duration::from_millis(150);

/// Where `cargo test` writes the generated TypeScript bindings.
pub(crate) const BINDINGS_DIR: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/../../src/lib/bindings/");
