//! Moving finished files into place and cleaning up job directories.

use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

/// `len` random lowercase hex characters (at most 32), for the names of scratch
/// folders and files and other short handles.
pub fn random_id(len: usize) -> String {
    let mut id = uuid::Uuid::new_v4().simple().to_string();
    id.truncate(len);
    id
}

/// `name.ext` for `n == 0`, otherwise `name (n).ext`.
fn candidate_name(file_name: &str, n: u32) -> String {
    if n == 0 {
        return file_name.to_owned();
    }
    let (stem, ext) = match file_name.rfind('.') {
        Some(i) if i > 0 => file_name.split_at(i),
        _ => (file_name, ""),
    };
    format!("{stem} ({n}){ext}")
}

/// Move `src` into `dest_dir` without ever overwriting an existing file:
/// `video.mp4` becomes `video (1).mp4`, `video (2).mp4`, ... if needed.
pub async fn move_into_unique(src: &Path, dest_dir: &Path) -> io::Result<PathBuf> {
    let name = src
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "source has no file name"))?
        .to_string_lossy()
        .into_owned();
    tokio::fs::create_dir_all(dest_dir).await?;

    for n in 0..10_000 {
        let candidate = dest_dir.join(candidate_name(&name, n));
        // Reserve the name atomically, then replace our own empty placeholder.
        match tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
            .await
        {
            Ok(placeholder) => {
                drop(placeholder);
                return match place(src, &candidate).await {
                    Ok(()) => Ok(candidate),
                    Err(e) => {
                        let _ = tokio::fs::remove_file(&candidate).await;
                        Err(e)
                    }
                };
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("no free file name in destination folder"))
}

async fn place(src: &Path, dst: &Path) -> io::Result<()> {
    // Same volume: rename. Retry briefly, as antivirus scanners on Windows often
    // hold a freshly written file for a moment.
    for attempt in 1..=5u64 {
        match tokio::fs::rename(src, dst).await {
            Ok(()) => return Ok(()),
            Err(e) if is_cross_device(&e) => break,
            Err(e) if attempt == 5 => {
                tracing::warn!(error = %e, "rename kept failing; falling back to copy");
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(150 * attempt)).await,
        }
    }
    // Different volume: copy over the placeholder, then delete the source.
    tokio::fs::copy(src, dst).await?;
    let _ = tokio::fs::remove_file(src).await;
    Ok(())
}

fn is_cross_device(e: &io::Error) -> bool {
    // ERROR_NOT_SAME_DEVICE on Windows, EXDEV on Linux/macOS.
    if cfg!(windows) {
        e.raw_os_error() == Some(17)
    } else {
        e.raw_os_error() == Some(18)
    }
}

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

/// Longest folder name made by [`folder_name`], in characters. Windows limits a
/// whole path to 260; the file name inside takes up to about 125 of them.
const MAX_FOLDER_NAME: usize = 60;
/// Names Windows keeps for devices, whatever the case or extension.
const DEVICE_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// `raw` (a playlist's title) made safe as one folder name on every system, or
/// `None` when nothing usable is left. Characters Windows forbids become `_`,
/// control characters go, runs of spaces become one, leading and trailing dots and
/// spaces are trimmed (Windows drops trailing ones, and a leading dot hides a
/// folder elsewhere), and device names (`CON`, `NUL`...) get an `_`.
pub fn folder_name(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_whitespace() => ' ',
            c => c,
        })
        .filter(|c| !c.is_control())
        .collect();
    let spaced = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let capped: String = spaced.chars().take(MAX_FOLDER_NAME).collect();
    let mut name = capped.trim_matches(|c| c == '.' || c == ' ').to_owned();
    if name.chars().all(|c| c == '_' || c == '.' || c == ' ') {
        return None;
    }
    let stem_len = name.find('.').unwrap_or(name.len());
    let stem = name[..stem_len].trim_end().to_ascii_uppercase();
    if DEVICE_NAMES.contains(&stem.as_str()) {
        name.insert(stem_len, '_');
    }
    Some(name)
}

/// Extensions of the video and audio files Syphra saves.
const MEDIA_EXTENSIONS: [&str; 26] = [
    "mp4", "m4v", "mkv", "webm", "mov", "avi", "flv", "3gp", "ts", "ogv", "mpg", "mpeg", "wmv",
    "m4a", "mp3", "opus", "ogg", "oga", "flac", "wav", "aac", "weba", "mka", "wma", "aiff", "alac",
];

/// Whether `path` is a video or audio file, safe to hand to the default player.
/// Anything else (a program, a shortcut, a script, a web page) is not opened.
pub fn is_media_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| MEDIA_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Largest regular file directly inside `dir` (fallback when yt-dlp didn't report a path).
pub fn find_largest_file(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            meta.is_file().then(|| (meta.len(), e.path()))
        })
        .max_by_key(|(len, _)| *len)
        .map(|(_, path)| path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_names_are_safe_everywhere() {
        let f = |raw: &str| folder_name(raw);
        assert_eq!(
            f("My Mix: Top 10 / 2026").as_deref(),
            Some("My Mix_ Top 10 _ 2026")
        );
        assert_eq!(f("  เพลงไทย   ฮิต  ").as_deref(), Some("เพลงไทย ฮิต"));
        assert_eq!(f("...hidden. ").as_deref(), Some("hidden"));
        assert_eq!(f("tab\tand\nnewline").as_deref(), Some("tab and newline"));
        assert_eq!(f("con").as_deref(), Some("con_"));
        assert_eq!(f("NUL.txt").as_deref(), Some("NUL_.txt"));
        assert_eq!(f("Console").as_deref(), Some("Console"));
        for nothing in ["", "   ", "???", "..", "\u{7}"] {
            assert_eq!(f(nothing), None, "{nothing:?}");
        }
        let long = "ก".repeat(200);
        assert_eq!(f(&long).unwrap().chars().count(), MAX_FOLDER_NAME);
    }

    #[test]
    fn candidate_names() {
        assert_eq!(candidate_name("clip.mp4", 0), "clip.mp4");
        assert_eq!(candidate_name("clip.mp4", 1), "clip (1).mp4");
        assert_eq!(candidate_name("a.b.c.mkv", 2), "a.b.c (2).mkv");
        assert_eq!(candidate_name("noext", 3), "noext (3)");
        assert_eq!(candidate_name(".hidden", 1), ".hidden (1)");
        assert_eq!(
            candidate_name("เพลงไทย [abc].m4a", 1),
            "เพลงไทย [abc] (1).m4a"
        );
    }

    #[test]
    fn only_media_files_are_opened() {
        for ok in ["a.mp4", "b.MKV", "เพลง [x].m4a", "c.opus", "d.webm"] {
            assert!(is_media_file(Path::new(ok)), "{ok}");
        }
        for bad in [
            "a.exe",
            "b.lnk",
            "c.bat",
            "d.html",
            "e",
            "f.mp4.exe",
            ".mp4",
        ] {
            assert!(!is_media_file(Path::new(bad)), "{bad}");
        }
    }

    #[tokio::test]
    async fn move_never_overwrites() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("dest");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("v.mp4"), b"existing").unwrap();

        let src = tmp.path().join("v.mp4");
        std::fs::write(&src, b"new").unwrap();
        let placed = move_into_unique(&src, &dest).await.unwrap();

        assert_eq!(placed.file_name().unwrap(), "v (1).mp4");
        assert_eq!(std::fs::read(dest.join("v.mp4")).unwrap(), b"existing");
        assert_eq!(std::fs::read(&placed).unwrap(), b"new");
        assert!(!src.exists());
    }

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
