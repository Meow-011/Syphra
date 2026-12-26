//! Running one download from start to finish.
//!
//! Each job gets a private directory `<jobs_root>/<job_id>/{out,tmp}`. yt-dlp writes
//! only there; on success Syphra moves the file into the destination folder itself
//! (renaming on collision). The directory is removed when the job completes, fails
//! or is cancelled. A paused job keeps it: the partial files let yt-dlp continue
//! where it stopped.

use std::{
    collections::VecDeque,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use crate::{
    deps::Toolchain,
    error::{ErrorCode, SyphraError},
    fsutil,
    network::{self, NetworkOptions},
    options::{DownloadOptions, DownloadPrefs},
    process::{self, StreamLine},
    url::normalize_url,
    ytdlp::{
        self,
        args::{JobPaths, Source},
        progress::{OutputLine, ProgressSnapshot, ProgressTracker, Stage},
    },
};

/// Minimum interval between progress events (stage changes are always sent).
const PROGRESS_INTERVAL: Duration = Duration::from_millis(150);
/// Trailing stderr lines kept for error reports.
const STDERR_KEEP: usize = 200;
/// Saved metadata is reused for this long (YouTube stream links last about 6 h).
const INFO_JSON_MAX_AGE: Duration = Duration::from_secs(60 * 60);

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

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct CompletedInfo {
    pub file_path: String,
    pub file_name: String,
    pub size_bytes: Option<f64>,
}

#[derive(Debug, Clone)]
pub enum JobOutcome {
    Completed(CompletedInfo),
    Failed(SyphraError),
    Cancelled,
    /// Stopped with partial files kept, to be resumed later.
    Paused,
}

/// Why a running job is being stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    Pause,
    Cancel,
}

/// Asks a running job to stop. A cancel wins over a pause sent before it.
#[derive(Debug, Clone, Default)]
pub struct StopSignal {
    token: CancellationToken,
    reason: Arc<AtomicU8>,
}

impl StopSignal {
    const PAUSE: u8 = 1;
    const CANCEL: u8 = 2;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn stop(&self, reason: StopReason) {
        let code = match reason {
            StopReason::Pause => Self::PAUSE,
            StopReason::Cancel => Self::CANCEL,
        };
        self.reason.fetch_max(code, Ordering::SeqCst);
        self.token.cancel();
    }

    pub fn reason(&self) -> Option<StopReason> {
        match self.reason.load(Ordering::SeqCst) {
            Self::PAUSE => Some(StopReason::Pause),
            Self::CANCEL => Some(StopReason::Cancel),
            _ => None,
        }
    }

    pub async fn stopped(&self) {
        self.token.cancelled().await;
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
    let mut id = uuid::Uuid::new_v4().simple().to_string();
    id.truncate(12);
    id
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
    let outcome = run_in_dir(tools, &job_dir, spec, &stop, emit).await;

    if !matches!(outcome, JobOutcome::Paused)
        && let Err(e) = fsutil::remove_dir_all_retry(&job_dir).await
    {
        tracing::warn!(job = spec.job_id, error = %e, "could not remove job directory");
    }
    match &outcome {
        JobOutcome::Completed(info) => {
            tracing::info!(job = spec.job_id, file = %info.file_path, "download completed");
        }
        JobOutcome::Failed(err) => {
            tracing::warn!(job = spec.job_id, code = ?err.code, message = %err.message, "download failed");
        }
        JobOutcome::Cancelled => tracing::info!(job = spec.job_id, "download cancelled"),
        JobOutcome::Paused => tracing::info!(job = spec.job_id, "download paused"),
    }
    outcome
}

async fn run_in_dir(
    tools: &Toolchain,
    job_dir: &Path,
    spec: JobSpec<'_>,
    stop: &StopSignal,
    emit: &(dyn Fn(ProgressSnapshot) + Send + Sync),
) -> JobOutcome {
    let url = match normalize_url(spec.url) {
        Ok(url) => url,
        Err(e) => return JobOutcome::Failed(e),
    };
    if let Err(e) = spec.options.validate() {
        return JobOutcome::Failed(e);
    }
    if let Err(e) = tokio::fs::create_dir_all(spec.dest_dir).await {
        return JobOutcome::Failed(SyphraError::io("cannot create the destination folder", e));
    }
    let out_dir = job_dir.join("out");
    let temp_dir = job_dir.join("tmp");
    let paths = JobPaths {
        out_dir: &out_dir,
        temp_dir: &temp_dir,
    };

    // Reusing the probe's metadata saves a second extraction (fewer requests means
    // fewer bot checks, and the download starts seconds sooner). A resumed job finds
    // the copy saved by its first run. Stream URLs expire, so fall back to a fresh
    // extraction when they fail; partial files are kept for it to continue.
    let info_path = job_dir.join("info.json");
    let have_info = match spec.info_json {
        Some(json) => async {
            tokio::fs::create_dir_all(job_dir).await?;
            tokio::fs::write(&info_path, json).await
        }
        .await
        .is_ok(),
        None => is_fresh(&info_path).await,
    };

    let mut use_cookies = spec.network.cookies_upfront(spec.use_cookies);
    let mut sources = Vec::with_capacity(2);
    if have_info {
        sources.push(Source::InfoJson(&info_path));
    }
    sources.push(Source::Url(&url));

    let mut outcome = JobOutcome::Failed(SyphraError::new(ErrorCode::Unknown, "nothing to run"));
    for (i, source) in sources.iter().enumerate() {
        let last = i + 1 == sources.len();
        outcome = attempt(
            tools,
            *source,
            spec,
            use_cookies,
            paths,
            job_dir,
            stop,
            emit,
        )
        .await;
        if let JobOutcome::Failed(err) = &outcome
            && !use_cookies
            && spec.network.retry_with_cookies(err.code)
        {
            tracing::info!(job = spec.job_id, code = ?err.code, "the site wants a signed-in user; retrying with cookies");
            use_cookies = true;
            outcome = attempt(
                tools,
                *source,
                spec,
                use_cookies,
                paths,
                job_dir,
                stop,
                emit,
            )
            .await;
        }
        match &outcome {
            JobOutcome::Failed(err) if !last && worth_fresh_retry(err.code) => {
                tracing::info!(job = spec.job_id, code = ?err.code, "saved metadata failed; extracting again");
                let _ = tokio::fs::remove_file(&info_path).await;
            }
            _ => break,
        }
    }
    outcome
}

/// Whether `path` exists and is recent enough to reuse.
async fn is_fresh(path: &Path) -> bool {
    let Ok(meta) = tokio::fs::metadata(path).await else {
        return false;
    };
    meta.modified()
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < INFO_JSON_MAX_AGE)
}

fn worth_fresh_retry(code: ErrorCode) -> bool {
    matches!(
        code,
        ErrorCode::Forbidden
            | ErrorCode::FormatUnavailable
            | ErrorCode::Network
            | ErrorCode::Unknown
    )
}

#[allow(clippy::too_many_arguments)]
async fn attempt(
    tools: &Toolchain,
    source: Source<'_>,
    spec: JobSpec<'_>,
    use_cookies: bool,
    paths: JobPaths<'_>,
    job_dir: &Path,
    stop: &StopSignal,
    emit: &(dyn Fn(ProgressSnapshot) + Send + Sync),
) -> JobOutcome {
    for dir in [paths.out_dir, paths.temp_dir] {
        if let Err(e) = tokio::fs::create_dir_all(dir).await {
            return JobOutcome::Failed(SyphraError::io("cannot create the job directory", e));
        }
    }
    let network: Vec<OsString> = match network::ytdlp_args(spec.network, use_cookies, job_dir).await
    {
        Ok(args) => args,
        Err(e) => return JobOutcome::Failed(e),
    };
    let args = ytdlp::args::download_args(
        tools,
        source,
        spec.playlist_item,
        spec.options,
        spec.prefs,
        &network,
        paths,
    );
    tracing::debug!(job = spec.job_id, args = ?ytdlp::args::redact_for_log(&args), "starting yt-dlp");
    let mut child = match process::spawn(&tools.yt_dlp, &args) {
        Ok(child) => child,
        Err(e) => {
            return JobOutcome::Failed(SyphraError::new(
                ErrorCode::DependencyMissing,
                format!("cannot start yt-dlp: {e}"),
            ));
        }
    };

    let mut tracker = ProgressTracker::new();
    let mut throttle = Throttle::default();
    let mut stderr_tail: VecDeque<String> = VecDeque::with_capacity(STDERR_KEEP);
    let mut final_path: Option<PathBuf> = None;
    emit(tracker.snapshot());

    loop {
        tokio::select! {
            biased;
            () = stop.stopped() => {
                let _ = child.kill();
                let _ = child.wait().await;
                return match stop.reason() {
                    Some(StopReason::Pause) => JobOutcome::Paused,
                    _ => JobOutcome::Cancelled,
                };
            }
            line = child.lines.recv() => {
                let Some(line) = line else { break };
                let (text, from_stderr) = match line {
                    StreamLine::Stdout(t) => (t, false),
                    StreamLine::Stderr(t) => (t, true),
                };
                match ytdlp::progress::parse_line(&text) {
                    OutputLine::Download(tick) => tracker.on_tick(tick),
                    OutputLine::Postprocess { name, status } => tracker.on_postprocess(name, &status),
                    OutputLine::Plan(plan) => tracker.set_plan(plan),
                    OutputLine::FinalPath(path) => final_path = Some(PathBuf::from(path)),
                    OutputLine::Other => {
                        if !text.trim().is_empty() {
                            tracing::debug!(job = spec.job_id, line = %text, stderr = from_stderr, "yt-dlp");
                            if from_stderr {
                                if stderr_tail.len() == STDERR_KEEP {
                                    stderr_tail.pop_front();
                                }
                                stderr_tail.push_back(text);
                            }
                        }
                        continue;
                    }
                }
                if throttle.ready(tracker.stage()) {
                    emit(tracker.snapshot());
                }
            }
        }
    }

    // Both pipes closed: yt-dlp is exiting. Wait for the whole process tree.
    let status = match child.wait().await {
        Ok(status) => status,
        Err(e) => {
            return JobOutcome::Failed(SyphraError::new(
                ErrorCode::Unknown,
                format!("waiting for yt-dlp failed: {e}"),
            ));
        }
    };
    let stderr: Vec<String> = stderr_tail.into();
    if !status.success() {
        return JobOutcome::Failed(ytdlp::errors::classify(&stderr, status.code()));
    }

    let produced = final_path
        .filter(|p| p.is_file())
        .or_else(|| fsutil::find_largest_file(paths.out_dir));
    let Some(produced) = produced else {
        return JobOutcome::Failed(
            SyphraError::new(
                ErrorCode::Unknown,
                "yt-dlp finished without producing a file (live streams are skipped)",
            )
            .with_detail(stderr.join("\n")),
        );
    };

    tracker.set_finalizing();
    emit(tracker.snapshot());
    match fsutil::move_into_unique(&produced, spec.dest_dir).await {
        Ok(path) => {
            let size_bytes = tokio::fs::metadata(&path)
                .await
                .ok()
                .map(|m| m.len() as f64);
            JobOutcome::Completed(CompletedInfo {
                file_name: path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                file_path: path.display().to_string(),
                size_bytes,
            })
        }
        Err(e) => JobOutcome::Failed(SyphraError::io(
            "could not move the file into the destination folder",
            e,
        )),
    }
}

#[derive(Default)]
struct Throttle {
    last: Option<Instant>,
    last_stage: Option<Stage>,
}

impl Throttle {
    fn ready(&mut self, stage: Stage) -> bool {
        let now = Instant::now();
        let due = self
            .last
            .is_none_or(|t| now.duration_since(t) >= PROGRESS_INTERVAL);
        if due || self.last_stage != Some(stage) {
            self.last = Some(now);
            self.last_stage = Some(stage);
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_wins_over_pause() {
        let s = StopSignal::new();
        assert_eq!(s.reason(), None);
        s.stop(StopReason::Pause);
        assert_eq!(s.reason(), Some(StopReason::Pause));
        s.stop(StopReason::Cancel);
        assert_eq!(s.reason(), Some(StopReason::Cancel));
        s.stop(StopReason::Pause);
        assert_eq!(s.reason(), Some(StopReason::Cancel));
    }
}
