//! Moving a file onto another drive: copied beside its place under a scratch
//! name, then renamed into it.

use std::{io, path::Path};

use super::{
    Interrupt,
    journal::{MoveLog, Step},
    random_id, rename_retry, stopped,
};

/// How the scratch copies of a move onto another drive are named: `.syphra-`,
/// a random id, `.part`.
pub(super) const SCRATCH_PREFIX: &str = ".syphra-";

/// Move `src` onto another volume: copy it beside `dst` under a scratch name,
/// flush it, then rename it over `dst`'s placeholder, flush that, and delete
/// the source. The file's own name never shows a partial copy, not even if
/// Syphra, or the computer, stops halfway; then the scratch copy, written down
/// in `log`, is deleted by the next try. A copy `interrupt` stops leaves nothing
/// but the placeholder.
pub(super) async fn copy_into_place(
    src: &Path,
    dst: &Path,
    interrupt: &Interrupt,
    log: &MoveLog,
) -> io::Result<()> {
    let part = dst.with_file_name(format!("{SCRATCH_PREFIX}{}.part", random_id(12)));
    // Written down before it's made, and its name is random: nothing else has
    // it.
    log.note(Step::Scratch(part.clone())).await;
    let out = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part)
        .await?
        .into_std()
        .await;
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
    // The new name reaches the disk before the source goes, on another drive:
    // a power cut could keep that deletion and lose the rename. Best effort, as
    // the copy's own flush is.
    let renamed = dst.to_owned();
    let flushed = tokio::task::spawn_blocking(move || flush_name(&renamed))
        .await
        .map_err(io::Error::other)
        .and_then(|flushed| flushed);
    if let Err(e) = flushed {
        tracing::warn!(error = %e, "could not flush the moved file's name");
    }
    let _ = tokio::fs::remove_file(src).await;
    Ok(())
}

/// Flush the rename that gave `path` its name: the file, which on Windows takes
/// its entry in the folder along, and on Linux and macOS the folder too.
fn flush_name(path: &Path) -> io::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)?
        .sync_all()?;
    #[cfg(unix)]
    if let Some(folder) = path.parent() {
        std::fs::File::open(folder)?.sync_all()?;
    }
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

pub(super) fn is_cross_device(e: &io::Error) -> bool {
    // ERROR_NOT_SAME_DEVICE on Windows, EXDEV on Linux/macOS.
    if cfg!(windows) {
        e.raw_os_error() == Some(17)
    } else {
        e.raw_os_error() == Some(18)
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::Arc, time::Duration};

    use super::*;
    use crate::fsutil::{place::reserve, testing::names, uninterrupted};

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
}
