//! Running one job: [`Runner`] is what the queue calls, [`YtDlpRunner`] the one
//! that runs yt-dlp.

use std::{
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
    sync::{Arc, RwLock},
};

use crate::{
    deps::ToolBox,
    error::{ErrorCode, SyphraError},
    job::{self, JobOutcome, JobSpec, StopSignal},
    network::NetworkOptions,
    options::DownloadPrefs,
    store::JobRecord,
    sync,
    ytdlp::progress::ProgressSnapshot,
};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;
pub type ProgressFn = Arc<dyn Fn(ProgressSnapshot) + Send + Sync>;

pub struct RunContext {
    pub stop: StopSignal,
    pub progress: ProgressFn,
    pub info_json: Option<String>,
    pub jobs_root: PathBuf,
}

/// Runs one job to its outcome. [`YtDlpRunner`] in the app; a fake in tests.
pub trait Runner: Send + Sync + 'static {
    fn run(&self, job: JobRecord, ctx: RunContext) -> BoxFuture<JobOutcome>;
}

/// Runs jobs with yt-dlp, using the current tools, network settings and download
/// preferences (file names, speed limit).
pub struct YtDlpRunner {
    pub tools: Arc<ToolBox>,
    pub network: Arc<RwLock<NetworkOptions>>,
    pub prefs: Arc<RwLock<DownloadPrefs>>,
}

impl Runner for YtDlpRunner {
    fn run(&self, job: JobRecord, ctx: RunContext) -> BoxFuture<JobOutcome> {
        let tools = self.tools.clone();
        let network = sync::read(&self.network).clone();
        let prefs = *sync::read(&self.prefs);
        Box::pin(async move {
            let dest_dir = Path::new(&job.dest_dir);
            // A download that was made but not moved into its folder is only
            // moved: no tools are needed for that.
            if job::has_kept_download(&ctx.jobs_root, &job.id) {
                return job::save_kept_download(
                    &ctx.jobs_root,
                    &job.id,
                    dest_dir,
                    ctx.stop,
                    &*ctx.progress,
                )
                .await;
            }
            // Before anything that could end the run and take the job's folder
            // with it.
            if job.options.is_live()
                && let Some(ended) = job::save_earlier_recording(
                    &ctx.jobs_root,
                    &job.id,
                    dest_dir,
                    &ctx.stop,
                    &*ctx.progress,
                )
                .await
            {
                return ended;
            }
            // Waits while a tool update is in progress; a pause or cancel still works.
            let acquired = tokio::select! {
                acquired = tools.acquire() => acquired,
                () = ctx.stop.stopped() => return ctx.stop.outcome(),
            };
            let (toolchain, _in_use) = match acquired {
                Ok(t) => t,
                Err(e) => return JobOutcome::Failed(e),
            };
            if toolchain.ffmpeg_dir.is_none() {
                // Every preset merges, extracts, converts or embeds with ffmpeg.
                return JobOutcome::Failed(SyphraError::new(
                    ErrorCode::FfmpegMissing,
                    "ffmpeg was not found",
                ));
            }
            let spec = JobSpec {
                job_id: &job.id,
                url: &job.url,
                playlist_item: job.playlist_item,
                options: &job.options,
                prefs,
                network: &network,
                use_cookies: job.use_cookies,
                dest_dir,
                info_json: ctx.info_json.as_deref(),
            };
            job::run_download(&toolchain, &ctx.jobs_root, spec, ctx.stop, &*ctx.progress).await
        })
    }
}
