//! What to download and how: a format preset plus optional extras (resolution cap,
//! time range, subtitles, embedded metadata and cover art).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{error::SyphraError, preset::Preset};

/// Heights the UI offers as a resolution cap.
pub const HEIGHT_CHOICES: [u32; 7] = [4320, 2160, 1440, 1080, 720, 480, 360];
/// Longest clip range accepted (48 h: longer than any VOD we expect).
const MAX_SECONDS: f64 = 48.0 * 3600.0;
const MAX_SUBTITLE_LANGS: usize = 10;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct DownloadOptions {
    pub preset: Preset,
    /// Tallest video to download, in pixels (e.g. 720). `None`: the preset's own limit.
    pub max_height: Option<u32>,
    /// Keep only this part of the video.
    pub trim: Option<TrimRange>,
    /// Subtitle languages to embed, e.g. `["th", "en"]`. Empty: no subtitles.
    pub subtitle_langs: Vec<String>,
    /// Fall back to auto-generated captions for languages without real subtitles.
    pub auto_subtitles: bool,
    /// Title, artist, date, description and chapters inside the file.
    pub embed_metadata: bool,
    /// The video's thumbnail as cover art.
    pub embed_thumbnail: bool,
}

impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            preset: Preset::default(),
            max_height: None,
            trim: None,
            subtitle_langs: Vec::new(),
            auto_subtitles: false,
            embed_metadata: true,
            embed_thumbnail: true,
        }
    }
}

/// A part of the video, in seconds from the start.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct TrimRange {
    pub start: f64,
    pub end: f64,
    /// Re-encode around the cut points so the clip starts exactly at `start`.
    /// Without it, cuts snap to the nearest keyframe (fast, a few seconds off).
    pub precise: bool,
}

impl DownloadOptions {
    pub fn validate(&self) -> Result<(), SyphraError> {
        if let Some(h) = self.max_height
            && !(144..=4320).contains(&h)
        {
            return Err(SyphraError::invalid_options(format!(
                "unsupported resolution cap: {h}p"
            )));
        }
        if let Some(t) = self.trim {
            if !(t.start.is_finite() && t.end.is_finite()) || t.start < 0.0 || t.end > MAX_SECONDS {
                return Err(SyphraError::invalid_options("time range out of bounds"));
            }
            if t.end - t.start < 1.0 {
                return Err(SyphraError::invalid_options(
                    "the clip must be at least one second long",
                ));
            }
        }
        if self.subtitle_langs.len() > MAX_SUBTITLE_LANGS {
            return Err(SyphraError::invalid_options("too many subtitle languages"));
        }
        if let Some(bad) = self.subtitle_langs.iter().find(|l| !valid_lang(l)) {
            return Err(SyphraError::invalid_options(format!(
                "invalid subtitle language code: {bad:?}"
            )));
        }
        Ok(())
    }

    /// Subtitles apply to video presets only. A clip would carry the subtitles of the
    /// whole video, out of sync, so trimming turns them off too.
    pub fn wants_subtitles(&self) -> bool {
        !self.preset.is_audio_only() && self.trim.is_none() && !self.subtitle_langs.is_empty()
    }
}

/// Language codes as sites use them: `th`, `en-US`, `zh-Hans`, `pt_BR`. They end up
/// in yt-dlp's `--sub-langs`, which treats its value as regular expressions (and a
/// leading `-` as "exclude"), so only letters, digits, `-` and `_` are accepted,
/// starting with a letter or digit.
fn valid_lang(code: &str) -> bool {
    (1..=24).contains(&code.len())
        && code.starts_with(|c: char| c.is_ascii_alphanumeric())
        && code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// `83.0` → `"83"`, `83.25` → `"83.25"`: compact seconds for yt-dlp arguments.
pub(crate) fn seconds_arg(value: f64) -> String {
    let text = format!("{value:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_embed_metadata_and_cover() {
        let o: DownloadOptions = serde_json::from_str(r#"{"preset":"mp3"}"#).unwrap();
        assert_eq!(o.preset, Preset::Mp3);
        assert!(o.embed_metadata && o.embed_thumbnail);
        assert!(o.validate().is_ok());
    }

    #[test]
    fn validates_ranges_and_languages() {
        let mut o = DownloadOptions {
            trim: Some(TrimRange {
                start: 10.0,
                end: 10.5,
                precise: false,
            }),
            ..DownloadOptions::default()
        };
        assert!(o.validate().is_err());
        o.trim = Some(TrimRange {
            start: 10.0,
            end: 20.0,
            precise: true,
        });
        assert!(o.validate().is_ok());
        o.trim = Some(TrimRange {
            start: f64::NAN,
            end: 20.0,
            precise: false,
        });
        assert!(o.validate().is_err());
        o.trim = None;

        o.subtitle_langs = vec!["th".into(), "en-US".into(), "pt_BR".into()];
        assert!(o.validate().is_ok());
        for bad in ["en.*", "a,b", "", "th|en", "--exec"] {
            o.subtitle_langs = vec![bad.into()];
            assert!(o.validate().is_err(), "{bad}");
        }
        o.subtitle_langs.clear();
        o.max_height = Some(100);
        assert!(o.validate().is_err());
    }

    #[test]
    fn subtitles_only_for_untrimmed_video() {
        let mut o = DownloadOptions {
            subtitle_langs: vec!["th".into()],
            ..DownloadOptions::default()
        };
        assert!(o.wants_subtitles());
        o.preset = Preset::Mp3;
        assert!(!o.wants_subtitles());
        o.preset = Preset::Best;
        o.trim = Some(TrimRange {
            start: 0.0,
            end: 5.0,
            precise: false,
        });
        assert!(!o.wants_subtitles());
    }

    #[test]
    fn seconds_are_compact() {
        assert_eq!(seconds_arg(83.0), "83");
        assert_eq!(seconds_arg(83.25), "83.25");
        assert_eq!(seconds_arg(0.0), "0");
        assert_eq!(seconds_arg(12.5), "12.5");
        assert_eq!(seconds_arg(3600.0), "3600");
    }
}
