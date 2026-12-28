//! SQLite storage for download history, the persistent queue and settings.
//!
//! One file (`syphra.db`) in the app's local data folder. Calls are synchronous and
//! short (single-row reads and writes); callers run them on background tasks.

mod record;

use std::{
    path::Path,
    sync::{Mutex, MutexGuard},
};

use rusqlite::{
    Connection, OptionalExtension, Row, TransactionBehavior, params, params_from_iter, types::Value,
};

pub use crate::time::now_ms;
use crate::{
    error::{ErrorCode, SyphraError},
    settings::Settings,
    sync,
};
use record::ListOrder;
pub use record::{
    JobQuery, JobRecord, JobStatus, MAX_PAGE, SavedFiles, StatusCounts, StatusFilter,
};

const SCHEMA_VERSION: i64 = 2;
const SETTINGS_KEY: &str = "app";

/// The first schema. A new database starts here and takes every later step.
const SCHEMA_V1: &str = "BEGIN;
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
     COMMIT;";

/// Version 2: what a completed job saved ([`SavedFiles`] as JSON, NULL for none).
const SCHEMA_V2: &str = "ALTER TABLE jobs ADD COLUMN saved TEXT;
     PRAGMA user_version = 2;";

pub struct Store {
    conn: Mutex<Connection>,
}

/// Why [`Store::open`] failed, which decides what the app does with the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenFailure {
    /// The file is damaged, or isn't a database at all (SQLite's "corrupt" and
    /// "not a database"): it can be moved aside and a new one started.
    Damaged,
    /// Written by a newer Syphra, which still needs it as it is.
    Newer,
    /// Anything else, such as another program holding the file, no permission
    /// or a full disk. The file itself may well be fine.
    Other,
}

/// [`Store::open`]'s error, and why it happened.
#[derive(Debug)]
pub struct OpenError {
    pub error: SyphraError,
    pub failure: OpenFailure,
}

impl From<rusqlite::Error> for OpenError {
    fn from(e: rusqlite::Error) -> Self {
        let failure = match e.sqlite_error_code() {
            Some(rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase) => {
                OpenFailure::Damaged
            }
            _ => OpenFailure::Other,
        };
        Self {
            error: e.into(),
            failure,
        }
    }
}

impl From<OpenError> for SyphraError {
    fn from(e: OpenError) -> Self {
        e.error
    }
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, OpenError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| OpenError {
                error: SyphraError::io("cannot create the data folder", e),
                failure: OpenFailure::Other,
            })?;
        }
        let conn = Connection::open(path)?;
        // Before anything touches the file: another program holding it for a
        // moment (a backup, a virus scanner) is waited for, not taken for damage.
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self, SyphraError> {
        Ok(Self::init(Connection::open_in_memory()?)?)
    }

    fn init(mut conn: Connection) -> Result<Self, OpenError> {
        let version = user_version(&conn)?;
        if version > SCHEMA_VERSION {
            return Err(OpenError {
                error: SyphraError::new(
                    ErrorCode::Storage,
                    "the history database was created by a newer Syphra",
                ),
                failure: OpenFailure::Newer,
            });
        }
        if version < 1 {
            conn.execute_batch(SCHEMA_V1)?;
        }
        if version < 2 {
            // Taken under the write lock and checked again, so a second copy of
            // the app opening the file at the same moment can't add the column twice.
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if user_version(&tx)? < 2 {
                tx.execute_batch(SCHEMA_V2)?;
            }
            tx.commit()?;
        }
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        sync::lock(&self.conn)
    }

    pub fn insert_jobs(&self, jobs: &[JobRecord]) -> Result<(), SyphraError> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO jobs (id, url, title, thumbnail, options, dest_dir, status, use_cookies,
                     file_path, file_size, error, created_at, updated_at, finished_at, queued_at,
                     playlist_item, saved)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                     ?17)",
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
                    row.saved,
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
                 finished_at = ?12, queued_at = ?13, saved = ?14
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
                row.saved,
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

    /// The next queued live recording (`recordings`), or the next queued download.
    pub fn next_queued_of(&self, recordings: bool) -> Result<Option<JobRecord>, SyphraError> {
        self.conn()
            .query_row(
                &format!(
                    "SELECT {COLUMNS} FROM jobs WHERE status = 'queued'
                     AND (json_extract(options, '$.live') IS NOT NULL) = ?1
                     ORDER BY queued_at, created_at LIMIT 1"
                ),
                [recordings],
                decode,
            )
            .optional()?
            .transpose()
    }

    pub fn jobs_with_status(&self, statuses: &[JobStatus]) -> Result<Vec<JobRecord>, SyphraError> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM jobs WHERE status IN ({}) ORDER BY queued_at, created_at",
            placeholders(statuses.len())
        ))?;
        let rows = stmt.query_map(
            params_from_iter(statuses.iter().map(|s| s.as_str())),
            decode,
        )?;
        collect(rows)
    }

    /// A page of jobs, and whether more match than the page holds.
    pub fn list_jobs(&self, query: &JobQuery) -> Result<(Vec<JobRecord>, bool), SyphraError> {
        let statuses = query.filter.statuses();
        let mut sql = format!(
            "SELECT {COLUMNS} FROM jobs WHERE status IN ({})",
            placeholders(statuses.len())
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
        let page = match query.limit {
            0 => MAX_PAGE,
            n => n.min(MAX_PAGE),
        };
        let order_by = match order {
            ListOrder::Created => "created_at DESC, id".to_owned(),
            ListOrder::Queue => {
                "CASE status WHEN 'running' THEN 0 WHEN 'queued' THEN 1 ELSE 2 END, \
                 queued_at, created_at, id"
                    .to_owned()
            }
            ListOrder::Finished => format!("{FINISHED_KEY} DESC, id"),
        };
        // One row past the page tells whether there is more.
        sql.push_str(&format!(" ORDER BY {order_by} LIMIT {}", page + 1));

        let conn = self.conn();
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(values), decode)?;
        let mut jobs = collect(rows)?;
        let has_more = jobs.len() > page as usize;
        jobs.truncate(page as usize);
        Ok((jobs, has_more))
    }

    /// The newest downloads of any of `urls` (whole videos, not playlist positions).
    pub fn jobs_by_url(&self, urls: &[String], limit: u32) -> Result<Vec<JobRecord>, SyphraError> {
        if urls.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM jobs WHERE url IN ({}) AND playlist_item IS NULL
             ORDER BY created_at DESC, id LIMIT {}",
            placeholders(urls.len()),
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
     file_size, error, created_at, updated_at, finished_at, queued_at, playlist_item, saved";
/// When a finished job finished (older rows without the time fall back to creation).
const FINISHED_KEY: &str = "COALESCE(finished_at, created_at)";

/// The schema version stamped in the database file (0 for a new file).
fn user_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.pragma_query_value(None, "user_version", |r| r.get(0))
}

/// `?, ?, ?` for an `IN (...)` list of `n` values.
fn placeholders(n: usize) -> String {
    vec!["?"; n].join(", ")
}

struct Encoded {
    options: String,
    error: Option<String>,
    saved: Option<String>,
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
        saved: job
            .saved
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
    let saved: Option<String> = row.get(16)?;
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
        saved: saved.and_then(|s| serde_json::from_str(&s).ok()),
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
    use crate::{options::DownloadOptions, preset::Preset, settings::Settings};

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
            saved: None,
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

        // What a completed job saved comes back as it was, from an update or an insert.
        a.status = JobStatus::Completed;
        a.error = None;
        a.file_path = Some("/downloads/Talk [x]".into());
        a.file_size = Some(12_345.0);
        a.saved = Some(SavedFiles {
            renamed: true,
            height: Some(1080),
            chapters: Some(12),
            subtitle_files: 2,
            thumbnail_file: true,
        });
        store.save_job(&a).unwrap();
        assert_eq!(store.get_job("a").unwrap().unwrap(), a);
        let mut b = a.clone();
        b.id = "b".into();
        store.insert_jobs(std::slice::from_ref(&b)).unwrap();
        assert_eq!(store.get_job("b").unwrap().unwrap(), b);
        // Retried: nothing saved yet.
        a.saved = None;
        store.save_job(&a).unwrap();
        assert_eq!(store.get_job("a").unwrap().unwrap().saved, None);

        let mut s = store.load_settings().unwrap();
        assert_eq!(s, Settings::default());
        s.parallel_downloads = 3;
        s.consent_accepted = true;
        store.save_settings(&s).unwrap();
        store.save_settings(&s).unwrap();
        assert_eq!(store.load_settings().unwrap(), s);
    }

    #[test]
    fn recordings_and_downloads_queue_apart() {
        let store = Store::open_in_memory().unwrap();
        let mut live = job("live", "Stream", JobStatus::Queued, 400.0);
        live.options.live = Some(crate::options::LiveRecording {
            starts_at: Some(1.8e12),
        });
        store
            .insert_jobs(&[
                live.clone(),
                job("q2", "second", JobStatus::Queued, 300.0),
                job("q1", "first", JobStatus::Queued, 200.0),
            ])
            .unwrap();
        assert_eq!(store.get_job("live").unwrap().unwrap(), live);
        assert_eq!(store.next_queued_of(true).unwrap().unwrap().id, "live");
        assert_eq!(store.next_queued_of(false).unwrap().unwrap().id, "q1");
        assert_eq!(store.next_queued().unwrap().unwrap().id, "q1");
        live.status = JobStatus::Running;
        store.save_job(&live).unwrap();
        assert!(store.next_queued_of(true).unwrap().is_none());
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
                .0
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
        let page = JobQuery {
            limit: 2,
            before: Some(300.0),
            ..JobQuery::default()
        };
        assert_eq!(ids(page.clone()), ["q1", "done"]);
        // One more matches than the page holds; the full list has nothing beyond.
        assert!(store.list_jobs(&page).unwrap().1);
        assert!(!store.list_jobs(&JobQuery::default()).unwrap().1);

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
                .0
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
            .insert_jobs(&[
                entry,
                old,
                new,
                job("other", "other", JobStatus::Completed, 400.0),
            ])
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

    #[test]
    fn version_1_databases_gain_the_saved_column() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("syphra.db");
        {
            // As the first release left it: the v1 schema and a finished job.
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(SCHEMA_V1).unwrap();
            conn.execute(
                "INSERT INTO jobs (id, url, title, thumbnail, options, dest_dir, status,
                     use_cookies, file_path, file_size, error, created_at, updated_at,
                     finished_at, queued_at, playlist_item)
                 VALUES ('old', 'https://example.com/v', 'Old one', NULL, '{\"preset\":\"mp3\"}',
                     '/downloads', 'completed', 0, '/downloads/Old one.mp3', 2048.0, NULL,
                     10, 20, 30, 10, NULL)",
                [],
            )
            .unwrap();
        }
        let store = Store::open(&path).unwrap();
        let old = store.get_job("old").unwrap().unwrap();
        assert_eq!(old.status, JobStatus::Completed);
        assert_eq!(old.file_path.as_deref(), Some("/downloads/Old one.mp3"));
        assert_eq!((old.file_size, &old.saved), (Some(2048.0), &None));
        assert_eq!(old.options.preset, Preset::Mp3);
        assert_eq!(user_version(&store.conn()).unwrap(), SCHEMA_VERSION);

        // The new column works, and opening again changes nothing.
        let mut done = old.clone();
        done.saved = Some(SavedFiles {
            height: Some(360),
            ..SavedFiles::default()
        });
        store.save_job(&done).unwrap();
        drop(store);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.get_job("old").unwrap().unwrap(), done);

        // A row whose saved JSON can't be read still shows, without it.
        store
            .conn()
            .execute("UPDATE jobs SET saved = 'not json' WHERE id = 'old'", [])
            .unwrap();
        assert_eq!(store.get_job("old").unwrap().unwrap().saved, None);
    }

    #[test]
    fn newer_databases_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("syphra.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
                .unwrap();
        }
        let err = Store::open(&path).err().unwrap();
        assert_eq!(err.error.code, ErrorCode::Storage);
        assert_eq!(err.failure, OpenFailure::Newer);
    }

    #[test]
    fn only_a_damaged_file_counts_as_damaged() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("syphra.db");
        std::fs::write(&path, b"this is not a database, just some text").unwrap();
        let err = Store::open(&path).err().unwrap();
        assert_eq!(err.failure, OpenFailure::Damaged, "{:?}", err.error);

        // A folder where the file should be can't be opened, but isn't damage.
        let dir = tmp.path().join("folder.db");
        std::fs::create_dir(&dir).unwrap();
        let err = Store::open(&dir).err().unwrap();
        assert_eq!(err.failure, OpenFailure::Other, "{:?}", err.error);
    }

    #[test]
    fn a_busy_file_is_waited_for() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("syphra.db");
        // Not in WAL mode yet, so opening it has to wait for the whole file:
        // another program is writing to it for a moment.
        let other = Connection::open(&path).unwrap();
        other.execute_batch(SCHEMA_V1).unwrap();
        other.execute_batch("BEGIN EXCLUSIVE;").unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            other.execute_batch("COMMIT;").unwrap();
        });
        assert!(Store::open(&path).is_ok());
        release.join().unwrap();
    }
}
