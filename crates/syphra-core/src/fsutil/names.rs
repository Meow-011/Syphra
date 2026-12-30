//! The names files and folders are saved under: numbered when taken, never
//! hidden, never one Windows keeps for a device.

use std::{borrow::Cow, io, path::Path};

/// A file name split at its last dot: `a.b.mp4` → (`a.b`, `.mp4`). A leading dot
/// doesn't count (`.hidden` has no extension).
pub(super) fn split_stem(file_name: &str) -> (&str, &str) {
    match file_name.rfind('.') {
        Some(i) if i > 0 => file_name.split_at(i),
        _ => (file_name, ""),
    }
}

/// `{stem}{rest}` for `n == 0`, otherwise `{stem} (n){rest}`.
pub(super) fn numbered(stem: &str, n: u32, rest: &str) -> String {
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
pub(super) fn saved_name(name: &str) -> Cow<'_, str> {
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
pub(super) const MAX_NUMBERED: u32 = 10_000;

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

pub(super) fn name_of(path: &Path) -> io::Result<String> {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the path has no file name"))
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
}
