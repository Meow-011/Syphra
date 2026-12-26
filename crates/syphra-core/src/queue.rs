//! The download queue: persistent jobs, a configurable number of parallel slots,
//! pause / resume / cancel / retry, and live updates for the UI.
//!
//! The database is the source of truth: every state change is written before it is
//! announced, and the scheduler picks the next job from the stored queue. Only
//! progress (frequent, disposable) lives purely in memory.

use std::{
    collections::HashMap,
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard, RwLock},
};

use serde::Serialize;
use tokio::sync::Notify;
use ts_rs::TS;

use crate::{
    deps::ToolBox,
    error::{ErrorCode, SyphraError},
    fsutil,
    job::{self, JobOutcome, JobSpec, StopReason, StopSignal},
    network::NetworkOptions,
    options::DownloadOptions,
    store::{JobQuery, JobRecord, JobStatus, MAX_PAGE, StatusCounts, Store, now_ms},
    url::normalize_url,
    ytdlp::progress::ProgressSnapshot,
};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;
pub type ProgressFn = Arc<dyn Fn(ProgressSnapshot) + Send + Sync>;
pub type UpdateSink = Arc<dyn Fn(JobUpdate) + Send + Sync>;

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

/// Runs jobs with yt-dlp, using the current tools and network settings.
pub struct YtDlpRunner {
    pub tools: Arc<ToolBox>,
    pub network: Arc<RwLock<NetworkOptions>>,
}

impl Runner for YtDlpRunner {
    fn run(&self, job: JobRecord, ctx: RunContext) -> BoxFuture<JobOutcome> {
        let tools = self.tools.clone();
        let network = self
            .network
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        Box::pin(async move {
            // Waits while a tool update is in progress; a pause or cancel still works.
            let acquired = tokio::select! {
                acquired = tools.acquire() => acquired,
                () = ctx.stop.stopped() => {
                    return match ctx.stop.reason() {
                        Some(StopReason::Pause) => JobOutcome::Paused,
                        _ => JobOutcome::Cancelled,
                    };
                }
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
                network: &network,
                use_cookies: job.use_cookies,
                dest_dir: Path::new(&job.dest_dir),
                info_json: ctx.info_json.as_deref(),
            };
            job::run_download(&toolchain, &ctx.jobs_root, spec, ctx.stop, &*ctx.progress).await
        })
    }
}

#[derive(Clone)]
pub struct JobManager {
    inner: Arc<Inner>,
}

struct Inner {
    store: Arc<Store>,
    jobs_root: PathBuf,
    runner: Arc<dyn Runner>,
    sink: UpdateSink,
    state: Mutex<State>,
    wake: Notify,
}

struct State {
    limit: usize,
    live: HashMap<String, Live>,
    /// Probe metadata waiting for a job's first run.
    prefetched: HashMap<String, String>,
    /// Where paused jobs stopped (this session only).
    paused_at: HashMap<String, ProgressSnapshot>,
    shutting_down: bool,
}

struct Live {
    stop: StopSignal,
    progress: Option<ProgressSnapshot>,
}

fn invalid_state(message: &str) -> SyphraError {
    SyphraError::new(ErrorCode::InvalidState, message)
}

const UNFINISHED: [JobStatus; 3] = [JobStatus::Queued, JobStatus::Running, JobStatus::Paused];

impl JobManager {
    pub fn new(
        store: Arc<Store>,
        jobs_root: PathBuf,
        runner: Arc<dyn Runner>,
        sink: UpdateSink,
        limit: u32,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                store,
                jobs_root,
                runner,
                sink,
                state: Mutex::new(State {
                    limit: limit.max(1) as usize,
                    live: HashMap::new(),
                    prefetched: HashMap::new(),
                    paused_at: HashMap::new(),
                    shutting_down: false,
                }),
                wake: Notify::new(),
            }),
        }
    }

    pub fn store(&self) -> &Arc<Store> {
        &self.inner.store
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.inner.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn emit(&self, update: JobUpdate) {
        (self.inner.sink)(update);
    }

    fn upsert(&self, view: JobView) {
        self.emit(JobUpdate::Upsert(Box::new(view)));
    }

    fn view(&self, job: JobRecord, progress: Option<ProgressSnapshot>) -> JobView {
        let file_exists = (job.status == JobStatus::Completed).then(|| {
            job.file_path
                .as_deref()
                .is_some_and(|p| Path::new(p).is_file())
        });
        JobView {
            job,
            progress,
            file_exists,
        }
    }

    fn get(&self, id: &str) -> Result<JobRecord, SyphraError> {
        self.inner
            .store
            .get_job(id)?
            .ok_or_else(|| invalid_state("no such download"))
    }

    /// Jobs left unfinished by the last session: put back in the queue (`resume`)
    /// or paused. Their partial files are kept either way.
    pub fn restore(&self, resume: bool) -> Result<usize, SyphraError> {
        let mut changed = Vec::new();
        {
            let _state = self.lock();
            let now = now_ms();
            for mut job in self.inner.store.jobs_with_status(&UNFINISHED)? {
                let target = match job.status {
                    JobStatus::Running | JobStatus::Queued if resume => JobStatus::Queued,
                    JobStatus::Running | JobStatus::Queued => JobStatus::Paused,
                    other => other,
                };
                if target != job.status || target == JobStatus::Queued {
                    job.status = target;
                    job.updated_at = now;
                    self.inner.store.save_job(&job)?;
                    changed.push(job);
                }
            }
        }
        let count = changed.len();
        for job in changed {
            self.upsert(self.view(job, None));
        }
        self.inner.wake.notify_one();
        Ok(count)
    }

    /// Whether `<jobs_root>/<name>` belongs to a job that may still need it.
    pub fn owns_dir(&self, name: &str) -> bool {
        if self.lock().live.contains_key(name) {
            return true;
        }
        matches!(
            self.inner.store.get_job(name),
            Ok(Some(job)) if UNFINISHED.contains(&job.status)
        )
    }

    pub fn running_count(&self) -> usize {
        self.lock().live.len()
    }

    pub fn activity(&self) -> Activity {
        let state = self.lock();
        let percents: Vec<f64> = state
            .live
            .values()
            .filter_map(|live| live.progress.as_ref()?.percent)
            .collect();
        Activity {
            running: state.live.len(),
            percent: (!percents.is_empty())
                .then(|| percents.iter().sum::<f64>() / percents.len() as f64),
        }
    }

    /// Nothing is downloading and nothing waits in the queue.
    pub fn is_idle(&self) -> bool {
        // Under the state lock: the scheduler moves jobs from queued to running under it.
        let state = self.lock();
        state.live.is_empty() && matches!(self.inner.store.next_queued(), Ok(None))
    }

    /// Start queued jobs whenever a slot is free. Runs until the app exits.
    pub async fn run_scheduler(self) {
        loop {
            self.fill_slots();
            self.inner.wake.notified().await;
        }
    }

    fn fill_slots(&self) {
        let mut started = Vec::new();
        {
            let mut state = self.lock();
            if state.shutting_down {
                return;
            }
            while state.live.len() < state.limit {
                let mut job = match self.inner.store.next_queued() {
                    Ok(Some(job)) => job,
                    Ok(None) => break,
                    Err(e) => {
                        tracing::error!(error = %e, "cannot read the queue");
                        break;
                    }
                };
                job.status = JobStatus::Running;
                job.updated_at = now_ms();
                job.error = None;
                if let Err(e) = self.inner.store.save_job(&job) {
                    tracing::error!(error = %e, "cannot start a queued job");
                    break;
                }
                let stop = StopSignal::new();
                // Registered before its folder exists, so folder cleanup never races it.
                state.live.insert(
                    job.id.clone(),
                    Live {
                        stop: stop.clone(),
                        progress: None,
                    },
                );
                let progress = state.paused_at.remove(&job.id);
                let info_json = state.prefetched.remove(&job.id);
                started.push((job, stop, info_json, progress));
            }
        }
        for (job, stop, info_json, progress) in started {
            self.upsert(self.view(job.clone(), progress));
            self.spawn_worker(job, stop, info_json);
        }
    }

    fn spawn_worker(&self, job: JobRecord, stop: StopSignal, info_json: Option<String>) {
        let this = self.clone();
        tokio::spawn(async move {
            let id = job.id.clone();
            let progress: ProgressFn = {
                let this = this.clone();
                let id = id.clone();
                Arc::new(move |p: ProgressSnapshot| this.on_progress(&id, p))
            };
            let ctx = RunContext {
                stop,
                progress,
                info_json,
                jobs_root: this.inner.jobs_root.clone(),
            };
            let run = this.inner.runner.run(job, ctx);
            // A panic inside the job must still end it properly.
            let outcome = match tokio::spawn(run).await {
                Ok(outcome) => outcome,
                Err(e) => {
                    tracing::error!(job = %id, error = %e, "download task crashed");
                    JobOutcome::Failed(SyphraError::new(
                        ErrorCode::Unknown,
                        "the download stopped unexpectedly",
                    ))
                }
            };
            this.finish(&id, outcome).await;
        });
    }

    fn on_progress(&self, id: &str, progress: ProgressSnapshot) {
        {
            let mut state = self.lock();
            match state.live.get_mut(id) {
                Some(live) => live.progress = Some(progress.clone()),
                None => return,
            }
        }
        self.emit(JobUpdate::Progress(JobProgress {
            id: id.to_owned(),
            progress,
        }));
    }

    async fn finish(&self, id: &str, outcome: JobOutcome) {
        let finished = !matches!(outcome, JobOutcome::Paused);
        let view = {
            let mut state = self.lock();
            let last = state.live.remove(id).and_then(|l| l.progress);
            match self.inner.store.get_job(id) {
                Ok(Some(mut job)) => {
                    let now = now_ms();
                    let mut progress = None;
                    match outcome {
                        JobOutcome::Completed(info) => {
                            job.status = JobStatus::Completed;
                            job.file_path = Some(info.file_path);
                            job.file_size = info.size_bytes;
                            job.error = None;
                            job.finished_at = Some(now);
                        }
                        JobOutcome::Failed(err) => {
                            job.status = JobStatus::Failed;
                            job.error = Some(err);
                            job.finished_at = Some(now);
                        }
                        JobOutcome::Cancelled => {
                            job.status = JobStatus::Cancelled;
                            job.finished_at = Some(now);
                        }
                        JobOutcome::Paused => {
                            job.status = JobStatus::Paused;
                            if let Some(p) = last {
                                state.paused_at.insert(id.to_owned(), p.clone());
                                progress = Some(p);
                            }
                        }
                    }
                    job.updated_at = now;
                    if let Err(e) = self.inner.store.save_job(&job) {
                        tracing::error!(job = %id, error = %e, "cannot save the job's result");
                    }
                    Some(self.view(job, progress))
                }
                Ok(None) => None,
                Err(e) => {
                    tracing::error!(job = %id, error = %e, "cannot load the finished job");
                    None
                }
            }
        };
        if finished {
            // Normally done by the job itself; this covers a crashed task.
            let _ = fsutil::remove_dir_all_retry(&self.inner.jobs_root.join(id)).await;
        }
        if let Some(view) = view {
            self.upsert(view);
        }
        self.inner.wake.notify_one();
    }

    /// Add downloads to the queue, in order.
    pub fn enqueue(&self, jobs: Vec<NewJob>) -> Result<Vec<JobRecord>, SyphraError> {
        let now = now_ms();
        let mut records = Vec::with_capacity(jobs.len());
        let mut prefetched = Vec::new();
        for (i, new) in jobs.into_iter().enumerate() {
            new.options.validate()?;
            let url = normalize_url(&new.url)?;
            let dest_dir = new.dest_dir.trim().to_owned();
            if !Path::new(&dest_dir).is_absolute() {
                return Err(SyphraError::new(
                    ErrorCode::FileSystem,
                    "choose a destination folder first",
                ));
            }
            if new.playlist_item == Some(0) {
                return Err(SyphraError::new(
                    ErrorCode::InvalidOptions,
                    "playlist positions start at 1",
                ));
            }
            let id = job::new_job_id();
            if let Some(json) = new.info_json {
                prefetched.push((id.clone(), json));
            }
            let title: String = new.title.trim().chars().take(300).collect();
            let offset = i as f64;
            records.push(JobRecord {
                title: if title.is_empty() {
                    url.to_string()
                } else {
                    title
                },
                id,
                url: url.to_string(),
                playlist_item: new.playlist_item,
                thumbnail: new
                    .thumbnail
                    .filter(|t| t.starts_with("https://") || t.starts_with("http://")),
                options: new.options,
                dest_dir,
                status: JobStatus::Queued,
                use_cookies: new.use_cookies,
                file_path: None,
                file_size: None,
                error: None,
                // A batch (playlist) lists top to bottom in playlist order, newest
                // batch first, and runs in playlist order.
                created_at: now - offset,
                updated_at: now,
                finished_at: None,
                queued_at: now + offset,
            });
        }
        {
            let mut state = self.lock();
            self.inner.store.insert_jobs(&records)?;
            state.prefetched.extend(prefetched);
        }
        for job in &records {
            self.upsert(self.view(job.clone(), None));
        }
        self.inner.wake.notify_one();
        Ok(records)
    }

    /// Change a stored job under the state lock and announce the result.
    fn update(
        &self,
        id: &str,
        change: impl FnOnce(&mut State, &mut JobRecord) -> Result<bool, SyphraError>,
    ) -> Result<(), SyphraError> {
        let view = {
            let mut state = self.lock();
            let mut job = self.get(id)?;
            if !change(&mut state, &mut job)? {
                return Ok(());
            }
            job.updated_at = now_ms();
            self.inner.store.save_job(&job)?;
            let progress = state.paused_at.get(id).cloned();
            self.view(job, progress)
        };
        self.upsert(view);
        self.inner.wake.notify_one();
        Ok(())
    }

    pub fn pause(&self, id: &str) -> Result<(), SyphraError> {
        self.update(id, |state, job| {
            if let Some(live) = state.live.get(id) {
                live.stop.stop(StopReason::Pause); // the worker records the result
                return Ok(false);
            }
            match job.status {
                JobStatus::Queued => {
                    job.status = JobStatus::Paused;
                    Ok(true)
                }
                JobStatus::Paused => Ok(false),
                _ => Err(invalid_state(
                    "only queued or running downloads can be paused",
                )),
            }
        })
    }

    pub fn resume(&self, id: &str) -> Result<(), SyphraError> {
        self.update(id, |_, job| match job.status {
            JobStatus::Paused => {
                job.status = JobStatus::Queued;
                job.queued_at = now_ms();
                Ok(true)
            }
            JobStatus::Queued | JobStatus::Running => Ok(false),
            _ => Err(invalid_state("only paused downloads can be resumed")),
        })
    }

    /// Download a finished job again (failed, cancelled, or completed and wanted again).
    pub fn retry(&self, id: &str) -> Result<(), SyphraError> {
        self.update(id, |state, job| {
            if !job.status.is_finished() {
                return Err(invalid_state("the download is still in progress"));
            }
            state.paused_at.remove(id);
            job.status = JobStatus::Queued;
            job.error = None;
            job.file_path = None;
            job.file_size = None;
            job.finished_at = None;
            job.queued_at = now_ms();
            Ok(true)
        })
    }

    pub async fn cancel(&self, id: &str) -> Result<(), SyphraError> {
        let mut drop_dir = false;
        self.update(id, |state, job| {
            if let Some(live) = state.live.get(id) {
                live.stop.stop(StopReason::Cancel);
                return Ok(false);
            }
            match job.status {
                JobStatus::Queued | JobStatus::Paused => {
                    state.paused_at.remove(id);
                    job.status = JobStatus::Cancelled;
                    job.finished_at = Some(now_ms());
                    drop_dir = true;
                    Ok(true)
                }
                _ => Err(invalid_state("the download has already finished")),
            }
        })?;
        if drop_dir {
            let _ = fsutil::remove_dir_all_retry(&self.inner.jobs_root.join(id)).await;
        }
        Ok(())
    }

    /// Delete jobs from the history. Running and queued jobs are skipped (cancel
    /// them first); a paused job's partial files are deleted with it.
    pub async fn remove(&self, ids: &[String]) -> Result<Vec<String>, SyphraError> {
        let removable: Vec<String> = {
            let mut state = self.lock();
            let removable: Vec<String> = ids
                .iter()
                .filter(|id| !state.live.contains_key(id.as_str()))
                .filter(|id| {
                    matches!(
                        self.inner.store.get_job(id),
                        Ok(Some(job)) if job.status.is_finished() || job.status == JobStatus::Paused
                    )
                })
                .cloned()
                .collect();
            self.inner.store.delete_jobs(&removable)?;
            for id in &removable {
                state.paused_at.remove(id);
                state.prefetched.remove(id);
            }
            removable
        };
        for id in &removable {
            let _ = fsutil::remove_dir_all_retry(&self.inner.jobs_root.join(id)).await;
        }
        if !removable.is_empty() {
            self.emit(JobUpdate::Removed(removable.clone()));
        }
        Ok(removable)
    }

    /// Delete every completed, failed and cancelled job from the history.
    pub async fn clear_finished(&self) -> Result<Vec<String>, SyphraError> {
        let ids: Vec<String> = self
            .inner
            .store
            .jobs_with_status(&[
                JobStatus::Completed,
                JobStatus::Failed,
                JobStatus::Cancelled,
            ])?
            .into_iter()
            .map(|j| j.id)
            .collect();
        self.remove(&ids).await
    }

    pub fn pause_all(&self) -> Result<(), SyphraError> {
        for job in self
            .inner
            .store
            .jobs_with_status(&[JobStatus::Queued, JobStatus::Running])?
        {
            let _ = self.pause(&job.id);
        }
        Ok(())
    }

    pub fn resume_all(&self) -> Result<(), SyphraError> {
        for job in self.inner.store.jobs_with_status(&[JobStatus::Paused])? {
            let _ = self.resume(&job.id);
        }
        Ok(())
    }

    pub fn set_limit(&self, limit: u32) {
        self.lock().limit = limit.max(1) as usize;
        self.inner.wake.notify_one();
    }

    pub fn list(&self, query: &JobQuery) -> Result<JobPage, SyphraError> {
        let limit = match query.limit {
            0 => MAX_PAGE,
            n => n.min(MAX_PAGE),
        } as usize;
        let mut q = query.clone();
        q.limit = limit as u32 + 1; // one extra row tells whether there is more
        let mut jobs = self.inner.store.list_jobs(&q)?;
        let has_more = jobs.len() > limit;
        jobs.truncate(limit);
        let counts = self.inner.store.count_by_status()?;
        let state = self.lock();
        let jobs = jobs
            .into_iter()
            .map(|job| {
                let progress = state
                    .live
                    .get(&job.id)
                    .and_then(|l| l.progress.clone())
                    .or_else(|| state.paused_at.get(&job.id).cloned());
                self.view(job, progress)
            })
            .collect();
        Ok(JobPage {
            jobs,
            counts,
            has_more,
        })
    }

    /// App exit: stop scheduling and pause running jobs, keeping their partial
    /// files so they continue next time. Synchronous: the process is about to end.
    pub fn shutdown(&self) {
        let mut state = self.lock();
        state.shutting_down = true;
        let now = now_ms();
        for (id, live) in &state.live {
            live.stop.stop(StopReason::Pause);
            if let Ok(Some(mut job)) = self.inner.store.get_job(id) {
                job.status = JobStatus::Paused;
                job.updated_at = now;
                let _ = self.inner.store.save_job(&job);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::CompletedInfo;
    use std::{
        sync::atomic::{AtomicUsize, Ordering},
        time::Duration,
    };

    /// Behaviour by title: "ok" completes, "fail" fails, anything else runs until stopped.
    #[derive(Default)]
    struct FakeRunner {
        running: Arc<AtomicUsize>,
        max_running: Arc<AtomicUsize>,
    }

    impl Runner for FakeRunner {
        fn run(&self, job: JobRecord, ctx: RunContext) -> BoxFuture<JobOutcome> {
            let now = self.running.fetch_add(1, Ordering::SeqCst) + 1;
            self.max_running.fetch_max(now, Ordering::SeqCst);
            let running = self.running.clone();
            Box::pin(async move {
                (ctx.progress)(ProgressSnapshot::queued());
                let outcome = match job.title.as_str() {
                    "ok" => {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                        JobOutcome::Completed(CompletedInfo {
                            file_path: "/nowhere/x.mp4".into(),
                            file_name: "x.mp4".into(),
                            size_bytes: Some(1.0),
                        })
                    }
                    "fail" => JobOutcome::Failed(SyphraError::new(ErrorCode::Network, "boom")),
                    _ => {
                        ctx.stop.stopped().await;
                        match ctx.stop.reason() {
                            Some(StopReason::Pause) => JobOutcome::Paused,
                            _ => JobOutcome::Cancelled,
                        }
                    }
                };
                running.fetch_sub(1, Ordering::SeqCst);
                outcome
            })
        }
    }

    type Updates = Arc<Mutex<Vec<JobUpdate>>>;

    fn setup(limit: u32) -> (JobManager, Updates, Arc<AtomicUsize>, tempfile::TempDir) {
        let runner = FakeRunner::default();
        let max_running = runner.max_running.clone();
        let updates: Updates = Arc::new(Mutex::new(Vec::new()));
        let sink: UpdateSink = {
            let updates = updates.clone();
            Arc::new(move |u| updates.lock().unwrap().push(u))
        };
        let tmp = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open_in_memory().unwrap());
        let manager = JobManager::new(
            store,
            tmp.path().to_path_buf(),
            Arc::new(runner),
            sink,
            limit,
        );
        tokio::spawn(manager.clone().run_scheduler());
        (manager, updates, max_running, tmp)
    }

    fn new_job(title: &str) -> NewJob {
        NewJob {
            url: format!("https://example.com/{title}"),
            playlist_item: None,
            title: title.into(),
            thumbnail: None,
            options: DownloadOptions::default(),
            dest_dir: std::env::temp_dir().display().to_string(),
            use_cookies: false,
            info_json: None,
        }
    }

    fn status(m: &JobManager, id: &str) -> JobStatus {
        m.store().get_job(id).unwrap().unwrap().status
    }

    async fn wait_for(mut cond: impl FnMut() -> bool) {
        for _ in 0..200 {
            if cond() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("condition not reached");
    }

    #[tokio::test]
    async fn runs_in_order_within_the_limit() {
        let (m, updates, max_running, _tmp) = setup(2);
        let ids: Vec<String> = m
            .enqueue(vec![
                new_job("a"),
                new_job("b"),
                new_job("c"),
                new_job("ok"),
            ])
            .unwrap()
            .into_iter()
            .map(|j| j.id)
            .collect();
        wait_for(|| m.running_count() == 2).await;
        assert_eq!(status(&m, &ids[0]), JobStatus::Running);
        assert_eq!(status(&m, &ids[1]), JobStatus::Running);
        assert_eq!(status(&m, &ids[2]), JobStatus::Queued);

        // Pausing a running job frees its slot for the next in line.
        m.pause(&ids[0]).unwrap();
        wait_for(|| status(&m, &ids[0]) == JobStatus::Paused).await;
        wait_for(|| status(&m, &ids[2]) == JobStatus::Running).await;

        // A queued job can be paused, resumed, and cancelled without running.
        m.pause(&ids[3]).unwrap();
        assert_eq!(status(&m, &ids[3]), JobStatus::Paused);
        assert!(m.pause(&ids[3]).is_ok(), "pausing twice is harmless");
        m.resume(&ids[0]).unwrap();
        assert_eq!(status(&m, &ids[0]), JobStatus::Queued);

        // Cancel the running ones; the resumed job and then "ok" get their turn.
        m.cancel(&ids[1]).await.unwrap();
        m.cancel(&ids[2]).await.unwrap();
        wait_for(|| status(&m, &ids[0]) == JobStatus::Running).await;
        m.resume(&ids[3]).unwrap();
        wait_for(|| status(&m, &ids[3]) == JobStatus::Completed).await;
        assert_eq!(status(&m, &ids[1]), JobStatus::Cancelled);
        assert!(max_running.load(Ordering::SeqCst) <= 2);

        // Finished jobs can't be paused; running ones can't be removed.
        assert_eq!(m.pause(&ids[1]).unwrap_err().code, ErrorCode::InvalidState);
        assert!(
            m.remove(std::slice::from_ref(&ids[0]))
                .await
                .unwrap()
                .is_empty()
        );
        let removed = m.clear_finished().await.unwrap();
        assert_eq!(removed.len(), 3);
        assert!(
            updates
                .lock()
                .unwrap()
                .iter()
                .any(|u| matches!(u, JobUpdate::Removed(ids) if ids.len() == 3))
        );
        let page = m.list(&JobQuery::default()).unwrap();
        assert_eq!(page.jobs.len(), 1);
        assert!(
            page.jobs[0].progress.is_some(),
            "running jobs carry progress"
        );
    }

    #[tokio::test]
    async fn reports_activity_until_the_queue_is_idle() {
        let (m, _updates, _max_running, _tmp) = setup(1);
        assert!(m.is_idle());
        let ids: Vec<String> = m
            .enqueue(vec![new_job("long"), new_job("ok")])
            .unwrap()
            .into_iter()
            .map(|j| j.id)
            .collect();
        wait_for(|| m.running_count() == 1).await;
        // The fake reports progress without a percentage.
        assert_eq!(
            m.activity(),
            Activity {
                running: 1,
                percent: None
            }
        );
        assert!(!m.is_idle());
        // Cancelling the first lets the second run and finish.
        m.cancel(&ids[0]).await.unwrap();
        wait_for(|| status(&m, &ids[1]) == JobStatus::Completed).await;
        wait_for(|| m.is_idle()).await;
        assert_eq!(m.activity().running, 0);
    }

    #[tokio::test]
    async fn failed_jobs_retry_and_restore_pauses_leftovers() {
        let (m, _updates, _max_running, _tmp) = setup(1);
        let id = m.enqueue(vec![new_job("fail")]).unwrap()[0].id.clone();
        wait_for(|| status(&m, &id) == JobStatus::Failed).await;
        let failed = m.store().get_job(&id).unwrap().unwrap();
        assert_eq!(failed.error.unwrap().code, ErrorCode::Network);
        m.retry(&id).unwrap();
        wait_for(|| status(&m, &id) == JobStatus::Failed).await;

        // A job still running when the app quit comes back paused.
        let long = m.enqueue(vec![new_job("long")]).unwrap()[0].id.clone();
        wait_for(|| status(&m, &long) == JobStatus::Running).await;
        m.shutdown();
        assert_eq!(status(&m, &long), JobStatus::Paused);

        let mut job = m.store().get_job(&long).unwrap().unwrap();
        job.status = JobStatus::Running; // as left by a crash
        m.store().save_job(&job).unwrap();
        assert_eq!(m.restore(false).unwrap(), 1);
        assert_eq!(status(&m, &long), JobStatus::Paused);
        assert!(m.owns_dir(&long));
        assert!(!m.owns_dir(&id));
    }
}
