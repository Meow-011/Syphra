//! State shared by all commands.

use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use syphra_core::{DependencyReport, ErrorCode, SyphraError, Toolchain, deps};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

/// Downloads running at the same time; further ones wait their turn.
/// (Also keeps request rates low enough to avoid YouTube's bot checks.)
pub const PARALLEL_DOWNLOADS: usize = 2;
/// How long a probe's metadata may be reused (YouTube stream links last about 6 h).
const PROBE_TTL: Duration = Duration::from_secs(60 * 60);
/// A probe's JSON can be around 1 MB, so only the latest few are kept.
const PROBE_CAPACITY: usize = 10;

pub struct AppState {
    pub bin_dir: PathBuf,
    pub jobs_dir: PathBuf,
    pub slots: Arc<Semaphore>,
    tools: tokio::sync::Mutex<Option<Toolchain>>,
    probes: Mutex<VecDeque<CachedProbe>>,
    jobs: Mutex<HashMap<String, CancellationToken>>,
}

struct CachedProbe {
    id: String,
    /// The URL the user entered and the canonical one yt-dlp reported.
    urls: [String; 2],
    raw_json: String,
    at: Instant,
}

/// A poisoned lock only means another task panicked; the data is still usable.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl AppState {
    pub fn new(bin_dir: PathBuf, jobs_dir: PathBuf) -> Self {
        Self {
            bin_dir,
            jobs_dir,
            slots: Arc::new(Semaphore::new(PARALLEL_DOWNLOADS)),
            tools: tokio::sync::Mutex::new(None),
            probes: Mutex::new(VecDeque::new()),
            jobs: Mutex::new(HashMap::new()),
        }
    }

    /// Detect the tools again (after the user installed or updated one).
    pub async fn refresh_tools(&self) -> DependencyReport {
        let mut tools = self.tools.lock().await;
        let (report, toolchain) = deps::inspect(&self.bin_dir).await;
        *tools = toolchain;
        report
    }

    /// The detected tools, detecting them on first use.
    pub async fn toolchain(&self) -> Result<Toolchain, SyphraError> {
        let mut tools = self.tools.lock().await;
        if tools.is_none() {
            *tools = deps::inspect(&self.bin_dir).await.1;
        }
        tools
            .clone()
            .ok_or_else(|| SyphraError::new(ErrorCode::DependencyMissing, "yt-dlp was not found"))
    }

    /// Keep a probe's JSON for a later download; returns the handle the UI passes back.
    pub fn remember_probe(&self, urls: [&str; 2], raw_json: String) -> String {
        let mut probes = lock(&self.probes);
        probes.retain(|p| p.at.elapsed() < PROBE_TTL);
        while probes.len() >= PROBE_CAPACITY {
            probes.pop_front();
        }
        let id = uuid::Uuid::new_v4().simple().to_string();
        probes.push_back(CachedProbe {
            id: id.clone(),
            urls: urls.map(str::to_owned),
            raw_json,
            at: Instant::now(),
        });
        id
    }

    /// The cached JSON for `id`, if it is still fresh and was made for `url`.
    pub fn cached_probe(&self, id: &str, url: &str) -> Option<String> {
        lock(&self.probes)
            .iter()
            .find(|p| p.id == id && p.at.elapsed() < PROBE_TTL && p.urls.iter().any(|u| u == url))
            .map(|p| p.raw_json.clone())
    }

    pub fn register_job(&self, id: &str, cancel: CancellationToken) {
        lock(&self.jobs).insert(id.to_owned(), cancel);
    }

    pub fn finish_job(&self, id: &str) {
        lock(&self.jobs).remove(id);
    }

    pub fn has_job(&self, id: &str) -> bool {
        lock(&self.jobs).contains_key(id)
    }

    /// Returns false when the job is unknown or already finished.
    pub fn cancel_job(&self, id: &str) -> bool {
        lock(&self.jobs)
            .get(id)
            .map(CancellationToken::cancel)
            .is_some()
    }

    pub fn cancel_all(&self) {
        for token in lock(&self.jobs).values() {
            token.cancel();
        }
    }
}
