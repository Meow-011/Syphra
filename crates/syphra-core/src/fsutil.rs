//! Moving finished files into place, cleaning up job directories, and how much
//! room a download folder has.

use std::{
    borrow::Cow,
    io,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use ts_rs::TS;

/// `len` random lowercase hex characters (at most 32), for the names of scratch
/// folders and files and other short handles.
pub fn random_id(len: usize) -> String {
    let mut id = uuid::Uuid::new_v4().simple().to_string();
    id.truncate(len);
    id
}

/// A file name split at its last dot: `a.b.mp4` → (`a.b`, `.mp4`). A leading dot
/// doesn't count (`.hidden` has no extension).
fn split_stem(file_name: &str) -> (&str, &str) {
    match file_name.rfind('.') {
        Some(i) if i > 0 => file_name.split_at(i),
        _ => (file_name, ""),
    }
}

/// `{stem}{rest}` for `n == 0`, otherwise `{stem} (n){rest}`.
fn numbered(stem: &str, n: u32, rest: &str) -> String {
    if n == 0 {
        format!("{stem}{rest}")
    } else {
        format!("{stem} ({n}){rest}")
    }
}

/// `name` as it's saved: macOS and Linux hide a name that starts with a dot, and
/// a title can start with one (a stream at `.../.m3u8` is called ".m3u8"). Those
/// dots go, with any spaces among them, and a name that is nothing else becomes
/// `_`. A name that starts with one Windows keeps for a device (`con.mp4`, which
/// `.con.mp4` would become) gets an `_` after it, as [`folder_name`] gives a
/// playlist's folder.
fn saved_name(name: &str) -> Cow<'_, str> {
    let shown = if name.starts_with('.') {
        match name.trim_start_matches(|c: char| c == '.' || c.is_whitespace()) {
            "" => "_",
            rest => rest,
        }
    } else {
        name
    };
    match device_name_end(shown) {
        Some(end) => {
            let mut safe = shown.to_owned();
            safe.insert(end, '_');
            Cow::Owned(safe)
        }
        None => Cow::Borrowed(shown),
    }
}

/// Where the part of `name` before its first dot ends, if Windows takes that
/// part for a device (`con` in `con.mp4`, `NUL ` in `NUL .txt`): a file named so
/// can't be made or opened there.
fn device_name_end(name: &str) -> Option<usize> {
    let end = name.find('.').unwrap_or(name.len());
    let stem = name[..end].trim_end();
    DEVICE_NAMES
        .iter()
        .any(|device| device.eq_ignore_ascii_case(stem))
        .then_some(end)
}

/// How many numbered names (" (1)", " (2)"...) are tried before giving up.
const MAX_NUMBERED: u32 = 10_000;

/// Asked while a download is moved into its folder, between the chapter files
/// and between the pieces of a copy onto another drive: `true` stops the move,
/// and what it made so far is taken back.
pub type Interrupt = Arc<dyn Fn() -> bool + Send + Sync>;

/// An [`Interrupt`] that never stops anything.
pub fn uninterrupted() -> Interrupt {
    Arc::new(|| false)
}

fn stopped() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "stopped while saving")
}

/// The steps a move into a download folder takes, written down in the job's
/// folder as they are taken. A move cut short by a crash or a power cut leaves
/// empty files holding names, a part copy, or some chapter files moved and some
/// not: the next try takes all of that back first ([`MoveLog::undo`]), then
/// moves the download again, under the names it would have had.
#[derive(Debug, Clone, Default)]
pub struct MoveLog {
    /// None: nothing is written down (a move that needs no taking back).
    path: Option<PathBuf>,
}

/// One step of a move, as [`MoveLog`] writes it down: each before it is taken.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Step {
    /// An empty file made to hold a name, until the file moved in replaces it.
    Placeholder(PathBuf),
    /// A copy onto another drive, made under a scratch name first.
    Scratch(PathBuf),
    /// A folder made for chapter files.
    Folder(PathBuf),
    /// A file moved, or about to be, from the first path to the second.
    Moved(PathBuf, PathBuf),
}

impl MoveLog {
    /// A log kept in the file `path`.
    pub fn at(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    /// No log.
    pub fn off() -> Self {
        Self::default()
    }

    /// Write `step` down, and onto the disk, before the move goes on. Best
    /// effort: a move isn't failed for its log.
    async fn note(&self, step: Step) {
        let Some(path) = &self.path else { return };
        let written = async {
            let mut line = serde_json::to_vec(&step).map_err(io::Error::other)?;
            line.push(b'\n');
            let mut file = tokio::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .await?;
            file.write_all(&line).await?;
            file.sync_data().await
        }
        .await;
        if let Err(e) = written {
            tracing::warn!(error = %e, "could not write down a step of the move");
        }
    }

    /// Take back what a move cut short did, its last step first, and forget it.
    /// Files are moved back. The only ones deleted are the move's own: an empty
    /// file holding a name, a part copy, and a whole copy whose source is still
    /// there.
    pub async fn undo(&self) {
        let Some(path) = &self.path else { return };
        let Ok(text) = tokio::fs::read(path).await else {
            return;
        };
        // A line the computer turned off in the middle of is skipped.
        let steps: Vec<Step> = text
            .split(|b| *b == b'\n')
            .filter_map(|line| serde_json::from_slice(line).ok())
            .collect();
        if !steps.is_empty() {
            tracing::info!(
                steps = steps.len(),
                "taking back a move into the download folder that was cut short"
            );
        }
        let whole = uninterrupted();
        for step in steps.iter().rev() {
            match step {
                Step::Moved(from, to) => {
                    if !to.exists() {
                        continue;
                    }
                    if from.exists() {
                        // Before the move both are there, the second an empty
                        // file holding its name (deleted below). After a copy
                        // onto another drive that ended just before its source
                        // was deleted, they are alike: the copy goes, as its
                        // source stays.
                        if same_size(from, to).await {
                            let _ = tokio::fs::remove_file(to).await;
                        }
                        continue;
                    }
                    if let Err(e) = place(to, from, &whole, &MoveLog::off()).await {
                        tracing::warn!(file = %to.display(), error = %e, "could not move a file back; it stays where it was moved");
                    }
                }
                Step::Placeholder(path) => {
                    if tokio::fs::metadata(path)
                        .await
                        .is_ok_and(|m| m.is_file() && m.len() == 0)
                    {
                        let _ = tokio::fs::remove_file(path).await;
                    }
                }
                Step::Scratch(path) => {
                    let _ = tokio::fs::remove_file(path).await;
                }
                // Only when nothing is left in it.
                Step::Folder(path) => {
                    let _ = tokio::fs::remove_dir(path).await;
                }
            }
        }
        self.clear().await;
    }

    /// Forget the steps written down: the move ended, done or taken back.
    pub async fn clear(&self) {
        if let Some(path) = &self.path {
            let _ = tokio::fs::remove_file(path).await;
        }
    }
}

/// Both are files of the same size.
async fn same_size(a: &Path, b: &Path) -> bool {
    match (tokio::fs::metadata(a).await, tokio::fs::metadata(b).await) {
        (Ok(a), Ok(b)) => a.is_file() && b.is_file() && a.len() == b.len(),
        _ => false,
    }
}

/// What a finished download left in its job folder, to be saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadFiles {
    /// The downloaded file.
    pub main: PathBuf,
    /// One file per chapter: the folder yt-dlp put them in. The whole file is
    /// then left behind (it goes with the job folder).
    pub chapters_dir: Option<PathBuf>,
    /// Files kept beside the main one, named after it (`v.en.srt`, `v.jpg`).
    pub sidecars: Vec<Sidecar>,
    /// The name to save the main file under, when not its own: a recording cut
    /// off is saved from FFmpeg's `v.mp4.part` as `v.ts`.
    pub save_as: Option<String>,
}

/// A file that belongs to a download and is saved with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sidecar {
    pub path: PathBuf,
    pub kind: SidecarKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidecarKind {
    Subtitle,
    Thumbnail,
}

/// Where a download's files went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    /// The saved file, or the folder of chapter files.
    pub path: PathBuf,
    /// The name was taken, so " (1)" or higher was added.
    pub renamed: bool,
    /// Bytes saved, every file together.
    pub bytes: u64,
    /// How many chapter files the folder holds (chapter downloads only).
    pub chapters: Option<u32>,
    pub subtitle_files: u32,
    pub thumbnail_file: bool,
}

impl Placed {
    fn add_sidecar(&mut self, kind: SidecarKind, bytes: u64) {
        self.bytes += bytes;
        match kind {
            SidecarKind::Subtitle => self.subtitle_files += 1,
            SidecarKind::Thumbnail => self.thumbnail_file = true,
        }
    }
}

/// Move a finished download into `dest_dir`, never overwriting anything.
///
/// The file and its sidecars share one free name, so they stay paired: `v.mp4`,
/// `v.en.srt` and `v.jpg` become `v (1).mp4`, `v (1).en.srt` and `v (1).jpg` when
/// any of those names is taken. Chapter files go into a new folder instead
/// (`name`, else `name (1)`...) with the thumbnail as `cover.<ext>` and the
/// subtitles under their own names; the whole file is not saved then. A name
/// that starts with a dot is saved without it ([`saved_name`]).
///
/// The main file, or any chapter file, failing to move fails the whole move, as
/// does `interrupt` saying stop; a sidecar that can't be moved is skipped. A move
/// that fails leaves the files where they were, to be moved again. Each step is
/// written down in `log` first, for a move cut short to be taken back.
pub async fn place_download(
    files: &DownloadFiles,
    dest_dir: &Path,
    interrupt: &Interrupt,
    log: &MoveLog,
) -> io::Result<Placed> {
    tokio::fs::create_dir_all(dest_dir).await?;
    if let Some(dir) = &files.chapters_dir {
        match files_in(dir).await {
            Ok(chapters) if !chapters.is_empty() => {
                return place_chapters(dir, &chapters, &files.sidecars, dest_dir, interrupt, log)
                    .await;
            }
            Ok(_) => {}
            // The whole file is saved instead.
            Err(e) => tracing::warn!(error = %e, "cannot read the chapter files"),
        }
    }
    // A name only, never a path out of `dest_dir`.
    let main_name = match files.save_as.as_deref().filter(|name| {
        let mut parts = Path::new(name).components();
        matches!(parts.next(), Some(std::path::Component::Normal(n)) if n == *name)
            && parts.next().is_none()
    }) {
        Some(name) => name.to_owned(),
        None => name_of(&files.main)?,
    };
    place_group(
        &files.main,
        &main_name,
        &files.sidecars,
        dest_dir,
        interrupt,
        log,
    )
    .await
}

/// The main file, saved as `main_name`, and its sidecars, under one free stem.
async fn place_group(
    main: &Path,
    main_name: &str,
    sidecars: &[Sidecar],
    dest_dir: &Path,
    interrupt: &Interrupt,
    log: &MoveLog,
) -> io::Result<Placed> {
    let (stem, main_rest) = split_stem(main_name);
    // Each file's name after the shared stem: ".mp4", ".en.srt", ".jpg".
    let mut rests = vec![main_rest.to_owned()];
    let mut members = Vec::with_capacity(sidecars.len());
    for sidecar in sidecars {
        let name = name_of(&sidecar.path)?;
        match name
            .strip_prefix(stem)
            .filter(|rest| rest.starts_with('.') && !rests.iter().any(|r| r.as_str() == *rest))
        {
            Some(rest) => {
                rests.push(rest.to_owned());
                members.push(sidecar);
            }
            None => tracing::warn!(file = %name, "not named after the download; left behind"),
        }
    }
    let (targets, n) = reserve_group(dest_dir, &saved_name(stem), &rests).await?;
    for target in &targets {
        log.note(Step::Placeholder(target.clone())).await;
    }

    // The main file first: without it the others mean nothing.
    log.note(Step::Moved(main.to_owned(), targets[0].clone()))
        .await;
    if let Err(e) = place(main, &targets[0], interrupt, log).await {
        remove_files(&targets).await;
        return Err(e);
    }
    let mut placed = Placed {
        path: targets[0].clone(),
        renamed: n > 0,
        bytes: size_of(&targets[0]).await,
        chapters: None,
        subtitle_files: 0,
        thumbnail_file: false,
    };
    // Small, and the download is saved by now: they aren't stopped.
    let small = uninterrupted();
    for (sidecar, target) in members.into_iter().zip(&targets[1..]) {
        log.note(Step::Moved(sidecar.path.clone(), target.clone()))
            .await;
        match place(&sidecar.path, target, &small, log).await {
            Ok(()) => placed.add_sidecar(sidecar.kind, size_of(target).await),
            Err(e) => {
                tracing::warn!(file = %target.display(), error = %e, "could not save a file beside the download");
                let _ = tokio::fs::remove_file(target).await;
            }
        }
    }
    Ok(placed)
}

/// Reserve `{stem}{rest}` for every one of `rests`, numbering the stem (" (1)",
/// " (2)"...) until every name of the group is free. Returns the reserved paths,
/// in the order of `rests`, and the number used.
async fn reserve_group(
    dest_dir: &Path,
    stem: &str,
    rests: &[String],
) -> io::Result<(Vec<PathBuf>, u32)> {
    for n in 0..MAX_NUMBERED {
        let targets: Vec<PathBuf> = rests
            .iter()
            .map(|rest| dest_dir.join(numbered(stem, n, rest)))
            .collect();
        if reserve_all(&targets).await? {
            return Ok((targets, n));
        }
    }
    Err(io::Error::other(
        "no free file name in the destination folder",
    ))
}

/// Reserve every path with an empty placeholder. If one is taken, the ones made
/// so far are removed again and `false` is returned.
async fn reserve_all(paths: &[PathBuf]) -> io::Result<bool> {
    for (i, path) in paths.iter().enumerate() {
        if let Err(e) = reserve(path).await {
            remove_files(&paths[..i]).await;
            return match e.kind() {
                io::ErrorKind::AlreadyExists => Ok(false),
                _ => Err(e),
            };
        }
    }
    Ok(true)
}

/// Take `path` atomically with an empty placeholder, which the file moved in
/// then replaces. Fails with `AlreadyExists` if anything is there.
async fn reserve(path: &Path) -> io::Result<()> {
    tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .await
        .map(drop)
}

/// Move `src` to `dst`, which must be free.
async fn move_to_free(
    src: &Path,
    dst: &Path,
    interrupt: &Interrupt,
    log: &MoveLog,
) -> io::Result<()> {
    reserve(dst).await?;
    log.note(Step::Placeholder(dst.to_owned())).await;
    log.note(Step::Moved(src.to_owned(), dst.to_owned())).await;
    if let Err(e) = place(src, dst, interrupt, log).await {
        let _ = tokio::fs::remove_file(dst).await;
        return Err(e);
    }
    Ok(())
}

/// The chapter files in a new folder named like the one yt-dlp made, with the
/// sidecars: the thumbnail as `cover.<ext>`, subtitles under their own names.
async fn place_chapters(
    chapters_dir: &Path,
    chapters: &[PathBuf],
    sidecars: &[Sidecar],
    dest_dir: &Path,
    interrupt: &Interrupt,
    log: &MoveLog,
) -> io::Result<Placed> {
    let names = chapters
        .iter()
        .map(|c| name_of(c))
        .collect::<io::Result<Vec<String>>>()?;
    let (folder, n) = create_free_dir(dest_dir, &saved_name(&name_of(chapters_dir)?)).await?;
    log.note(Step::Folder(folder.clone())).await;
    let mut placed = Placed {
        path: folder.clone(),
        renamed: n > 0,
        bytes: 0,
        chapters: None,
        subtitle_files: 0,
        thumbnail_file: false,
    };
    let mut moved: Vec<(&Path, PathBuf)> = Vec::with_capacity(chapters.len());
    for (src, name) in chapters.iter().zip(names) {
        let target = folder.join(name);
        let result = if interrupt() {
            Err(stopped())
        } else {
            move_to_free(src, &target, interrupt, log).await
        };
        if let Err(e) = result {
            // Leave nothing half done: put back what was moved, so the download
            // is whole where it was, and fail as a whole file would. The folder
            // is ours, made a moment ago.
            put_back(&moved).await;
            let _ = tokio::fs::remove_dir(&folder).await;
            return Err(e);
        }
        placed.bytes += size_of(&target).await;
        moved.push((src, target));
    }
    placed.chapters = Some(u32::try_from(moved.len()).unwrap_or(u32::MAX));

    for sidecar in sidecars {
        let name = match sidecar.kind {
            SidecarKind::Thumbnail => match sidecar.path.extension() {
                Some(ext) => format!("cover.{}", ext.to_string_lossy()),
                None => "cover".to_owned(),
            },
            SidecarKind::Subtitle => saved_name(&name_of(&sidecar.path)?).into_owned(),
        };
        let target = folder.join(name);
        match move_to_free(&sidecar.path, &target, &uninterrupted(), log).await {
            Ok(()) => placed.add_sidecar(sidecar.kind, size_of(&target).await),
            Err(e) => {
                tracing::warn!(file = %target.display(), error = %e, "could not save a file beside the chapters");
            }
        }
    }
    Ok(placed)
}

/// Make a new folder `name` in `dest_dir`, or `name (1)`, `name (2)`... when
/// that is taken. Returns it and the number used.
async fn create_free_dir(dest_dir: &Path, name: &str) -> io::Result<(PathBuf, u32)> {
    for n in 0..MAX_NUMBERED {
        let dir = dest_dir.join(numbered(name, n, ""));
        match tokio::fs::create_dir(&dir).await {
            Ok(()) => return Ok((dir, n)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other(
        "no free folder name in the destination folder",
    ))
}

/// Regular files directly inside `dir`, by name, but a part copy a move back
/// from another drive left there ([`put_back`] stopped by a crash).
async fn files_in(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut entries = tokio::fs::read_dir(dir).await?;
    let mut files = Vec::new();
    while let Some(entry) = entries.next_entry().await? {
        let scratch = entry
            .file_name()
            .to_string_lossy()
            .starts_with(SCRATCH_PREFIX);
        if !scratch && entry.file_type().await?.is_file() {
            files.push(entry.path());
        }
    }
    files.sort();
    Ok(files)
}

fn name_of(path: &Path) -> io::Result<String> {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the path has no file name"))
}

async fn size_of(path: &Path) -> u64 {
    tokio::fs::metadata(path).await.map_or(0, |m| m.len())
}

async fn remove_files(paths: &[PathBuf]) {
    for path in paths {
        let _ = tokio::fs::remove_file(path).await;
    }
}

/// Move files back where they came from (each moved from `.0` to `.1`). One that
/// can't go back stays where it is: it is never deleted.
async fn put_back(moved: &[(&Path, PathBuf)]) {
    let whole = uninterrupted();
    for (from, to) in moved.iter().rev() {
        if let Err(e) = place(to, from, &whole, &MoveLog::off()).await {
            tracing::warn!(file = %to.display(), error = %e, "could not put a file back; it stays where it was moved");
        }
    }
}

async fn place(src: &Path, dst: &Path, interrupt: &Interrupt, log: &MoveLog) -> io::Result<()> {
    // Same volume: rename. Retry briefly, as antivirus scanners on Windows often
    // hold a freshly written file for a moment.
    for attempt in 1..=5u64 {
        match tokio::fs::rename(src, dst).await {
            Ok(()) => return Ok(()),
            Err(e) if is_cross_device(&e) => break,
            // Nothing to move, or nowhere to put it: a copy can't help either.
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(e),
            Err(e) if attempt == 5 => {
                tracing::warn!(error = %e, "rename kept failing; falling back to copy");
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(150 * attempt)).await,
        }
    }
    copy_into_place(src, dst, interrupt, log).await
}

/// How the scratch copies of a move onto another drive are named: `.syphra-`,
/// a random id, `.part`.
const SCRATCH_PREFIX: &str = ".syphra-";

/// Move `src` onto another volume: copy it beside `dst` under a scratch name,
/// flush it, then rename it over `dst`'s placeholder and delete the source. The
/// file's own name never shows a partial copy, not even if Syphra, or the
/// computer, stops halfway; then the scratch copy, written down in `log`, is
/// deleted by the next try. A copy `interrupt` stops leaves nothing but the
/// placeholder.
async fn copy_into_place(
    src: &Path,
    dst: &Path,
    interrupt: &Interrupt,
    log: &MoveLog,
) -> io::Result<()> {
    let part = dst.with_file_name(format!("{SCRATCH_PREFIX}{}.part", random_id(12)));
    let out = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part)
        .await?
        .into_std()
        .await;
    log.note(Step::Scratch(part.clone())).await;
    let copied = async {
        let (from, interrupt) = (src.to_owned(), interrupt.clone());
        tokio::task::spawn_blocking(move || copy_file(&from, out, &*interrupt))
            .await
            .map_err(io::Error::other)??;
        rename_retry(&part, dst).await
    }
    .await;
    if let Err(e) = copied {
        let _ = tokio::fs::remove_file(&part).await;
        return Err(e);
    }
    let _ = tokio::fs::remove_file(src).await;
    Ok(())
}

/// How much of a file a copy onto another drive reads at a time: between these
/// pieces it can be stopped.
const COPY_PIECE: usize = 1 << 20;

/// Copy `src` into the new, empty file `out` piece by piece, asking `interrupt`
/// before each, then flush it and give it `src`'s modification time, as a move
/// keeps it.
fn copy_file(
    src: &Path,
    mut out: std::fs::File,
    interrupt: &(dyn Fn() -> bool + Send + Sync),
) -> io::Result<()> {
    use std::io::{Read, Write};
    let mut from = std::fs::File::open(src)?;
    let mut piece = vec![0; COPY_PIECE];
    loop {
        if interrupt() {
            return Err(stopped());
        }
        let n = match from.read(&mut piece) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        out.write_all(&piece[..n])?;
    }
    // Durable before it takes the name. Best effort: a scanner briefly holding
    // the new file shouldn't fail a copy that worked.
    if let Err(e) = out.sync_all() {
        tracing::warn!(error = %e, "could not flush the copied file");
    }
    if let Ok(modified) = from.metadata().and_then(|m| m.modified()) {
        let _ = out.set_modified(modified);
    }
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
    if let Some(end) = device_name_end(&name) {
        name.insert(end, '_');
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

/// Subtitle formats yt-dlp writes (`--sub-format`) or converts to (`--convert-subs`).
const SUBTITLE_EXTENSIONS: [&str; 11] = [
    "srt", "vtt", "ass", "ssa", "lrc", "ttml", "srv1", "srv2", "srv3", "json3", "sbv",
];
/// Thumbnail formats: `--convert-thumbnails jpg` makes JPEG, the site's own
/// format stays when converting fails.
const IMAGE_EXTENSIONS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];

/// The files beside `main` that belong to it: named after it, then a dot
/// (`v.en.srt` and `v.jpg` for `v.mp4`). Subtitles only when `subtitles`, images
/// only when `images`; anything else is left where it is.
pub fn find_sidecars(main: &Path, subtitles: bool, images: bool) -> Vec<Sidecar> {
    if !(subtitles || images) {
        return Vec::new();
    }
    let (Some(dir), Ok(main_name)) = (main.parent(), name_of(main)) else {
        return Vec::new();
    };
    let prefix = format!("{}.", split_stem(&main_name).0);
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<Sidecar> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name == main_name || !name.starts_with(&prefix) {
                return None;
            }
            let ext = split_stem(&name)
                .1
                .trim_start_matches('.')
                .to_ascii_lowercase();
            let kind = if subtitles && SUBTITLE_EXTENSIONS.contains(&ext.as_str()) {
                SidecarKind::Subtitle
            } else if images && IMAGE_EXTENSIONS.contains(&ext.as_str()) {
                SidecarKind::Thumbnail
            } else {
                return None;
            };
            Some(Sidecar {
                path: e.path(),
                kind,
            })
        })
        .collect();
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

/// The folder directly inside `dir` that holds files (where yt-dlp put the
/// chapter files); with several, the one holding the most.
pub fn find_folder_with_files(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let files = std::fs::read_dir(e.path())
                .ok()?
                .filter_map(Result::ok)
                .filter(|f| f.file_type().is_ok_and(|t| t.is_file()))
                .count();
            (files > 0).then(|| (files, e.path()))
        })
        .max_by_key(|(files, _)| *files)
        .map(|(_, path)| path)
}

/// Room in a download folder, so the UI can warn before a download starts.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct FolderSpace {
    /// The folder exists, or can be made: the nearest part of its path that
    /// exists is a folder.
    pub reachable: bool,
    /// Bytes free for this user on the folder's drive. `None` when unknown or
    /// unreachable.
    pub free: Option<f64>,
    /// Bytes free where downloads are put together before they are moved in,
    /// only when that is on another drive than the folder (else `None`): a
    /// download needs room in both places then.
    pub scratch_free: Option<f64>,
}

/// How much room there is in `folder`, measured at its nearest existing parent
/// when it doesn't exist yet. `scratch` is where downloads are put together (the
/// jobs folder); its free space is given too when it is on another drive.
pub fn folder_space(folder: &Path, scratch: &Path) -> FolderSpace {
    let Some(existing) = nearest_existing(folder).filter(|p| p.is_dir()) else {
        return FolderSpace {
            reachable: false,
            free: None,
            scratch_free: None,
        };
    };
    let scratch_free = nearest_existing(scratch)
        .filter(|s| volume::differs(&existing, s))
        .and_then(|s| volume::free_bytes(&s));
    FolderSpace {
        reachable: true,
        free: volume::free_bytes(&existing),
        scratch_free,
    }
}

/// The kind of drive a folder is on, as far as it matters to a long recording,
/// which is moved into the folder only when it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum DriveKind {
    /// Built in, or not known to be anything else.
    Fixed,
    /// A USB stick, a memory card, a disc: it can be taken out meanwhile.
    Removable,
    /// A network share: it can go away with the connection.
    Network,
}

/// The download folder, looked at before a live recording starts: it may run
/// for hours, written to Syphra's own folder, and is only moved into the download
/// folder when it ends.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct RecordingPlace {
    /// A file could be made in the folder (and was deleted again).
    pub writable: bool,
    pub drive: DriveKind,
    /// Bytes free on the folder's drive, if known.
    pub free: Option<f64>,
    /// Bytes free where the recording is written as it goes, if known.
    pub scratch_free: Option<f64>,
    /// The two are one drive: moving the recording in takes no more room.
    pub same_drive: bool,
}

/// Look at `folder` before a recording that will be put together in `scratch`:
/// whether a file can be made there (the folder is made too, as the recording
/// would make it), the kind of drive, and the room on both drives.
pub fn recording_place(folder: &Path, scratch: &Path) -> RecordingPlace {
    let writable =
        folder.is_absolute() && std::fs::create_dir_all(folder).is_ok() && can_write_in(folder);
    let scratch = nearest_existing(scratch);
    RecordingPlace {
        writable,
        drive: if writable {
            volume::drive_kind(folder)
        } else {
            DriveKind::Fixed
        },
        free: writable.then(|| volume::free_bytes(folder)).flatten(),
        scratch_free: scratch.as_deref().and_then(volume::free_bytes),
        same_drive: !writable || scratch.is_none_or(|s| !volume::differs(folder, &s)),
    }
}

/// Whether a file can be made in the folder `dir`: one is, and deleted again.
fn can_write_in(dir: &Path) -> bool {
    let probe = dir.join(format!(".syphra-check-{}", random_id(8)));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(file) => {
            drop(file);
            if let Err(e) = std::fs::remove_file(&probe) {
                tracing::warn!(error = %e, path = %probe.display(), "could not delete the file made to test the folder");
            }
            true
        }
        Err(e) => {
            tracing::info!(error = %e, folder = %dir.display(), "a file can't be made in the folder");
            false
        }
    }
}

/// `path` itself or the nearest of its parents that exists. A relative path
/// has none.
fn nearest_existing(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    path.ancestors().find(|p| p.exists()).map(Path::to_path_buf)
}

#[cfg(windows)]
mod volume {
    use std::{os::windows::ffi::OsStrExt, path::Path};

    use windows_sys::Win32::{
        Foundation::MAX_PATH,
        Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetVolumePathNameW},
    };

    const BACKSLASH: u16 = b'\\' as u16;
    const SLASH: u16 = b'/' as u16;

    /// `path` as a NUL-terminated UTF-16 string, ending in a backslash if
    /// `as_dir`; `None` if it holds a NUL.
    fn wide(path: &Path, as_dir: bool) -> Option<Vec<u16>> {
        let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        if wide.contains(&0) {
            return None;
        }
        if as_dir && !matches!(wide.last(), Some(&BACKSLASH | &SLASH)) {
            wide.push(BACKSLASH);
        }
        wide.push(0);
        Some(wide)
    }

    /// Bytes free for this user (quotas included) on the drive of the folder `dir`.
    pub(super) fn free_bytes(dir: &Path) -> Option<f64> {
        // A share's root only works with its trailing backslash ("\\server\share\").
        let dir = wide(dir, true)?;
        let mut free: u64 = 0;
        // SAFETY: `dir` is NUL-terminated and outlives the call, `free` is a
        // writable u64, and the two totals we don't need may be null.
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                dir.as_ptr(),
                &mut free,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(free as f64)
    }

    /// The root of the volume holding `path` (`c:\`, or a folder a drive is
    /// mounted in), in lower case for comparing.
    fn root(path: &Path) -> Option<String> {
        let path = wide(path, false)?;
        let mut root = vec![0u16; path.len().max(MAX_PATH as usize) + 1];
        let len = u32::try_from(root.len()).ok()?;
        // SAFETY: `path` is NUL-terminated and outlives the call; `root` has room
        // for `len` UTF-16 units, the most the call writes.
        let ok = unsafe { GetVolumePathNameW(path.as_ptr(), root.as_mut_ptr(), len) };
        if ok == 0 {
            return None;
        }
        let end = root.iter().position(|&c| c == 0).unwrap_or(root.len());
        Some(String::from_utf16_lossy(&root[..end]).to_lowercase())
    }

    /// Whether `a` and `b` are on different volumes (`false` when unsure).
    pub(super) fn differs(a: &Path, b: &Path) -> bool {
        matches!((root(a), root(b)), (Some(a), Some(b)) if a != b)
    }

    /// The kind of drive `dir` is on, from its volume's root (a mapped drive or
    /// a `\\server\share` is a network one).
    pub(super) fn drive_kind(dir: &Path) -> super::DriveKind {
        // GetDriveTypeW's answers (WindowsProgramming, in windows-sys).
        const DRIVE_REMOVABLE: u32 = 2;
        const DRIVE_REMOTE: u32 = 4;
        const DRIVE_CDROM: u32 = 5;
        let Some(root) = root(dir).and_then(|r| wide(Path::new(&r), true)) else {
            return super::DriveKind::Fixed;
        };
        // SAFETY: `root` is NUL-terminated and outlives the call.
        match unsafe { GetDriveTypeW(root.as_ptr()) } {
            DRIVE_REMOVABLE | DRIVE_CDROM => super::DriveKind::Removable,
            DRIVE_REMOTE => super::DriveKind::Network,
            _ => super::DriveKind::Fixed,
        }
    }
}

#[cfg(unix)]
mod volume {
    use std::{
        ffi::CString,
        mem::MaybeUninit,
        os::unix::{ffi::OsStrExt, fs::MetadataExt},
        path::Path,
    };

    /// Bytes free for an unprivileged user on the file system of `dir`.
    pub(super) fn free_bytes(dir: &Path) -> Option<f64> {
        let dir = CString::new(dir.as_os_str().as_bytes()).ok()?;
        let mut stat = MaybeUninit::<libc::statvfs>::uninit();
        // SAFETY: `dir` is NUL-terminated and outlives the call; `stat` is
        // writable memory for one `statvfs`, filled in when the call returns 0.
        if unsafe { libc::statvfs(dir.as_ptr(), stat.as_mut_ptr()) } != 0 {
            return None;
        }
        // SAFETY: statvfs returned 0, so it filled `stat` in.
        let stat = unsafe { stat.assume_init() };
        // Blocks free for users other than root, in units of the fragment size.
        Some(stat.f_bavail as f64 * stat.f_frsize as f64)
    }

    /// Whether `a` and `b` are on different file systems (`false` when unsure).
    pub(super) fn differs(a: &Path, b: &Path) -> bool {
        match (std::fs::metadata(a), std::fs::metadata(b)) {
            (Ok(a), Ok(b)) => a.dev() != b.dev(),
            _ => false,
        }
    }

    /// The kind of drive `dir` is on: a network share by its file system, a
    /// removable drive by where it's mounted.
    pub(super) fn drive_kind(dir: &Path) -> super::DriveKind {
        if is_network(dir) {
            super::DriveKind::Network
        } else if is_removable(dir) {
            super::DriveKind::Removable
        } else {
            super::DriveKind::Fixed
        }
    }

    /// What the file system of `dir` is.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn fs_stats(dir: &Path) -> Option<libc::statfs> {
        let dir = CString::new(dir.as_os_str().as_bytes()).ok()?;
        let mut stat = MaybeUninit::<libc::statfs>::uninit();
        // SAFETY: `dir` is NUL-terminated and outlives the call; `stat` is
        // writable memory for one `statfs`, filled in when the call returns 0.
        if unsafe { libc::statfs(dir.as_ptr(), stat.as_mut_ptr()) } != 0 {
            return None;
        }
        // SAFETY: statfs returned 0, so it filled `stat` in.
        Some(unsafe { stat.assume_init() })
    }

    /// NFS, SMB and the other network file systems, by their magic numbers
    /// (linux/magic.h, and cifs' and Lustre's own).
    #[cfg(target_os = "linux")]
    fn is_network(dir: &Path) -> bool {
        const NETWORK: [u64; 8] = [
            0x6969,      // NFS
            0x517B,      // SMB
            0xFF53_4D42, // CIFS
            0xFE53_4D42, // SMB2
            0x7375_7245, // Coda
            0x5346_414F, // AFS
            0x00C3_6400, // Ceph
            0x0BD0_0BD0, // Lustre
        ];
        fs_stats(dir).is_some_and(|s| NETWORK.contains(&((s.f_type as u64) & 0xFFFF_FFFF)))
    }

    /// A file system that isn't local is a network one.
    #[cfg(target_os = "macos")]
    fn is_network(dir: &Path) -> bool {
        fs_stats(dir).is_some_and(|s| (s.f_flags & libc::MNT_LOCAL as u32) == 0)
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    fn is_network(_dir: &Path) -> bool {
        false
    }

    /// Under /Volumes, where macOS mounts every disk but the start-up one (which
    /// only has a link to `/` there).
    #[cfg(target_os = "macos")]
    fn is_removable(dir: &Path) -> bool {
        dir.starts_with("/Volumes")
            && fs_stats(dir).is_some_and(|s| (s.f_flags & libc::MNT_ROOTFS as u32) == 0)
    }

    /// Where Linux desktops mount USB drives and memory cards (udisks).
    #[cfg(not(target_os = "macos"))]
    fn is_removable(dir: &Path) -> bool {
        dir.starts_with("/media") || dir.starts_with("/run/media")
    }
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
        let candidate = |name: &str, n| {
            let (stem, ext) = split_stem(name);
            numbered(stem, n, ext)
        };
        assert_eq!(candidate("clip.mp4", 0), "clip.mp4");
        assert_eq!(candidate("clip.mp4", 1), "clip (1).mp4");
        assert_eq!(candidate("a.b.c.mkv", 2), "a.b.c (2).mkv");
        assert_eq!(candidate("noext", 3), "noext (3)");
        assert_eq!(candidate(".hidden", 1), ".hidden (1)");
        assert_eq!(candidate("เพลงไทย [abc].m4a", 1), "เพลงไทย [abc] (1).m4a");
        // A folder is numbered after its whole name, dots and all.
        assert_eq!(numbered("Mr. Bean [x]", 2, ""), "Mr. Bean [x] (2)");
    }

    #[test]
    fn hidden_names_lose_their_dots() {
        assert_eq!(
            saved_name(".m3u8 2026-12-29 00_57 [.m3u8]"),
            "m3u8 2026-12-29 00_57 [.m3u8]"
        );
        assert_eq!(saved_name(". . .ไลฟ์สด"), "ไลฟ์สด");
        for nothing in [".", "...", ". . "] {
            assert_eq!(saved_name(nothing), "_", "{nothing:?}");
        }
        // Names macOS and Linux show stay as they are.
        for shown in ["Talk [x]", "Mr. Bean", " .x", "_.x", "Console", "con game"] {
            assert_eq!(saved_name(shown), shown);
        }
    }

    #[test]
    fn names_windows_keeps_for_devices_get_an_underscore() {
        // A title of ".con" would be saved as "con", which Windows can't make.
        assert_eq!(saved_name(".con"), "con_");
        assert_eq!(saved_name("..NUL"), "NUL_");
        assert_eq!(saved_name("aux"), "aux_");
        assert_eq!(saved_name("Com1 .en"), "Com1 _.en");
        assert_eq!(saved_name("lpt9.x"), "lpt9_.x");
    }

    /// Make `dir` with these files in it (name, contents).
    fn write_files(dir: &Path, files: &[(&str, &str)]) {
        std::fs::create_dir_all(dir).unwrap();
        for (name, body) in files {
            std::fs::write(dir.join(name), body).unwrap();
        }
    }

    /// The names in `dir`, sorted.
    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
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
        let files = DownloadFiles {
            save_as: None,
            main: src.clone(),
            chapters_dir: None,
            sidecars: Vec::new(),
        };
        let placed = place_download(&files, &dest, &uninterrupted(), &MoveLog::off())
            .await
            .unwrap();

        assert_eq!(placed.path.file_name().unwrap(), "v (1).mp4");
        assert!(placed.renamed);
        assert_eq!(placed.bytes, 3);
        assert_eq!(std::fs::read(dest.join("v.mp4")).unwrap(), b"existing");
        assert_eq!(std::fs::read(&placed.path).unwrap(), b"new");
        assert!(!src.exists());
    }

    // The path a move across drives takes, on one drive here.
    #[tokio::test]
    async fn copies_onto_the_placeholder_in_one_step() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("dest");
        std::fs::create_dir_all(&dest).unwrap();
        let src = tmp.path().join("v.mp4");
        std::fs::write(&src, b"the whole video").unwrap();
        let dst = dest.join("v.mp4");
        reserve(&dst).await.unwrap();

        copy_into_place(&src, &dst, &uninterrupted(), &MoveLog::off())
            .await
            .unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), b"the whole video");
        assert!(!src.exists());
        assert_eq!(names(&dest), ["v.mp4"], "no scratch copy is left");

        // A copy that fails leaves the placeholder as it was, and nothing else.
        let dst = dest.join("w.mp4");
        reserve(&dst).await.unwrap();
        let missing = tmp.path().join("gone.mp4");
        assert!(
            copy_into_place(&missing, &dst, &uninterrupted(), &MoveLog::off())
                .await
                .is_err()
        );
        assert_eq!(std::fs::read(&dst).unwrap(), b"");
        assert_eq!(names(&dest), ["v.mp4", "w.mp4"]);
    }

    #[tokio::test]
    async fn a_stopped_copy_leaves_the_file_where_it_was() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("dest");
        std::fs::create_dir_all(&dest).unwrap();
        let src = tmp.path().join("v.mp4");
        std::fs::write(&src, vec![7u8; COPY_PIECE * 3 + 5]).unwrap();
        let dst = dest.join("v.mp4");
        reserve(&dst).await.unwrap();

        // Stopped after the second piece.
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let stop: Interrupt = {
            let asked = asked.clone();
            Arc::new(move || asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= 2)
        };
        let err = copy_into_place(&src, &dst, &stop, &MoveLog::off())
            .await
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Interrupted);
        assert_eq!(
            std::fs::metadata(&src).unwrap().len(),
            COPY_PIECE as u64 * 3 + 5
        );
        assert_eq!(names(&dest), ["v.mp4"], "no scratch copy is left");
        assert_eq!(std::fs::read(&dst).unwrap(), b"", "the placeholder only");

        // Not stopped, it copies every piece, and keeps the file's date.
        let date = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        std::fs::File::options()
            .write(true)
            .open(&src)
            .unwrap()
            .set_modified(date)
            .unwrap();
        copy_into_place(&src, &dst, &uninterrupted(), &MoveLog::off())
            .await
            .unwrap();
        let copied = std::fs::metadata(&dst).unwrap();
        assert_eq!(copied.len(), COPY_PIECE as u64 * 3 + 5);
        assert_eq!(copied.modified().unwrap(), date);
        assert!(!src.exists());
    }

    #[tokio::test]
    async fn chapters_moved_before_a_failure_are_put_back() {
        let tmp = tempfile::tempdir().unwrap();
        let chapters = tmp.path().join("out").join("Talk");
        write_files(&chapters, &[("01.mp4", "one"), ("02.mp4", "two")]);
        let dest = tmp.path().join("dest");
        std::fs::create_dir_all(&dest).unwrap();
        let list = [
            chapters.join("01.mp4"),
            chapters.join("02.mp4"),
            chapters.join("03.mp4"),
        ];

        // The third is missing: the two moved go back, and the folder goes.
        let err = place_chapters(
            &chapters,
            &list,
            &[],
            &dest,
            &uninterrupted(),
            &MoveLog::off(),
        )
        .await
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
        assert_eq!(names(&chapters), ["01.mp4", "02.mp4"]);
        assert_eq!(
            std::fs::read_to_string(chapters.join("02.mp4")).unwrap(),
            "two"
        );
        assert!(names(&dest).is_empty());

        // Stopped after the first one: the same.
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let stop: Interrupt = {
            let asked = asked.clone();
            Arc::new(move || asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= 1)
        };
        let err = place_chapters(&chapters, &list[..2], &[], &dest, &stop, &MoveLog::off())
            .await
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Interrupted);
        assert_eq!(names(&chapters), ["01.mp4", "02.mp4"]);
        assert!(names(&dest).is_empty());
    }

    #[test]
    fn sidecars_are_found_by_name_and_kind() {
        let tmp = tempfile::tempdir().unwrap();
        write_files(
            tmp.path(),
            &[
                ("Talk [x].mkv", "video"),
                ("Talk [x].en.srt", "sub"),
                ("Talk [x].EN-us.VTT", "sub"),
                ("Talk [x].webp", "image"),
                ("Talk [x].f251.webm", "a stream left over"),
                ("Talk [x].info.json", "{}"),
                ("Talk [x] 10-20s.jpg", "another name"),
            ],
        );
        let main = tmp.path().join("Talk [x].mkv");
        let found = |subtitles, images| -> Vec<(String, SidecarKind)> {
            find_sidecars(&main, subtitles, images)
                .into_iter()
                .map(|s| (name_of(&s.path).unwrap(), s.kind))
                .collect()
        };
        let sub = |name: &str| (name.to_owned(), SidecarKind::Subtitle);
        let thumb = |name: &str| (name.to_owned(), SidecarKind::Thumbnail);
        assert_eq!(
            found(true, true),
            [
                sub("Talk [x].EN-us.VTT"),
                sub("Talk [x].en.srt"),
                thumb("Talk [x].webp")
            ]
        );
        assert_eq!(
            found(true, false),
            [sub("Talk [x].EN-us.VTT"), sub("Talk [x].en.srt")]
        );
        assert_eq!(found(false, true), [thumb("Talk [x].webp")]);
        assert!(found(false, false).is_empty());
    }

    #[tokio::test]
    async fn sidecars_share_the_free_name() {
        let tmp = tempfile::tempdir().unwrap();
        // Nothing in the way; the video's name taken; only the thumbnail's taken.
        for (case, taken) in [None, Some("v.mp4"), Some("v.jpg")].into_iter().enumerate() {
            let out = tmp.path().join(format!("{case}")).join("out");
            let dest = tmp.path().join(format!("{case}")).join("dest");
            write_files(
                &out,
                &[
                    ("v.mp4", "0123456789"),
                    ("v.en.srt", "1\n"),
                    ("v.th.srt", "2\n"),
                    ("v.jpg", "jpeg"),
                    ("v.f137.mp4", "left over"),
                    ("vv.jpg", "not ours"),
                ],
            );
            if let Some(name) = taken {
                write_files(&dest, &[(name, "old")]);
            }
            let main = out.join("v.mp4");
            let files = DownloadFiles {
                save_as: None,
                sidecars: find_sidecars(&main, true, true),
                chapters_dir: None,
                main,
            };
            let placed = place_download(&files, &dest, &uninterrupted(), &MoveLog::off())
                .await
                .unwrap();

            let stem = if taken.is_some() { "v (1)" } else { "v" };
            assert_eq!(
                placed,
                Placed {
                    path: dest.join(format!("{stem}.mp4")),
                    renamed: taken.is_some(),
                    bytes: 10 + 2 + 2 + 4,
                    chapters: None,
                    subtitle_files: 2,
                    thumbnail_file: true,
                }
            );
            let mut expected: Vec<String> = [".en.srt", ".jpg", ".mp4", ".th.srt"]
                .iter()
                .map(|rest| format!("{stem}{rest}"))
                .collect();
            if let Some(name) = taken {
                expected.push(name.to_owned());
                assert_eq!(std::fs::read_to_string(dest.join(name)).unwrap(), "old");
            }
            expected.sort();
            assert_eq!(names(&dest), expected, "case {case}");
            // The rest stays in the job folder, to be deleted with it.
            assert_eq!(names(&out), ["v.f137.mp4", "vv.jpg"]);
        }
    }

    #[tokio::test]
    async fn chapters_go_into_a_new_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("out");
        let chapters = out.join("Talk [x]");
        write_files(
            &out,
            &[
                ("Talk [x].mp4", "the whole video"),
                ("Talk [x].en.srt", "s1"),
                ("Talk [x].jpg", "jpg"),
            ],
        );
        write_files(
            &chapters,
            &[
                ("01 - Intro.mp4", "intro"),
                ("02 - Rest of it.mp4", "the rest"),
            ],
        );
        assert_eq!(find_folder_with_files(&out), Some(chapters.clone()));
        let main = out.join("Talk [x].mp4");
        let files = DownloadFiles {
            save_as: None,
            sidecars: find_sidecars(&main, true, true),
            chapters_dir: Some(chapters.clone()),
            main: main.clone(),
        };
        let dest = tmp.path().join("dest");
        let placed = place_download(&files, &dest, &uninterrupted(), &MoveLog::off())
            .await
            .unwrap();
        let folder = dest.join("Talk [x]");
        assert_eq!(
            placed,
            Placed {
                path: folder.clone(),
                renamed: false,
                bytes: 5 + 8 + 2 + 3,
                chapters: Some(2),
                subtitle_files: 1,
                thumbnail_file: true,
            }
        );
        assert_eq!(
            names(&folder),
            [
                "01 - Intro.mp4",
                "02 - Rest of it.mp4",
                "Talk [x].en.srt",
                "cover.jpg"
            ]
        );
        // The whole file is not saved: it goes with the job folder.
        assert_eq!(names(&dest), ["Talk [x]"]);
        assert!(main.exists());

        // Again: the folder's name is taken, so is a file's of that name elsewhere.
        write_files(&chapters, &[("01 - Intro.mp4", "intro")]);
        let again = DownloadFiles {
            save_as: None,
            main: main.clone(),
            chapters_dir: Some(chapters.clone()),
            sidecars: Vec::new(),
        };
        let placed = place_download(&again, &dest, &uninterrupted(), &MoveLog::off())
            .await
            .unwrap();
        assert_eq!(placed.path, dest.join("Talk [x] (1)"));
        assert!(placed.renamed);
        assert_eq!(
            (placed.chapters, placed.bytes, placed.subtitle_files),
            (Some(1), 5, 0)
        );
        assert_eq!(names(&dest), ["Talk [x]", "Talk [x] (1)"]);

        let blocked = tmp.path().join("blocked");
        write_files(&blocked, &[("Talk [x]", "a file, not a folder")]);
        write_files(&chapters, &[("01 - Intro.mp4", "intro")]);
        let placed = place_download(&again, &blocked, &uninterrupted(), &MoveLog::off())
            .await
            .unwrap();
        assert_eq!(placed.path, blocked.join("Talk [x] (1)"));
    }

    #[tokio::test]
    async fn no_chapter_files_saves_the_whole_video() {
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("out");
        write_files(&out, &[("v.mp4", "video")]);
        std::fs::create_dir_all(out.join("empty")).unwrap();
        assert_eq!(find_folder_with_files(&out), None);

        let files = DownloadFiles {
            save_as: None,
            main: out.join("v.mp4"),
            chapters_dir: Some(out.join("empty")),
            sidecars: Vec::new(),
        };
        let dest = tmp.path().join("dest");
        let placed = place_download(&files, &dest, &uninterrupted(), &MoveLog::off())
            .await
            .unwrap();
        assert_eq!((placed.path, placed.chapters), (dest.join("v.mp4"), None));
    }

    #[tokio::test]
    async fn names_that_would_be_hidden_are_saved_without_the_dot() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("dest");
        // A stream at ".../.m3u8" is called ".m3u8", and so is its id.
        let out = tmp.path().join("out");
        write_files(
            &out,
            &[
                (".m3u8 2026-12-29 [.m3u8].mp4", "video"),
                (".m3u8 2026-12-29 [.m3u8].en.srt", "s"),
            ],
        );
        let main = out.join(".m3u8 2026-12-29 [.m3u8].mp4");
        let files = DownloadFiles {
            save_as: None,
            sidecars: find_sidecars(&main, true, false),
            chapters_dir: None,
            main: main.clone(),
        };
        let placed = place_download(&files, &dest, &uninterrupted(), &MoveLog::off())
            .await
            .unwrap();
        assert_eq!(placed.path, dest.join("m3u8 2026-12-29 [.m3u8].mp4"));
        assert!(!placed.renamed);
        assert_eq!(placed.subtitle_files, 1);
        assert_eq!(
            names(&dest),
            [
                "m3u8 2026-12-29 [.m3u8].en.srt",
                "m3u8 2026-12-29 [.m3u8].mp4"
            ]
        );

        // Again: the number goes after the name as it's saved.
        write_files(&out, &[(".m3u8 2026-12-29 [.m3u8].mp4", "video")]);
        let again = DownloadFiles {
            save_as: None,
            main,
            chapters_dir: None,
            sidecars: Vec::new(),
        };
        let placed = place_download(&again, &dest, &uninterrupted(), &MoveLog::off())
            .await
            .unwrap();
        assert_eq!(placed.path, dest.join("m3u8 2026-12-29 [.m3u8] (1).mp4"));
        assert!(placed.renamed);

        // Chapter files: their folder, and a subtitle named after the video.
        let out = tmp.path().join("chapters");
        let chapters = out.join(".m3u8 [x]");
        write_files(
            &out,
            &[(".m3u8 [x].mp4", "whole"), (".m3u8 [x].en.srt", "s")],
        );
        write_files(&chapters, &[("01 - Intro.mp4", "intro")]);
        let main = out.join(".m3u8 [x].mp4");
        let files = DownloadFiles {
            save_as: None,
            sidecars: find_sidecars(&main, true, false),
            chapters_dir: Some(chapters),
            main,
        };
        let placed = place_download(&files, &dest, &uninterrupted(), &MoveLog::off())
            .await
            .unwrap();
        assert_eq!(placed.path, dest.join("m3u8 [x]"));
        assert_eq!(names(&placed.path), ["01 - Intro.mp4", "m3u8 [x].en.srt"]);
    }

    #[tokio::test]
    async fn a_file_can_be_saved_under_another_name() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("dest");
        let out = tmp.path().join("out");
        write_files(&out, &[("v.mp4.part", "recorded")]);
        let files = DownloadFiles {
            main: out.join("v.mp4.part"),
            chapters_dir: None,
            sidecars: Vec::new(),
            save_as: Some("v.ts".into()),
        };
        let placed = place_download(&files, &dest, &uninterrupted(), &MoveLog::off())
            .await
            .unwrap();
        assert_eq!(placed.path, dest.join("v.ts"));
        assert!(names(&out).is_empty());

        // Never anywhere but the folder.
        write_files(&out, &[("w.mp4.part", "recorded")]);
        let files = DownloadFiles {
            main: out.join("w.mp4.part"),
            save_as: Some(format!("..{}w.ts", std::path::MAIN_SEPARATOR)),
            ..files
        };
        let placed = place_download(&files, &dest, &uninterrupted(), &MoveLog::off())
            .await
            .unwrap();
        assert_eq!(placed.path, dest.join("w.mp4.part"));
    }

    #[tokio::test]
    async fn a_move_cut_short_is_taken_back() {
        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("dest");
        let out = tmp.path().join("out");
        let log = MoveLog::at(tmp.path().join("moving.log"));
        write_files(&out, &[("v.mp4", "video"), ("v.en.srt", "s")]);
        let main = out.join("v.mp4");
        let files = DownloadFiles {
            sidecars: find_sidecars(&main, true, false),
            chapters_dir: None,
            main,
            save_as: None,
        };
        // As if the computer turned off as the move ended: all of it is taken
        // back, and the next try saves under the same names.
        place_download(&files, &dest, &uninterrupted(), &log)
            .await
            .unwrap();
        assert_eq!(names(&dest), ["v.en.srt", "v.mp4"]);
        log.undo().await;
        assert!(names(&dest).is_empty());
        assert_eq!(std::fs::read_to_string(out.join("v.mp4")).unwrap(), "video");
        assert_eq!(names(&out), ["v.en.srt", "v.mp4"]);
        assert!(!tmp.path().join("moving.log").exists());
        let placed = place_download(&files, &dest, &uninterrupted(), &log)
            .await
            .unwrap();
        assert_eq!(placed.path, dest.join("v.mp4"));
        log.clear().await;

        // Chapter files, some moved: they go back, and so does their folder.
        let chapters = out.join("Talk");
        write_files(&chapters, &[("01.mp4", "one"), ("02.mp4", "two")]);
        let files = DownloadFiles {
            main: out.join("Talk.mp4"),
            chapters_dir: Some(chapters.clone()),
            sidecars: Vec::new(),
            save_as: None,
        };
        place_download(&files, &dest, &uninterrupted(), &log)
            .await
            .unwrap();
        std::fs::rename(dest.join("Talk").join("02.mp4"), chapters.join("02.mp4")).unwrap();
        log.undo().await;
        assert_eq!(names(&chapters), ["01.mp4", "02.mp4"]);
        assert_eq!(names(&dest), ["v.en.srt", "v.mp4"]);

        // Cut short before the file moved: the empty file holding its name and
        // a part copy go, a file of the user's stays, and a torn last line is
        // skipped.
        write_files(&out, &[("w.mp4", "video")]);
        let (held, part) = (dest.join("w.mp4"), dest.join(".syphra-0123456789ab.part"));
        reserve(&held).await.unwrap();
        log.note(Step::Placeholder(held.clone())).await;
        log.note(Step::Moved(out.join("w.mp4"), held.clone())).await;
        std::fs::write(&part, "vid").unwrap();
        log.note(Step::Scratch(part)).await;
        log.note(Step::Placeholder(dest.join("v.mp4"))).await;
        let mut torn = std::fs::OpenOptions::new()
            .append(true)
            .open(tmp.path().join("moving.log"))
            .unwrap();
        std::io::Write::write_all(&mut torn, b"{\"moved\":[\"").unwrap();
        drop(torn);
        log.undo().await;
        assert_eq!(names(&dest), ["v.en.srt", "v.mp4"]);
        assert_eq!(std::fs::read_to_string(out.join("w.mp4")).unwrap(), "video");

        // A copy onto another drive, cut short just before its source was
        // deleted: the copy goes, the source stays, and the name is free again.
        let copied = dest.join("w.mp4");
        reserve(&copied).await.unwrap();
        log.note(Step::Placeholder(copied.clone())).await;
        log.note(Step::Moved(out.join("w.mp4"), copied.clone()))
            .await;
        std::fs::write(&copied, "video").unwrap();
        log.undo().await;
        assert_eq!(names(&dest), ["v.en.srt", "v.mp4"]);
        assert_eq!(std::fs::read_to_string(out.join("w.mp4")).unwrap(), "video");
        // A file unlike the source isn't that copy, and stays.
        std::fs::write(&copied, "vid").unwrap();
        log.note(Step::Moved(out.join("w.mp4"), copied.clone()))
            .await;
        log.undo().await;
        assert_eq!(std::fs::read_to_string(&copied).unwrap(), "vid");
        assert_eq!(std::fs::read_to_string(out.join("w.mp4")).unwrap(), "video");
    }

    #[tokio::test]
    async fn a_part_copy_left_among_chapters_is_no_chapter() {
        let tmp = tempfile::tempdir().unwrap();
        write_files(
            tmp.path(),
            &[("01.mp4", "one"), (".syphra-0123456789ab.part", "on")],
        );
        assert_eq!(
            files_in(tmp.path()).await.unwrap(),
            [tmp.path().join("01.mp4")]
        );
    }

    #[test]
    fn space_in_existing_missing_and_impossible_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let here = folder_space(tmp.path(), tmp.path());
        assert!(here.reachable);
        assert!(here.free.is_some_and(|f| f > 0.0), "{here:?}");
        // Downloads are put together on the same drive: nothing more to measure.
        assert_eq!(here.scratch_free, None);

        // A folder not made yet is measured where it would be made, and not made.
        let missing = tmp.path().join("not").join("yet");
        let later = folder_space(&missing, &tmp.path().join("jobs"));
        assert!(later.reachable && later.free.is_some_and(|f| f > 0.0));
        assert_eq!(later.scratch_free, None);
        assert!(!missing.exists());

        // A file in the way, or no full path: it can't be made.
        let file = tmp.path().join("file.txt");
        std::fs::write(&file, b"x").unwrap();
        let none = FolderSpace {
            reachable: false,
            free: None,
            scratch_free: None,
        };
        assert_eq!(folder_space(&file, tmp.path()), none);
        assert_eq!(folder_space(&file.join("sub"), tmp.path()), none);
        assert_eq!(folder_space(Path::new("relative/folder"), tmp.path()), none);
    }

    #[test]
    fn a_recording_place_is_tried_before_recording() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("Videos").join("Streams");
        let place = recording_place(&folder, tmp.path());
        assert!(place.writable);
        // Made, as the recording would make it, and the file tried there is gone.
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        assert_eq!(place.drive, DriveKind::Fixed);
        assert!(place.free.is_some() && place.scratch_free.is_some());
        assert!(place.same_drive);
        // A folder that can't be made: a file is in the way.
        let file = tmp.path().join("file.txt");
        std::fs::write(&file, b"x").unwrap();
        let blocked = recording_place(&file.join("sub"), tmp.path());
        assert!(!blocked.writable);
        assert_eq!(blocked.free, None);
        assert!(!recording_place(Path::new("relative/folder"), tmp.path()).writable);
    }

    #[cfg(windows)]
    #[test]
    fn space_on_a_drive_that_is_not_there() {
        let Some(letter) = ('D'..='Z')
            .rev()
            .find(|l| !Path::new(&format!("{l}:\\")).exists())
        else {
            return; // every drive letter is in use
        };
        let folder = format!("{letter}:\\Downloads\\Syphra");
        let space = folder_space(Path::new(&folder), &std::env::temp_dir());
        assert!(!space.reachable, "{folder}");
        assert_eq!((space.free, space.scratch_free), (None, None));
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
