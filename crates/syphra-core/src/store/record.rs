//! What the history stores and how it is queried: jobs, their statuses, list
//! filters and counts.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{
    error::{ErrorCode, SyphraError},
    options::DownloadOptions,
};

/// Most jobs one page lists. The UI's copy: the queue notes in `jobs.svelte.ts`
/// ("listed up to 500").
pub const MAX_PAGE: u32 = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum JobStatus {
    /// Waiting for a free download slot.
    Queued,
    Running,
    /// Stopped by the user or by closing the app; partial files are kept.
    Paused,
    Completed,
    Failed,
    Cancelled,
}

impl JobStatus {
    pub const ALL: [JobStatus; 6] = [
        Self::Queued,
        Self::Running,
        Self::Paused,
        Self::Completed,
        Self::Failed,
        Self::Cancelled,
    ];
    /// Queued, running or paused: jobs that may still run, and need their folder.
    pub const UNFINISHED: [JobStatus; 3] = [Self::Queued, Self::Running, Self::Paused];
    /// Completed, failed or cancelled.
    pub const FINISHED: [JobStatus; 3] = [Self::Completed, Self::Failed, Self::Cancelled];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub(super) fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == text)
    }

    pub fn is_finished(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

/// One download, as stored and as shown in the history.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct JobRecord {
    pub id: String,
    pub url: String,
    /// Only this position of the playlist at `url` (see `PlaylistEntry::playlist_item`).
    pub playlist_item: Option<u32>,
    pub title: String,
    pub thumbnail: Option<String>,
    pub options: DownloadOptions,
    pub dest_dir: String,
    pub status: JobStatus,
    /// Fetching the details needed cookies, so the download starts with them.
    pub use_cookies: bool,
    /// The saved file, or the folder of chapter files (see [`SavedFiles::chapters`]).
    pub file_path: Option<String>,
    /// Bytes saved, every file together.
    pub file_size: Option<f64>,
    /// Completed jobs: more about what was saved. `None` until a job completes,
    /// and for jobs saved before this was recorded.
    pub saved: Option<SavedFiles>,
    pub error: Option<SyphraError>,
    /// Milliseconds since the Unix epoch.
    pub created_at: f64,
    pub updated_at: f64,
    pub finished_at: Option<f64>,
    /// When the job last joined the queue; the queue runs oldest first.
    pub queued_at: f64,
}

impl JobRecord {
    /// Failed as "not saved": downloaded, but not moved into its folder, so its
    /// files wait in the job's folder for its next run to move. Only part of
    /// whether a job holds a kept download: ask `JobManager::holds_kept`.
    pub(crate) fn failed_unsaved(&self) -> bool {
        self.status == JobStatus::Failed
            && self
                .error
                .as_ref()
                .is_some_and(|e| e.code == ErrorCode::NotSaved)
    }
}

/// What a completed download saved, beyond its path and size.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct SavedFiles {
    /// The name was taken, so " (1)" or higher was added.
    pub renamed: bool,
    /// Height of the saved video in pixels. `None` for audio, or when the site
    /// doesn't say.
    pub height: Option<u32>,
    /// One file per chapter: how many. `file_path` is then their folder.
    pub chapters: Option<u32>,
    /// Subtitle files saved beside the video (or in the chapter folder).
    pub subtitle_files: u32,
    /// The thumbnail was saved as a file too (`cover.jpg` in a chapter folder).
    pub thumbnail_file: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum StatusFilter {
    #[default]
    All,
    /// Queued, running or paused.
    Active,
    /// Completed, failed or cancelled.
    Finished,
    Completed,
    Failed,
    Cancelled,
}

impl StatusFilter {
    pub(super) fn statuses(self) -> &'static [JobStatus] {
        match self {
            Self::All => &JobStatus::ALL,
            Self::Active => &JobStatus::UNFINISHED,
            Self::Finished => &JobStatus::FINISHED,
            Self::Completed => &[JobStatus::Completed],
            Self::Failed => &[JobStatus::Failed],
            Self::Cancelled => &[JobStatus::Cancelled],
        }
    }

    /// How the jobs are listed, and what [`JobQuery::before`] compares with.
    pub(super) fn order(self) -> ListOrder {
        match self {
            Self::All => ListOrder::Created,
            Self::Active => ListOrder::Queue,
            Self::Finished | Self::Completed | Self::Failed | Self::Cancelled => {
                ListOrder::Finished
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ListOrder {
    /// Newest first.
    Created,
    /// The order downloads run in: running, then waiting (next first), then paused.
    Queue,
    /// Most recently finished first.
    Finished,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct JobQuery {
    /// Matched against title and link.
    pub search: Option<String>,
    pub filter: StatusFilter,
    /// Page size (at most [`MAX_PAGE`]; 0 means the maximum).
    pub limit: u32,
    /// The cursor for the next page (ms): only jobs created before this time, or
    /// for the finished filters, jobs that finished before it. The active filter
    /// has no pages: it lists up to [`MAX_PAGE`] jobs in queue order.
    pub before: Option<f64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct StatusCounts {
    pub all: u32,
    /// Queued, running and paused together (the "active" filter).
    pub active: u32,
    pub queued: u32,
    pub running: u32,
    /// Of the running ones, live recordings under way (not ones still waiting
    /// for their stream). Not from the history: the queue fills it in.
    pub recording: u32,
    pub paused: u32,
    pub completed: u32,
    pub failed: u32,
    pub cancelled: u32,
}
