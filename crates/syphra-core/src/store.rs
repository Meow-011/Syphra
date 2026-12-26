//! SQLite storage for download history, the persistent queue and settings.
//!
//! One file (`syphra.db`) in the app's local data folder. Calls are synchronous and
//! short (single-row reads and writes); callers run them on background tasks.

use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter, types::Value};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{
    error::{ErrorCode, SyphraError},
    options::DownloadOptions,
    settings::Settings,
};

const SCHEMA_VERSION: i64 = 1;
const SETTINGS_KEY: &str = "app";
pub const MAX_PAGE: u32 = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum JobStatus {
    /// Waiting for a free download slot.
    Queued,
    Running,
    /// Stopped by the user or by closing the app; partial files are kept.
    Paused,
    Completed,
    Failed,
    Cancelled,
}

impl JobStatus {
    pub const ALL: [JobStatus; 6] = [
        Self::Queued,
        Self::Running,
        Self::Paused,
        Self::Completed,
        Self::Failed,
        Self::Cancelled,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == text)
    }

    pub fn is_finished(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

/// One download, as stored and as shown in the history.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct JobRecord {
    pub id: String,
    pub url: String,
    /// Only this position of the playlist at `url` (see `PlaylistEntry::playlist_item`).
    pub playlist_item: Option<u32>,
    pub title: String,
    pub thumbnail: Option<String>,
    pub options: DownloadOptions,
    pub dest_dir: String,
    pub status: JobStatus,
    /// Fetching the details needed cookies, so the download starts with them.
    pub use_cookies: bool,
    pub file_path: Option<String>,
    pub file_size: Option<f64>,
    pub error: Option<SyphraError>,
    /// Milliseconds since the Unix epoch.
    pub created_at: f64,
    pub updated_at: f64,
    pub finished_at: Option<f64>,
    /// When the job last joined the queue; the queue runs oldest first.
    pub queued_at: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum StatusFilter {
    #[default]
    All,
    /// Queued, running or paused.
    Active,
    /// Completed, failed or cancelled.
    Finished,
    Completed,
    Failed,
    Cancelled,
}

impl StatusFilter {
    fn statuses(self) -> &'static [JobStatus] {
        match self {
            Self::All => &JobStatus::ALL,
            Self::Active => &[JobStatus::Queued, JobStatus::Running, JobStatus::Paused],
            Self::Finished => &[JobStatus::Completed, JobStatus::Failed, JobStatus::Cancelled],
            Self::Completed => &[JobStatus::Completed],
            Self::Failed => &[JobStatus::Failed],
            Self::Cancelled => &[JobStatus::Cancelled],
        }
    }

    /// How the jobs are listed, and what [`JobQuery::before`] compares with.
    fn order(self) -> ListOrder {
        match self {
            Self::All => ListOrder::Created,
            Self::Active => ListOrder::Queue,
            Self::Finished | Self::Completed | Self::Failed | Self::Cancelled => {
                ListOrder::Finished
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListOrder {
    /// Newest first.
    Created,
    /// The order downloads run in: running, then waiting (next first), then paused.
    Queue,
    /// Most recently finished first.
    Finished,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct JobQuery {
    /// Matched against title and link.
    pub search: Option<String>,
    pub filter: StatusFilter,
    /// Page size (at most [`MAX_PAGE`]; 0 means the maximum).
    pub limit: u32,
    /// The cursor for the next page (ms): only jobs created before this time, or
    /// for the finished filters, jobs that finished before it. The active filter
    /// has no pages: it lists up to [`MAX_PAGE`] jobs in queue order.
    pub before: Option<f64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct StatusCounts {
    pub all: u32,
    /// Queued, running and paused together (the "active" filter).
    pub active: u32,
    pub queued: u32,
    pub running: u32,
    pub paused: u32,
    pub completed: u32,
    pub failed: u32,
    pub cancelled: u32,
}

pub fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_millis() as f64)
}

pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, SyphraError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| SyphraError::io("cannot create the data folder", e))?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self, SyphraError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self, SyphraError> {
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(SyphraError::new(
                ErrorCode::Storage,
                "the history database was created by a newer Syphra",
            ));
        }
        if version < 1 {
            conn.execute_batch(
                "BEGIN;
                 CREATE TABLE IF NOT EXISTS jobs (
                     id TEXT PRIMARY KEY,
                     url TEXT NOT NULL,
                     title TEXT NOT NULL,
                     thumbnail TEXT,
                     options TEXT NOT NULL,
                     dest_dir TEXT NOT NULL,
                     status TEXT NOT NULL,
                     use_cookies INTEGER NOT NULL DEFAULT 0,
                     file_path TEXT,
                     file_size REAL,
                     error TEXT,
                     created_at INTEGER NOT NULL,
                     updated_at INTEGER NOT NULL,
                     finished_at INTEGER,
                     queued_at INTEGER NOT NULL,
                     playlist_item INTEGER
                 );
                 CREATE INDEX IF NOT EXISTS jobs_by_created ON jobs(created_at DESC);
                 CREATE INDEX IF NOT EXISTS jobs_by_status ON jobs(status, queued_at);
                 CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 PRAGMA user_version = 1;
                 COMMIT;",
            )?;
        }
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn insert_jobs(&self, jobs: &[JobRecord]) -> Result<(), SyphraError> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO jobs (id, url, title, thumbnail, options, dest_dir, status, use_cookies,
                     file_path, file_size, error, created_at, updated_at, finished_at, queued_at,
                     playlist_item)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            )?;
            for job in jobs {
                let row = encode(job)?;
                stmt.execute(params![
                    job.id,
                    job.url,
                    job.title,
                    job.thumbnail,
                    row.options,
                    job.dest_dir,
                    job.status.as_str(),
                    job.use_cookies,
                    job.file_path,
                    job.file_size,
                    row.error,
                    job.created_at as i64,
                    job.updated_at as i64,
                    job.finished_at.map(|t| t as i64),
                    job.queued_at as i64,
                    job.playlist_item,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Write every mutable field of `job` back.
    pub fn save_job(&self, job: &JobRecord) -> Result<(), SyphraError> {
        let row = encode(job)?;
        self.conn().execute(
            "UPDATE jobs SET title = ?2, thumbnail = ?3, options = ?4, dest_dir = ?5, status = ?6,
                 use_cookies = ?7, file_path = ?8, file_size = ?9, error = ?10, updated_at = ?11,
                 finished_at = ?12, queued_at = ?13
             WHERE id = ?1",
            params![
                job.id,
                job.title,
                job.thumbnail,
                row.options,
                job.dest_dir,
                job.status.as_str(),
                job.use_cookies,
                job.file_path,
                job.file_size,
                row.error,
                job.updated_at as i64,
                job.finished_at.map(|t| t as i64),
                job.queued_at as i64,
            ],
        )?;
        Ok(())
    }

    pub fn get_job(&self, id: &str) -> Result<Option<JobRecord>, SyphraError> {
        self.conn()
            .query_row(
                &format!("SELECT {COLUMNS} FROM jobs WHERE id = ?1"),
                [id],
                decode,
            )
            .optional()?
            .transpose()
    }

    pub fn delete_jobs(&self, ids: &[String]) -> Result<usize, SyphraError> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let mut removed = 0;
        for id in ids {
            removed += tx.execute("DELETE FROM jobs WHERE id = ?1", [id])?;
        }
        tx.commit()?;
        Ok(removed)
    }

    /// The oldest queued job.
    pub fn next_queued(&self) -> Result<Option<JobRecord>, SyphraError> {
        self.conn()
            .query_row(
                &format!(
                    "SELECT {COLUMNS} FROM jobs WHERE status = 'queued'
                     ORDER BY queued_at, created_at LIMIT 1"
                ),
                [],
                decode,
            )
            .optional()?
            .transpose()
    }

    pub fn jobs_with_status(&self, statuses: &[JobStatus]) -> Result<Vec<JobRecord>, SyphraError> {
        let placeholders = vec!["?"; statuses.len()].join(", ");
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM jobs WHERE status IN ({placeholders}) ORDER BY queued_at, created_at"
        ))?;
        let rows = stmt.query_map(
            params_from_iter(statuses.iter().map(|s| s.as_str())),
            decode,
        )?;
        collect(rows)
    }

    pub fn list_jobs(&self, query: &JobQuery) -> Result<Vec<JobRecord>, SyphraError> {
        let statuses = query.filter.statuses();
        let mut sql = format!(
            "SELECT {COLUMNS} FROM jobs WHERE status IN ({})",
            vec!["?"; statuses.len()].join(", ")
        );
        let mut values: Vec<Value> = statuses
            .iter()
            .map(|s| Value::Text(s.as_str().to_owned()))
            .collect();
        if let Some(term) = query
            .search
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            sql.push_str(" AND (title LIKE ? ESCAPE '\\' OR url LIKE ? ESCAPE '\\')");
            let pattern = format!("%{}%", escape_like(term));
            values.push(Value::Text(pattern.clone()));
            values.push(Value::Text(pattern));
        }
        let order = query.filter.order();
        match (order, query.before) {
            (ListOrder::Created, Some(before)) => {
                sql.push_str(" AND created_at < ?");
                values.push(Value::Integer(before as i64));
            }
            (ListOrder::Finished, Some(before)) => {
                sql.push_str(&format!(" AND {FINISHED_KEY} < ?"));
                values.push(Value::Integer(before as i64));
            }
            _ => {}
        }
        // One row past a full page is allowed: callers use it to tell if there's more.
        let limit = match query.limit {
            0 => MAX_PAGE,
            n => n.min(MAX_PAGE + 1),
        };
        let order_by = match order {
            ListOrder::Created => "created_at DESC, id".to_owned(),
            ListOrder::Queue => "CASE status WHEN 'running' THEN 0 WHEN 'queued' THEN 1 ELSE 2 END, \
                 queued_at, created_at, id"
                .to_owned(),
            ListOrder::Finished => format!("{FINISHED_KEY} DESC, id"),
        };
        sql.push_str(&format!(" ORDER BY {order_by} LIMIT {limit}"));

        let conn = self.conn();
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(values), decode)?;
        collect(rows)
    }

    /// The newest downloads of any of `urls` (whole videos, not playlist positions).
    pub fn jobs_by_url(&self, urls: &[String], limit: u32) -> Result<Vec<JobRecord>, SyphraError> {
        if urls.is_empty() {
            return Ok(Vec::new());
        }
        let placeholders = vec!["?"; urls.len()].join(", ");
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM jobs WHERE url IN ({placeholders}) AND playlist_item IS NULL
             ORDER BY created_at DESC, id LIMIT {}",
            limit.min(MAX_PAGE)
        ))?;
        let rows = stmt.query_map(params_from_iter(urls), decode)?;
        collect(rows)
    }

    pub fn count_by_status(&self) -> Result<StatusCounts, SyphraError> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT status, COUNT(*) FROM jobs GROUP BY status")?;
        let mut counts = StatusCounts::default();
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?)))?;
        for row in rows {
            let (status, n) = row?;
            counts.all += n;
            match JobStatus::parse(&status) {
                Some(JobStatus::Queued) => counts.queued += n,
                Some(JobStatus::Running) => counts.running += n,
                Some(JobStatus::Paused) => counts.paused += n,
                Some(JobStatus::Completed) => counts.completed += n,
                Some(JobStatus::Failed) => counts.failed += n,
                Some(JobStatus::Cancelled) => counts.cancelled += n,
                None => {}
            }
        }
        counts.active = counts.queued + counts.running + counts.paused;
        Ok(counts)
    }

    pub fn load_settings(&self) -> Result<Settings, SyphraError> {
        let raw: Option<String> = self
            .conn()
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                [SETTINGS_KEY],
                |r| r.get(0),
            )
            .optional()?;
        Ok(match raw {
            // Unknown or missing fields fall back to defaults, so older and newer
            // versions of the app can share a database.
            Some(json) => serde_json::from_str(&json).unwrap_or_else(|e| {
                tracing::warn!(error = %e, "settings unreadable; using defaults");
                Settings::default()
            }),
            None => Settings::default(),
        })
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), SyphraError> {
        let json = serde_json::to_string(settings)
            .map_err(|e| SyphraError::new(ErrorCode::Storage, e.to_string()))?;
        self.conn().execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![SETTINGS_KEY, json],
        )?;
        Ok(())
    }
}

const COLUMNS: &str = "id, url, title, thumbnail, options, dest_dir, status, use_cookies, file_path, \
     file_size, error, created_at, updated_at, finished_at, queued_at, playlist_item";
/// When a finished job finished (older rows without the time fall back to creation).
const FINISHED_KEY: &str = "COALESCE(finished_at, created_at)";

struct Encoded {
    options: String,
    error: Option<String>,
}

fn encode(job: &JobRecord) -> Result<Encoded, SyphraError> {
    let json = |e: serde_json::Error| SyphraError::new(ErrorCode::Storage, e.to_string());
    Ok(Encoded {
        options: serde_json::to_string(&job.options).map_err(json)?,
        error: job
            .error
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(json)?,
    })
}

/// Row → record. Bad JSON in a column falls back to defaults rather than hiding the
/// whole history; an unknown status is an error for that row only.
fn decode(row: &Row<'_>) -> rusqlite::Result<Result<JobRecord, SyphraError>> {
    let status: String = row.get(6)?;
    let Some(status) = JobStatus::parse(&status) else {
        return Ok(Err(SyphraError::new(
            ErrorCode::Storage,
            format!("unknown job status {status:?}"),
        )));
    };
    let options: String = row.get(4)?;
    let error: Option<String> = row.get(10)?;
    Ok(Ok(JobRecord {
        id: row.get(0)?,
        url: row.get(1)?,
        playlist_item: row.get(15)?,
        title: row.get(2)?,
        thumbnail: row.get(3)?,
        options: serde_json::from_str(&options).unwrap_or_default(),
        dest_dir: row.get(5)?,
        status,
        use_cookies: row.get(7)?,
        file_path: row.get(8)?,
        file_size: row.get(9)?,
        error: error.and_then(|e| serde_json::from_str(&e).ok()),
        created_at: row.get::<_, i64>(11)? as f64,
        updated_at: row.get::<_, i64>(12)? as f64,
        finished_at: row.get::<_, Option<i64>>(13)?.map(|t| t as f64),
        queued_at: row.get::<_, i64>(14)? as f64,
    }))
}

fn collect(
    rows: impl Iterator<Item = rusqlite::Result<Result<JobRecord, SyphraError>>>,
) -> Result<Vec<JobRecord>, SyphraError> {
    let mut out = Vec::new();
    for row in rows {
        match row? {
            Ok(job) => out.push(job),
            Err(e) => tracing::warn!(error = %e, "skipping unreadable history row"),
        }
    }
    Ok(out)
}

fn escape_like(term: &str) -> String {
    let mut out = String::with_capacity(term.len());
    for c in term.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{preset::Preset, settings::Settings};

    fn job(id: &str, title: &str, status: JobStatus, at: f64) -> JobRecord {
        JobRecord {
            id: id.into(),
            url: format!("https://example.com/{id}"),
            playlist_item: None,
            title: title.into(),
            thumbnail: None,
            options: DownloadOptions {
                preset: Preset::Mp3,
                ..DownloadOptions::default()
            },
            dest_dir: "/downloads".into(),
            status,
            use_cookies: false,
            file_path: None,
            file_size: None,
            error: None,
            created_at: at,
            updated_at: at,
            finished_at: None,
            queued_at: at,
        }
    }

    #[test]
    fn round_trips_jobs_and_settings() {
        let store = Store::open_in_memory().unwrap();
        let mut a = job("a", "เพลงไทย 100%", JobStatus::Queued, 1000.0);
        store.insert_jobs(std::slice::from_ref(&a)).unwrap();
        assert_eq!(store.get_job("a").unwrap().unwrap(), a);

        a.status = JobStatus::Failed;
        a.error = Some(SyphraError::new(ErrorCode::BotCheck, "not a bot"));
        a.finished_at = Some(2000.0);
        store.save_job(&a).unwrap();
        assert_eq!(store.get_job("a").unwrap().unwrap(), a);
        assert!(store.get_job("missing").unwrap().is_none());

        let mut s = store.load_settings().unwrap();
        assert_eq!(s, Settings::default());
        s.parallel_downloads = 3;
        s.consent_accepted = true;
        store.save_settings(&s).unwrap();
        store.save_settings(&s).unwrap();
        assert_eq!(store.load_settings().unwrap(), s);
    }

    #[test]
    fn queue_order_filters_and_search() {
        let store = Store::open_in_memory().unwrap();
        store
            .insert_jobs(&[
                job("q2", "second in line", JobStatus::Queued, 300.0),
                job("q1", "first in line", JobStatus::Queued, 200.0),
                job("done", "Big Buck Bunny", JobStatus::Completed, 100.0),
                job("fail", "50%_off sale", JobStatus::Failed, 50.0),
            ])
            .unwrap();
        assert_eq!(store.next_queued().unwrap().unwrap().id, "q1");

        let ids = |q: JobQuery| -> Vec<String> {
            store
                .list_jobs(&q)
                .unwrap()
                .into_iter()
                .map(|j| j.id)
                .collect()
        };
        assert_eq!(ids(JobQuery::default()), ["q2", "q1", "done", "fail"]);
        // The active filter lists the queue in the order it runs.
        assert_eq!(
            ids(JobQuery {
                filter: StatusFilter::Active,
                ..JobQuery::default()
            }),
            ["q1", "q2"]
        );
        assert_eq!(
            ids(JobQuery {
                search: Some("bunny".into()),
                ..JobQuery::default()
            }),
            ["done"]
        );
        // LIKE wildcards in the search text are literal.
        assert_eq!(
            ids(JobQuery {
                search: Some("50%_".into()),
                ..JobQuery::default()
            }),
            ["fail"]
        );
        assert_eq!(
            ids(JobQuery {
                limit: 2,
                before: Some(300.0),
                ..JobQuery::default()
            }),
            ["q1", "done"]
        );

        let counts = store.count_by_status().unwrap();
        assert_eq!(
            (counts.all, counts.active, counts.completed, counts.failed),
            (4, 2, 1, 1)
        );
        assert_eq!(
            store.delete_jobs(&["done".into(), "nope".into()]).unwrap(),
            1
        );
        assert_eq!(
            store
                .jobs_with_status(&[JobStatus::Queued])
                .unwrap()
                .iter()
                .map(|j| j.id.as_str())
                .collect::<Vec<_>>(),
            ["q1", "q2"]
        );
    }

    #[test]
    fn queue_and_finished_orders() {
        let store = Store::open_in_memory().unwrap();
        let mut running = job("run", "running", JobStatus::Running, 50.0);
        running.queued_at = 400.0;
        let mut paused = job("pause", "paused", JobStatus::Paused, 10.0);
        paused.queued_at = 5.0;
        let mut moved = job("moved", "moved up", JobStatus::Queued, 300.0);
        moved.queued_at = 100.0;
        let waiting = job("wait", "waiting", JobStatus::Queued, 200.0);
        // Finished long after it was created: listed by when it finished.
        let mut late = job("late", "late", JobStatus::Completed, 1.0);
        late.finished_at = Some(900.0);
        let mut early = job("early", "early", JobStatus::Failed, 600.0);
        early.finished_at = Some(700.0);
        let mut legacy = job("legacy", "no finish time", JobStatus::Cancelled, 800.0);
        legacy.finished_at = None;
        store
            .insert_jobs(&[running, paused, moved, waiting, late, early, legacy])
            .unwrap();

        let ids = |filter, before| -> Vec<String> {
            store
                .list_jobs(&JobQuery {
                    filter,
                    before,
                    ..JobQuery::default()
                })
                .unwrap()
                .into_iter()
                .map(|j| j.id)
                .collect()
        };
        assert_eq!(
            ids(StatusFilter::Active, None),
            ["run", "moved", "wait", "pause"]
        );
        assert_eq!(
            ids(StatusFilter::Finished, None),
            ["late", "legacy", "early"]
        );
        assert_eq!(ids(StatusFilter::Finished, Some(800.0)), ["early"]);
        assert_eq!(ids(StatusFilter::Completed, None), ["late"]);
        // A cursor means nothing to the queue order: it always lists from the start.
        assert_eq!(ids(StatusFilter::Active, Some(1.0)).len(), 4);
    }

    #[test]
    fn finds_earlier_downloads_of_a_link() {
        let store = Store::open_in_memory().unwrap();
        let mut entry = job("entry", "playlist position", JobStatus::Completed, 300.0);
        entry.url = "https://example.com/same".into();
        entry.playlist_item = Some(2);
        let mut old = job("old", "first time", JobStatus::Completed, 100.0);
        old.url = "https://example.com/same".into();
        let mut new = job("new", "second time", JobStatus::Failed, 200.0);
        new.url = "https://example.com/same".into();
        store
            .insert_jobs(&[entry, old, new, job("other", "other", JobStatus::Completed, 400.0)])
            .unwrap();
        let found: Vec<String> = store
            .jobs_by_url(&["https://example.com/same".into()], 5)
            .unwrap()
            .into_iter()
            .map(|j| j.id)
            .collect();
        assert_eq!(found, ["new", "old"]);
        assert!(store.jobs_by_url(&[], 5).unwrap().is_empty());
    }

    #[test]
    fn reopening_a_file_keeps_data() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("data").join("syphra.db");
        {
            let store = Store::open(&path).unwrap();
            store
                .insert_jobs(&[job("x", "kept", JobStatus::Paused, 1.0)])
                .unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(
            store.get_job("x").unwrap().unwrap().status,
            JobStatus::Paused
        );
    }
}
