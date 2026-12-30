//! What the queue takes in and what it reports: requests and new jobs, the views
//! and live updates the UI gets, and where updates and finishes go.

use std::{path::Path, sync::Arc};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{
    fsutil,
    options::DownloadOptions,
    store::{JobRecord, StatusCounts},
    url::normalize_url,
    ytdlp::progress::ProgressSnapshot,
};

pub type UpdateSink = Arc<dyn Fn(JobUpdate) + Send + Sync>;
/// Told about each run that ends (completed, failed or cancelled), once, with the
/// job as saved and as the window is sent it. A pause is not an end, a run
/// cancelled by hand ends quietly unless it completed meanwhile, and jobs put
/// back by "Undo" are not reported again.
pub type FinishSink = Arc<dyn Fn(&JobView) + Send + Sync>;

/// A job with what the UI needs beyond the stored record.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct JobView {
    pub job: JobRecord,
    /// Latest progress while running (or where a paused job stopped).
    pub progress: Option<ProgressSnapshot>,
    /// Completed jobs: whether the file is still where it was saved.
    pub file_exists: Option<bool>,
    /// The job holds a finished download not moved into its folder yet, for
    /// Save again to move: it couldn't be saved, or it waits or is paused on
    /// its way. Cancelling it keeps the download (see `JobManager::holds_kept`).
    pub kept_download: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct JobProgress {
    pub id: String,
    pub progress: ProgressSnapshot,
}

/// Live updates pushed to the UI.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum JobUpdate {
    /// A job was added or changed state.
    Upsert(Box<JobView>),
    Progress(JobProgress),
    /// Jobs deleted from the history (ids).
    Removed(Vec<String>),
}

/// What the running downloads are doing, for the taskbar button.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Activity {
    pub running: usize,
    /// Of those, live recordings (or ones waiting for their stream).
    pub recordings: usize,
    /// Average progress (0–100) of the running downloads that report one.
    pub percent: Option<f64>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct JobPage {
    pub jobs: Vec<JobView>,
    pub counts: StatusCounts,
    /// More jobs match than were returned (load the next page with `before`).
    pub has_more: bool,
}

/// A download to add to the queue.
#[derive(Debug, Clone)]
pub struct NewJob {
    pub url: String,
    /// See `PlaylistEntry::playlist_item`.
    pub playlist_item: Option<u32>,
    pub title: String,
    pub thumbnail: Option<String>,
    pub options: DownloadOptions,
    pub dest_dir: String,
    pub use_cookies: bool,
    /// Metadata from a recent probe, reused by the first run.
    pub info_json: Option<String>,
}

/// What the UI asks to download.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct DownloadRequest {
    pub url: String,
    /// Shown in the list until the file exists.
    pub title: String,
    pub thumbnail: Option<String>,
    pub options: DownloadOptions,
    pub dest_dir: String,
    /// Handle from a previous "fetch info" whose metadata can be reused.
    #[serde(default)]
    pub probe_id: Option<String>,
    /// Fetching the details needed cookies (see `FetchResponse::used_cookies`).
    #[serde(default)]
    pub use_cookies: bool,
    /// See `PlaylistEntry::playlist_item`.
    #[serde(default)]
    pub playlist_item: Option<u32>,
    /// Save into this folder inside `dest_dir` (a playlist's name). It is made safe
    /// for a folder name first; a name with nothing usable left is ignored.
    #[serde(default)]
    #[ts(optional)]
    pub subfolder: Option<String>,
}

impl DownloadRequest {
    /// The job to queue. `cached_probe(probe_id, url)` gives the metadata a
    /// recent lookup saved for the link, if it is still kept.
    pub fn into_new_job(self, cached_probe: impl FnOnce(&str, &str) -> Option<String>) -> NewJob {
        // A playlist position needs the playlist itself, never a saved probe.
        let probe_id = self
            .probe_id
            .as_deref()
            .filter(|_| self.playlist_item.is_none());
        let info_json = probe_id.and_then(|id| {
            let url = normalize_url(&self.url).ok()?;
            cached_probe(id, url.as_str())
        });
        // A playlist's own folder inside the chosen one, with a name that is
        // safe everywhere. Created when its first download starts.
        let dest_dir = match self.subfolder.as_deref().and_then(fsutil::folder_name) {
            Some(name) => Path::new(&self.dest_dir).join(name).display().to_string(),
            None => self.dest_dir,
        };
        NewJob {
            url: self.url,
            playlist_item: self.playlist_item,
            title: self.title,
            thumbnail: self.thumbnail,
            options: self.options,
            dest_dir,
            use_cookies: self.use_cookies,
            info_json,
        }
    }
}
