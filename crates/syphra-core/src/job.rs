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

use std::{
    collections::VecDeque,
    ffi::OsString,
    path::{Component, Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::{
    PROGRESS_INTERVAL,
    deps::Toolchain,
    error::{ErrorCode, SyphraError},
    fsutil,
    network::{self, NetworkOptions},
    options::{DownloadOptions, DownloadPrefs},
    process::{self, Child, StreamLine},
    store::SavedFiles,
    url::normalize_url,
    ytdlp::{
        self,
        args::{JobPaths, Source},
        progress::{OutputLine, ProgressSnapshot, ProgressTracker, RecordingLine, Stage},
    },
};

/// Trailing stderr lines kept for error reports.
const STDERR_KEEP: usize = 200;
/// How long FFmpeg may take to stop recording after Ctrl+C before the recording
/// is cut off and saved as it is.
const RECORDING_END_WAIT: Duration = Duration::from_secs(20);
/// Saved metadata is reused for this long (YouTube stream links last about 6 h).
pub const INFO_JSON_MAX_AGE: Duration = Duration::from_secs(60 * 60);
/// In a job's folder: the files of a finished download, until they are moved
/// into the destination folder ([`KeptFiles`]).
const KEPT_LIST: &str = "kept.json";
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

/// Why a running job is being stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    Pause,
    /// End a live recording and save what it holds.
    Finish,
    /// Syphra is closing and can't wait any longer: stop where it is, even while
    /// saving a recording, and keep the files for next time, as a pause does.
    Abandon,
    Cancel,
}

/// Asks a running job to stop. A cancel wins over everything sent before it, an
/// abandon over a finish or pause, and a finish over a pause.
#[derive(Debug, Clone, Default)]
pub struct StopSignal {
    token: CancellationToken,
    /// Cancelled by a cancel only: it still reaches a recording that is saving.
    cancel: CancellationToken,
    reason: Arc<AtomicU8>,
}

impl StopSignal {
    const PAUSE: u8 = 1;
    const FINISH: u8 = 2;
    const ABANDON: u8 = 3;
    const CANCEL: u8 = 4;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn stop(&self, reason: StopReason) {
        let code = match reason {
            StopReason::Pause => Self::PAUSE,
            StopReason::Finish => Self::FINISH,
            StopReason::Abandon => Self::ABANDON,
            StopReason::Cancel => Self::CANCEL,
        };
        self.reason.fetch_max(code, Ordering::SeqCst);
        if reason == StopReason::Cancel {
            self.cancel.cancel();
        }
        self.token.cancel();
    }

    pub fn reason(&self) -> Option<StopReason> {
        match self.reason.load(Ordering::SeqCst) {
            Self::PAUSE => Some(StopReason::Pause),
            Self::FINISH => Some(StopReason::Finish),
            Self::ABANDON => Some(StopReason::Abandon),
            Self::CANCEL => Some(StopReason::Cancel),
            _ => None,
        }
    }

    pub async fn stopped(&self) {
        self.token.cancelled().await;
    }

    async fn cancelled(&self) {
        self.cancel.cancelled().await;
    }

    /// How a job stopped by this signal ends: paused, or else cancelled (a
    /// recording asked to finish before it recorded anything has nothing to save).
    pub fn outcome(&self) -> JobOutcome {
        match self.reason() {
            Some(StopReason::Pause | StopReason::Abandon) => JobOutcome::Paused,
            _ => JobOutcome::Cancelled,
        }
    }

    /// Whether moving the files into place should stop: on anything but a
    /// finish, which is how a recording gets saved.
    fn stops_saving(&self) -> bool {
        self.reason()
            .is_some_and(|reason| reason != StopReason::Finish)
    }

    fn saving_interrupt(&self) -> fsutil::Interrupt {
        let stop = self.clone();
        Arc::new(move || stop.stops_saving())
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

/// The job's folder holds a finished download that wasn't moved into its folder
/// yet: its next run moves it ([`save_kept_download`]) instead of downloading.
pub fn has_kept_download(jobs_root: &Path, job_id: &str) -> bool {
    jobs_root.join(job_id).join(KEPT_LIST).is_file()
}

/// Where a kept download is (its folder of chapter files, or its file), to show
/// it in the file manager.
pub fn kept_download_path(jobs_root: &Path, job_id: &str) -> Option<PathBuf> {
    let job_dir = jobs_root.join(job_id);
    let (files, _) = KeptFiles::from_list(&job_dir, std::fs::read(job_dir.join(KEPT_LIST)))?;
    Some(
        files
            .chapters_dir
            .filter(|d| d.is_dir())
            .unwrap_or(files.main),
    )
}

/// Move a kept download into `dest_dir`: what a run made but couldn't move (the
/// drive was full or gone), or didn't get to (Syphra stopped meanwhile). Nothing
/// is downloaded again, and a cancel keeps the download.
pub async fn save_kept_download(
    jobs_root: &Path,
    job_id: &str,
    dest_dir: &Path,
    stop: StopSignal,
    emit: &(dyn Fn(ProgressSnapshot) + Send + Sync),
) -> JobOutcome {
    let job_dir = jobs_root.join(job_id);
    let log = move_log(&job_dir);
    // A move cut short is taken back first, so the files are all where listed.
    let taken_back = log.undo().await;
    let mut tracker = ProgressTracker::new();
    tracker.set_finalizing();
    emit(tracker.snapshot());
    let outcome = match KeptFiles::read(&job_dir).await {
        Some((files, height)) => {
            tracing::info!(job = job_id, "saving the download kept in the job folder");
            kept_when_cancelled(place_files(&files, dest_dir, height, &stop, &log).await)
        }
        // Moved by a try cut short, maybe whole, onto a drive that is gone now.
        None if !taken_back => JobOutcome::Failed(SyphraError::new(
            ErrorCode::NotSaved,
            "the download was being moved into a folder that can't be reached now: connect its drive, then choose Save again",
        )),
        None => JobOutcome::Failed(SyphraError::new(
            ErrorCode::FileSystem,
            "the download kept to be saved is gone: download it again",
        )),
    };
    end_run(job_id, &job_dir, &outcome).await;
    outcome
}

/// A live recording that starts over (Syphra was closed without saving it, or
/// the computer turned off) first saves what its earlier run recorded, as a
/// file of its own, before FFmpeg writes over it. This comes before anything
/// that could end the run, so nothing ends it with that recording deleted.
///
/// None when there was nothing to save, or it was saved: the recording goes
/// on. Else how the job ends instead: with the earlier recording kept for its
/// next run to move (it couldn't be moved, or the job was paused or cancelled
/// while it was), or saved (the recording was asked to finish meanwhile).
pub async fn save_earlier_recording(
    jobs_root: &Path,
    job_id: &str,
    dest_dir: &Path,
    stop: &StopSignal,
    emit: &(dyn Fn(ProgressSnapshot) + Send + Sync),
) -> Option<JobOutcome> {
    let job_dir = jobs_root.join(job_id);
    let log = move_log(&job_dir);
    log.undo().await;
    let found = recording_left_behind(&[&job_dir.join("tmp"), &job_dir.join("out")])?;
    tracing::info!(job = job_id, file = %found.display(), "saving what the recording's earlier run recorded");
    let mut tracker = ProgressTracker::new();
    tracker.set_finalizing();
    emit(tracker.snapshot());
    let outcome = kept_when_cancelled(save_as_is(&job_dir, found, dest_dir, stop).await);
    match &outcome {
        JobOutcome::Completed(info) => {
            tracing::info!(job = job_id, file = %info.file_path, "saved what the recording's earlier run recorded");
            // The recording goes on: its own files are listed when it ends.
            KeptFiles::forget(&job_dir).await;
            if stop.reason() != Some(StopReason::Finish) {
                return None;
            }
        }
        // Found again by the next run, which then goes on recording: listed,
        // it would only be moved, and the job end there.
        JobOutcome::Paused => KeptFiles::forget(&job_dir).await,
        _ => {}
    }
    end_run(job_id, &job_dir, &outcome).await;
    Some(outcome)
}

/// How a job ends that was cancelled while it held a finished download not
/// moved into its folder yet: that is kept, to save again. Only removing the
/// job deletes it.
pub fn cancelled_with_download_kept() -> SyphraError {
    SyphraError::new(
        ErrorCode::NotSaved,
        "cancelled before the download was moved into its folder; the file is kept",
    )
}

/// A cancel stops a move of what an earlier run made, and the job ends, but
/// what it was moving stays (see [`cancelled_with_download_kept`]).
fn kept_when_cancelled(outcome: JobOutcome) -> JobOutcome {
    match outcome {
        JobOutcome::Cancelled => JobOutcome::Failed(cancelled_with_download_kept()),
        other => other,
    }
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

/// A finished download's files, listed in its job folder before they are moved
/// into place: if the move fails, or Syphra stops during it, the job's next run
/// moves them instead of downloading again. Paths are inside the job folder.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeptFiles {
    main: PathBuf,
    chapters_dir: Option<PathBuf>,
    #[serde(default)]
    subtitles: Vec<PathBuf>,
    #[serde(default)]
    thumbnails: Vec<PathBuf>,
    height: Option<u32>,
    /// The name the main file is saved under, when not its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    save_as: Option<String>,
}

impl KeptFiles {
    /// The list for `files`, if every one is inside `job_dir`.
    fn new(files: &fsutil::DownloadFiles, height: Option<u32>, job_dir: &Path) -> Option<Self> {
        let inside = |p: &Path| p.strip_prefix(job_dir).ok().map(Path::to_path_buf);
        let mut kept = Self {
            main: inside(&files.main)?,
            chapters_dir: match &files.chapters_dir {
                Some(dir) => Some(inside(dir)?),
                None => None,
            },
            subtitles: Vec::new(),
            thumbnails: Vec::new(),
            height,
            save_as: files.save_as.clone(),
        };
        for sidecar in &files.sidecars {
            let path = inside(&sidecar.path)?;
            match sidecar.kind {
                fsutil::SidecarKind::Subtitle => kept.subtitles.push(path),
                fsutil::SidecarKind::Thumbnail => kept.thumbnails.push(path),
            }
        }
        Some(kept)
    }

    /// The files listed, if the download is still there. Only paths inside
    /// `job_dir` are taken.
    fn files(self, job_dir: &Path) -> Option<(fsutil::DownloadFiles, Option<u32>)> {
        let inside = |p: &Path| {
            let plain = p.components().all(|c| matches!(c, Component::Normal(_)));
            (plain && !p.as_os_str().is_empty()).then(|| job_dir.join(p))
        };
        let main = inside(&self.main)?;
        let chapters_dir = match &self.chapters_dir {
            Some(dir) => Some(inside(dir)?),
            None => None,
        };
        let subtitles = self
            .subtitles
            .iter()
            .map(|p| (p, fsutil::SidecarKind::Subtitle));
        let thumbnails = self
            .thumbnails
            .iter()
            .map(|p| (p, fsutil::SidecarKind::Thumbnail));
        let sidecars = subtitles
            .chain(thumbnails)
            .filter_map(|(p, kind)| {
                Some(fsutil::Sidecar {
                    path: inside(p)?,
                    kind,
                })
            })
            .filter(|s| s.path.is_file())
            .collect();
        // An empty file is no download: the name a move held for it, say.
        let main_there = std::fs::metadata(&main).is_ok_and(|m| m.is_file() && m.len() > 0);
        let there = main_there || chapters_dir.as_ref().is_some_and(|d| d.is_dir());
        there.then_some((
            fsutil::DownloadFiles {
                main,
                chapters_dir,
                sidecars,
                save_as: self.save_as,
            },
            self.height,
        ))
    }

    /// List `files` in `job_dir`. Best effort: the move is tried either way.
    async fn write(job_dir: &Path, files: &fsutil::DownloadFiles, height: Option<u32>) {
        use tokio::io::AsyncWriteExt;
        let Some(kept) = Self::new(files, height, job_dir) else {
            tracing::warn!("the download isn't inside its job folder; not listing it");
            return;
        };
        let written = async {
            let json = serde_json::to_vec(&kept).map_err(std::io::Error::other)?;
            // Whole or not at all, and on the disk before it takes the name: a
            // torn list, or an empty one left by a power cut, would lose the
            // download.
            let scratch = job_dir.join(format!("{KEPT_LIST}.part"));
            let mut file = tokio::fs::File::create(&scratch).await?;
            file.write_all(&json).await?;
            file.sync_all().await?;
            drop(file);
            fsutil::rename_retry(&scratch, &job_dir.join(KEPT_LIST)).await
        }
        .await;
        if let Err(e) = written {
            tracing::warn!(error = %e, "could not list the download's files");
        }
    }

    async fn read(job_dir: &Path) -> Option<(fsutil::DownloadFiles, Option<u32>)> {
        Self::from_list(job_dir, tokio::fs::read(job_dir.join(KEPT_LIST)).await)
    }

    /// The files the list `text` names, if the download is still there. A list
    /// that can't be read (the computer turned off as it was written) is made up
    /// from what the job folder holds instead.
    fn from_list(
        job_dir: &Path,
        text: std::io::Result<Vec<u8>>,
    ) -> Option<(fsutil::DownloadFiles, Option<u32>)> {
        let error = match text {
            Ok(text) => match serde_json::from_slice::<Self>(&text) {
                Ok(kept) => return kept.files(job_dir),
                Err(e) => e.to_string(),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(e) => e.to_string(),
        };
        tracing::warn!(%error, "the list of the kept download can't be read; looking for the download itself");
        Self::found(job_dir).map(|files| (files, None))
    }

    /// The download in `job_dir`, unlisted: the biggest media file in its `out`
    /// folder, with its chapter files, subtitles and thumbnail, else what a
    /// recording left behind.
    fn found(job_dir: &Path) -> Option<fsutil::DownloadFiles> {
        let out = job_dir.join("out");
        let finished = std::fs::read_dir(&out)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let path = entry.path();
                let meta = entry.metadata().ok()?;
                (meta.is_file() && meta.len() > 0 && fsutil::is_media_file(&path))
                    .then_some((meta.len(), path))
            })
            .max_by_key(|(len, _)| *len)
            .map(|(_, path)| path);
        if let Some(main) = finished {
            return Some(fsutil::DownloadFiles {
                chapters_dir: fsutil::find_folder_with_files(&out),
                sidecars: fsutil::find_sidecars(&main, true, true),
                main,
                save_as: None,
            });
        }
        let found = recording_left_behind(&[&job_dir.join("tmp"), &out])?;
        Some(fsutil::DownloadFiles {
            save_as: as_saved_recording(&found),
            main: found,
            chapters_dir: None,
            sidecars: Vec::new(),
        })
    }

    async fn forget(job_dir: &Path) {
        let _ = tokio::fs::remove_file(job_dir.join(KEPT_LIST)).await;
    }
}

/// Move a finished download into `dest_dir`. A pause or cancel stops a move onto
/// another drive, and the job ends as that stop says; any other failure keeps
/// the files, for the job's next run to move. The steps are written down in
/// `log` meanwhile, for a move a crash cuts short to be taken back.
async fn place_files(
    files: &fsutil::DownloadFiles,
    dest_dir: &Path,
    height: Option<u32>,
    stop: &StopSignal,
    log: &fsutil::MoveLog,
) -> JobOutcome {
    let placed = fsutil::place_download(files, dest_dir, &stop.saving_interrupt(), log).await;
    if placed.is_ok() {
        log.clear().await;
    } else {
        // Taken back by the move itself, as far as it could be: the rest when
        // it can (the drive was pulled out, say), by the next try.
        log.undo().await;
    }
    match placed {
        Ok(placed) => JobOutcome::Completed(CompletedInfo {
            file_name: placed
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            file_path: placed.path.display().to_string(),
            size_bytes: (placed.bytes > 0).then_some(placed.bytes as f64),
            saved: SavedFiles {
                renamed: placed.renamed,
                height,
                chapters: placed.chapters,
                subtitle_files: placed.subtitle_files,
                thumbnail_file: placed.thumbnail_file,
            },
        }),
        Err(_) if stop.stops_saving() => stop.outcome(),
        Err(e) => JobOutcome::Failed(SyphraError::new(
            ErrorCode::NotSaved,
            format!("could not move the download into the destination folder: {e}"),
        )),
    }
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
    // Only FFmpeg cuts time ranges, and through this proxy it would connect to
    // the site directly (see download_args). The window says so before queuing.
    if spec.options.trim.is_some() && !spec.network.ffmpeg_can_use_proxy() {
        return JobOutcome::Failed(SyphraError::invalid_options(
            "clips are cut by FFmpeg, which can only use an http:// proxy: download the whole video, or switch to an http:// proxy",
        ));
    }
    // FFmpeg records live streams too.
    if spec.options.is_live() && !spec.network.ffmpeg_can_use_proxy() {
        return JobOutcome::Failed(SyphraError::invalid_options(
            "live streams are recorded by FFmpeg, which can only use an http:// proxy: switch to an http:// proxy to record one",
        ));
    }
    if let Err(e) = tokio::fs::create_dir_all(spec.dest_dir).await {
        return JobOutcome::Failed(SyphraError::io("cannot create the destination folder", e));
    }
    // A recording that starts over saved its earlier part already
    // (`save_earlier_recording`).
    let out_dir = job_dir.join("out");
    let temp_dir = job_dir.join("tmp");
    let attempt = Attempt {
        tools,
        spec,
        paths: JobPaths {
            out_dir: &out_dir,
            temp_dir: &temp_dir,
        },
        job_dir,
        stop,
        emit,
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
    // A live stream's links change as it goes, and one waiting to start has none
    // yet: a recording always looks it up afresh.
    if have_info && !spec.options.is_live() {
        sources.push(Source::InfoJson(&info_path));
    }
    sources.push(Source::Url(&url));

    let mut outcome = JobOutcome::Failed(SyphraError::new(ErrorCode::Unknown, "nothing to run"));
    for (i, source) in sources.iter().enumerate() {
        let last = i + 1 == sources.len();
        outcome = attempt.run(*source, use_cookies).await;
        if let JobOutcome::Failed(err) = &outcome
            && !use_cookies
            && spec.network.retry_with_cookies(err.code)
        {
            tracing::info!(job = spec.job_id, code = ?err.code, "the site wants a signed-in user; retrying with cookies");
            use_cookies = true;
            outcome = attempt.run(*source, use_cookies).await;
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

/// What stays the same across the attempts of one download (a saved-metadata
/// run, a fresh one, each perhaps again with cookies).
struct Attempt<'a> {
    tools: &'a Toolchain,
    spec: JobSpec<'a>,
    paths: JobPaths<'a>,
    job_dir: &'a Path,
    stop: &'a StopSignal,
    emit: &'a (dyn Fn(ProgressSnapshot) + Send + Sync),
}

/// What yt-dlp printed while it ran, for the steps after it exits.
struct Output {
    tracker: ProgressTracker,
    stderr_tail: VecDeque<String>,
    final_path: Option<PathBuf>,
    height: Option<u32>,
}

impl Attempt<'_> {
    /// One run of yt-dlp, from `source`, to its outcome.
    async fn run(&self, source: Source<'_>, use_cookies: bool) -> JobOutcome {
        let mut child = match self.start(source, use_cookies).await {
            Ok(child) => child,
            Err(e) => return JobOutcome::Failed(e),
        };
        let output = match self.follow(&mut child).await {
            Ok(output) => output,
            Err(stopped) => return stopped,
        };
        self.conclude(child, output).await
    }

    /// Prepare the job's folders and start yt-dlp.
    async fn start(&self, source: Source<'_>, use_cookies: bool) -> Result<Child, SyphraError> {
        for dir in [self.paths.out_dir, self.paths.temp_dir] {
            if let Err(e) = tokio::fs::create_dir_all(dir).await {
                return Err(SyphraError::io("cannot create the job directory", e));
            }
        }
        let cookies: Vec<OsString> =
            network::cookie_args(self.spec.network, use_cookies, self.job_dir).await?;
        let network = ytdlp::args::NetworkArgs {
            cookies: &cookies,
            ffmpeg_cant_use_proxy: !self.spec.network.ffmpeg_can_use_proxy(),
        };
        let args = ytdlp::args::download_args(
            self.tools,
            source,
            self.spec.playlist_item,
            self.spec.options,
            self.spec.prefs,
            network,
            self.paths,
        );
        tracing::debug!(job = self.spec.job_id, args = ?ytdlp::args::redact_for_log(&args), "starting yt-dlp");
        let env = network::proxy_env(self.spec.network);
        process::spawn(&self.tools.yt_dlp, &args, &env).map_err(|e| {
            SyphraError::new(
                ErrorCode::DependencyMissing,
                format!("cannot start yt-dlp: {e}"),
            )
        })
    }

    /// Read yt-dlp's output until both pipes close, sending progress. A stop kills
    /// it and ends the attempt with the stop's outcome instead. A recording asked
    /// to finish gets Ctrl+C instead, and is followed while yt-dlp saves it.
    async fn follow(&self, child: &mut Child) -> Result<Output, JobOutcome> {
        let mut tracker = ProgressTracker::new();
        let mut throttle = Throttle::default();
        let mut stderr_tail: VecDeque<String> = VecDeque::with_capacity(STDERR_KEEP);
        let mut final_path: Option<PathBuf> = None;
        let mut height: Option<u32> = None;
        // When the recording must have stopped by, once asked to.
        let mut ending: Option<tokio::time::Instant> = None;
        let mut recording_ended = false;
        (self.emit)(tracker.snapshot());

        loop {
            let deadline = ending.filter(|_| !recording_ended);
            tokio::select! {
                biased;
                () = self.stop.stopped(), if ending.is_none() => {
                    if self.stop.reason() == Some(StopReason::Finish) && tracker.is_recording() {
                        if recording_ended || tracker.stage() != Stage::Recording {
                            // Being saved already: Ctrl+C would cut that short.
                            ending = Some(tokio::time::Instant::now());
                            recording_ended = true;
                            continue;
                        }
                        match child.interrupt().await {
                            Ok(()) => {
                                tracing::info!(job = self.spec.job_id, "ending the recording");
                                ending = Some(tokio::time::Instant::now() + RECORDING_END_WAIT);
                                tracker.set_saving();
                                (self.emit)(tracker.snapshot());
                                continue;
                            }
                            Err(e) => {
                                tracing::warn!(job = self.spec.job_id, error = %e, "could not end the recording; saving it as it is");
                                return Err(self.cut_recording(child).await);
                            }
                        }
                    }
                    let _ = child.kill();
                    let _ = child.wait().await;
                    return Err(self.stop.outcome());
                }
                () = self.stop.cancelled(), if ending.is_some() => {
                    let _ = child.kill();
                    let _ = child.wait().await;
                    return Err(JobOutcome::Cancelled);
                }
                () = tokio::time::sleep_until(deadline.unwrap_or_else(tokio::time::Instant::now)), if deadline.is_some() => {
                    tracing::warn!(job = self.spec.job_id, "the recording didn't stop; saving it as it is");
                    return Err(self.cut_recording(child).await);
                }
                line = child.lines.recv() => {
                    let Some(line) = line else { break };
                    let (text, from_stderr) = match line {
                        StreamLine::Stdout(t) => (t, false),
                        StreamLine::Stderr(t) => (t, true),
                    };
                    if !from_stderr && let Some(line) = ytdlp::progress::parse_recording(&text) {
                        recording_ended |= line == RecordingLine::Ended;
                        tracker.on_recording(line);
                        if throttle.ready(tracker.stage()) {
                            (self.emit)(tracker.snapshot());
                        }
                        continue;
                    }
                    match ytdlp::progress::parse_line(&text) {
                        OutputLine::Download(tick) => tracker.on_tick(tick),
                        OutputLine::Postprocess { name, status } => tracker.on_postprocess(name, &status),
                        OutputLine::Plan(plan) => tracker.set_plan(plan),
                        OutputLine::FinalPath(path) => final_path = Some(PathBuf::from(path)),
                        OutputLine::Height(h) => height = h,
                        OutputLine::Other => {
                            if !text.trim().is_empty() {
                                let text = ytdlp::errors::scrub(text);
                                tracing::debug!(job = self.spec.job_id, line = %text, stderr = from_stderr, "yt-dlp");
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
                        (self.emit)(tracker.snapshot());
                    }
                }
            }
        }
        Ok(Output {
            tracker,
            stderr_tail,
            final_path,
            height,
        })
    }

    /// Both pipes closed: yt-dlp is exiting. Its exit status decides, then the
    /// files it made are moved into the destination folder.
    async fn conclude(&self, mut child: Child, output: Output) -> JobOutcome {
        let Output {
            mut tracker,
            stderr_tail,
            final_path,
            height,
        } = output;
        // Wait for the whole process tree.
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
            let error = ytdlp::errors::classify(&stderr, status.code());
            if tracker.is_recording() {
                // Cut off (the stream or the connection failed) or a step after
                // it failed: what was recorded is still worth keeping.
                tracing::warn!(job = self.spec.job_id, code = ?error.code, message = %error.message, "the recording ended with an error; saving what it holds");
                match self.save_recording_as_is().await {
                    // Nothing to save: yt-dlp's error says why.
                    JobOutcome::Failed(e) if e.code != ErrorCode::NotSaved => {}
                    // Saved, kept to save again, or stopped while saving.
                    saved => return saved,
                }
            }
            return JobOutcome::Failed(error);
        }

        let main = final_path
            .filter(|p| p.is_file())
            .or_else(|| fsutil::find_largest_file(self.paths.out_dir));
        let Some(main) = main else {
            return JobOutcome::Failed(
                SyphraError::new(
                    ErrorCode::Unknown,
                    "yt-dlp finished without saving a file (a download skips a stream that's live: add it again on its own to record it)",
                )
                .with_detail(stderr.join("\n")),
            );
        };
        let options = self.spec.options;
        let files = fsutil::DownloadFiles {
            // A video without chapters has no such folder: the whole file is saved.
            chapters_dir: options
                .wants_chapter_split()
                .then(|| fsutil::find_folder_with_files(self.paths.out_dir))
                .flatten(),
            sidecars: fsutil::find_sidecars(
                &main,
                options.wants_subtitle_files(),
                options.thumbnail_file,
            ),
            main,
            save_as: None,
        };

        tracker.set_finalizing();
        (self.emit)(tracker.snapshot());
        // An audio preset can fall back to a stream with video and keep only its
        // sound.
        self.place(&files, height.filter(|_| !options.preset.is_audio_only()))
            .await
    }

    /// The recording couldn't be ended the usual way: stop yt-dlp and save what
    /// FFmpeg wrote so far as it is.
    async fn cut_recording(&self, child: &mut Child) -> JobOutcome {
        let _ = child.kill();
        let _ = child.wait().await;
        self.save_recording_as_is().await
    }

    /// Save the recording yt-dlp left behind without its last steps.
    async fn save_recording_as_is(&self) -> JobOutcome {
        let Some(found) = recording_left_behind(&[self.paths.temp_dir, self.paths.out_dir]) else {
            return JobOutcome::Failed(SyphraError::new(
                ErrorCode::Unknown,
                "the recording left no file to save",
            ));
        };
        tracing::info!(job = self.spec.job_id, file = %found.display(), "saving the recording as it is");
        save_as_is(self.job_dir, found, self.spec.dest_dir, self.stop).await
    }

    async fn place(&self, files: &fsutil::DownloadFiles, height: Option<u32>) -> JobOutcome {
        keep_and_place(self.job_dir, files, height, self.spec.dest_dir, self.stop).await
    }
}

/// Move what was made into the destination folder, listing it in the job
/// folder first: if it can't be moved, or Syphra stops meanwhile, it is kept for
/// the job's next run to move.
async fn keep_and_place(
    job_dir: &Path,
    files: &fsutil::DownloadFiles,
    height: Option<u32>,
    dest_dir: &Path,
    stop: &StopSignal,
) -> JobOutcome {
    KeptFiles::write(job_dir, files, height).await;
    place_files(files, dest_dir, height, stop, &move_log(job_dir)).await
}

/// Save `found`, a recording yt-dlp left behind without its last steps: the
/// `.part` FFmpeg was writing, saved under a name for what it holds (an HLS
/// stream is recorded as MPEG-TS, which every player reads: `.ts`), or the file
/// it had become. The cover and details may be missing from it. It is moved
/// straight into the destination folder under that name, so nothing but the
/// move can fail, and a move that fails keeps it.
async fn save_as_is(
    job_dir: &Path,
    found: PathBuf,
    dest_dir: &Path,
    stop: &StopSignal,
) -> JobOutcome {
    let files = fsutil::DownloadFiles {
        save_as: as_saved_recording(&found),
        main: found,
        chapters_dir: None,
        sidecars: Vec::new(),
    };
    keep_and_place(job_dir, &files, None, dest_dir, stop).await
}

/// The biggest media file, or `.part` of one, directly inside these folders: a
/// recording yt-dlp didn't get to finish.
fn recording_left_behind(dirs: &[&Path]) -> Option<PathBuf> {
    dirs.iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let meta = entry.metadata().ok()?;
            let media = fsutil::is_media_file(&path) || finished_name(&path).is_some();
            (meta.is_file() && media && meta.len() > 0).then_some((meta.len(), path))
        })
        .max_by_key(|(len, _)| *len)
        .map(|(_, path)| path)
}

/// `v.mp4.part` → `v.mp4`: the name a recording FFmpeg is writing will get.
fn finished_name(path: &Path) -> Option<&Path> {
    let name = path.file_name()?.to_str()?;
    let finished = Path::new(name.strip_suffix(".part")?);
    fsutil::is_media_file(finished).then_some(finished)
}

/// The name to save a cut-off recording (`v.mp4.part`) under, by what it holds:
/// FFmpeg records an HLS stream as MPEG-TS whatever its final name (`v.ts`), and
/// others in their own format (`v.flv`, `v.mp3`). Else the name it would have had.
fn as_saved_recording(path: &Path) -> Option<String> {
    let finished = finished_name(path)?;
    let ext = container_of(path).or_else(|| finished.extension()?.to_str())?;
    Some(finished.with_extension(ext).to_str()?.to_owned())
}

/// The kind of media file `path` holds, by its first bytes, as an extension.
fn container_of(path: &Path) -> Option<&'static str> {
    use std::io::Read;
    let mut head = Vec::with_capacity(189);
    std::fs::File::open(path)
        .ok()?
        .take(189)
        .read_to_end(&mut head)
        .ok()?;
    let at = |i: usize, bytes: &[u8]| head.get(i..i + bytes.len()) == Some(bytes);
    Some(
        if at(0, &[0x47]) && head.get(188).is_none_or(|b| *b == 0x47) {
            "ts"
        } else if at(0, b"FLV") {
            "flv"
        } else if at(4, b"ftyp") {
            "mp4"
        } else if at(0, b"OggS") {
            "ogg"
        } else if at(0, &[0x1A, 0x45, 0xDF, 0xA3]) {
            "mkv"
        } else if at(0, b"ID3") {
            "mp3"
        } else if head.len() >= 2 && head[0] == 0xFF && head[1] & 0xE0 == 0xE0 {
            // An audio frame: AAC's ADTS has no layer, MPEG audio (MP3) has one.
            if head[1] & 0x06 == 0 { "aac" } else { "mp3" }
        } else {
            return None;
        },
    )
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

    #[tokio::test]
    async fn a_finish_can_still_be_cancelled() {
        let s = StopSignal::new();
        s.stop(StopReason::Pause);
        s.stop(StopReason::Finish);
        assert_eq!(s.reason(), Some(StopReason::Finish));
        s.stop(StopReason::Pause);
        assert_eq!(s.reason(), Some(StopReason::Finish));
        // Nothing recorded yet: there's nothing to save.
        assert!(matches!(s.outcome(), JobOutcome::Cancelled));
        let cancelled = tokio::time::timeout(Duration::from_millis(20), s.cancelled()).await;
        assert!(cancelled.is_err(), "a finish isn't a cancel");
        s.stop(StopReason::Cancel);
        s.cancelled().await;
        assert_eq!(s.reason(), Some(StopReason::Cancel));
    }

    #[test]
    fn only_a_finish_lets_saving_go_on() {
        let s = StopSignal::new();
        assert!(!s.stops_saving());
        s.stop(StopReason::Finish);
        assert!(!s.stops_saving(), "how a recording is saved");
        // Closing can't wait any longer: it stops and keeps what's there.
        s.stop(StopReason::Abandon);
        s.stop(StopReason::Pause);
        assert_eq!(s.reason(), Some(StopReason::Abandon));
        assert!(s.stops_saving());
        assert!(matches!(s.outcome(), JobOutcome::Paused));
        s.stop(StopReason::Cancel);
        assert!(matches!(s.outcome(), JobOutcome::Cancelled));
    }

    #[test]
    fn a_cut_off_recording_is_saved_as_what_it_holds() {
        let dir = tempfile::tempdir().unwrap();
        let (tmp, out) = (dir.path().join("tmp"), dir.path().join("out"));
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        assert_eq!(recording_left_behind(&[&tmp, &out]), None);
        // MPEG-TS: a sync byte every 188 bytes.
        let mut ts = vec![0u8; 4000];
        (ts[0], ts[188]) = (0x47, 0x47);
        std::fs::write(tmp.join("Ep. 3 [x].mp4.part"), ts).unwrap();
        std::fs::write(tmp.join("Ep. 3 [x].mp4.part-Frag7"), vec![0u8; 9000]).unwrap();
        std::fs::write(tmp.join("Ep. 3 [x].info.json"), vec![0u8; 9000]).unwrap();
        std::fs::write(out.join("Ep. 3 [x].jpg"), vec![0u8; 9000]).unwrap();
        let found = recording_left_behind(&[&tmp, &out]).unwrap();
        assert_eq!(found, tmp.join("Ep. 3 [x].mp4.part"));
        assert_eq!(as_saved_recording(&found).as_deref(), Some("Ep. 3 [x].ts"));
        // A finished file keeps its name; anything else isn't a recording.
        assert_eq!(as_saved_recording(&out.join("Ep. 3 [x].mp4")), None);
        assert_eq!(as_saved_recording(&out.join("notes.txt.part")), None);
        // Streams sent over plain HTTP are recorded in their own format.
        for (name, head, saved) in [
            ("Radio.mp3.part", &b"ID3\x04\0"[..], "Radio.mp3"),
            ("Radio.aac.part", &[0xFF, 0xF1, 0x50][..], "Radio.aac"),
            ("Show.mp4.part", &b"FLV\x01\x05"[..], "Show.flv"),
            ("Show.webm.part", &[0x1A, 0x45, 0xDF, 0xA3][..], "Show.mkv"),
            ("Odd.mp4.part", &b"????"[..], "Odd.mp4"),
        ] {
            let part = out.join(name);
            std::fs::write(&part, head).unwrap();
            assert_eq!(as_saved_recording(&part).as_deref(), Some(saved), "{name}");
            std::fs::remove_file(part).unwrap();
        }
        std::fs::write(out.join("Ep. 3 [x].mp4"), vec![0u8; 5000]).unwrap();
        assert_eq!(
            recording_left_behind(&[&tmp, &out]),
            Some(out.join("Ep. 3 [x].mp4"))
        );
    }

    #[tokio::test]
    async fn a_download_that_cant_be_moved_is_kept_and_saved_later() {
        let root = tempfile::tempdir().unwrap();
        let job_dir = root.path().join("job1");
        let out = job_dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("v.mp4"), b"video").unwrap();
        std::fs::write(out.join("v.en.srt"), b"subs").unwrap();
        let files = fsutil::DownloadFiles {
            main: out.join("v.mp4"),
            chapters_dir: None,
            sidecars: fsutil::find_sidecars(&out.join("v.mp4"), true, false),
            save_as: None,
        };
        KeptFiles::write(&job_dir, &files, Some(720)).await;
        assert!(has_kept_download(root.path(), "job1"));
        assert_eq!(
            kept_download_path(root.path(), "job1"),
            Some(out.join("v.mp4"))
        );
        let save = |dest: PathBuf| {
            let root = root.path().to_path_buf();
            async move { save_kept_download(&root, "job1", &dest, StopSignal::new(), &|_| {}).await }
        };

        // The folder can't be made (a file has its name): kept, to save again.
        let blocked = root.path().join("blocked");
        std::fs::write(&blocked, b"a file").unwrap();
        let outcome = save(blocked).await;
        assert!(
            matches!(&outcome, JobOutcome::Failed(e) if e.code == ErrorCode::NotSaved),
            "{outcome:?}"
        );
        assert!(outcome.keeps_files());
        assert!(out.join("v.mp4").is_file() && out.join("v.en.srt").is_file());

        // Saved: the job folder goes.
        let dest = root.path().join("dest");
        let outcome = save(dest.clone()).await;
        let JobOutcome::Completed(info) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(
            (info.saved.height, info.saved.subtitle_files),
            (Some(720), 1)
        );
        assert_eq!(std::fs::read(dest.join("v.mp4")).unwrap(), b"video");
        assert!(dest.join("v.en.srt").is_file());
        assert!(!job_dir.exists());

        // Nothing left to save: a plain failure, which keeps nothing.
        let outcome = save(dest).await;
        assert!(matches!(&outcome, JobOutcome::Failed(e) if e.code == ErrorCode::FileSystem));
        assert!(!outcome.keeps_files());
    }

    #[tokio::test]
    async fn a_move_cut_short_is_taken_back_and_saved_again() {
        let root = tempfile::tempdir().unwrap();
        let job_dir = root.path().join("job1");
        let out = job_dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("v.mp4"), b"video").unwrap();
        let files = fsutil::DownloadFiles {
            main: out.join("v.mp4"),
            chapters_dir: None,
            sidecars: Vec::new(),
            save_as: None,
        };
        KeptFiles::write(&job_dir, &files, None).await;
        // The computer turned off once the file was moved, before the job ended.
        let dest = root.path().join("dest");
        fsutil::place_download(&files, &dest, &fsutil::uninterrupted(), &move_log(&job_dir))
            .await
            .unwrap();
        let outcome =
            save_kept_download(root.path(), "job1", &dest, StopSignal::new(), &|_| {}).await;
        let JobOutcome::Completed(info) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(info.file_name, "v.mp4", "not numbered after itself");
        assert_eq!(std::fs::read(dest.join("v.mp4")).unwrap(), b"video");
        assert!(!job_dir.exists());
    }

    #[tokio::test]
    async fn cancelling_the_move_of_a_kept_download_keeps_it() {
        let root = tempfile::tempdir().unwrap();
        let job_dir = root.path().join("job1");
        let chapters = job_dir.join("out").join("Talk");
        std::fs::create_dir_all(&chapters).unwrap();
        std::fs::write(job_dir.join("out").join("Talk.mp4"), b"whole").unwrap();
        std::fs::write(chapters.join("01.mp4"), b"one").unwrap();
        std::fs::write(chapters.join("02.mp4"), b"two").unwrap();
        let files = fsutil::DownloadFiles {
            main: job_dir.join("out").join("Talk.mp4"),
            chapters_dir: Some(chapters.clone()),
            sidecars: Vec::new(),
            save_as: None,
        };
        KeptFiles::write(&job_dir, &files, None).await;
        // "Save again", cancelled: chapter files are moved one by one, and a
        // cancel stops them before the next (a file onto another drive, within
        // its copy).
        let stop = StopSignal::new();
        stop.stop(StopReason::Cancel);
        let dest = root.path().join("dest");
        let outcome = save_kept_download(root.path(), "job1", &dest, stop, &|_| {}).await;
        assert!(
            matches!(&outcome, JobOutcome::Failed(e) if e.code == ErrorCode::NotSaved),
            "{outcome:?}"
        );
        assert!(outcome.keeps_files());
        assert!(chapters.join("01.mp4").is_file() && chapters.join("02.mp4").is_file());
        assert!(has_kept_download(root.path(), "job1"));
        assert!(!dest.join("Talk").exists());
    }

    #[tokio::test]
    async fn a_kept_download_moved_onto_a_drive_that_went_away_waits_for_it() {
        let root = tempfile::tempdir().unwrap();
        let job_dir = root.path().join("job1");
        let out = job_dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("v.mp4"), b"video").unwrap();
        let files = fsutil::DownloadFiles {
            main: out.join("v.mp4"),
            chapters_dir: None,
            sidecars: Vec::new(),
            save_as: None,
        };
        KeptFiles::write(&job_dir, &files, None).await;
        // Moved whole, then Syphra stopped before the job ended, and the drive
        // was pulled out before the next try: the download is on it, not gone.
        let (drive, away) = (root.path().join("usb"), root.path().join("usb-away"));
        let dest = drive.join("Videos");
        fsutil::place_download(&files, &dest, &fsutil::uninterrupted(), &move_log(&job_dir))
            .await
            .unwrap();
        std::fs::rename(&drive, &away).unwrap();
        let outcome =
            save_kept_download(root.path(), "job1", &dest, StopSignal::new(), &|_| {}).await;
        assert!(
            matches!(&outcome, JobOutcome::Failed(e) if e.code == ErrorCode::NotSaved),
            "{outcome:?}"
        );
        assert!(has_kept_download(root.path(), "job1"));

        // Back: saved, under its own name, and nothing is downloaded again.
        std::fs::rename(&away, &drive).unwrap();
        let outcome =
            save_kept_download(root.path(), "job1", &dest, StopSignal::new(), &|_| {}).await;
        let JobOutcome::Completed(info) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(info.file_name, "v.mp4");
        assert_eq!(std::fs::read(dest.join("v.mp4")).unwrap(), b"video");
        assert!(!job_dir.exists());
    }

    #[tokio::test]
    async fn an_empty_file_is_no_kept_download() {
        let root = tempfile::tempdir().unwrap();
        let out = root.path().join("job1").join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("v.mp4"), b"").unwrap();
        let files = fsutil::DownloadFiles {
            main: out.join("v.mp4"),
            chapters_dir: None,
            sidecars: Vec::new(),
            save_as: None,
        };
        KeptFiles::write(&root.path().join("job1"), &files, None).await;
        assert_eq!(kept_download_path(root.path(), "job1"), None);
        // Saved, it would be a download of nothing marked as done.
        let dest = root.path().join("dest");
        let outcome =
            save_kept_download(root.path(), "job1", &dest, StopSignal::new(), &|_| {}).await;
        assert!(
            matches!(&outcome, JobOutcome::Failed(e) if e.code == ErrorCode::FileSystem),
            "{outcome:?}"
        );
        assert!(!dest.join("v.mp4").exists());
    }

    #[tokio::test]
    async fn an_unreadable_list_still_finds_the_download() {
        let root = tempfile::tempdir().unwrap();
        let dest = root.path().join("dest");
        // A download, its list left empty by a power cut.
        let out = root.path().join("job1").join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("v.mp4"), b"video").unwrap();
        std::fs::write(out.join("v.en.srt"), b"subs").unwrap();
        std::fs::write(out.join("v.info.json"), b"{}").unwrap();
        std::fs::write(root.path().join("job1").join(KEPT_LIST), b"").unwrap();
        assert_eq!(
            kept_download_path(root.path(), "job1"),
            Some(out.join("v.mp4"))
        );
        let outcome =
            save_kept_download(root.path(), "job1", &dest, StopSignal::new(), &|_| {}).await;
        let JobOutcome::Completed(info) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(
            (info.file_name.as_str(), info.saved.subtitle_files),
            ("v.mp4", 1)
        );

        // A recording cut off, its list torn.
        let tmp = root.path().join("job2").join("tmp");
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("Live.mp4.part"), [0x47; 200]).unwrap();
        std::fs::write(root.path().join("job2").join(KEPT_LIST), b"{\"main\":\"tm").unwrap();
        let outcome =
            save_kept_download(root.path(), "job2", &dest, StopSignal::new(), &|_| {}).await;
        let JobOutcome::Completed(info) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(info.file_name, "Live.ts");
    }

    #[tokio::test]
    async fn an_earlier_recording_is_saved_before_the_recording_starts_over() {
        let root = tempfile::tempdir().unwrap();
        let tmp = root.path().join("job1").join("tmp");
        let write_part = || {
            std::fs::create_dir_all(&tmp).unwrap();
            std::fs::write(tmp.join("Live [x].mp4.part"), [0x47; 400]).unwrap();
        };
        let save = |dest: PathBuf, stop: StopSignal| {
            let root = root.path().to_path_buf();
            async move { save_earlier_recording(&root, "job1", &dest, &stop, &|_| {}).await }
        };
        let dest = root.path().join("dest");

        // Nothing recorded yet: the recording just starts.
        assert!(save(dest.clone(), StopSignal::new()).await.is_none());

        // Saved as what it holds, straight into the folder: the recording goes on.
        write_part();
        assert!(save(dest.clone(), StopSignal::new()).await.is_none());
        assert_eq!(
            std::fs::read(dest.join("Live [x].ts")).unwrap(),
            [0x47; 400]
        );
        assert!(!has_kept_download(root.path(), "job1"));
        assert!(!tmp.join("Live [x].mp4.part").exists());

        // It can't be moved: the job ends, keeping it to save again.
        write_part();
        let blocked = root.path().join("blocked");
        std::fs::write(&blocked, b"a file").unwrap();
        let outcome = save(blocked, StopSignal::new()).await;
        assert!(
            matches!(&outcome, Some(JobOutcome::Failed(e)) if e.code == ErrorCode::NotSaved),
            "{outcome:?}"
        );
        assert!(tmp.join("Live [x].mp4.part").is_file());
        assert!(has_kept_download(root.path(), "job1"));
        let outcome =
            save_kept_download(root.path(), "job1", &dest, StopSignal::new(), &|_| {}).await;
        let JobOutcome::Completed(info) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(info.file_name, "Live [x] (1).ts");

        // Asked to finish meanwhile: what was saved ends the job.
        write_part();
        let stop = StopSignal::new();
        stop.stop(StopReason::Finish);
        let outcome = save(dest.clone(), stop).await;
        assert!(
            matches!(outcome, Some(JobOutcome::Completed(_))),
            "{outcome:?}"
        );
        assert!(!root.path().join("job1").exists());
    }

    #[test]
    fn the_kept_list_names_only_files_inside_the_job_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let job_dir = tmp.path().join("job");
        std::fs::create_dir_all(job_dir.join("out")).unwrap();
        std::fs::write(job_dir.join("out").join("v.mp4"), b"x").unwrap();
        std::fs::write(tmp.path().join("v.mp4"), b"x").unwrap();
        let files = fsutil::DownloadFiles {
            main: job_dir.join("out").join("v.mp4"),
            chapters_dir: None,
            sidecars: Vec::new(),
            save_as: Some("v.ts".into()),
        };
        let kept = KeptFiles::new(&files, None, &job_dir).unwrap();
        assert_eq!(kept.main, Path::new("out").join("v.mp4"));
        assert_eq!(kept.files(&job_dir).unwrap().0, files);

        let elsewhere = fsutil::DownloadFiles {
            main: tmp.path().join("v.mp4"),
            ..files
        };
        assert!(KeptFiles::new(&elsewhere, None, &job_dir).is_none());
        // Older lists have no name to save under.
        let old: KeptFiles =
            serde_json::from_str(r#"{"main":"out/v.mp4","chaptersDir":null,"height":720}"#)
                .unwrap();
        assert_eq!(old.save_as, None);
        // A list naming a path outside the folder is refused.
        let sneaky = KeptFiles {
            main: Path::new("..").join("v.mp4"),
            chapters_dir: None,
            subtitles: Vec::new(),
            thumbnails: Vec::new(),
            height: None,
            save_as: None,
        };
        assert!(sneaky.files(&job_dir).is_none());
    }
}
