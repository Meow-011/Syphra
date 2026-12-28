//! Running one download from start to finish.
//!
//! Each job gets a private directory `<jobs_root>/<job_id>/{out,tmp}`. yt-dlp writes
//! only there; on success Syphra moves the file into the destination folder itself
//! (renaming on collision), with the subtitle and thumbnail files asked for, or
//! the folder of chapter files instead. The directory is removed when the job
//! completes, fails or is cancelled, with anything not saved. A paused job keeps
//! it: the partial files let yt-dlp continue where it stopped.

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

/// Why a running job is being stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    Pause,
    /// End a live recording and save what it holds.
    Finish,
    Cancel,
}

/// Asks a running job to stop. A cancel wins over a pause or finish sent before
/// it, and a finish over a pause.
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
    const CANCEL: u8 = 3;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn stop(&self, reason: StopReason) {
        let code = match reason {
            StopReason::Pause => Self::PAUSE,
            StopReason::Finish => Self::FINISH,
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
            Some(StopReason::Pause) => JobOutcome::Paused,
            _ => JobOutcome::Cancelled,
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

    if spec.options.is_live() {
        attempt.keep_earlier_recording().await;
    }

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
                if let saved @ JobOutcome::Completed(_) = self.save_recording_as_is().await {
                    return saved;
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
        };

        tracker.set_finalizing();
        (self.emit)(tracker.snapshot());
        // An audio preset can fall back to a stream with video and keep only its
        // sound.
        self.place(&files, height.filter(|_| !options.preset.is_audio_only()))
            .await
    }

    /// A recording that started over (Syphra was closed without saving it, or
    /// the computer turned off) finds what its first run recorded: that is saved
    /// as a file of its own, as it is, before FFmpeg writes over it.
    async fn keep_earlier_recording(&self) {
        if recording_left_behind(&[self.paths.temp_dir, self.paths.out_dir]).is_none() {
            return;
        }
        match self.save_recording_as_is().await {
            JobOutcome::Completed(info) => {
                tracing::info!(job = self.spec.job_id, file = %info.file_path, "saved what the recording's earlier run recorded");
            }
            JobOutcome::Failed(e) => {
                tracing::warn!(job = self.spec.job_id, error = %e.message, "could not save what the recording's earlier run recorded");
            }
            _ => {}
        }
    }

    /// The recording couldn't be ended the usual way: stop yt-dlp and save what
    /// FFmpeg wrote so far as it is.
    async fn cut_recording(&self, child: &mut Child) -> JobOutcome {
        let _ = child.kill();
        let _ = child.wait().await;
        self.save_recording_as_is().await
    }

    /// Save the recording yt-dlp left behind without its last steps: the `.part`
    /// FFmpeg was writing (an MPEG-TS stream every player reads, so named `.ts`),
    /// or the file it had become. The cover and details may be missing from it.
    async fn save_recording_as_is(&self) -> JobOutcome {
        let Some(found) = recording_left_behind(&[self.paths.temp_dir, self.paths.out_dir]) else {
            return JobOutcome::Failed(SyphraError::new(
                ErrorCode::Unknown,
                "the recording left no file to save",
            ));
        };
        let main = match as_transport_stream(&found) {
            Some(ts) => match tokio::fs::rename(&found, &ts).await {
                Ok(()) => ts,
                Err(e) => {
                    return JobOutcome::Failed(SyphraError::io("could not save the recording", e));
                }
            },
            None => found,
        };
        tracing::info!(job = self.spec.job_id, file = %main.display(), "saving the recording as it is");
        let files = fsutil::DownloadFiles {
            main,
            chapters_dir: None,
            sidecars: Vec::new(),
        };
        self.place(&files, None).await
    }

    /// Move what was made into the destination folder.
    async fn place(&self, files: &fsutil::DownloadFiles, height: Option<u32>) -> JobOutcome {
        match fsutil::place_download(files, self.spec.dest_dir).await {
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
            Err(e) => JobOutcome::Failed(SyphraError::io(
                "could not move the download into the destination folder",
                e,
            )),
        }
    }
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
            let media = fsutil::is_media_file(&path) || as_transport_stream(&path).is_some();
            (meta.is_file() && media && meta.len() > 0).then_some((meta.len(), path))
        })
        .max_by_key(|(len, _)| *len)
        .map(|(_, path)| path)
}

/// `v.mp4.part` → `v.ts`: what FFmpeg writes while it records is MPEG-TS,
/// whatever the name it will get.
fn as_transport_stream(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let finished = Path::new(name.strip_suffix(".part")?);
    if !fsutil::is_media_file(finished) {
        return None;
    }
    Some(path.with_file_name(finished.with_extension("ts")))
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
    fn a_cut_off_recording_is_saved_as_mpeg_ts() {
        let dir = tempfile::tempdir().unwrap();
        let (tmp, out) = (dir.path().join("tmp"), dir.path().join("out"));
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        assert_eq!(recording_left_behind(&[&tmp, &out]), None);
        std::fs::write(tmp.join("Ep. 3 [x].mp4.part"), vec![0u8; 4000]).unwrap();
        std::fs::write(tmp.join("Ep. 3 [x].mp4.part-Frag7"), vec![0u8; 9000]).unwrap();
        std::fs::write(tmp.join("Ep. 3 [x].info.json"), vec![0u8; 9000]).unwrap();
        std::fs::write(out.join("Ep. 3 [x].jpg"), vec![0u8; 9000]).unwrap();
        let found = recording_left_behind(&[&tmp, &out]).unwrap();
        assert_eq!(found, tmp.join("Ep. 3 [x].mp4.part"));
        assert_eq!(as_transport_stream(&found), Some(tmp.join("Ep. 3 [x].ts")));
        // A finished file keeps its name; anything else isn't a recording.
        assert_eq!(as_transport_stream(&out.join("Ep. 3 [x].mp4")), None);
        assert_eq!(as_transport_stream(&out.join("notes.txt.part")), None);
        std::fs::write(out.join("Ep. 3 [x].mp4"), vec![0u8; 5000]).unwrap();
        assert_eq!(
            recording_left_behind(&[&tmp, &out]),
            Some(out.join("Ep. 3 [x].mp4"))
        );
    }
}
