//! A finished download kept in its job folder, listed in `kept.json`, until it
//! is moved into the destination folder: the list, and the moves that save it.

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{
    CompletedInfo, JobOutcome, StopReason, StopSignal, end_run, move_log,
    recording::{as_saved_recording, recording_left_behind},
};
use crate::{
    error::{ErrorCode, SyphraError},
    fsutil,
    store::SavedFiles,
    ytdlp::progress::{ProgressSnapshot, ProgressTracker},
};

/// In a job's folder: the files of a finished download, until they are moved
/// into the destination folder ([`KeptFiles`]).
const KEPT_LIST: &str = "kept.json";

/// The job's folder holds a finished download that wasn't moved into its folder
/// yet: its next run moves it ([`save_kept_download`]) instead of downloading.
pub fn has_kept_download(jobs_root: &Path, job_id: &str) -> bool {
    jobs_root.join(job_id).join(KEPT_LIST).is_file()
}

/// Where a kept download is (its folder of chapter files, or its file), to show
/// it in the file manager.
pub fn kept_download_path(jobs_root: &Path, job_id: &str) -> Option<PathBuf> {
    let job_dir = jobs_root.join(job_id);
    let (files, _) = KeptFiles::from_list(&job_dir, std::fs::read(job_dir.join(KEPT_LIST)))?;
    Some(
        files
            .chapters_dir
            .filter(|d| d.is_dir())
            .unwrap_or(files.main),
    )
}

/// Move a kept download into `dest_dir`: what a run made but couldn't move (the
/// drive was full or gone), or didn't get to (Syphra stopped meanwhile). Nothing
/// is downloaded again, and a cancel keeps the download.
pub async fn save_kept_download(
    jobs_root: &Path,
    job_id: &str,
    dest_dir: &Path,
    stop: StopSignal,
    emit: &(dyn Fn(ProgressSnapshot) + Send + Sync),
) -> JobOutcome {
    let job_dir = jobs_root.join(job_id);
    let log = move_log(&job_dir);
    // A move cut short is taken back first, so the files are all where listed.
    let taken_back = log.undo().await;
    let mut tracker = ProgressTracker::new();
    tracker.set_finalizing();
    emit(tracker.snapshot());
    let outcome = match KeptFiles::read(&job_dir).await {
        Some((files, height)) => {
            tracing::info!(job = job_id, "saving the download kept in the job folder");
            kept_when_cancelled(place_files(&files, dest_dir, height, &stop, &log).await)
        }
        // Moved by a try cut short, maybe whole, onto a drive that is gone now.
        None if !taken_back => JobOutcome::Failed(SyphraError::new(
            ErrorCode::NotSaved,
            "the download was being moved into a folder that can't be reached now: connect its drive, then choose Save again",
        )),
        None => JobOutcome::Failed(SyphraError::new(
            ErrorCode::FileSystem,
            "the download kept to be saved is gone: download it again",
        )),
    };
    end_run(job_id, &job_dir, &outcome).await;
    outcome
}

/// A live recording that starts over (Syphra was closed without saving it, or
/// the computer turned off) first saves what its earlier run recorded, as a
/// file of its own, before FFmpeg writes over it. This comes before anything
/// that could end the run, so nothing ends it with that recording deleted.
///
/// None when there was nothing to save, or it was saved: the recording goes
/// on. Else how the job ends instead: with the earlier recording kept for its
/// next run to move (it couldn't be moved, or the job was paused or cancelled
/// while it was), or saved (the recording was asked to finish meanwhile).
pub async fn save_earlier_recording(
    jobs_root: &Path,
    job_id: &str,
    dest_dir: &Path,
    stop: &StopSignal,
    emit: &(dyn Fn(ProgressSnapshot) + Send + Sync),
) -> Option<JobOutcome> {
    let job_dir = jobs_root.join(job_id);
    let log = move_log(&job_dir);
    log.undo().await;
    let found = recording_left_behind(&[&job_dir.join("tmp"), &job_dir.join("out")])?;
    tracing::info!(job = job_id, file = %found.display(), "saving what the recording's earlier run recorded");
    let mut tracker = ProgressTracker::new();
    tracker.set_finalizing();
    emit(tracker.snapshot());
    let outcome = kept_when_cancelled(save_as_is(&job_dir, found, dest_dir, stop).await);
    match &outcome {
        JobOutcome::Completed(info) => {
            tracing::info!(job = job_id, file = %info.file_path, "saved what the recording's earlier run recorded");
            // The recording goes on: its own files are listed when it ends.
            KeptFiles::forget(&job_dir).await;
            if stop.reason() != Some(StopReason::Finish) {
                return None;
            }
        }
        // Found again by the next run, which then goes on recording: listed,
        // it would only be moved, and the job end there.
        JobOutcome::Paused => KeptFiles::forget(&job_dir).await,
        _ => {}
    }
    end_run(job_id, &job_dir, &outcome).await;
    Some(outcome)
}

/// How a job ends that was cancelled while it held a finished download not
/// moved into its folder yet: that is kept, to save again. Only removing the
/// job deletes it.
pub fn cancelled_with_download_kept() -> SyphraError {
    SyphraError::new(
        ErrorCode::NotSaved,
        "cancelled before the download was moved into its folder; the file is kept",
    )
}

/// A cancel stops a move of what an earlier run made, and the job ends, but
/// what it was moving stays (see [`cancelled_with_download_kept`]).
fn kept_when_cancelled(outcome: JobOutcome) -> JobOutcome {
    match outcome {
        JobOutcome::Cancelled => JobOutcome::Failed(cancelled_with_download_kept()),
        other => other,
    }
}

/// A finished download's files, listed in its job folder before they are moved
/// into place: if the move fails, or Syphra stops during it, the job's next run
/// moves them instead of downloading again. Paths are inside the job folder.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeptFiles {
    main: PathBuf,
    chapters_dir: Option<PathBuf>,
    #[serde(default)]
    subtitles: Vec<PathBuf>,
    #[serde(default)]
    thumbnails: Vec<PathBuf>,
    height: Option<u32>,
    /// The name the main file is saved under, when not its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    save_as: Option<String>,
}

impl KeptFiles {
    /// The list for `files`, if every one is inside `job_dir`.
    fn new(files: &fsutil::DownloadFiles, height: Option<u32>, job_dir: &Path) -> Option<Self> {
        let inside = |p: &Path| p.strip_prefix(job_dir).ok().map(Path::to_path_buf);
        let mut kept = Self {
            main: inside(&files.main)?,
            chapters_dir: match &files.chapters_dir {
                Some(dir) => Some(inside(dir)?),
                None => None,
            },
            subtitles: Vec::new(),
            thumbnails: Vec::new(),
            height,
            save_as: files.save_as.clone(),
        };
        for sidecar in &files.sidecars {
            let path = inside(&sidecar.path)?;
            match sidecar.kind {
                fsutil::SidecarKind::Subtitle => kept.subtitles.push(path),
                fsutil::SidecarKind::Thumbnail => kept.thumbnails.push(path),
            }
        }
        Some(kept)
    }

    /// The files listed, if the download is still there. Only paths inside
    /// `job_dir` are taken.
    fn files(self, job_dir: &Path) -> Option<(fsutil::DownloadFiles, Option<u32>)> {
        let inside = |p: &Path| {
            let plain = p.components().all(|c| matches!(c, Component::Normal(_)));
            (plain && !p.as_os_str().is_empty()).then(|| job_dir.join(p))
        };
        let main = inside(&self.main)?;
        let chapters_dir = match &self.chapters_dir {
            Some(dir) => Some(inside(dir)?),
            None => None,
        };
        let subtitles = self
            .subtitles
            .iter()
            .map(|p| (p, fsutil::SidecarKind::Subtitle));
        let thumbnails = self
            .thumbnails
            .iter()
            .map(|p| (p, fsutil::SidecarKind::Thumbnail));
        let sidecars = subtitles
            .chain(thumbnails)
            .filter_map(|(p, kind)| {
                Some(fsutil::Sidecar {
                    path: inside(p)?,
                    kind,
                })
            })
            .filter(|s| s.path.is_file())
            .collect();
        // An empty file is no download: the name a move held for it, say.
        let main_there = std::fs::metadata(&main).is_ok_and(|m| m.is_file() && m.len() > 0);
        let there = main_there || chapters_dir.as_ref().is_some_and(|d| d.is_dir());
        there.then_some((
            fsutil::DownloadFiles {
                main,
                chapters_dir,
                sidecars,
                save_as: self.save_as,
            },
            self.height,
        ))
    }

    /// List `files` in `job_dir`. Best effort: the move is tried either way.
    async fn write(job_dir: &Path, files: &fsutil::DownloadFiles, height: Option<u32>) {
        use tokio::io::AsyncWriteExt;
        let Some(kept) = Self::new(files, height, job_dir) else {
            tracing::warn!("the download isn't inside its job folder; not listing it");
            return;
        };
        let written = async {
            let json = serde_json::to_vec(&kept).map_err(std::io::Error::other)?;
            // Whole or not at all, and on the disk before it takes the name: a
            // torn list, or an empty one left by a power cut, would lose the
            // download.
            let scratch = job_dir.join(format!("{KEPT_LIST}.part"));
            let mut file = tokio::fs::File::create(&scratch).await?;
            file.write_all(&json).await?;
            file.sync_all().await?;
            drop(file);
            fsutil::rename_retry(&scratch, &job_dir.join(KEPT_LIST)).await
        }
        .await;
        if let Err(e) = written {
            tracing::warn!(error = %e, "could not list the download's files");
        }
    }

    async fn read(job_dir: &Path) -> Option<(fsutil::DownloadFiles, Option<u32>)> {
        Self::from_list(job_dir, tokio::fs::read(job_dir.join(KEPT_LIST)).await)
    }

    /// The files the list `text` names, if the download is still there. A list
    /// that can't be read (the computer turned off as it was written) is made up
    /// from what the job folder holds instead.
    fn from_list(
        job_dir: &Path,
        text: std::io::Result<Vec<u8>>,
    ) -> Option<(fsutil::DownloadFiles, Option<u32>)> {
        let error = match text {
            Ok(text) => match serde_json::from_slice::<Self>(&text) {
                Ok(kept) => return kept.files(job_dir),
                Err(e) => e.to_string(),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(e) => e.to_string(),
        };
        tracing::warn!(%error, "the list of the kept download can't be read; looking for the download itself");
        Self::found(job_dir).map(|files| (files, None))
    }

    /// The download in `job_dir`, unlisted: the biggest media file in its `out`
    /// folder, with its chapter files, subtitles and thumbnail, else what a
    /// recording left behind.
    fn found(job_dir: &Path) -> Option<fsutil::DownloadFiles> {
        let out = job_dir.join("out");
        let finished = std::fs::read_dir(&out)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let path = entry.path();
                let meta = entry.metadata().ok()?;
                (meta.is_file() && meta.len() > 0 && fsutil::is_media_file(&path))
                    .then_some((meta.len(), path))
            })
            .max_by_key(|(len, _)| *len)
            .map(|(_, path)| path);
        if let Some(main) = finished {
            return Some(fsutil::DownloadFiles {
                chapters_dir: fsutil::find_folder_with_files(&out),
                sidecars: fsutil::find_sidecars(&main, true, true),
                main,
                save_as: None,
            });
        }
        let found = recording_left_behind(&[&job_dir.join("tmp"), &out])?;
        Some(fsutil::DownloadFiles {
            save_as: as_saved_recording(&found),
            main: found,
            chapters_dir: None,
            sidecars: Vec::new(),
        })
    }

    async fn forget(job_dir: &Path) {
        let _ = tokio::fs::remove_file(job_dir.join(KEPT_LIST)).await;
    }
}

/// Move a finished download into `dest_dir`. A pause or cancel stops a move onto
/// another drive, and the job ends as that stop says; any other failure keeps
/// the files, for the job's next run to move. The steps are written down in
/// `log` meanwhile, for a move a crash cuts short to be taken back.
async fn place_files(
    files: &fsutil::DownloadFiles,
    dest_dir: &Path,
    height: Option<u32>,
    stop: &StopSignal,
    log: &fsutil::MoveLog,
) -> JobOutcome {
    let placed = fsutil::place_download(files, dest_dir, &stop.saving_interrupt(), log).await;
    if placed.is_ok() {
        log.clear().await;
    } else {
        // Taken back by the move itself, as far as it could be: the rest when
        // it can (the drive was pulled out, say), by the next try.
        log.undo().await;
    }
    match placed {
        Ok(placed) => JobOutcome::Completed(CompletedInfo {
            file_name: placed
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            file_path: placed.path.display().to_string(),
            size_bytes: (placed.bytes > 0).then_some(placed.bytes as f64),
            saved: SavedFiles {
                renamed: placed.renamed,
                height,
                chapters: placed.chapters,
                subtitle_files: placed.subtitle_files,
                thumbnail_file: placed.thumbnail_file,
            },
        }),
        Err(_) if stop.stops_saving() => stop.outcome(),
        Err(e) => JobOutcome::Failed(SyphraError::new(
            ErrorCode::NotSaved,
            format!("could not move the download into the destination folder: {e}"),
        )),
    }
}

/// Move what was made into the destination folder, listing it in the job
/// folder first: if it can't be moved, or Syphra stops meanwhile, it is kept for
/// the job's next run to move.
pub(super) async fn keep_and_place(
    job_dir: &Path,
    files: &fsutil::DownloadFiles,
    height: Option<u32>,
    dest_dir: &Path,
    stop: &StopSignal,
) -> JobOutcome {
    KeptFiles::write(job_dir, files, height).await;
    place_files(files, dest_dir, height, stop, &move_log(job_dir)).await
}

/// Save `found`, a recording yt-dlp left behind without its last steps: the
/// `.part` FFmpeg was writing, saved under a name for what it holds (an HLS
/// stream is recorded as MPEG-TS, which every player reads: `.ts`), or the file
/// it had become. The cover and details may be missing from it. It is moved
/// straight into the destination folder under that name, so nothing but the
/// move can fail, and a move that fails keeps it.
pub(super) async fn save_as_is(
    job_dir: &Path,
    found: PathBuf,
    dest_dir: &Path,
    stop: &StopSignal,
) -> JobOutcome {
    let files = fsutil::DownloadFiles {
        save_as: as_saved_recording(&found),
        main: found,
        chapters_dir: None,
        sidecars: Vec::new(),
    };
    keep_and_place(job_dir, &files, None, dest_dir, stop).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_download_that_cant_be_moved_is_kept_and_saved_later() {
        let root = tempfile::tempdir().unwrap();
        let job_dir = root.path().join("job1");
        let out = job_dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("v.mp4"), b"video").unwrap();
        std::fs::write(out.join("v.en.srt"), b"subs").unwrap();
        let files = fsutil::DownloadFiles {
            main: out.join("v.mp4"),
            chapters_dir: None,
            sidecars: fsutil::find_sidecars(&out.join("v.mp4"), true, false),
            save_as: None,
        };
        KeptFiles::write(&job_dir, &files, Some(720)).await;
        assert!(has_kept_download(root.path(), "job1"));
        assert_eq!(
            kept_download_path(root.path(), "job1"),
            Some(out.join("v.mp4"))
        );
        let save = |dest: PathBuf| {
            let root = root.path().to_path_buf();
            async move { save_kept_download(&root, "job1", &dest, StopSignal::new(), &|_| {}).await }
        };

        // The folder can't be made (a file has its name): kept, to save again.
        let blocked = root.path().join("blocked");
        std::fs::write(&blocked, b"a file").unwrap();
        let outcome = save(blocked).await;
        assert!(
            matches!(&outcome, JobOutcome::Failed(e) if e.code == ErrorCode::NotSaved),
            "{outcome:?}"
        );
        assert!(outcome.keeps_files());
        assert!(out.join("v.mp4").is_file() && out.join("v.en.srt").is_file());

        // Saved: the job folder goes.
        let dest = root.path().join("dest");
        let outcome = save(dest.clone()).await;
        let JobOutcome::Completed(info) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(
            (info.saved.height, info.saved.subtitle_files),
            (Some(720), 1)
        );
        assert_eq!(std::fs::read(dest.join("v.mp4")).unwrap(), b"video");
        assert!(dest.join("v.en.srt").is_file());
        assert!(!job_dir.exists());

        // Nothing left to save: a plain failure, which keeps nothing.
        let outcome = save(dest).await;
        assert!(matches!(&outcome, JobOutcome::Failed(e) if e.code == ErrorCode::FileSystem));
        assert!(!outcome.keeps_files());
    }

    #[tokio::test]
    async fn a_move_cut_short_is_taken_back_and_saved_again() {
        let root = tempfile::tempdir().unwrap();
        let job_dir = root.path().join("job1");
        let out = job_dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("v.mp4"), b"video").unwrap();
        let files = fsutil::DownloadFiles {
            main: out.join("v.mp4"),
            chapters_dir: None,
            sidecars: Vec::new(),
            save_as: None,
        };
        KeptFiles::write(&job_dir, &files, None).await;
        // The computer turned off once the file was moved, before the job ended.
        let dest = root.path().join("dest");
        fsutil::place_download(&files, &dest, &fsutil::uninterrupted(), &move_log(&job_dir))
            .await
            .unwrap();
        let outcome =
            save_kept_download(root.path(), "job1", &dest, StopSignal::new(), &|_| {}).await;
        let JobOutcome::Completed(info) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(info.file_name, "v.mp4", "not numbered after itself");
        assert_eq!(std::fs::read(dest.join("v.mp4")).unwrap(), b"video");
        assert!(!job_dir.exists());
    }

    #[tokio::test]
    async fn cancelling_the_move_of_a_kept_download_keeps_it() {
        let root = tempfile::tempdir().unwrap();
        let job_dir = root.path().join("job1");
        let chapters = job_dir.join("out").join("Talk");
        std::fs::create_dir_all(&chapters).unwrap();
        std::fs::write(job_dir.join("out").join("Talk.mp4"), b"whole").unwrap();
        std::fs::write(chapters.join("01.mp4"), b"one").unwrap();
        std::fs::write(chapters.join("02.mp4"), b"two").unwrap();
        let files = fsutil::DownloadFiles {
            main: job_dir.join("out").join("Talk.mp4"),
            chapters_dir: Some(chapters.clone()),
            sidecars: Vec::new(),
            save_as: None,
        };
        KeptFiles::write(&job_dir, &files, None).await;
        // "Save again", cancelled: chapter files are moved one by one, and a
        // cancel stops them before the next (a file onto another drive, within
        // its copy).
        let stop = StopSignal::new();
        stop.stop(StopReason::Cancel);
        let dest = root.path().join("dest");
        let outcome = save_kept_download(root.path(), "job1", &dest, stop, &|_| {}).await;
        assert!(
            matches!(&outcome, JobOutcome::Failed(e) if e.code == ErrorCode::NotSaved),
            "{outcome:?}"
        );
        assert!(outcome.keeps_files());
        assert!(chapters.join("01.mp4").is_file() && chapters.join("02.mp4").is_file());
        assert!(has_kept_download(root.path(), "job1"));
        assert!(!dest.join("Talk").exists());
    }

    #[tokio::test]
    async fn a_kept_download_moved_onto_a_drive_that_went_away_waits_for_it() {
        let root = tempfile::tempdir().unwrap();
        let job_dir = root.path().join("job1");
        let out = job_dir.join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("v.mp4"), b"video").unwrap();
        let files = fsutil::DownloadFiles {
            main: out.join("v.mp4"),
            chapters_dir: None,
            sidecars: Vec::new(),
            save_as: None,
        };
        KeptFiles::write(&job_dir, &files, None).await;
        // Moved whole, then Syphra stopped before the job ended, and the drive
        // was pulled out before the next try: the download is on it, not gone.
        let (drive, away) = (root.path().join("usb"), root.path().join("usb-away"));
        let dest = drive.join("Videos");
        fsutil::place_download(&files, &dest, &fsutil::uninterrupted(), &move_log(&job_dir))
            .await
            .unwrap();
        std::fs::rename(&drive, &away).unwrap();
        let outcome =
            save_kept_download(root.path(), "job1", &dest, StopSignal::new(), &|_| {}).await;
        assert!(
            matches!(&outcome, JobOutcome::Failed(e) if e.code == ErrorCode::NotSaved),
            "{outcome:?}"
        );
        assert!(has_kept_download(root.path(), "job1"));

        // Back: saved, under its own name, and nothing is downloaded again.
        std::fs::rename(&away, &drive).unwrap();
        let outcome =
            save_kept_download(root.path(), "job1", &dest, StopSignal::new(), &|_| {}).await;
        let JobOutcome::Completed(info) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(info.file_name, "v.mp4");
        assert_eq!(std::fs::read(dest.join("v.mp4")).unwrap(), b"video");
        assert!(!job_dir.exists());
    }

    #[tokio::test]
    async fn an_empty_file_is_no_kept_download() {
        let root = tempfile::tempdir().unwrap();
        let out = root.path().join("job1").join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("v.mp4"), b"").unwrap();
        let files = fsutil::DownloadFiles {
            main: out.join("v.mp4"),
            chapters_dir: None,
            sidecars: Vec::new(),
            save_as: None,
        };
        KeptFiles::write(&root.path().join("job1"), &files, None).await;
        assert_eq!(kept_download_path(root.path(), "job1"), None);
        // Saved, it would be a download of nothing marked as done.
        let dest = root.path().join("dest");
        let outcome =
            save_kept_download(root.path(), "job1", &dest, StopSignal::new(), &|_| {}).await;
        assert!(
            matches!(&outcome, JobOutcome::Failed(e) if e.code == ErrorCode::FileSystem),
            "{outcome:?}"
        );
        assert!(!dest.join("v.mp4").exists());
    }

    #[tokio::test]
    async fn an_unreadable_list_still_finds_the_download() {
        let root = tempfile::tempdir().unwrap();
        let dest = root.path().join("dest");
        // A download, its list left empty by a power cut.
        let out = root.path().join("job1").join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("v.mp4"), b"video").unwrap();
        std::fs::write(out.join("v.en.srt"), b"subs").unwrap();
        std::fs::write(out.join("v.info.json"), b"{}").unwrap();
        std::fs::write(root.path().join("job1").join(KEPT_LIST), b"").unwrap();
        assert_eq!(
            kept_download_path(root.path(), "job1"),
            Some(out.join("v.mp4"))
        );
        let outcome =
            save_kept_download(root.path(), "job1", &dest, StopSignal::new(), &|_| {}).await;
        let JobOutcome::Completed(info) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(
            (info.file_name.as_str(), info.saved.subtitle_files),
            ("v.mp4", 1)
        );

        // A recording cut off, its list torn.
        let tmp = root.path().join("job2").join("tmp");
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("Live.mp4.part"), [0x47; 200]).unwrap();
        std::fs::write(root.path().join("job2").join(KEPT_LIST), b"{\"main\":\"tm").unwrap();
        let outcome =
            save_kept_download(root.path(), "job2", &dest, StopSignal::new(), &|_| {}).await;
        let JobOutcome::Completed(info) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(info.file_name, "Live.ts");
    }

    #[tokio::test]
    async fn an_earlier_recording_is_saved_before_the_recording_starts_over() {
        let root = tempfile::tempdir().unwrap();
        let tmp = root.path().join("job1").join("tmp");
        let write_part = || {
            std::fs::create_dir_all(&tmp).unwrap();
            std::fs::write(tmp.join("Live [x].mp4.part"), [0x47; 400]).unwrap();
        };
        let save = |dest: PathBuf, stop: StopSignal| {
            let root = root.path().to_path_buf();
            async move { save_earlier_recording(&root, "job1", &dest, &stop, &|_| {}).await }
        };
        let dest = root.path().join("dest");

        // Nothing recorded yet: the recording just starts.
        assert!(save(dest.clone(), StopSignal::new()).await.is_none());

        // Saved as what it holds, straight into the folder: the recording goes on.
        write_part();
        assert!(save(dest.clone(), StopSignal::new()).await.is_none());
        assert_eq!(
            std::fs::read(dest.join("Live [x].ts")).unwrap(),
            [0x47; 400]
        );
        assert!(!has_kept_download(root.path(), "job1"));
        assert!(!tmp.join("Live [x].mp4.part").exists());

        // It can't be moved: the job ends, keeping it to save again.
        write_part();
        let blocked = root.path().join("blocked");
        std::fs::write(&blocked, b"a file").unwrap();
        let outcome = save(blocked, StopSignal::new()).await;
        assert!(
            matches!(&outcome, Some(JobOutcome::Failed(e)) if e.code == ErrorCode::NotSaved),
            "{outcome:?}"
        );
        assert!(tmp.join("Live [x].mp4.part").is_file());
        assert!(has_kept_download(root.path(), "job1"));
        let outcome =
            save_kept_download(root.path(), "job1", &dest, StopSignal::new(), &|_| {}).await;
        let JobOutcome::Completed(info) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(info.file_name, "Live [x] (1).ts");

        // Asked to finish meanwhile: what was saved ends the job.
        write_part();
        let stop = StopSignal::new();
        stop.stop(StopReason::Finish);
        let outcome = save(dest.clone(), stop).await;
        assert!(
            matches!(outcome, Some(JobOutcome::Completed(_))),
            "{outcome:?}"
        );
        assert!(!root.path().join("job1").exists());
    }

    #[test]
    fn the_kept_list_names_only_files_inside_the_job_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let job_dir = tmp.path().join("job");
        std::fs::create_dir_all(job_dir.join("out")).unwrap();
        std::fs::write(job_dir.join("out").join("v.mp4"), b"x").unwrap();
        std::fs::write(tmp.path().join("v.mp4"), b"x").unwrap();
        let files = fsutil::DownloadFiles {
            main: job_dir.join("out").join("v.mp4"),
            chapters_dir: None,
            sidecars: Vec::new(),
            save_as: Some("v.ts".into()),
        };
        let kept = KeptFiles::new(&files, None, &job_dir).unwrap();
        assert_eq!(kept.main, Path::new("out").join("v.mp4"));
        assert_eq!(kept.files(&job_dir).unwrap().0, files);

        let elsewhere = fsutil::DownloadFiles {
            main: tmp.path().join("v.mp4"),
            ..files
        };
        assert!(KeptFiles::new(&elsewhere, None, &job_dir).is_none());
        // Older lists have no name to save under.
        let old: KeptFiles =
            serde_json::from_str(r#"{"main":"out/v.mp4","chaptersDir":null,"height":720}"#)
                .unwrap();
        assert_eq!(old.save_as, None);
        // A list naming a path outside the folder is refused.
        let sneaky = KeptFiles {
            main: Path::new("..").join("v.mp4"),
            chapters_dir: None,
            subtitles: Vec::new(),
            thumbnails: Vec::new(),
            height: None,
            save_as: None,
        };
        assert!(sneaky.files(&job_dir).is_none());
    }
}
