//! The download queue: persistent jobs, a configurable number of parallel slots,
//! pause / resume / cancel / retry, and live updates for the UI.
//!
//! The database is the source of truth: every state change is written before it is
//! announced, and the scheduler picks the next job from the stored queue. Only
//! progress (frequent, disposable) lives purely in memory.

mod runner;
mod scheduler;
mod trash;
mod types;

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
};

use tokio::sync::Notify;

pub use runner::{BoxFuture, ProgressFn, RunContext, Runner, YtDlpRunner};
use trash::Trash;
pub use types::{
    Activity, DownloadRequest, FinishSink, JobPage, JobProgress, JobUpdate, JobView, NewJob,
    UpdateSink,
};

use crate::{
    error::{ErrorCode, SyphraError},
    fsutil,
    job::{self, StopReason, StopSignal},
    store::{JobQuery, JobRecord, JobStatus, Store},
    sync,
    time::now_ms,
    url::normalize_url,
    ytdlp::progress::ProgressSnapshot,
};

/// Longest title kept for a job, in characters.
const MAX_TITLE_CHARS: usize = 300;
/// How many earlier downloads of a link [`JobManager::find_by_url`] returns.
const MAX_PREVIOUS: u32 = 5;

#[derive(Clone)]
pub struct JobManager {
    inner: Arc<Inner>,
}

struct Inner {
    store: Arc<Store>,
    jobs_root: PathBuf,
    runner: Arc<dyn Runner>,
    sink: UpdateSink,
    on_finish: FinishSink,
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
    /// Jobs deleted from the history lately, for "Undo".
    trash: Trash,
    shutting_down: bool,
    /// The running jobs `shutdown` paused, for `reopen`.
    paused_for_exit: Vec<String>,
}

struct Live {
    stop: StopSignal,
    progress: Option<ProgressSnapshot>,
    /// A live recording: it runs beside the downloads, in no slot.
    recording: bool,
}

impl Live {
    /// A live recording that holds something by now (one still waiting for its
    /// stream to start doesn't).
    fn has_recorded(&self) -> bool {
        self.recording
            && self
                .progress
                .as_ref()
                .is_some_and(|p| p.recorded_secs.is_some())
    }
}

impl State {
    /// Live recordings under way.
    fn recording_count(&self) -> usize {
        self.live.values().filter(|l| l.has_recorded()).count()
    }

    /// The latest progress of a running job, or where a paused one stopped.
    fn progress_of(&self, id: &str) -> Option<ProgressSnapshot> {
        self.live
            .get(id)
            .and_then(|l| l.progress.clone())
            .or_else(|| self.paused_at.get(id).cloned())
    }
}

/// Downloads that may run at once for the limit in the settings: at least one.
fn slots(limit: u32) -> usize {
    limit.max(1) as usize
}

impl JobManager {
    pub fn new(
        store: Arc<Store>,
        jobs_root: PathBuf,
        runner: Arc<dyn Runner>,
        sink: UpdateSink,
        on_finish: FinishSink,
        limit: u32,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                store,
                jobs_root,
                runner,
                sink,
                on_finish,
                state: Mutex::new(State {
                    limit: slots(limit),
                    live: HashMap::new(),
                    prefetched: HashMap::new(),
                    paused_at: HashMap::new(),
                    trash: Trash::default(),
                    shutting_down: false,
                    paused_for_exit: Vec::new(),
                }),
                wake: Notify::new(),
            }),
        }
    }

    pub fn store(&self) -> &Arc<Store> {
        &self.inner.store
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        sync::lock(&self.inner.state)
    }

    fn emit(&self, update: JobUpdate) {
        (self.inner.sink)(update);
    }

    fn upsert(&self, view: JobView) {
        self.emit(JobUpdate::Upsert(Box::new(view)));
    }

    /// Tell the UI about jobs that are new or back, none of them running.
    fn announce(&self, jobs: impl IntoIterator<Item = JobRecord>) {
        for job in jobs {
            self.upsert(self.view(job, None));
        }
    }

    fn view(&self, job: JobRecord, progress: Option<ProgressSnapshot>) -> JobView {
        // A file, or the folder of a chapter download.
        let file_exists = (job.status == JobStatus::Completed).then(|| {
            job.file_path
                .as_deref()
                .is_some_and(|p| Path::new(p).exists())
        });
        let kept_download = self.holds_kept(&job);
        JobView {
            job,
            progress,
            file_exists,
            kept_download,
        }
    }

    /// The stored job with this id.
    pub fn get(&self, id: &str) -> Result<JobRecord, SyphraError> {
        self.inner
            .store
            .get_job(id)?
            .ok_or_else(|| SyphraError::invalid_state("no such download"))
    }

    /// Delete a job's private folder. Failures are left to the startup sweep.
    async fn drop_job_dir(&self, id: &str) {
        let _ = fsutil::remove_dir_all_retry(&self.inner.jobs_root.join(id)).await;
    }

    /// Jobs left unfinished by the last session: put back in the queue (`resume`)
    /// or paused. Their partial files are kept either way.
    pub fn restore(&self, resume: bool) -> Result<usize, SyphraError> {
        let mut changed = Vec::new();
        {
            let _state = self.lock();
            let now = now_ms();
            for mut job in self.inner.store.jobs_with_status(&JobStatus::UNFINISHED)? {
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
        self.announce(changed);
        self.inner.wake.notify_one();
        Ok(count)
    }

    /// Whether `job` holds a finished download that wasn't moved into its folder
    /// yet, for Save again to move: one that couldn't be saved, or one waiting
    /// or paused on its way to be saved again. Cancelling it, or clearing the
    /// list, keeps that; only removing the job deletes it. A running job's own
    /// run decides what becomes of its files (`job::crashed` too).
    ///
    /// The one rule for this: every action on a job that keeps or deletes its
    /// files asks here, and the window reads it as `JobView::kept_download`.
    pub fn holds_kept(&self, job: &JobRecord) -> bool {
        match job.status {
            JobStatus::Failed => job.failed_unsaved(),
            JobStatus::Queued | JobStatus::Paused => {
                job::has_kept_download(&self.inner.jobs_root, &job.id)
            }
            JobStatus::Running | JobStatus::Completed | JobStatus::Cancelled => false,
        }
    }

    /// Whether `<jobs_root>/<name>` belongs to a job that may still need it: an
    /// unfinished one, or one whose download wasn't moved into its folder.
    pub fn owns_dir(&self, name: &str) -> bool {
        if self.lock().live.contains_key(name) {
            return true;
        }
        matches!(
            self.inner.store.get_job(name),
            Ok(Some(job)) if JobStatus::UNFINISHED.contains(&job.status) || self.holds_kept(&job)
        )
    }

    pub fn running_count(&self) -> usize {
        self.lock().live.len()
    }

    /// Live recordings under way (not those still waiting for their stream).
    pub fn recording_count(&self) -> usize {
        self.lock().recording_count()
    }

    pub fn activity(&self) -> Activity {
        let state = self.lock();
        let percents: Vec<f64> = state
            .live
            .values()
            .filter(|live| !live.recording)
            .filter_map(|live| live.progress.as_ref()?.percent)
            .collect();
        Activity {
            running: state.live.len(),
            recordings: state.live.values().filter(|l| l.recording).count(),
            percent: (!percents.is_empty())
                .then(|| percents.iter().sum::<f64>() / percents.len() as f64),
        }
    }

    /// Nothing is downloading or recording, and nothing waits in the queue.
    pub fn is_idle(&self) -> bool {
        // Under the state lock: the scheduler moves jobs from queued to running under it.
        let state = self.lock();
        state.live.is_empty() && matches!(self.inner.store.next_queued(), Ok(None))
    }

    /// Like [`Self::is_idle`], but live recordings may still be going: they can
    /// last for hours.
    pub fn downloads_idle(&self) -> bool {
        let state = self.lock();
        state.live.values().all(|l| l.recording)
            && matches!(self.inner.store.next_queued_of(false), Ok(None))
    }

    /// Add downloads to the queue, in order.
    pub fn enqueue(&self, jobs: Vec<NewJob>) -> Result<Vec<JobRecord>, SyphraError> {
        let now = now_ms();
        let mut records = Vec::with_capacity(jobs.len());
        let mut prefetched = Vec::new();
        for (i, new) in jobs.into_iter().enumerate() {
            let (record, info_json) = new_record(new, now, i as f64)?;
            if let Some(json) = info_json {
                prefetched.push((record.id.clone(), json));
            }
            records.push(record);
        }
        {
            let mut state = self.lock();
            self.inner.store.insert_jobs(&records)?;
            state.prefetched.extend(prefetched);
        }
        self.announce(records.iter().cloned());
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
                if live.has_recorded() {
                    // A stream can't be picked up where it was.
                    return Err(SyphraError::invalid_state(
                        "a live recording can't pause: stop it to save what it has",
                    ));
                }
                live.stop.stop(StopReason::Pause); // the worker records the result
                return Ok(false);
            }
            match job.status {
                JobStatus::Queued => {
                    job.status = JobStatus::Paused;
                    Ok(true)
                }
                JobStatus::Paused => Ok(false),
                _ => Err(SyphraError::invalid_state(
                    "only queued or running downloads can be paused",
                )),
            }
        })
    }

    /// End a live recording and save what it holds. yt-dlp finishes the file as
    /// it would at the end of the stream; the worker records the result.
    pub fn stop_recording(&self, id: &str) -> Result<(), SyphraError> {
        let state = self.lock();
        match state.live.get(id) {
            Some(live) if live.recording => {
                live.stop.stop(StopReason::Finish);
                Ok(())
            }
            _ => Err(SyphraError::invalid_state(
                "this isn't a live recording under way",
            )),
        }
    }

    pub fn resume(&self, id: &str) -> Result<(), SyphraError> {
        self.update(id, |_, job| match job.status {
            JobStatus::Paused => {
                job.status = JobStatus::Queued;
                job.queued_at = now_ms();
                Ok(true)
            }
            JobStatus::Queued | JobStatus::Running => Ok(false),
            _ => Err(SyphraError::invalid_state(
                "only paused downloads can be resumed",
            )),
        })
    }

    /// Download a finished job again (failed, cancelled, or completed and wanted again).
    pub fn retry(&self, id: &str) -> Result<(), SyphraError> {
        self.update(id, |state, job| {
            if !job.status.is_finished() {
                return Err(SyphraError::invalid_state(
                    "the download is still in progress",
                ));
            }
            state.paused_at.remove(id);
            job.status = JobStatus::Queued;
            job.error = None;
            job.file_path = None;
            job.file_size = None;
            job.saved = None;
            job.finished_at = None;
            job.queued_at = now_ms();
            Ok(true)
        })
    }

    /// Queue every failed download again, in the order they were queued before.
    /// Returns how many went back into the queue.
    pub fn retry_failed(&self) -> Result<usize, SyphraError> {
        let failed = self.inner.store.jobs_with_status(&[JobStatus::Failed])?;
        Ok(failed
            .iter()
            .filter(|job| self.retry(&job.id).is_ok())
            .count())
    }

    /// Make a waiting download the next one to start.
    pub fn move_to_front(&self, id: &str) -> Result<(), SyphraError> {
        self.update(id, |_, job| {
            if job.status != JobStatus::Queued {
                return Err(SyphraError::invalid_state(
                    "only waiting downloads can be moved up",
                ));
            }
            // Under the state lock, so the scheduler can't take the first one meanwhile.
            match self.inner.store.next_queued()? {
                Some(first) if first.id != job.id => {
                    job.queued_at = first.queued_at - 1.0;
                    Ok(true)
                }
                _ => Ok(false),
            }
        })
    }

    /// Stop a download for good, deleting its partial files. One that holds a
    /// finished download not moved into its folder yet (a "Save again" waiting
    /// its turn or being moved, or a download paused while being moved) keeps
    /// it instead, as a failed move does: it is deleted only when the job is
    /// removed.
    pub async fn cancel(&self, id: &str) -> Result<(), SyphraError> {
        let mut drop_dir = false;
        self.update(id, |state, job| {
            if let Some(live) = state.live.get(id) {
                live.stop.stop(StopReason::Cancel);
                return Ok(false);
            }
            match job.status {
                JobStatus::Queued | JobStatus::Paused if self.holds_kept(job) => {
                    state.paused_at.remove(id);
                    job.status = JobStatus::Failed;
                    job.error = Some(job::cancelled_with_download_kept());
                    job.finished_at = Some(now_ms());
                    Ok(true)
                }
                JobStatus::Queued | JobStatus::Paused => {
                    state.paused_at.remove(id);
                    job.status = JobStatus::Cancelled;
                    job.finished_at = Some(now_ms());
                    drop_dir = true;
                    Ok(true)
                }
                _ => Err(SyphraError::invalid_state(
                    "the download has already finished",
                )),
            }
        })?;
        if drop_dir {
            self.drop_job_dir(id).await;
        }
        Ok(())
    }

    /// Delete jobs from the history. Running and queued jobs are skipped (cancel
    /// them first); a paused job's partial files are deleted with it. Downloaded
    /// files are never touched. For a while the jobs can be put back with
    /// [`Self::restore_removed`]. A download that wasn't moved into its folder
    /// (also one paused while being moved) stays until the next start's sweep,
    /// so that brings it back whole.
    pub async fn remove(&self, ids: &[String]) -> Result<Vec<String>, SyphraError> {
        let mut kept = HashSet::new();
        let removable: Vec<String> = {
            let mut state = self.lock();
            let records: Vec<JobRecord> = ids
                .iter()
                .filter(|id| !state.live.contains_key(id.as_str()))
                .filter_map(|id| match self.inner.store.get_job(id) {
                    Ok(Some(job))
                        if job.status.is_finished() || job.status == JobStatus::Paused =>
                    {
                        Some(job)
                    }
                    _ => None,
                })
                .collect();
            let removable: Vec<String> = records.iter().map(|job| job.id.clone()).collect();
            kept.extend(
                records
                    .iter()
                    .filter(|job| self.holds_kept(job))
                    .map(|job| job.id.clone()),
            );
            self.inner.store.delete_jobs(&removable)?;
            for id in &removable {
                state.paused_at.remove(id);
                state.prefetched.remove(id);
            }
            state.trash.keep(records);
            removable
        };
        for id in removable.iter().filter(|id| !kept.contains(*id)) {
            self.drop_job_dir(id).await;
        }
        if !removable.is_empty() {
            self.emit(JobUpdate::Removed(removable.clone()));
        }
        Ok(removable)
    }

    /// Put jobs deleted in the last few minutes back into the history ("Undo").
    /// A paused job's partial files went with it, so it starts over when resumed.
    /// The jobs did not end again, so the finish sink hears nothing of them.
    /// Returns the ids put back.
    pub fn restore_removed(&self, ids: &[String]) -> Result<Vec<String>, SyphraError> {
        let wanted: HashSet<&str> = ids.iter().map(String::as_str).collect();
        let restored = {
            let mut state = self.lock();
            let records: Vec<JobRecord> = state
                .trash
                .take(&wanted)
                .into_iter()
                .filter(|job| matches!(self.inner.store.get_job(&job.id), Ok(None)))
                .collect();
            if let Err(e) = self.inner.store.insert_jobs(&records) {
                // Still undoable after a failed attempt.
                state.trash.keep(records);
                return Err(e);
            }
            records
        };
        let ids = restored.iter().map(|job| job.id.clone()).collect();
        self.announce(restored);
        Ok(ids)
    }

    /// The newest downloads of a link (any of `urls`, e.g. the one entered and the
    /// one the site reports), so the UI can mention a repeat before it is queued.
    pub fn find_by_url(&self, urls: &[String]) -> Result<Vec<JobView>, SyphraError> {
        let mut normalized: Vec<String> = urls
            .iter()
            .filter_map(|u| normalize_url(u).ok())
            .map(|u| u.to_string())
            .collect();
        normalized.dedup();
        let jobs = self.inner.store.jobs_by_url(&normalized, MAX_PREVIOUS)?;
        let state = self.lock();
        Ok(jobs
            .into_iter()
            .map(|job| {
                let progress = state.progress_of(&job.id);
                self.view(job, progress)
            })
            .collect())
    }

    /// Delete every completed, failed and cancelled job from the history, but
    /// those whose download still has to be moved into its folder.
    pub async fn clear_finished(&self) -> Result<Vec<String>, SyphraError> {
        let ids: Vec<String> = self
            .inner
            .store
            .jobs_with_status(&JobStatus::FINISHED)?
            .into_iter()
            .filter(|j| !self.holds_kept(j))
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
        self.lock().limit = slots(limit);
        self.inner.wake.notify_one();
    }

    pub fn list(&self, query: &JobQuery) -> Result<JobPage, SyphraError> {
        let (jobs, has_more) = self.inner.store.list_jobs(query)?;
        let mut counts = self.inner.store.count_by_status()?;
        let state = self.lock();
        counts.recording = u32::try_from(state.recording_count()).unwrap_or(u32::MAX);
        let jobs = jobs
            .into_iter()
            .map(|job| {
                let progress = state.progress_of(&job.id);
                self.view(job, progress)
            })
            .collect();
        Ok(JobPage {
            jobs,
            counts,
            has_more,
        })
    }

    /// App exit: stop scheduling and stop running jobs, keeping their partial
    /// files. They are stored as waiting, so the next start continues them, or
    /// pauses them, as "Resume unfinished downloads automatically" says
    /// ([`restore`](Self::restore)). Live recordings are ended and saved
    /// instead: a stream can't be picked up where it was. A job paused or
    /// cancelled a moment before, and still stopping, ends as asked; it is
    /// stored as paused meanwhile, so it never starts again by itself.
    /// Synchronous: the process is about to end.
    pub fn shutdown(&self) {
        let mut state = self.lock();
        state.shutting_down = true;
        let now = now_ms();
        let mut paused = Vec::new();
        for (id, live) in &state.live {
            let status = match live.stop.reason() {
                Some(StopReason::Pause | StopReason::Cancel) => JobStatus::Paused,
                // Asked to save its recording already.
                Some(_) => continue,
                None if live.has_recorded() => {
                    live.stop.stop(StopReason::Finish);
                    continue;
                }
                None => {
                    live.stop.stop(StopReason::Pause);
                    paused.push(id.clone());
                    JobStatus::Queued
                }
            };
            if let Ok(Some(mut job)) = self.inner.store.get_job(id) {
                job.status = status;
                job.updated_at = now;
                let _ = self.inner.store.save_job(&job);
            }
        }
        state.paused_for_exit = paused;
    }

    /// Closing can't wait any longer, after [`shutdown`](Self::shutdown): jobs
    /// still running stop where they are, even a recording being moved into its
    /// folder, and keep their files for next time. One paused or cancelled by
    /// hand before closing stays so.
    pub fn abandon(&self) {
        let mut state = self.lock();
        let mut stopped = Vec::new();
        for (id, live) in &state.live {
            let asked = live.stop.reason();
            live.stop.stop(StopReason::Abandon);
            if !matches!(asked, Some(StopReason::Pause | StopReason::Cancel)) {
                stopped.push(id.clone());
            }
        }
        for id in stopped {
            if !state.paused_for_exit.contains(&id) {
                state.paused_for_exit.push(id);
            }
        }
    }

    /// The exit [`shutdown`](Self::shutdown) made ready for didn't come, as when
    /// Windows' update installer couldn't start: downloads start again, and the
    /// ones it paused continue. One still stopping stays paused, to resume by
    /// hand: stored as waiting, it would start a second time beside itself.
    pub fn reopen(&self) {
        let paused: Vec<String> = {
            let mut state = self.lock();
            if !state.shutting_down {
                return;
            }
            state.shutting_down = false;
            let ids = std::mem::take(&mut state.paused_for_exit);
            let (stopping, paused): (Vec<String>, Vec<String>) =
                ids.into_iter().partition(|id| state.live.contains_key(id));
            // Under the lock, before the scheduler can look at the queue again.
            for id in stopping {
                if let Ok(Some(mut job)) = self.inner.store.get_job(&id)
                    && job.status == JobStatus::Queued
                {
                    job.status = JobStatus::Paused;
                    job.updated_at = now_ms();
                    if let Err(e) = self.inner.store.save_job(&job) {
                        tracing::warn!(job = %id, error = %e, "could not keep a download paused");
                    }
                }
            }
            paused
        };
        for id in paused {
            // Back in its place, ahead of the downloads that were waiting behind it.
            let back = self.update(&id, |_, job| {
                if job.status != JobStatus::Paused {
                    return Ok(false);
                }
                job.status = JobStatus::Queued;
                Ok(true)
            });
            if let Err(e) = back {
                tracing::warn!(job = %id, error = %e, "could not continue a download");
            }
        }
        self.inner.wake.notify_one();
    }
}

/// The stored form of a new download, queued at `now`, with the probe metadata
/// for its first run. `offset` is its place in the batch.
fn new_record(
    new: NewJob,
    now: f64,
    offset: f64,
) -> Result<(JobRecord, Option<String>), SyphraError> {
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
    let title: String = new.title.trim().chars().take(MAX_TITLE_CHARS).collect();
    let record = JobRecord {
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
        saved: None,
        error: None,
        // A batch (playlist) lists top to bottom in playlist order, newest
        // batch first, and runs in playlist order.
        created_at: now - offset,
        updated_at: now,
        finished_at: None,
        queued_at: now + offset,
    };
    Ok((record, new.info_json))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        job::{CompletedInfo, JobOutcome},
        options::{DownloadOptions, LiveRecording},
        store::SavedFiles,
        ytdlp::progress::Stage,
    };
    use std::{
        sync::atomic::{AtomicUsize, Ordering},
        time::Duration,
    };

    /// Behaviour by title: "ok" completes, "fail" fails, anything else runs until
    /// stopped. "rec" records something first, and a finish saves it. "slow"
    /// takes a moment to stop. "moving" keeps its download when cancelled, as a
    /// "Save again" does.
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
                            saved: SavedFiles {
                                height: Some(720),
                                ..SavedFiles::default()
                            },
                        })
                    }
                    "fail" => JobOutcome::Failed(SyphraError::new(ErrorCode::Network, "boom")),
                    // Downloaded, but its folder's drive is full.
                    "unsaved" => {
                        let dir = ctx.jobs_root.join(&job.id);
                        std::fs::create_dir_all(dir.join("out")).unwrap();
                        std::fs::write(dir.join("out").join("x.mp4"), b"video").unwrap();
                        std::fs::write(dir.join("kept.json"), br#"{"main":"out/x.mp4"}"#).unwrap();
                        JobOutcome::Failed(SyphraError::new(ErrorCode::NotSaved, "drive full"))
                    }
                    // A bug ends the run: while it downloads, or while it moves
                    // what it downloaded into its folder.
                    "crash" | "crash-moving" => {
                        let dir = ctx.jobs_root.join(&job.id);
                        std::fs::create_dir_all(dir.join("out")).unwrap();
                        std::fs::write(dir.join("out").join("x.mp4"), b"video").unwrap();
                        if job.title == "crash-moving" {
                            std::fs::write(dir.join("kept.json"), br#"{"main":"out/x.mp4"}"#)
                                .unwrap();
                        }
                        running.fetch_sub(1, Ordering::SeqCst);
                        panic!("a bug in the job");
                    }
                    title => {
                        if title == "rec" {
                            (ctx.progress)(ProgressSnapshot {
                                stage: Stage::Recording,
                                recorded_secs: Some(5.0),
                                ..ProgressSnapshot::queued()
                            });
                        }
                        ctx.stop.stopped().await;
                        if title == "slow" {
                            tokio::time::sleep(Duration::from_millis(150)).await;
                        }
                        match ctx.stop.reason() {
                            Some(StopReason::Finish) if title == "rec" => {
                                JobOutcome::Completed(CompletedInfo {
                                    file_path: "/nowhere/rec.mp4".into(),
                                    file_name: "rec.mp4".into(),
                                    size_bytes: Some(1.0),
                                    saved: SavedFiles::default(),
                                })
                            }
                            Some(StopReason::Cancel) if title == "moving" => {
                                JobOutcome::Failed(job::cancelled_with_download_kept())
                            }
                            _ => ctx.stop.outcome(),
                        }
                    }
                };
                running.fetch_sub(1, Ordering::SeqCst);
                outcome
            })
        }
    }

    type Updates = Arc<Mutex<Vec<JobUpdate>>>;
    /// What the finish sink was told: each job's id and status.
    type Finishes = Arc<Mutex<Vec<(String, JobStatus)>>>;

    fn setup(limit: u32) -> (JobManager, Updates, Arc<AtomicUsize>, tempfile::TempDir) {
        let (manager, updates, _finishes, max_running, tmp) = setup_full(limit);
        (manager, updates, max_running, tmp)
    }

    fn setup_full(
        limit: u32,
    ) -> (
        JobManager,
        Updates,
        Finishes,
        Arc<AtomicUsize>,
        tempfile::TempDir,
    ) {
        let runner = FakeRunner::default();
        let max_running = runner.max_running.clone();
        let updates: Updates = Arc::new(Mutex::new(Vec::new()));
        let sink: UpdateSink = {
            let updates = updates.clone();
            Arc::new(move |u| updates.lock().unwrap().push(u))
        };
        let finishes: Finishes = Arc::new(Mutex::new(Vec::new()));
        let on_finish: FinishSink = {
            let finishes = finishes.clone();
            Arc::new(move |view: &JobView| {
                finishes
                    .lock()
                    .unwrap()
                    .push((view.job.id.clone(), view.job.status));
            })
        };
        let tmp = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open_in_memory().unwrap());
        let manager = JobManager::new(
            store,
            tmp.path().to_path_buf(),
            Arc::new(runner),
            sink,
            on_finish,
            limit,
        );
        tokio::spawn(manager.clone().run_scheduler());
        (manager, updates, finishes, max_running, tmp)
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

    fn live_job(title: &str) -> NewJob {
        let mut job = new_job(title);
        job.options.live = Some(LiveRecording {
            starts_at: (title == "wait").then_some(4.1e12),
        });
        job
    }

    fn ids(jobs: Vec<JobRecord>) -> Vec<String> {
        jobs.into_iter().map(|j| j.id).collect()
    }

    #[tokio::test]
    async fn recordings_run_beside_downloads_and_save_when_stopped() {
        let (m, _updates, finishes, _max, _tmp) = setup_full(1);
        let ids = ids(m
            .enqueue(vec![
                new_job("a"),
                new_job("b"),
                live_job("rec"),
                live_job("wait"),
            ])
            .unwrap());
        // One slot: "a" downloads and "b" waits, while both recordings start.
        wait_for(|| m.running_count() == 3 && m.recording_count() == 1).await;
        assert_eq!(status(&m, &ids[1]), JobStatus::Queued);
        assert_eq!(m.activity().recordings, 2);
        assert!(!m.is_idle() && !m.downloads_idle());
        // The counts the window gets say so too, whatever list it shows.
        let counts = m
            .list(&JobQuery {
                filter: crate::store::StatusFilter::Completed,
                ..JobQuery::default()
            })
            .unwrap()
            .counts;
        assert_eq!((counts.running, counts.recording), (3, 1));

        // Pausing everything leaves the recording going; the one still waiting
        // for its stream pauses like a download.
        m.pause_all().unwrap();
        wait_for(|| {
            status(&m, &ids[3]) == JobStatus::Paused && status(&m, &ids[0]) == JobStatus::Paused
        })
        .await;
        assert_eq!(status(&m, &ids[2]), JobStatus::Running);
        assert!(m.pause(&ids[2]).is_err());
        assert!(
            m.stop_recording(&ids[0]).is_err(),
            "a download isn't a recording"
        );

        // Only the recording goes on: downloads are done, for the notification.
        m.cancel(&ids[1]).await.unwrap();
        wait_for(|| m.downloads_idle()).await;
        assert!(!m.is_idle());

        m.stop_recording(&ids[2]).unwrap();
        wait_for(|| status(&m, &ids[2]) == JobStatus::Completed).await;
        assert!(
            finishes
                .lock()
                .unwrap()
                .contains(&(ids[2].clone(), JobStatus::Completed))
        );
        assert!(m.stop_recording(&ids[2]).is_err(), "saved already");
    }

    #[tokio::test]
    async fn closing_saves_recordings_and_stops_the_rest() {
        let (m, _updates, _finishes, _max, _tmp) = setup_full(2);
        let ids = ids(m
            .enqueue(vec![live_job("rec"), live_job("wait"), new_job("a")])
            .unwrap());
        wait_for(|| m.running_count() == 3 && m.recording_count() == 1).await;
        m.shutdown();
        wait_for(|| m.running_count() == 0).await;
        assert_eq!(status(&m, &ids[0]), JobStatus::Completed);
        // Stored as waiting, for the next start to continue or pause.
        assert_eq!(status(&m, &ids[1]), JobStatus::Queued);
        assert_eq!(status(&m, &ids[2]), JobStatus::Queued);
        // Not closing after all: what was paused goes on; the recording stays saved.
        m.reopen();
        wait_for(|| {
            status(&m, &ids[1]) == JobStatus::Running && status(&m, &ids[2]) == JobStatus::Running
        })
        .await;
        assert_eq!(status(&m, &ids[0]), JobStatus::Completed);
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
        let (m, updates, _max_running, _tmp) = setup(1);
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
                recordings: 0,
                percent: None
            }
        );
        assert!(!m.is_idle());
        // Cancelling the first lets the second run and finish.
        m.cancel(&ids[0]).await.unwrap();
        wait_for(|| status(&m, &ids[1]) == JobStatus::Completed).await;
        wait_for(|| m.is_idle()).await;
        assert_eq!(m.activity().running, 0);

        // What the run saved stays with the job, until it is downloaded again.
        let done = m.store().get_job(&ids[1]).unwrap().unwrap();
        assert_eq!(done.saved.and_then(|s| s.height), Some(720));
        let seen = updates.lock().unwrap().len();
        m.retry(&ids[1]).unwrap();
        assert!(updates.lock().unwrap()[seen..].iter().any(|u| matches!(
            u,
            JobUpdate::Upsert(v) if v.job.id == ids[1]
                && v.job.status == JobStatus::Queued
                && v.job.saved.is_none()
                && v.job.file_path.is_none()
        )));
        wait_for(|| status(&m, &ids[1]) == JobStatus::Completed).await;
        wait_for(|| m.is_idle()).await;
    }

    #[tokio::test]
    async fn move_up_retry_failed_and_undo_removal() {
        let (m, updates, _max_running, _tmp) = setup(1);
        let ids: Vec<String> = m
            .enqueue(vec![
                new_job("long"),
                new_job("w1"),
                new_job("w2"),
                new_job("w3"),
            ])
            .unwrap()
            .into_iter()
            .map(|j| j.id)
            .collect();
        wait_for(|| status(&m, &ids[0]) == JobStatus::Running).await;
        let queue = |m: &JobManager| -> Vec<String> {
            m.list(&JobQuery {
                filter: crate::store::StatusFilter::Active,
                ..JobQuery::default()
            })
            .unwrap()
            .jobs
            .into_iter()
            .map(|v| v.job.id)
            .collect()
        };
        assert_eq!(queue(&m), ids);

        // The last one waiting moves to the front; moving the first is a no-op.
        m.move_to_front(&ids[3]).unwrap();
        assert_eq!(queue(&m), [0, 3, 1, 2].map(|i| ids[i].clone()));
        m.move_to_front(&ids[3]).unwrap();
        assert_eq!(queue(&m), [0, 3, 1, 2].map(|i| ids[i].clone()));
        assert_eq!(
            m.move_to_front(&ids[0]).unwrap_err().code,
            ErrorCode::InvalidState,
            "a running job isn't waiting"
        );
        // Freeing the slot starts the one moved up.
        m.cancel(&ids[0]).await.unwrap();
        wait_for(|| status(&m, &ids[3]) == JobStatus::Running).await;
        m.cancel(&ids[3]).await.unwrap();
        m.cancel(&ids[1]).await.unwrap();
        m.cancel(&ids[2]).await.unwrap();

        // Two failures, retried together, fail again.
        let failed: Vec<String> = m
            .enqueue(vec![new_job("fail"), new_job("fail")])
            .unwrap()
            .into_iter()
            .map(|j| j.id)
            .collect();
        wait_for(|| failed.iter().all(|id| status(&m, id) == JobStatus::Failed)).await;
        assert_eq!(m.retry_failed().unwrap(), 2);
        wait_for(|| failed.iter().all(|id| status(&m, id) == JobStatus::Failed)).await;

        // Removed jobs come back with everything they had; unknown ids are ignored.
        let before = m.store().get_job(&failed[0]).unwrap().unwrap();
        assert_eq!(m.remove(&failed).await.unwrap().len(), 2);
        assert!(m.store().get_job(&failed[0]).unwrap().is_none());
        let mut asked = failed.clone();
        asked.push("nope".into());
        let seen = updates.lock().unwrap().len();
        assert_eq!(m.restore_removed(&asked).unwrap(), failed);
        assert_eq!(m.store().get_job(&failed[0]).unwrap().unwrap(), before);
        assert!(m.restore_removed(&failed).unwrap().is_empty(), "only once");
        // The UI hears about the jobs coming back.
        assert!(updates.lock().unwrap()[seen..].iter().any(
            |u| matches!(u, JobUpdate::Upsert(v) if v.job.id == failed[0] && v.job.status == JobStatus::Failed)
        ));

        // Earlier downloads of a link are found by it.
        let found = m
            .find_by_url(&["https://example.com/fail".into(), "not a link".into()])
            .unwrap();
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|v| v.job.status == JobStatus::Failed));
    }

    #[tokio::test]
    async fn only_real_finishes_are_reported() {
        let (m, updates, finishes, _max_running, _tmp) = setup_full(1);
        let ids = ids(m
            .enqueue(vec![
                new_job("ok"),
                new_job("fail"),
                new_job("long"),
                new_job("moving"),
            ])
            .unwrap());
        // Cancelled by hand: they end quietly, also the one that keeps its
        // download and so ends as failed.
        for id in &ids[2..] {
            wait_for(|| status(&m, id) == JobStatus::Running).await;
            m.cancel(id).await.unwrap();
        }
        wait_for(|| {
            updates.lock().unwrap().iter().any(|u| {
                matches!(u, JobUpdate::Upsert(v) if v.job.id == ids[3] && v.job.status.is_finished())
            })
        })
        .await;
        assert_eq!(status(&m, &ids[2]), JobStatus::Cancelled);
        assert!(m.holds_kept(&m.get(&ids[3]).unwrap()));
        let ended = vec![
            (ids[0].clone(), JobStatus::Completed),
            (ids[1].clone(), JobStatus::Failed),
        ];
        assert_eq!(*finishes.lock().unwrap(), ended);

        // A pause is not an end.
        let paused = m.enqueue(vec![new_job("long")]).unwrap()[0].id.clone();
        wait_for(|| status(&m, &paused) == JobStatus::Running).await;
        m.pause(&paused).unwrap();
        wait_for(|| status(&m, &paused) == JobStatus::Paused).await;

        // "Undo" puts finished jobs back: the UI hears of them, but they did not
        // finish again (this used to repeat the "finished" notification).
        let done = ids[..2].to_vec();
        assert_eq!(m.remove(&done).await.unwrap(), done);
        let seen = updates.lock().unwrap().len();
        assert_eq!(m.restore_removed(&done).unwrap(), done);
        let back = updates.lock().unwrap()[seen..]
            .iter()
            .filter(|u| matches!(u, JobUpdate::Upsert(v) if v.job.status.is_finished()))
            .count();
        assert_eq!(back, 2);
        assert_eq!(*finishes.lock().unwrap(), ended);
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
        assert_eq!(status(&m, &long), JobStatus::Queued);
        wait_for(|| m.running_count() == 0).await;
        assert_eq!(status(&m, &long), JobStatus::Queued);
        // Nothing starts while the app is on its way out.
        let waiting = m.enqueue(vec![new_job("ok")]).unwrap()[0].id.clone();
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(status(&m, &waiting), JobStatus::Queued);

        // The exit didn't come (Windows' update installer couldn't start): the
        // paused download continues and the queue moves again.
        m.reopen();
        wait_for(|| status(&m, &long) == JobStatus::Running).await;
        assert_eq!(
            status(&m, &waiting),
            JobStatus::Queued,
            "it keeps its place"
        );
        m.reopen(); // only once
        m.pause(&long).unwrap();
        wait_for(|| status(&m, &waiting) == JobStatus::Completed).await;
        wait_for(|| status(&m, &long) == JobStatus::Paused).await;
        m.shutdown();

        let mut job = m.store().get_job(&long).unwrap().unwrap();
        job.status = JobStatus::Running; // as left by a crash
        m.store().save_job(&job).unwrap();
        assert_eq!(m.restore(false).unwrap(), 1);
        assert_eq!(status(&m, &long), JobStatus::Paused);
        assert!(m.owns_dir(&long));
        assert!(!m.owns_dir(&id));
    }

    #[tokio::test]
    async fn downloads_stopped_by_closing_continue_as_the_setting_says() {
        for resume in [false, true] {
            let (m, _updates, _max_running, _tmp) = setup(1);
            let id = m.enqueue(vec![new_job("long")]).unwrap()[0].id.clone();
            wait_for(|| status(&m, &id) == JobStatus::Running).await;
            m.shutdown();
            wait_for(|| m.running_count() == 0).await;
            // What the next start does with the same history.
            assert_eq!(m.restore(resume).unwrap(), 1);
            let expected = if resume {
                JobStatus::Queued
            } else {
                JobStatus::Paused
            };
            assert_eq!(status(&m, &id), expected, "resume: {resume}");
        }
    }

    #[tokio::test]
    async fn a_download_not_moved_into_its_folder_keeps_its_files() {
        let (m, _updates, _max_running, tmp) = setup(1);
        let id = m.enqueue(vec![new_job("unsaved")]).unwrap()[0].id.clone();
        wait_for(|| status(&m, &id) == JobStatus::Failed).await;
        wait_for(|| m.running_count() == 0).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        let file = tmp.path().join(&id).join("out").join("x.mp4");
        assert!(file.is_file(), "kept to save again");
        assert!(m.owns_dir(&id), "the startup sweep leaves it");

        // Clearing the list leaves it: it still has to be saved.
        assert!(m.clear_finished().await.unwrap().is_empty());
        // Removed, it goes from the list but its files wait, so Undo brings it
        // back whole; the next start's sweep deletes them otherwise.
        assert_eq!(
            m.remove(std::slice::from_ref(&id)).await.unwrap(),
            std::slice::from_ref(&id)
        );
        assert!(file.is_file());
        assert!(!m.owns_dir(&id));
        m.restore_removed(std::slice::from_ref(&id)).unwrap();
        assert!(m.owns_dir(&id));
    }

    #[tokio::test]
    async fn a_crash_keeps_a_finished_download_it_was_moving() {
        let (m, _updates, _max_running, tmp) = setup(1);
        let ids: Vec<String> = m
            .enqueue(vec![new_job("crash"), new_job("crash-moving")])
            .unwrap()
            .into_iter()
            .map(|j| j.id)
            .collect();
        for id in &ids {
            wait_for(|| status(&m, id) == JobStatus::Failed).await;
        }
        let error = |id: &str| m.get(id).unwrap().error.unwrap().code;

        // Crashed while it downloaded: a failure, and its folder goes.
        assert_eq!(error(&ids[0]), ErrorCode::Unknown);
        wait_for(|| !tmp.path().join(&ids[0]).exists()).await;

        // Crashed while it moved what it downloaded: kept, to save again.
        assert_eq!(error(&ids[1]), ErrorCode::NotSaved);
        assert!(m.holds_kept(&m.get(&ids[1]).unwrap()));
        wait_for(|| m.running_count() == 0).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(tmp.path().join(&ids[1]).join("out").join("x.mp4").is_file());
        assert!(job::has_kept_download(tmp.path(), &ids[1]));
    }

    #[tokio::test]
    async fn cancelling_or_removing_a_download_kept_to_save_keeps_its_file() {
        let (m, updates, _max_running, tmp) = setup(1);
        let id = m.enqueue(vec![new_job("unsaved")]).unwrap()[0].id.clone();
        wait_for(|| status(&m, &id) == JobStatus::Failed).await;
        wait_for(|| m.running_count() == 0).await;
        let file = tmp.path().join(&id).join("out").join("x.mp4");
        // What the window last heard: whether the job keeps its download when
        // cancelled, so it doesn't ask "Cancel and delete" first.
        let kept = |id: &str| {
            updates.lock().unwrap().iter().rev().find_map(|u| match u {
                JobUpdate::Upsert(v) if v.job.id == id => Some(v.kept_download),
                _ => None,
            })
        };

        // "Save again" waits behind a download in the one slot, and is
        // cancelled there: the file stays, to save again.
        let long = m.enqueue(vec![new_job("long")]).unwrap()[0].id.clone();
        wait_for(|| status(&m, &long) == JobStatus::Running).await;
        m.retry(&id).unwrap();
        assert_eq!(status(&m, &id), JobStatus::Queued);
        assert_eq!(kept(&id), Some(true));
        assert_eq!(kept(&long), Some(false));
        m.cancel(&id).await.unwrap();
        let job = m.store().get_job(&id).unwrap().unwrap();
        assert_eq!(job.status, JobStatus::Failed);
        assert!(m.holds_kept(&job));
        // The window hears it from the same rule: Save again, and Show file.
        assert_eq!(kept(&id), Some(true));
        assert!(file.is_file());

        // Paused while it was being moved: removed, it waits for Undo too.
        let mut job = m.store().get_job(&id).unwrap().unwrap();
        job.status = JobStatus::Paused;
        job.error = None;
        m.store().save_job(&job).unwrap();
        assert_eq!(m.remove(std::slice::from_ref(&id)).await.unwrap().len(), 1);
        assert!(file.is_file());
        m.restore_removed(std::slice::from_ref(&id)).unwrap();
        assert_eq!(status(&m, &id), JobStatus::Paused);
        assert_eq!(kept(&id), Some(true));
        m.cancel(&long).await.unwrap();
    }

    #[tokio::test]
    async fn a_download_paused_or_cancelled_just_before_closing_stays_so() {
        for cancel in [false, true] {
            let (m, _updates, _max_running, _tmp) = setup(2);
            let ids = ids(m.enqueue(vec![new_job("slow"), new_job("a")]).unwrap());
            wait_for(|| m.running_count() == 2).await;
            if cancel {
                m.cancel(&ids[0]).await.unwrap();
            } else {
                m.pause(&ids[0]).unwrap();
            }
            // Still stopping when Syphra closes, and gone before it ends.
            m.shutdown();
            assert_eq!(status(&m, &ids[0]), JobStatus::Paused, "cancel: {cancel}");
            assert_eq!(status(&m, &ids[1]), JobStatus::Queued);
            m.abandon();
            wait_for(|| m.running_count() == 0).await;
            let ended = if cancel {
                JobStatus::Cancelled
            } else {
                JobStatus::Paused
            };
            assert_eq!(status(&m, &ids[0]), ended, "cancel: {cancel}");
            assert_eq!(status(&m, &ids[1]), JobStatus::Queued);
        }
    }

    #[tokio::test]
    async fn a_download_still_stopping_when_closing_is_called_off_runs_once() {
        let (m, _updates, max_running, _tmp) = setup(2);
        let id = m.enqueue(vec![new_job("slow")]).unwrap()[0].id.clone();
        wait_for(|| status(&m, &id) == JobStatus::Running).await;
        m.shutdown();
        assert_eq!(status(&m, &id), JobStatus::Queued);
        // Windows' update installer didn't start, while the job still stops.
        m.reopen();
        wait_for(|| m.running_count() == 0).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(
            max_running.load(Ordering::SeqCst),
            1,
            "never two runs at once"
        );
        assert_eq!(status(&m, &id), JobStatus::Paused, "to resume by hand");
    }
}
