//! The record of a move into a download folder, written down step by step,
//! for a move cut short to be taken back.

use std::{
    collections::HashSet,
    io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;

use super::{place::place, retry::remove_file_retry, uninterrupted};

/// The steps a move into a download folder takes, written down in the job's
/// folder as they are taken. A move cut short by a crash or a power cut, or by
/// its drive going away, leaves empty files holding names, a part copy, or some
/// chapter files moved and some not: the next try takes all of that back first
/// ([`MoveLog::undo`]), then moves the download again, under the names it would
/// have had.
#[derive(Debug, Clone, Default)]
pub struct MoveLog {
    /// None: nothing is written down (a move that needs no taking back).
    path: Option<PathBuf>,
}

/// One step of a move, as [`MoveLog`] writes it down: each before it is taken.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Step {
    /// An empty file made to hold a name, until the file moved in replaces it.
    Placeholder(PathBuf),
    /// A copy onto another drive, made under a scratch name first.
    Scratch(PathBuf),
    /// A folder made for chapter files.
    Folder(PathBuf),
    /// A file moved, or about to be, from the first path to the second.
    Moved(PathBuf, PathBuf),
    /// The move ended, but its log couldn't be deleted: the steps before this
    /// are never taken back.
    Ended,
    /// The placeholder or folder just written down for this path wasn't made:
    /// another program took the name first, and what is there isn't the move's.
    Taken(PathBuf),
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
    pub(super) async fn note(&self, step: Step) {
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
    /// file holding a name, a scratch copy (but one that is all there is of its
    /// file, which goes back too), and a whole copy whose source is still there.
    ///
    /// False if part of the move is left where it was: on a drive that is gone
    /// (pulled out, or a network share that went offline), or a file that
    /// couldn't be moved back or deleted. The steps are kept then, for the next
    /// try to take back.
    pub async fn undo(&self) -> bool {
        let Some(path) = &self.path else { return true };
        let Ok(text) = tokio::fs::read(path).await else {
            return true;
        };
        // A line the computer turned off in the middle of is skipped.
        let steps: Vec<Step> = text
            .split(|b| *b == b'\n')
            .filter_map(|line| serde_json::from_slice(line).ok())
            .collect();
        // Only what came after the last move that ended.
        let start = steps
            .iter()
            .rposition(|step| matches!(step, Step::Ended))
            .map_or(0, |i| i + 1);
        let steps = &steps[start..];
        if !steps.is_empty() {
            tracing::info!(
                steps = steps.len(),
                "taking back a move into the download folder that was cut short"
            );
        }
        let whole = uninterrupted();
        let made: Vec<&Path> = steps
            .iter()
            .filter_map(|step| match step {
                Step::Folder(folder) => Some(folder.as_path()),
                _ => None,
            })
            .collect();
        let mut left = false;
        let mut taken = HashSet::new();
        for (i, step) in steps.iter().enumerate().rev() {
            match step {
                Step::Taken(path) => {
                    taken.insert(path.as_path());
                }
                // Another program's: left as it is.
                Step::Placeholder(path) | Step::Folder(path) if taken.remove(path.as_path()) => {}
                Step::Moved(from, to) => {
                    if !to.exists() {
                        left |= out_of_reach(to, &made);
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
                    // Still the empty file holding the name: the download never
                    // got there, and that file is no download.
                    if !has_content(to).await {
                        continue;
                    }
                    if let Err(e) = place(to, from, &whole, &MoveLog::off()).await {
                        tracing::warn!(file = %to.display(), error = %e, "could not move a file back; it stays where it was moved");
                        left = true;
                    }
                }
                Step::Placeholder(path) => {
                    if tokio::fs::metadata(path)
                        .await
                        .is_ok_and(|m| m.is_file() && m.len() == 0)
                    {
                        left |= remove_file_retry(path).await.is_err();
                    } else {
                        left |= out_of_reach(path, &made);
                    }
                }
                Step::Scratch(path) => match lost_rename(path, &steps[..i]).await {
                    Some(from) => {
                        if let Err(e) = place(path, from, &whole, &MoveLog::off()).await {
                            tracing::warn!(file = %path.display(), error = %e, "could not move a copy back; it stays where it was made");
                            left = true;
                        }
                    }
                    None => {
                        let removed = remove_file_retry(path).await;
                        left |= removed.is_err() || out_of_reach(path, &made);
                    }
                },
                // Only when nothing is left in it.
                Step::Folder(path) => {
                    let _ = tokio::fs::remove_dir(path).await;
                    left |= out_of_reach(path, &made);
                }
                Step::Ended => {}
            }
        }
        if left {
            tracing::warn!(
                "part of the move can't be taken back now; its record is kept for the next try"
            );
        } else {
            self.clear().await;
        }
        !left
    }

    /// Forget the steps written down: the move ended, done or taken back. A log
    /// that can't be deleted is marked as ended instead: taken back later, its
    /// steps would move a saved download out of its folder again.
    pub async fn clear(&self) {
        let Some(path) = &self.path else { return };
        if let Err(e) = remove_file_retry(path).await {
            tracing::warn!(error = %e, "could not delete the record of a move; marking it as ended");
            self.note(Step::Ended).await;
        }
    }
}

/// Where the file `scratch` is a copy of was, if the copy is all there is of it:
/// whole, its source deleted, and its place still the empty file holding the
/// name. The power went before the copy's rename reached the disk. The file
/// is the one moved last in `before`, the steps written down before the copy.
async fn lost_rename<'a>(scratch: &Path, before: &'a [Step]) -> Option<&'a Path> {
    let (from, to) = before.iter().rev().find_map(|step| match step {
        Step::Moved(from, to) => Some((from, to)),
        _ => None,
    })?;
    let lost = !from.exists() && !has_content(to).await && has_content(scratch).await;
    lost.then_some(from.as_path())
}

/// `path` isn't there because its folder isn't: on a drive that is gone, or in a
/// folder deleted since. What the move left there can't be taken back now. A
/// folder in `made`, one the move made itself, doesn't count: it went with
/// what was in it, taken back.
fn out_of_reach(path: &Path, made: &[&Path]) -> bool {
    path.parent()
        .is_some_and(|folder| !made.contains(&folder) && !folder.exists())
}

/// A file with something in it.
async fn has_content(path: &Path) -> bool {
    tokio::fs::metadata(path)
        .await
        .is_ok_and(|m| m.is_file() && m.len() > 0)
}

/// Both are files of the same size.
async fn same_size(a: &Path, b: &Path) -> bool {
    match (tokio::fs::metadata(a).await, tokio::fs::metadata(b).await) {
        (Ok(a), Ok(b)) => a.is_file() && b.is_file() && a.len() == b.len(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::{
        DownloadFiles, find_sidecars,
        place::reserve,
        place_download,
        testing::{names, write_files},
    };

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

    fn one_file(main: PathBuf) -> DownloadFiles {
        DownloadFiles {
            main,
            chapters_dir: None,
            sidecars: Vec::new(),
            save_as: None,
        }
    }

    #[tokio::test]
    async fn a_move_that_ended_is_never_taken_back() {
        let tmp = tempfile::tempdir().unwrap();
        let (dest, out) = (tmp.path().join("dest"), tmp.path().join("out"));
        let log = MoveLog::at(tmp.path().join("moving.log"));
        write_files(&out, &[("v.mp4", "video")]);
        place_download(&one_file(out.join("v.mp4")), &dest, &uninterrupted(), &log)
            .await
            .unwrap();
        // Its log outlived it, marked as ended: a later try (a recording going
        // on after saving its earlier part) leaves the saved file in its folder.
        log.note(Step::Ended).await;
        log.undo().await;
        assert_eq!(names(&dest), ["v.mp4"]);
        assert!(names(&out).is_empty());

        // A move after it is still taken back when cut short.
        write_files(&out, &[("w.mp4", "other")]);
        place_download(&one_file(out.join("w.mp4")), &dest, &uninterrupted(), &log)
            .await
            .unwrap();
        log.note(Step::Ended).await;
        write_files(&out, &[("x.mp4", "third")]);
        place_download(&one_file(out.join("x.mp4")), &dest, &uninterrupted(), &log)
            .await
            .unwrap();
        log.undo().await;
        assert_eq!(names(&dest), ["v.mp4", "w.mp4"]);
        assert_eq!(names(&out), ["x.mp4"]);
    }

    #[tokio::test]
    async fn a_whole_copy_whose_new_name_was_lost_goes_back() {
        let tmp = tempfile::tempdir().unwrap();
        let (dest, out) = (tmp.path().join("dest"), tmp.path().join("out"));
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        let log = MoveLog::at(tmp.path().join("moving.log"));
        // A copy onto another drive, whole and its source deleted, but the
        // power went before its rename reached the disk: the empty file holding
        // the name is all that shows, the copy is under its scratch name.
        let (src, held) = (out.join("v.mp4"), dest.join("v.mp4"));
        let part = dest.join(".syphra-0123456789ab.part");
        reserve(&held).await.unwrap();
        log.note(Step::Placeholder(held.clone())).await;
        log.note(Step::Moved(src.clone(), held.clone())).await;
        log.note(Step::Scratch(part.clone())).await;
        std::fs::write(&part, "the whole video").unwrap();
        log.undo().await;
        assert_eq!(std::fs::read_to_string(&src).unwrap(), "the whole video");
        assert!(names(&dest).is_empty());

        // The copy is lost too: the empty file isn't taken for the download.
        let (src, held) = (out.join("w.mp4"), dest.join("w.mp4"));
        reserve(&held).await.unwrap();
        log.note(Step::Placeholder(held.clone())).await;
        log.note(Step::Moved(src.clone(), held.clone())).await;
        log.undo().await;
        assert!(!src.exists());
        assert!(names(&dest).is_empty());
        assert_eq!(names(&out), ["v.mp4"]);
    }

    #[tokio::test]
    async fn a_move_onto_a_drive_that_went_away_is_taken_back_once_it_is_back() {
        let tmp = tempfile::tempdir().unwrap();
        let (drive, away) = (tmp.path().join("usb"), tmp.path().join("usb-away"));
        let (dest, out) = (drive.join("Videos"), tmp.path().join("out"));
        let path = tmp.path().join("moving.log");
        let log = MoveLog::at(path.clone());
        // Cut short during the copy, its source still there: the empty file
        // holding the name and the scratch copy are on the drive, pulled out.
        write_files(&out, &[("v.mp4", "video")]);
        std::fs::create_dir_all(&dest).unwrap();
        let (held, part) = (dest.join("v.mp4"), dest.join(".syphra-0123456789ab.part"));
        reserve(&held).await.unwrap();
        log.note(Step::Placeholder(held.clone())).await;
        log.note(Step::Moved(out.join("v.mp4"), held.clone())).await;
        log.note(Step::Scratch(part.clone())).await;
        std::fs::write(&part, "vid").unwrap();
        std::fs::rename(&drive, &away).unwrap();
        assert!(!log.undo().await);
        assert!(path.exists(), "kept for when the drive is back");
        // Back: taken back, and the move saves under the name it would have had.
        std::fs::rename(&away, &drive).unwrap();
        assert!(log.undo().await);
        assert!(names(&dest).is_empty());
        assert!(!path.exists());
        let placed = place_download(&one_file(out.join("v.mp4")), &dest, &uninterrupted(), &log)
            .await
            .unwrap();
        assert_eq!(placed.path, dest.join("v.mp4"));

        // Moved whole, and the drive went before the move was forgotten: the
        // file comes back once the drive does.
        std::fs::rename(&drive, &away).unwrap();
        assert!(!log.undo().await);
        assert!(names(&out).is_empty());
        std::fs::rename(&away, &drive).unwrap();
        assert!(log.undo().await);
        assert_eq!(std::fs::read_to_string(out.join("v.mp4")).unwrap(), "video");
        assert!(names(&dest).is_empty());
    }

    #[tokio::test]
    async fn what_has_a_name_the_move_wanted_is_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let (dest, out) = (tmp.path().join("dest"), tmp.path().join("out"));
        let log = MoveLog::at(tmp.path().join("moving.log"));
        // An empty file and an empty folder of the user's, with the names the
        // downloads would have had.
        std::fs::create_dir_all(dest.join("Talk")).unwrap();
        std::fs::write(dest.join("v.mp4"), b"").unwrap();
        write_files(&out, &[("v.mp4", "video")]);
        place_download(&one_file(out.join("v.mp4")), &dest, &uninterrupted(), &log)
            .await
            .unwrap();
        let chapters = out.join("Talk");
        write_files(&chapters, &[("01.mp4", "one")]);
        let files = DownloadFiles {
            main: out.join("Talk.mp4"),
            chapters_dir: Some(chapters),
            sidecars: Vec::new(),
            save_as: None,
        };
        place_download(&files, &dest, &uninterrupted(), &log)
            .await
            .unwrap();
        assert_eq!(names(&dest), ["Talk", "Talk (1)", "v (1).mp4", "v.mp4"]);
        // Cut short: what the moves made goes, what the user had stays.
        log.undo().await;
        assert_eq!(names(&dest), ["Talk", "v.mp4"]);
        assert_eq!(names(&out), ["Talk", "v.mp4"]);

        // Taken by another program between the look and the making: written
        // down as such, what it has there stays, however empty.
        let (file, folder) = (dest.join("w.mp4"), dest.join("Show"));
        log.note(Step::Placeholder(file.clone())).await;
        std::fs::write(&file, b"").unwrap();
        log.note(Step::Taken(file.clone())).await;
        log.note(Step::Folder(folder.clone())).await;
        std::fs::create_dir(&folder).unwrap();
        log.note(Step::Taken(folder.clone())).await;
        assert!(log.undo().await);
        assert!(file.is_file() && folder.is_dir());
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_log_that_cant_be_deleted_is_marked_as_ended() {
        use std::os::windows::fs::OpenOptionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let (dest, out) = (tmp.path().join("dest"), tmp.path().join("out"));
        let path = tmp.path().join("moving.log");
        let log = MoveLog::at(path.clone());
        write_files(&out, &[("v.mp4", "video")]);
        place_download(&one_file(out.join("v.mp4")), &dest, &uninterrupted(), &log)
            .await
            .unwrap();
        // Held by a scanner that lets it be read and written, not deleted.
        const SHARE_READ_WRITE: u32 = 0x1 | 0x2;
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(SHARE_READ_WRITE)
            .open(&path)
            .unwrap();
        log.clear().await;
        assert!(path.exists());
        drop(held);
        log.undo().await;
        assert_eq!(names(&dest), ["v.mp4"]);
        assert!(!path.exists(), "deleted once it can be");
    }
}
