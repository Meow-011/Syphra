//! State shared by all commands.

use std::{
    collections::{HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, RwLock},
    time::{Duration, Instant},
};

use syphra_core::{
    AppUpdate, DownloadPrefs, ErrorCode, HistoryProblem, JobManager, JobStatus, JobUpdate, JobView,
    NetworkOptions, OpenFailure, PasswordPlace, PasswordStore, ProxyAuth, Settings, Store,
    SyphraError, ToolBox, ToolUpdate, YtDlpRunner,
    fsutil::random_id,
    images::Images,
    job, proxy_auth,
    queue::{FinishSink, UpdateSink},
    sync::{lock, read, write},
    updater,
};
use tauri::ipc::Channel;
use tokio::sync::{
    OnceCell,
    mpsc::{UnboundedReceiver, unbounded_channel},
};
use tokio_util::sync::CancellationToken;

use crate::secrets::SystemKeychain;

/// A download that just completed or failed, for the "finished" notification.
pub struct Finished {
    pub title: String,
    pub ok: bool,
    /// A live recording, not a download.
    pub recording: bool,
    /// Downloaded, but not moved into its folder: Syphra keeps it to save again.
    pub kept: bool,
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
    /// The network settings runs use: the proxy's address with its password.
    network: Arc<RwLock<NetworkOptions>>,
    /// Where the proxy's password is kept: the system's credential store.
    passwords: Arc<dyn PasswordStore>,
    /// The proxy as the settings hold it and as runs use it, complete once
    /// `proxy_loaded` is set.
    proxy: Mutex<ProxyAuth>,
    proxy_loaded: OnceCell<()>,
    /// One settings change at a time: saving can wait on the credential store.
    saving: tokio::sync::Mutex<()>,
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
    /// Syphra updating itself: cancels the download while it lasts.
    self_update: Mutex<Option<CancellationToken>>,
    /// The history database couldn't be used as it was at startup.
    pub history_problem: Option<HistoryProblem>,
    /// The window's pictures, fetched through the proxy (images.rs).
    pub images: Images,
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

/// Syphra updating itself. Dropping it ends the update.
pub struct SelfUpdate<'a> {
    state: &'a AppState,
    /// Cancelled by [`AppState::cancel_self_update`].
    pub cancel: CancellationToken,
}

impl Drop for SelfUpdate<'_> {
    fn drop(&mut self) {
        lock(&self.state.self_update).take();
    }
}

/// Run `work` off the async threads: the credential store may block, or (on
/// macOS) wait for the user to allow access.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, SyphraError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| {
            SyphraError::new(
                ErrorCode::Unknown,
                format!("the credential store failed: {e}"),
            )
        })
}

/// Open the history database, so the app opens whatever state it's in:
/// - Damaged (SQLite says corrupt, or not a database): moved aside, not
///   deleted, and a new one started.
/// - Anything else (a newer Syphra's, held by another program, no permission):
///   left exactly as it is, and this session keeps its list and settings in
///   memory. Moving a good file aside for a passing problem would hide every
///   download and setting from then on.
///
/// The problem, if any, goes to the window (`AppInfo::history_problem`).
fn open_store(path: &Path) -> Result<(Store, Option<HistoryProblem>), SyphraError> {
    let err = match Store::open(path) {
        Ok(store) => return Ok((store, None)),
        Err(e) => e,
    };
    tracing::error!(error = %err.error, failure = ?err.failure, "cannot open the history database");
    let problem = match err.failure {
        OpenFailure::Damaged => match move_aside(path) {
            Some(kept) => match Store::open(path) {
                Ok(store) => {
                    tracing::warn!(kept = %kept.display(), "started a new history database");
                    let file = kept.display().to_string();
                    return Ok((store, Some(HistoryProblem::Damaged { file })));
                }
                Err(e) => HistoryProblem::Unavailable {
                    detail: e.error.message,
                },
            },
            None => HistoryProblem::Unavailable {
                detail: err.error.message,
            },
        },
        OpenFailure::Newer => HistoryProblem::Newer,
        OpenFailure::Other => HistoryProblem::Unavailable {
            detail: err.error.message,
        },
    };
    tracing::warn!("keeping this session's history in memory only");
    Ok((Store::open_in_memory()?, Some(problem)))
}

/// Move a damaged database, with its WAL and shared-memory files, to
/// `<name>.broken-<time>`. The WAL goes first: left beside a new database, it
/// would be played into it. Returns the main file's new path, or `None` when a
/// file couldn't be moved (then the rest is left together).
fn move_aside(path: &Path) -> Option<PathBuf> {
    let stamp = syphra_core::store::now_ms() as u64;
    let named = |suffix: &str| PathBuf::from(format!("{}{suffix}", path.display()));
    for suffix in ["-wal", "-shm", ""] {
        let from = named(suffix);
        if !from.exists() {
            continue;
        }
        let to = named(&format!(".broken-{stamp}{suffix}"));
        if let Err(e) = std::fs::rename(&from, &to) {
            tracing::warn!(error = %e, file = %from.display(), "could not move the damaged database aside");
            return None;
        }
    }
    Some(named(&format!(".broken-{stamp}")))
}

impl AppState {
    /// The state, and the downloads that finish from now on (for notifications).
    pub fn new(
        data_dir: PathBuf,
        log_dir: PathBuf,
    ) -> Result<(Self, UnboundedReceiver<Finished>), SyphraError> {
        let (store, history_problem) = open_store(&data_dir.join("syphra.db"))?;
        let store = Arc::new(store);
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
        let on_finish: FinishSink = Arc::new(move |view: &JobView| {
            let job = &view.job;
            // A cancelled download ends quietly.
            if matches!(job.status, JobStatus::Completed | JobStatus::Failed) {
                let _ = finished_tx.send(Finished {
                    title: job.title.clone(),
                    ok: job.status == JobStatus::Completed,
                    recording: job.options.is_live(),
                    kept: view.kept_download,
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
        let proxy = ProxyAuth::plain(settings.network.proxy.as_deref());
        let state = Self {
            data_dir,
            jobs_dir,
            log_dir,
            store,
            tools,
            network,
            passwords: Arc::new(SystemKeychain),
            proxy: Mutex::new(proxy),
            proxy_loaded: OnceCell::new(),
            saving: tokio::sync::Mutex::new(()),
            prefs,
            manager,
            settings: Mutex::new(settings),
            subscriber,
            probes: Mutex::new(VecDeque::new()),
            active_probes: Mutex::new(HashSet::new()),
            install: Mutex::new(None),
            updates: Mutex::new(None),
            app_update: Mutex::new(None),
            self_update: Mutex::new(None),
            history_problem,
            images: Images::new(),
        };
        Ok((state, finished_rx))
    }

    pub fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    /// Validate, store and apply new settings. Returns them with the previous ones
    /// (the window's zoom is applied by the caller). A password in the proxy's
    /// address moves to the credential store; the settings keep the address
    /// without it.
    pub async fn save_settings(
        &self,
        mut settings: Settings,
    ) -> Result<(Settings, Settings), SyphraError> {
        settings.validate()?;
        let _saving = self.saving.lock().await;
        self.proxy_ready().await;
        let proxy = lock(&self.proxy).clone();
        let proxy = if settings.network.proxy_url() == proxy.stored.as_deref() {
            proxy
        } else {
            let new = settings.network.proxy.clone();
            let store = self.passwords.clone();
            blocking(move || proxy_auth::save(&proxy, new.as_deref(), &*store)).await?
        };
        settings.network.proxy = proxy.stored.clone();

        let mut current = lock(&self.settings);
        self.store.save_settings(&settings)?;
        let mut network = settings.network.clone();
        network.proxy = proxy.effective.clone();
        *write(&self.network) = network;
        *lock(&self.proxy) = proxy;
        *write(&self.prefs) = settings.download_prefs();
        if current.parallel_downloads != settings.parallel_downloads {
            self.manager.set_limit(settings.parallel_downloads);
        }
        let previous = std::mem::replace(&mut *current, settings.clone());
        Ok((settings, previous))
    }

    /// Read the proxy's password from the credential store, once, and move one
    /// found in the settings there. Downloads, lookups and GitHub requests wait
    /// for this, so none of them goes out without the password.
    pub async fn proxy_ready(&self) {
        self.proxy_loaded
            .get_or_init(|| async {
                let stored = lock(&self.settings).network.proxy.clone();
                let read_from = stored.clone();
                let store = self.passwords.clone();
                let proxy = blocking(move || proxy_auth::load(read_from.as_deref(), &*store))
                    .await
                    .unwrap_or_else(|e| {
                        tracing::warn!(error = %e, "could not read the proxy's password");
                        ProxyAuth::plain(stored.as_deref())
                    });
                if proxy.stored != stored
                    && let Err(e) = self.store_proxy(proxy.stored.clone())
                {
                    tracing::warn!(error = %e, "could not take the proxy's password out of the settings");
                }
                write(&self.network).proxy = proxy.effective.clone();
                *lock(&self.proxy) = proxy;
            })
            .await;
    }

    /// Put `proxy` in the settings in place of the address there (its password
    /// has moved, or is gone).
    fn store_proxy(&self, proxy: Option<String>) -> Result<Settings, SyphraError> {
        let mut settings = lock(&self.settings);
        let mut updated = settings.clone();
        updated.network.proxy = proxy;
        self.store.save_settings(&updated)?;
        *settings = updated.clone();
        Ok(updated)
    }

    /// Where the proxy's password is, for Settings.
    pub async fn proxy_password_place(&self) -> PasswordPlace {
        self.proxy_ready().await;
        lock(&self.proxy).place
    }

    /// Remove the proxy's password, wherever it's kept. Returns the settings.
    pub async fn forget_proxy_password(&self) -> Result<Settings, SyphraError> {
        let _saving = self.saving.lock().await;
        self.proxy_ready().await;
        let current = lock(&self.proxy).clone();
        let store = self.passwords.clone();
        let proxy = blocking(move || proxy_auth::forget(&current, &*store)).await?;
        let settings = if self.settings().network.proxy == proxy.stored {
            self.settings()
        } else {
            self.store_proxy(proxy.stored.clone())?
        };
        write(&self.network).proxy = proxy.effective.clone();
        *lock(&self.proxy) = proxy;
        Ok(settings)
    }

    /// The network settings for a lookup, with the proxy's password.
    pub async fn network(&self) -> NetworkOptions {
        self.proxy_ready().await;
        read(&self.network).clone()
    }

    /// An HTTPS client for GitHub, through the proxy in the settings.
    pub async fn http_client(&self) -> Result<updater::HttpClient, SyphraError> {
        updater::http_client(self.network().await.proxy_url())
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

    /// Mark Syphra's own update as running until the guard is dropped; `None`
    /// if one already is.
    pub fn begin_self_update(&self) -> Option<SelfUpdate<'_>> {
        let mut slot = lock(&self.self_update);
        if slot.is_some() {
            return None;
        }
        let cancel = CancellationToken::new();
        *slot = Some(cancel.clone());
        Some(SelfUpdate {
            state: self,
            cancel,
        })
    }

    pub fn cancel_self_update(&self) -> bool {
        lock(&self.self_update)
            .as_ref()
            .map(CancellationToken::cancel)
            .is_some()
    }
}
