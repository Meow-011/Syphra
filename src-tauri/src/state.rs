//! State shared by all commands.

use std::{
    collections::{HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, RwLock},
    time::{Duration, Instant},
};

use syphra_core::{
    DownloadPrefs, JobManager, JobStatus, JobUpdate, NetworkOptions, Settings, Store, SyphraError,
    ToolBox, ToolUpdate, YtDlpRunner, queue::UpdateSink,
};
use tauri::ipc::Channel;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio_util::sync::CancellationToken;

/// A download that just completed or failed, for the "finished" notification.
pub struct Finished {
    pub title: String,
    pub ok: bool,
}

/// How long a probe's metadata may be reused (YouTube stream links last about 6 h).
const PROBE_TTL: Duration = Duration::from_secs(60 * 60);
/// A probe's JSON can be around 1 MB, so only the latest few are kept.
const PROBE_CAPACITY: usize = 10;
/// GitHub allows 60 unauthenticated API requests an hour; a check costs three.
const UPDATE_CHECK_TTL: Duration = Duration::from_secs(60 * 60);

pub struct AppState {
    pub data_dir: PathBuf,
    pub jobs_dir: PathBuf,
    pub log_dir: PathBuf,
    pub store: Arc<Store>,
    pub tools: Arc<ToolBox>,
    pub network: Arc<RwLock<NetworkOptions>>,
    /// File names and speed limit, read by each download as it starts.
    prefs: Arc<RwLock<DownloadPrefs>>,
    pub manager: JobManager,
    settings: Mutex<Settings>,
    /// Where job updates go: the window's channel, replaced when the page reloads.
    subscriber: Arc<Mutex<Option<Channel<JobUpdate>>>>,
    probes: Mutex<VecDeque<CachedProbe>>,
    /// Scratch folders of probes in progress (kept by the startup sweep).
    active_probes: Mutex<HashSet<String>>,
    install: Mutex<Option<CancellationToken>>,
    updates: Mutex<Option<(Instant, Vec<ToolUpdate>)>>,
}

struct CachedProbe {
    id: String,
    /// The URL the user entered and the canonical one yt-dlp reported.
    urls: [String; 2],
    raw_json: String,
    at: Instant,
}

/// A poisoned lock only means another task panicked; the data is still usable.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Open the history database. A damaged one (or one from a newer Syphra) is moved
/// aside, not deleted, and a fresh one started, so the app still opens.
fn open_store(path: &Path) -> Result<Store, SyphraError> {
    match Store::open(path) {
        Ok(store) => Ok(store),
        Err(e) => {
            tracing::error!(error = %e, "cannot open the history database; starting a new one");
            let stamp = syphra_core::store::now_ms() as u64;
            for suffix in ["", "-wal", "-shm"] {
                let from = PathBuf::from(format!("{}{suffix}", path.display()));
                if from.exists() {
                    let to = PathBuf::from(format!("{}.broken-{stamp}{suffix}", path.display()));
                    if let Err(e) = std::fs::rename(&from, &to) {
                        tracing::warn!(error = %e, file = %from.display(), "could not move the old database");
                    }
                }
            }
            Store::open(path)
        }
    }
}

impl AppState {
    /// The state, and the downloads that finish from now on (for notifications).
    pub fn new(
        data_dir: PathBuf,
        log_dir: PathBuf,
    ) -> Result<(Self, UnboundedReceiver<Finished>), SyphraError> {
        let store = Arc::new(open_store(&data_dir.join("syphra.db"))?);
        let settings = store.load_settings()?;
        let tools = Arc::new(ToolBox::new(data_dir.join("bin")));
        let network = Arc::new(RwLock::new(settings.network.clone()));
        let prefs = Arc::new(RwLock::new(settings.download_prefs()));
        let jobs_dir = data_dir.join("jobs");

        let subscriber: Arc<Mutex<Option<Channel<JobUpdate>>>> = Arc::default();
        let (finished_tx, finished_rx) = unbounded_channel();
        let sink: UpdateSink = {
            let subscriber = subscriber.clone();
            Arc::new(move |update| {
                // Completed and failed are only ever announced when a job ends.
                if let JobUpdate::Upsert(view) = &update
                    && matches!(view.job.status, JobStatus::Completed | JobStatus::Failed)
                {
                    let _ = finished_tx.send(Finished {
                        title: view.job.title.clone(),
                        ok: view.job.status == JobStatus::Completed,
                    });
                }
                if let Some(channel) = lock(&subscriber).as_ref() {
                    // Fails only while the page is reloading; it lists jobs again after.
                    let _ = channel.send(update);
                }
            })
        };
        let runner = Arc::new(YtDlpRunner {
            tools: tools.clone(),
            network: network.clone(),
            prefs: prefs.clone(),
        });
        let manager = JobManager::new(
            store.clone(),
            jobs_dir.clone(),
            runner,
            sink,
            settings.parallel_downloads,
        );
        let state = Self {
            data_dir,
            jobs_dir,
            log_dir,
            store,
            tools,
            network,
            prefs,
            manager,
            settings: Mutex::new(settings),
            subscriber,
            probes: Mutex::new(VecDeque::new()),
            active_probes: Mutex::new(HashSet::new()),
            install: Mutex::new(None),
            updates: Mutex::new(None),
        };
        Ok((state, finished_rx))
    }

    pub fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    /// Validate, store and apply new settings. Returns them with the previous ones
    /// (the window's zoom is applied by the caller).
    pub fn save_settings(&self, settings: Settings) -> Result<(Settings, Settings), SyphraError> {
        settings.validate()?;
        let mut current = lock(&self.settings);
        self.store.save_settings(&settings)?;
        *self.network.write().unwrap_or_else(|e| e.into_inner()) = settings.network.clone();
        *self.prefs.write().unwrap_or_else(|e| e.into_inner()) = settings.download_prefs();
        if current.parallel_downloads != settings.parallel_downloads {
            self.manager.set_limit(settings.parallel_downloads);
        }
        let previous = std::mem::replace(&mut *current, settings.clone());
        Ok((settings, previous))
    }

    pub fn network(&self) -> NetworkOptions {
        self.network
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn subscribe(&self, channel: Channel<JobUpdate>) {
        *lock(&self.subscriber) = Some(channel);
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

    pub fn probe_started(&self, dir_name: &str) {
        lock(&self.active_probes).insert(dir_name.to_owned());
    }

    pub fn probe_finished(&self, dir_name: &str) {
        lock(&self.active_probes).remove(dir_name);
    }

    /// Whether the folder `jobs/<name>` is still needed (startup sweep).
    pub fn keeps_dir(&self, name: &str) -> bool {
        lock(&self.active_probes).contains(name) || self.manager.owns_dir(name)
    }

    /// Mark an install as running; `None` if one already is.
    pub fn begin_install(&self) -> Option<CancellationToken> {
        let mut slot = lock(&self.install);
        if slot.is_some() {
            return None;
        }
        let token = CancellationToken::new();
        *slot = Some(token.clone());
        Some(token)
    }

    pub fn end_install(&self) {
        lock(&self.install).take();
        lock(&self.updates).take();
    }

    pub fn cancel_install(&self) -> bool {
        lock(&self.install)
            .as_ref()
            .map(CancellationToken::cancel)
            .is_some()
    }

    pub fn cached_updates(&self) -> Option<Vec<ToolUpdate>> {
        lock(&self.updates)
            .as_ref()
            .filter(|(at, _)| at.elapsed() < UPDATE_CHECK_TTL)
            .map(|(_, updates)| updates.clone())
    }

    pub fn remember_updates(&self, updates: &[ToolUpdate]) {
        // Failed checks (offline, rate limit) aren't worth keeping.
        if updates.iter().all(|u| u.error.is_none()) {
            *lock(&self.updates) = Some((Instant::now(), updates.to_vec()));
        }
    }
}
