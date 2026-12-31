//! User preferences, stored in the app database.

use std::path::Path;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{
    error::SyphraError,
    network::NetworkOptions,
    options::{DownloadOptions, DownloadPrefs, FileNameStyle},
};

/// Downloads allowed at the same time. More than three mostly invites YouTube's
/// rate limiting (bot checks) without finishing sooner. The UI's copy: the
/// parallel download choices in `GeneralPanel.svelte`.
pub const MAX_PARALLEL: u32 = 3;
/// Speed limits accepted, in KiB/s: 50 KiB/s up to about 1 GB/s. The UI's copy:
/// `MIN_LIMIT` and `MAX_LIMIT` in `GeneralPanel.svelte`.
pub const SPEED_LIMIT_RANGE: std::ops::RangeInclusive<u32> = 50..=1_000_000;
/// Interface sizes accepted (1.0 = 100%). The UI's copy: `ZOOM_STEPS` in
/// `ui.svelte.ts`.
pub const ZOOM_RANGE: std::ops::RangeInclusive<f64> = 0.5..=2.0;
/// Most fragments of one stream fetched at once. The UI's copy: the fragment
/// choices in `GeneralPanel.svelte`.
pub const MAX_CONCURRENT_FRAGMENTS: u32 = 8;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct Settings {
    /// Folder new downloads go to; `None` until chosen (the UI suggests Downloads).
    pub dest_dir: Option<String>,
    /// Options pre-selected for each new download.
    pub defaults: DownloadOptions,
    pub parallel_downloads: u32,
    /// Restart downloads left unfinished when the app was closed, instead of
    /// leaving them paused.
    pub resume_on_startup: bool,
    /// Look for a newer Syphra and new yt-dlp / FFmpeg / Deno releases when the
    /// app starts. Nothing is installed without the user.
    pub check_updates_on_start: bool,
    pub network: NetworkOptions,
    /// The user confirmed they only download content they have the rights to.
    pub consent_accepted: bool,
    /// Show a system notification when the queue finishes while Syphra isn't the
    /// active window.
    pub notify_on_finish: bool,
    /// Offer links found in the clipboard when the window comes to the front. They
    /// are only offered, never fetched on their own.
    pub suggest_clipboard_links: bool,
    /// How saved files are named.
    pub file_names: FileNameStyle,
    /// A playlist's videos go into a folder named after it, numbered in playlist
    /// order ("01 - ..."). Chosen in the playlist view.
    pub playlist_folder: bool,
    /// The most each download may use, in KiB per second. `None`: no limit.
    pub speed_limit: Option<u32>,
    /// Keep the computer from going to sleep while downloads run. The screen can
    /// still turn off.
    pub keep_awake: bool,
    /// Size of the whole interface: 1.0 is 100%.
    pub zoom: f64,
    /// Fragments of a stream each download fetches at once (sites that send
    /// video in small pieces: HLS, DASH). 1: one at a time.
    pub concurrent_fragments: u32,
    /// A pasted or dropped link is queued at once with the last-used options,
    /// instead of showing its details first.
    pub download_right_away: bool,
    /// Closing the window while downloads run hides Syphra to the system tray,
    /// where it finishes the queue and then quits.
    pub finish_in_background: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            dest_dir: None,
            defaults: DownloadOptions::default(),
            parallel_downloads: 2,
            resume_on_startup: false,
            check_updates_on_start: true,
            network: NetworkOptions::default(),
            consent_accepted: false,
            notify_on_finish: true,
            suggest_clipboard_links: true,
            file_names: FileNameStyle::default(),
            playlist_folder: true,
            speed_limit: None,
            keep_awake: true,
            zoom: 1.0,
            concurrent_fragments: 1,
            download_right_away: false,
            finish_in_background: false,
        }
    }
}

/// Version and the folders Syphra keeps its files in (shown in Settings).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct AppInfo {
    pub version: String,
    pub data_dir: String,
    pub log_dir: String,
    pub bin_dir: String,
    /// `windows`, `macos` or `linux`.
    pub os: String,
    pub arch: String,
    /// Why this session isn't using the usual history database, if it isn't.
    pub history_problem: Option<HistoryProblem>,
}

/// What happened to the history database (`syphra.db`) at startup, when it
/// couldn't be opened as it was. The window says so in the status bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum HistoryProblem {
    /// It was damaged: it's kept as `file`, and a new, empty one was started.
    Damaged { file: String },
    /// A newer Syphra made it: it's left as it is, and this session keeps its
    /// list and settings in memory only.
    Newer,
    /// It couldn't be opened (`detail` says why): it's left as it is, and this
    /// session keeps its list and settings in memory only.
    Unavailable { detail: String },
}

impl Settings {
    pub fn validate(&self) -> Result<(), SyphraError> {
        if !(1..=MAX_PARALLEL).contains(&self.parallel_downloads) {
            return Err(SyphraError::invalid_options(format!(
                "parallel downloads must be between 1 and {MAX_PARALLEL}"
            )));
        }
        if let Some(dir) = &self.dest_dir
            && !Path::new(dir.trim()).is_absolute()
        {
            return Err(SyphraError::invalid_options(
                "the download folder must be an absolute path",
            ));
        }
        // A time range, a file number or the audio tracks to keep belong to one
        // video, never to the defaults.
        if self.defaults.trim.is_some() {
            return Err(SyphraError::invalid_options(
                "default options cannot include a time range",
            ));
        }
        if self.defaults.number.is_some() {
            return Err(SyphraError::invalid_options(
                "default options cannot include a file number",
            ));
        }
        if !self.defaults.audio_tracks.is_empty() {
            return Err(SyphraError::invalid_options(
                "default options cannot include audio tracks",
            ));
        }
        if let Some(limit) = self.speed_limit
            && !SPEED_LIMIT_RANGE.contains(&limit)
        {
            return Err(SyphraError::invalid_options(format!(
                "the speed limit must be between {} and {} KiB/s",
                SPEED_LIMIT_RANGE.start(),
                SPEED_LIMIT_RANGE.end()
            )));
        }
        if !ZOOM_RANGE.contains(&self.zoom) {
            return Err(SyphraError::invalid_options(
                "the zoom must be between 50% and 200%",
            ));
        }
        if !(1..=MAX_CONCURRENT_FRAGMENTS).contains(&self.concurrent_fragments) {
            return Err(SyphraError::invalid_options(format!(
                "fragments at once must be between 1 and {MAX_CONCURRENT_FRAGMENTS}"
            )));
        }
        self.defaults.validate()?;
        self.network.validate()
    }

    /// What every download takes from these settings when it starts.
    pub fn download_prefs(&self) -> DownloadPrefs {
        DownloadPrefs {
            file_names: self.file_names,
            speed_limit: self.speed_limit,
            concurrent_fragments: self.concurrent_fragments,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_json_fills_defaults() {
        let s: Settings = serde_json::from_str(r#"{"parallelDownloads":3}"#).unwrap();
        assert_eq!(s.parallel_downloads, 3);
        assert!(s.check_updates_on_start && !s.consent_accepted);
        // Settings saved before these existed turn them on.
        assert!(
            s.notify_on_finish && s.suggest_clipboard_links && s.keep_awake && s.playlist_folder
        );
        assert_eq!(s.file_names, FileNameStyle::TitleId);
        assert_eq!((s.speed_limit, s.zoom), (None, 1.0));
        // Settings saved before these existed: one fragment at a time, details
        // shown before a download, and closing the window quits as before.
        assert_eq!(s.concurrent_fragments, 1);
        assert!(!s.download_right_away && !s.finish_in_background);
        assert!(s.validate().is_ok());
    }

    #[test]
    fn limits_zoom_and_defaults_are_checked() {
        let mut ok = Settings {
            speed_limit: Some(2048),
            zoom: 1.25,
            file_names: FileNameStyle::ChannelTitle,
            concurrent_fragments: 4,
            download_right_away: true,
            finish_in_background: true,
            ..Settings::default()
        };
        // Extra files, chapters, SponsorBlock and an audio language may be defaults
        // for every download.
        ok.defaults.subtitle_files = true;
        ok.defaults.thumbnail_file = true;
        ok.defaults.split_chapters = true;
        ok.defaults.sponsor_block = crate::options::SponsorBlock::Remove;
        ok.defaults.audio_language = Some("th".into());
        assert!(ok.validate().is_ok());
        assert_eq!(
            ok.download_prefs(),
            DownloadPrefs {
                file_names: FileNameStyle::ChannelTitle,
                speed_limit: Some(2048),
                concurrent_fragments: 4,
            }
        );
        for bad in [
            Settings {
                speed_limit: Some(10),
                ..Settings::default()
            },
            Settings {
                zoom: 3.0,
                ..Settings::default()
            },
            Settings {
                zoom: f64::NAN,
                ..Settings::default()
            },
            Settings {
                concurrent_fragments: 0,
                ..Settings::default()
            },
            Settings {
                concurrent_fragments: MAX_CONCURRENT_FRAGMENTS + 1,
                ..Settings::default()
            },
        ] {
            assert!(bad.validate().is_err(), "{bad:?}");
        }
        let mut numbered = Settings::default();
        numbered.defaults.number = Some(crate::options::FileNumber { value: 1, width: 2 });
        assert!(numbered.validate().is_err());
        let mut tracks = Settings::default();
        tracks.defaults.audio_tracks = vec!["en".into(), "th".into()];
        assert!(tracks.validate().is_err());
    }

    #[test]
    fn rejects_out_of_range_values() {
        let s = Settings {
            parallel_downloads: 9,
            ..Settings::default()
        };
        assert!(s.validate().is_err());
        let s = Settings {
            dest_dir: Some("relative/dir".into()),
            ..Settings::default()
        };
        assert!(s.validate().is_err());
    }
}
