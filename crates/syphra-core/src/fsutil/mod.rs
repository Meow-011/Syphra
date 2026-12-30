//! Files on disk: moving finished downloads into place (`place`, onto another
//! drive `copy`, written down as it goes `journal`), the names they are saved
//! under (`names`), finding a download's files (`scan`), renames and deletes
//! that wait out brief locks (`retry`), and how much room a download folder
//! has (`space`).

use std::{io, sync::Arc};

mod copy;
mod journal;
mod names;
mod place;
mod retry;
mod scan;
mod space;

pub use journal::MoveLog;
pub use names::folder_name;
pub use place::{DownloadFiles, Placed, place_download};
pub use retry::{remove_dir_all_retry, rename_retry, sweep_job_dirs};
pub use scan::{
    Sidecar, SidecarKind, find_folder_with_files, find_largest_file, find_sidecars, is_media_file,
};
pub use space::{DriveKind, FolderSpace, RecordingPlace, folder_space, recording_place};

/// `len` random lowercase hex characters (at most 32), for the names of scratch
/// folders and files and other short handles.
pub fn random_id(len: usize) -> String {
    let mut id = uuid::Uuid::new_v4().simple().to_string();
    id.truncate(len);
    id
}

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

/// Files for the tests of these modules.
#[cfg(test)]
mod testing {
    use std::path::Path;

    /// Make `dir` with these files in it (name, contents).
    pub(super) fn write_files(dir: &Path, files: &[(&str, &str)]) {
        std::fs::create_dir_all(dir).unwrap();
        for (name, body) in files {
            std::fs::write(dir.join(name), body).unwrap();
        }
    }

    /// The names in `dir`, sorted.
    pub(super) fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}
