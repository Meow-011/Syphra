//! Running one download from start to finish.
//!
//! Each job gets a private directory `<jobs_root>/<job_id>/{out,tmp}`. yt-dlp writes
//! only there; on success Syphra moves the file into the destination folder itself
//! (renaming on collision), and the job directory is always removed afterwards.

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use crate::{
    deps::Toolchain,
    error::{ErrorCode, SyphraError},
    fsutil,
    preset::Preset,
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

/// What the UI asks for.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct DownloadRequest {
    pub url: String,
    pub preset: Preset,
    pub dest_dir: String,
    /// Handle from a previous "fetch info" whose metadata can be reused.
    #[serde(default)]
    pub probe_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct CompletedInfo {
    pub file_path: String,
    pub file_name: String,
    pub size_bytes: Option<f64>,
}

/// Streamed to the UI while a job runs. Exactly one terminal event ends the stream.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum JobEvent {
    Progress(ProgressSnapshot),
    Completed(CompletedInfo),
    Failed(SyphraError),
    Cancelled,
}

#[derive(Debug, Clone)]
pub enum JobOutcome {
    Completed(CompletedInfo),
    Failed(SyphraError),
    Cancelled,
}

/// Inputs for [`run_download`].
#[derive(Debug, Clone, Copy)]
pub struct JobSpec<'a> {
    pub job_id: &'a str,
    pub url: &'a str,
    pub preset: Preset,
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

/// Run a download, emitting progress and exactly one terminal event.
pub async fn run_download(
    tools: &Toolchain,
    jobs_root: &Path,
    spec: JobSpec<'_>,
    cancel: CancellationToken,
    emit: &(dyn Fn(JobEvent) + Send + Sync),
) -> JobOutcome {
    let job_dir = jobs_root.join(spec.job_id);
    let outcome = run_in_dir(tools, &job_dir, spec, &cancel, emit).await;
    if let Err(e) = fsutil::remove_dir_all_retry(&job_dir).await {
        tracing::warn!(job = spec.job_id, error = %e, "could not remove job directory");
    }

    match &outcome {
        JobOutcome::Completed(info) => {
            tracing::info!(job = spec.job_id, file = %info.file_path, "download completed");
            emit(JobEvent::Completed(info.clone()));
        }
        JobOutcome::Failed(err) => {
            tracing::warn!(job = spec.job_id, code = ?err.code, message = %err.message, "download failed");
            emit(JobEvent::Failed(err.clone()));
        }
        JobOutcome::Cancelled => {
            tracing::info!(job = spec.job_id, "download cancelled");
            emit(JobEvent::Cancelled);
        }
    }
    outcome
}

async fn run_in_dir(
    tools: &Toolchain,
    job_dir: &Path,
    spec: JobSpec<'_>,
    cancel: &CancellationToken,
    emit: &(dyn Fn(JobEvent) + Send + Sync),
) -> JobOutcome {
    let url = match normalize_url(spec.url) {
        Ok(url) => url,
        Err(e) => return JobOutcome::Failed(e),
    };
    if let Err(e) = tokio::fs::create_dir_all(spec.dest_dir).await {
        return JobOutcome::Failed(SyphraError::io("cannot create the destination folder", e));
    }
    let out_dir = job_dir.join("out");
    let temp_dir = job_dir.join("tmp");
    let paths = JobPaths {
        out_dir: &out_dir,
        temp_dir: &temp_dir,
    };

    // Reusing the probe's metadata saves a second YouTube extraction (fewer requests
    // means fewer bot checks, and the download starts seconds sooner). Its stream
    // URLs expire after a few hours, so fall back to a fresh extraction on failure.
    if let Some(json) = spec.info_json {
        let info_path = job_dir.join("info.json");
        let written = async {
            tokio::fs::create_dir_all(job_dir).await?;
            tokio::fs::write(&info_path, json).await
        }
        .await;
        if written.is_ok() {
            match attempt(
                tools,
                Source::InfoJson(&info_path),
                spec,
                paths,
                cancel,
                emit,
            )
            .await
            {
                JobOutcome::Failed(err) if worth_fresh_retry(err.code) => {
                    tracing::info!(job = spec.job_id, code = ?err.code, "cached metadata failed; extracting again");
                    let _ = fsutil::remove_dir_all_retry(&out_dir).await;
                    let _ = fsutil::remove_dir_all_retry(&temp_dir).await;
                }
                outcome => return outcome,
            }
        }
    }
    attempt(tools, Source::Url(&url), spec, paths, cancel, emit).await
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

async fn attempt(
    tools: &Toolchain,
    source: Source<'_>,
    spec: JobSpec<'_>,
    paths: JobPaths<'_>,
    cancel: &CancellationToken,
    emit: &(dyn Fn(JobEvent) + Send + Sync),
) -> JobOutcome {
    for dir in [paths.out_dir, paths.temp_dir] {
        if let Err(e) = tokio::fs::create_dir_all(dir).await {
            return JobOutcome::Failed(SyphraError::io("cannot create the job directory", e));
        }
    }

    let args = ytdlp::args::download_args(tools, source, spec.preset, paths);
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
    emit(JobEvent::Progress(tracker.snapshot()));

    loop {
        tokio::select! {
            biased;
            () = cancel.cancelled() => {
                let _ = child.kill();
                let _ = child.wait().await;
                return JobOutcome::Cancelled;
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
                    emit(JobEvent::Progress(tracker.snapshot()));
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
    emit(JobEvent::Progress(tracker.snapshot()));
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
