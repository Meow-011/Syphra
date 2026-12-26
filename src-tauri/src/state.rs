//! State shared by all commands.

use std::{
    collections::{HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, RwLock},
    time::{Duration, Instant},
};

use syphra_core::{
    AppUpdate, DownloadPrefs, JobManager, JobRecord, JobStatus, JobUpdate, NetworkOptions,
    Settings, Store, SyphraError, ToolBox, ToolUpdate, YtDlpRunner,
    fsutil::random_id,
    job,
    queue::{FinishSink, UpdateSink},
    sync::{lock, read, write},
    updater,
};
use tauri::ipc::Channel;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio_util::sync::CancellationToken;

/// A download that just completed or failed, for the "finished" notification.
pub struct Finished {
    pub title: String,
    pub ok: bool,
}

/// How long a probe's metadata may be reused: as long as a job reuses its copy.
const PROBE_TTL: Duration = job::INFO_JSON_MAX_AGE;
/// A probe's JSON can be around 1 MB, so only the latest few are kept.
const PROBE_CAPACITY: usize = 10;
/// GitHub allows 60 unauthenticated API requests an hour. Checking the tools costs
/// three, and checking for a newer Syphra one more.
const UPDATE_CHECK_TTL: Duration = Duration::from_secs(60 * 60);

pub struct AppState {
    pub data_dir: PathBuf,
    pub jobs_dir: PathBuf,
    pub log_dir: PathBuf,
    store: Arc<Store>,
    pub tools: Arc<ToolBox>,
    network: Arc<RwLock<NetworkOptions>>,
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
    /// The last check for a newer Syphra, and what it found.
    app_update: Mutex<Option<(Instant, Option<AppUpdate>)>>,
}

struct CachedProbe {
    id: String,
    /// The URL the user entered and the canonical one yt-dlp reported.
    urls: [String; 2],
    raw_json: String,
    at: Instant,
}

/// A probe's scratch folder `jobs/<name>`, kept by the startup sweep while this
/// lives.
pub struct ProbeScratch<'a> {
    state: &'a AppState,
    name: String,
}

impl ProbeScratch<'_> {
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl Drop for ProbeScratch<'_> {
    fn drop(&mut self) {
        lock(&self.state.active_probes).remove(&self.name);
    }
}

/// A tool install in progress. Dropping it ends the install and forgets the last
/// update check, which the install made stale.
pub struct Install<'a> {
    state: &'a AppState,
    /// Cancelled by [`AppState::cancel_install`].
    pub cancel: CancellationToken,
}

impl Drop for Install<'_> {
    fn drop(&mut self) {
        lock(&self.state.install).take();
        lock(&self.state.updates).take();
    }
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
                if let Some(channel) = lock(&subscriber).as_ref() {
                    // Fails only while the page is reloading; it lists jobs again after.
                    let _ = channel.send(update);
                }
            })
        };
        // Each download that ends, once; jobs put back by "Undo" are not among them.
        let on_finish: FinishSink = Arc::new(move |job: &JobRecord| {
            // A cancelled download ends quietly.
            if matches!(job.status, JobStatus::Completed | JobStatus::Failed) {
                let _ = finished_tx.send(Finished {
                    title: job.title.clone(),
                    ok: job.status == JobStatus::Completed,
                });
            }
        });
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
            on_finish,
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
            app_update: Mutex::new(None),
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
        *write(&self.network) = settings.network.clone();
        *write(&self.prefs) = settings.download_prefs();
        if current.parallel_downloads != settings.parallel_downloads {
            self.manager.set_limit(settings.parallel_downloads);
        }
        let previous = std::mem::replace(&mut *current, settings.clone());
        Ok((settings, previous))
    }

    pub fn network(&self) -> NetworkOptions {
        read(&self.network).clone()
    }

    /// An HTTPS client for GitHub, through the proxy in the settings.
    pub fn http_client(&self) -> Result<updater::HttpClient, SyphraError> {
        updater::http_client(self.network().proxy_url())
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
        let id = random_id(32);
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

    /// Mark the probe folder `jobs/<name>` as in use until the guard is dropped.
    pub fn probe_scratch(&self, name: String) -> ProbeScratch<'_> {
        lock(&self.active_probes).insert(name.clone());
        ProbeScratch { state: self, name }
    }

    /// Whether the folder `jobs/<name>` is still needed (startup sweep).
    pub fn keeps_dir(&self, name: &str) -> bool {
        lock(&self.active_probes).contains(name) || self.manager.owns_dir(name)
    }

    /// Mark an install as running until the guard is dropped; `None` if one
    /// already is.
    pub fn begin_install(&self) -> Option<Install<'_>> {
        let mut slot = lock(&self.install);
        if slot.is_some() {
            return None;
        }
        let cancel = CancellationToken::new();
        *slot = Some(cancel.clone());
        Some(Install {
            state: self,
            cancel,
        })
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

    /// What the last check for a newer Syphra found, if it was recent.
    pub fn cached_app_update(&self) -> Option<Option<AppUpdate>> {
        lock(&self.app_update)
            .as_ref()
            .filter(|(at, _)| at.elapsed() < UPDATE_CHECK_TTL)
            .map(|(_, update)| update.clone())
    }

    pub fn remember_app_update(&self, update: Option<AppUpdate>) {
        *lock(&self.app_update) = Some((Instant::now(), update));
    }
}
