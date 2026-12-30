//! Finding a finished download's files: the file itself when yt-dlp didn't
//! say, the files named after it, and the folder of chapter files.

use std::path::{Path, PathBuf};

use super::names::{name_of, split_stem};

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::testing::write_files;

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
}
