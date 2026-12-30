//! How much room a download folder has, and what kind of drive it is on.

use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;

use super::random_id;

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
}
