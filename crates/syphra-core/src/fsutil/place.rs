//! Moving a finished download into its folder, never overwriting anything.

use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use super::{
    Interrupt,
    copy::{SCRATCH_PREFIX, copy_into_place, is_cross_device},
    journal::{MoveLog, Step},
    names::{MAX_NUMBERED, name_of, numbered, saved_name, split_stem},
    scan::{Sidecar, SidecarKind},
    stopped, uninterrupted,
};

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
    let (targets, n) = reserve_group(dest_dir, &saved_name(stem), &rests, log).await?;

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
    log: &MoveLog,
) -> io::Result<(Vec<PathBuf>, u32)> {
    for n in 0..MAX_NUMBERED {
        let targets: Vec<PathBuf> = rests
            .iter()
            .map(|rest| dest_dir.join(numbered(stem, n, rest)))
            .collect();
        if reserve_all(&targets, log).await? {
            return Ok((targets, n));
        }
    }
    Err(io::Error::other(
        "no free file name in the destination folder",
    ))
}

/// Reserve every path with an empty placeholder ([`reserve_noted`]). If one is
/// taken, the ones made so far are removed again and `false` is returned.
async fn reserve_all(paths: &[PathBuf], log: &MoveLog) -> io::Result<bool> {
    for (i, path) in paths.iter().enumerate() {
        if let Err(e) = reserve_noted(path, log).await {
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
pub(super) async fn reserve(path: &Path) -> io::Result<()> {
    tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .await
        .map(drop)
}

/// [`reserve`] `path`, written down in `log` first: a crash between the two
/// can't leave a placeholder nothing knows of.
async fn reserve_noted(path: &Path, log: &MoveLog) -> io::Result<()> {
    noted_unless_taken(path, Step::Placeholder(path.to_owned()), log, || {
        reserve(path)
    })
    .await
}

/// Make `path` (`make`), with `step` written down first. A name plainly taken
/// is skipped unwritten; one that another program takes in between is written
/// down as such, so what it has there is never taken for the move's.
async fn noted_unless_taken<F: Future<Output = io::Result<()>>>(
    path: &Path,
    step: Step,
    log: &MoveLog,
    make: impl FnOnce() -> F,
) -> io::Result<()> {
    if tokio::fs::symlink_metadata(path).await.is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    log.note(step).await;
    let made = make().await;
    if made
        .as_ref()
        .is_err_and(|e| e.kind() == io::ErrorKind::AlreadyExists)
    {
        log.note(Step::Taken(path.to_owned())).await;
    }
    made
}

/// Move `src` to `dst`, which must be free.
async fn move_to_free(
    src: &Path,
    dst: &Path,
    interrupt: &Interrupt,
    log: &MoveLog,
) -> io::Result<()> {
    reserve_noted(dst, log).await?;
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
    let (folder, n) = create_free_dir(dest_dir, &saved_name(&name_of(chapters_dir)?), log).await?;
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
/// that is taken, written down in `log` first. Returns it and the number used.
async fn create_free_dir(dest_dir: &Path, name: &str, log: &MoveLog) -> io::Result<(PathBuf, u32)> {
    for n in 0..MAX_NUMBERED {
        let dir = dest_dir.join(numbered(name, n, ""));
        let made = noted_unless_taken(&dir, Step::Folder(dir.clone()), log, || {
            tokio::fs::create_dir(&dir)
        })
        .await;
        match made {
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

pub(super) async fn place(
    src: &Path,
    dst: &Path,
    interrupt: &Interrupt,
    log: &MoveLog,
) -> io::Result<()> {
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::fsutil::{
        find_folder_with_files, find_sidecars,
        testing::{names, write_files},
    };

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
}
