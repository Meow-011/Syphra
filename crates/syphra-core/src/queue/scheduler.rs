//! Starting queued jobs whenever a slot is free, running each on its own task,
//! and recording how it ends.

use std::sync::Arc;

use super::{JobManager, JobProgress, JobUpdate, Live, ProgressFn, RunContext};
use crate::{
    error::{ErrorCode, SyphraError},
    job::{JobOutcome, StopReason, StopSignal},
    store::{JobRecord, JobStatus},
    time::now_ms,
    ytdlp::progress::ProgressSnapshot,
};

impl JobManager {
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
            // Live recordings start at once and take no slot: a stream doesn't
            // wait its turn.
            let mut downloads = state.live.values().filter(|l| !l.recording).count();
            for recordings in [true, false] {
                while recordings || downloads < state.limit {
                    let mut job = match self.inner.store.next_queued_of(recordings) {
                        Ok(Some(job)) => job,
                        Ok(None) => break,
                        Err(e) => {
                            tracing::error!(error = %e, "cannot read the queue");
                            break;
                        }
                    };
                    // Never twice at once: it starts once its last run has ended.
                    if state.live.contains_key(&job.id) {
                        tracing::warn!(job = %job.id, "a queued download is still stopping");
                        break;
                    }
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
                            recording: recordings,
                        },
                    );
                    if !recordings {
                        downloads += 1;
                    }
                    let progress = state.paused_at.remove(&job.id);
                    let info_json = state.prefetched.remove(&job.id);
                    started.push((job, stop, info_json, progress));
                }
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

    /// Record how a run ended, report an end to the finish sink, and free the slot.
    async fn finish(&self, id: &str, outcome: JobOutcome) {
        let finished = !matches!(outcome, JobOutcome::Paused);
        let completed = matches!(outcome, JobOutcome::Completed(_));
        let keeps_files = outcome.keeps_files();
        let (view, cancelled) = {
            let mut state = self.lock();
            let live = state.live.remove(id);
            let cancelled = live
                .as_ref()
                .is_some_and(|l| l.stop.reason() == Some(StopReason::Cancel));
            let last = live.and_then(|l| l.progress);
            // Stopped by closing Syphra: stored as waiting, as `shutdown` left it,
            // so the next start continues it if the settings say so.
            let exiting = state.shutting_down && state.paused_for_exit.iter().any(|p| p == id);
            let view = match self.inner.store.get_job(id) {
                Ok(Some(mut job)) => {
                    apply_outcome(&mut job, outcome, now_ms());
                    if exiting && job.status == JobStatus::Paused {
                        job.status = JobStatus::Queued;
                    }
                    let mut progress = None;
                    if !finished && let Some(p) = last {
                        state.paused_at.insert(id.to_owned(), p.clone());
                        progress = Some(p);
                    }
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
            };
            (view, cancelled)
        };
        if !keeps_files {
            // Normally done by the job itself; this covers a crashed task.
            self.drop_job_dir(id).await;
        }
        if let Some(view) = view {
            // One cancelled by hand ends quietly, also when it failed meanwhile
            // or kept its download to save again.
            if finished && (completed || !cancelled) {
                (self.inner.on_finish)(&view.job);
            }
            self.upsert(view);
        }
        self.inner.wake.notify_one();
    }
}

/// Write a run's outcome into its job. A paused job keeps its file fields and
/// error as they were.
fn apply_outcome(job: &mut JobRecord, outcome: JobOutcome, now: f64) {
    match outcome {
        JobOutcome::Completed(info) => {
            job.status = JobStatus::Completed;
            job.file_path = Some(info.file_path);
            job.file_size = info.size_bytes;
            job.saved = Some(info.saved);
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
        JobOutcome::Paused => job.status = JobStatus::Paused,
    }
    job.updated_at = now;
}
