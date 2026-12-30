//! Renames and deletes that wait out brief locks (antivirus scanners on
//! Windows, processes just killed), and removing the job folders nothing
//! needs any more.

use std::{io, path::Path, time::Duration};

/// A rename that waits out the brief locks antivirus scanners put on freshly
/// unpacked files on Windows.
pub async fn rename_retry(from: &Path, to: &Path) -> io::Result<()> {
    let mut delay = 100;
    for attempt in 1..=6 {
        match tokio::fs::rename(from, to).await {
            Ok(()) => return Ok(()),
            Err(e) if attempt == 6 => return Err(e),
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(delay)).await;
                delay *= 2;
            }
        }
    }
    unreachable!()
}

/// `remove_file` that waits out brief locks, as [`rename_retry`] does. A file
/// that isn't there counts as removed.
pub(super) async fn remove_file_retry(path: &Path) -> io::Result<()> {
    let mut delay = 100;
    for attempt in 1..=5 {
        match tokio::fs::remove_file(path).await {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) if attempt == 5 => return Err(e),
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(delay)).await;
                delay *= 2;
            }
        }
    }
    unreachable!()
}

/// `remove_dir_all` that tolerates files still briefly locked by just-killed processes.
pub async fn remove_dir_all_retry(path: &Path) -> io::Result<()> {
    let mut delay = 100;
    for _ in 0..8 {
        match tokio::fs::remove_dir_all(path).await {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(delay)).await;
                delay = (delay * 2).min(1000);
            }
        }
    }
    match tokio::fs::remove_dir_all(path).await {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Delete job directories under `root` for which `keep` returns false. Returns how
/// many were removed. `keep` is asked per entry, at deletion time, so a job that is
/// registered before it creates its directory is never swept, even mid-sweep.
pub async fn sweep_job_dirs(root: &Path, keep: impl Fn(&str) -> bool) -> usize {
    let Ok(mut entries) = tokio::fs::read_dir(root).await else {
        return 0;
    };
    let mut removed = 0;
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_dir = entry.file_type().await.is_ok_and(|t| t.is_dir());
        if is_dir && !keep(&name) && remove_dir_all_retry(&entry.path()).await.is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn sweep_keeps_active_jobs() {
        let tmp = tempfile::tempdir().unwrap();
        for d in ["keep", "stale1", "stale2"] {
            std::fs::create_dir_all(tmp.path().join(d).join("tmp")).unwrap();
        }
        assert_eq!(sweep_job_dirs(tmp.path(), |name| name == "keep").await, 2);
        assert!(tmp.path().join("keep").exists());
        assert!(!tmp.path().join("stale1").exists());
    }
}
