//! User preferences, stored in the app database.

use std::path::Path;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{error::SyphraError, network::NetworkOptions, options::DownloadOptions};

/// Downloads allowed at the same time. More than three mostly invites YouTube's
/// rate limiting (bot checks) without finishing sooner.
pub const MAX_PARALLEL: u32 = 3;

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
    /// Look for new yt-dlp / FFmpeg / Deno releases when the app starts.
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
        // A time range belongs to one video, never to the defaults.
        if self.defaults.trim.is_some() {
            return Err(SyphraError::invalid_options(
                "default options cannot include a time range",
            ));
        }
        self.defaults.validate()?;
        self.network.validate()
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
        assert!(s.notify_on_finish && s.suggest_clipboard_links);
        assert!(s.validate().is_ok());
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
