//! Jobs deleted from the history lately, kept for a while so "Undo" can put them
//! back.

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use crate::store::JobRecord;

/// How long deleted jobs can be put back ("Undo"), and how many are kept for it.
/// The UI offers its undo for a much shorter time: `UNDO_MS` in `jobs.svelte.ts`.
const TTL: Duration = Duration::from_secs(10 * 60);
const CAPACITY: usize = 10_000;

/// Oldest first.
#[derive(Default)]
pub(super) struct Trash(Vec<Trashed>);

struct Trashed {
    at: Instant,
    job: JobRecord,
}

impl Trash {
    fn prune(&mut self) {
        self.0.retain(|t| t.at.elapsed() < TTL);
    }

    /// Keep `jobs`, dropping the oldest past the capacity.
    pub(super) fn keep(&mut self, jobs: Vec<JobRecord>) {
        self.prune();
        let at = Instant::now();
        self.0
            .extend(jobs.into_iter().map(|job| Trashed { at, job }));
        let excess = self.0.len().saturating_sub(CAPACITY);
        self.0.drain(..excess);
    }

    /// Take out the jobs with these ids that are still kept.
    pub(super) fn take(&mut self, ids: &HashSet<&str>) -> Vec<JobRecord> {
        self.prune();
        let (back, keep): (Vec<Trashed>, Vec<Trashed>) = std::mem::take(&mut self.0)
            .into_iter()
            .partition(|t| ids.contains(t.job.id.as_str()));
        self.0 = keep;
        back.into_iter().map(|t| t.job).collect()
    }
}
