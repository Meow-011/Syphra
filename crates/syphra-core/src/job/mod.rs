//! Running one download from start to finish.
//!
//! Each job gets a private directory `<jobs_root>/<job_id>/{out,tmp}`. yt-dlp writes
//! only there; on success Syphra moves the file into the destination folder itself
//! (renaming on collision), with the subtitle and thumbnail files asked for, or
//! the folder of chapter files instead. The directory is removed when the job
//! completes, fails or is cancelled, with anything not saved. A paused job keeps
//! it: the partial files let yt-dlp continue where it stopped. So does a job
//! whose files couldn't be moved into the destination folder: they are listed in
//! the directory before the move, and its next run only moves them.
//!
//! Here: how a run ends and its folder goes. Running yt-dlp is in `attempt`, a
//! download kept to save again in `kept`, what a recording cut off left behind
//! in `recording`, and asking a job to stop in `stop`.

mod attempt;
mod kept;
mod recording;
mod stop;

use std::{path::Path, time::Duration};

use attempt::run_in_dir;

use crate::{
    deps::Toolchain,
    error::{ErrorCode, SyphraError},
    fsutil,
    network::NetworkOptions,
    options::{DownloadOptions, DownloadPrefs},
    store::SavedFiles,
    ytdlp::progress::ProgressSnapshot,
};

pub use kept::{
    cancelled_with_download_kept, has_kept_download, kept_download_path, save_earlier_recording,
    save_kept_download,
};
pub use stop::{StopReason, StopSignal};

/// Saved metadata is reused for this long (YouTube stream links last about 6 h).
pub const INFO_JSON_MAX_AGE: Duration = Duration::from_secs(60 * 60);

/// In a job's folder: the steps of a move into the destination folder, while it
/// goes on ([`fsutil::MoveLog`]).
const MOVE_LOG: &str = "moving.log";

#[derive(Debug, Clone, PartialEq)]
pub struct CompletedInfo {
    /// The saved file, or the folder of chapter files.
    pub file_path: String,
    pub file_name: String,
    /// Bytes saved, every file together.
    pub size_bytes: Option<f64>,
    /// More about what was saved.
    pub saved: SavedFiles,
}

#[derive(Debug, Clone)]
pub enum JobOutcome {
    Completed(CompletedInfo),
    Failed(SyphraError),
    Cancelled,
    /// Stopped with partial files kept, to be resumed later.
    Paused,
}

impl JobOutcome {
    /// The job's folder is kept: it holds partial files to continue from, or a
    /// download that couldn't be moved into its folder.
    pub fn keeps_files(&self) -> bool {
        match self {
            Self::Paused => true,
            Self::Failed(e) => e.code == ErrorCode::NotSaved,
            Self::Completed(_) | Self::Cancelled => false,
        }
    }
}

/// Inputs for [`run_download`].
#[derive(Debug, Clone, Copy)]
pub struct JobSpec<'a> {
    pub job_id: &'a str,
    pub url: &'a str,
    /// Only this position of the playlist at `url` (see `PlaylistEntry::playlist_item`).
    pub playlist_item: Option<u32>,
    pub options: &'a DownloadOptions,
    /// File names and speed limit from the settings.
    pub prefs: DownloadPrefs,
    pub network: &'a NetworkOptions,
    /// Start with cookies (the probe needed them).
    pub use_cookies: bool,
    pub dest_dir: &'a Path,
    /// Raw `yt-dlp -J` output from a recent probe, if available.
    pub info_json: Option<&'a str>,
}

/// A short random job id (12 hex characters, 48 random bits). Job folders are part
/// of every download path and Windows paths are limited to 260 characters.
pub fn new_job_id() -> String {
    fsutil::random_id(12)
}

/// Run a download until it completes, fails, or `stop` is signalled. Progress goes
/// to `emit`; the outcome is returned.
pub async fn run_download(
    tools: &Toolchain,
    jobs_root: &Path,
    spec: JobSpec<'_>,
    stop: StopSignal,
    emit: &(dyn Fn(ProgressSnapshot) + Send + Sync),
) -> JobOutcome {
    let job_dir = jobs_root.join(spec.job_id);
    move_log(&job_dir).undo().await;
    let outcome = run_in_dir(tools, &job_dir, spec, &stop, emit).await;
    end_run(spec.job_id, &job_dir, &outcome).await;
    outcome
}

/// The record of a move out of `job_dir`, for one cut short to be taken back.
fn move_log(job_dir: &Path) -> fsutil::MoveLog {
    fsutil::MoveLog::at(job_dir.join(MOVE_LOG))
}

/// How a job ends whose run crashed (its task panicked). A download kept to
/// save again stays, with the record of a move cut short for its next run to
/// take back: deleting it would lose a finished download. Anything else is a
/// failure, and the job's folder goes.
pub fn crashed(jobs_root: &Path, job_id: &str) -> JobOutcome {
    if has_kept_download(jobs_root, job_id) {
        return JobOutcome::Failed(SyphraError::new(
            ErrorCode::NotSaved,
            "the download stopped unexpectedly while it was moved into its folder; the file is kept",
        ));
    }
    JobOutcome::Failed(SyphraError::new(
        ErrorCode::Unknown,
        "the download stopped unexpectedly",
    ))
}

/// Remove the job's folder unless it is still needed, and log how the run ended.
async fn end_run(job_id: &str, job_dir: &Path, outcome: &JobOutcome) {
    if !outcome.keeps_files()
        && let Err(e) = fsutil::remove_dir_all_retry(job_dir).await
    {
        tracing::warn!(job = job_id, error = %e, "could not remove job directory");
    }
    match outcome {
        JobOutcome::Completed(info) => {
            tracing::info!(job = job_id, file = %info.file_path, "download completed");
        }
        JobOutcome::Failed(err) => {
            tracing::warn!(job = job_id, code = ?err.code, message = %err.message, "download failed");
        }
        JobOutcome::Cancelled => tracing::info!(job = job_id, "download cancelled"),
        JobOutcome::Paused => tracing::info!(job = job_id, "download paused"),
    }
}
