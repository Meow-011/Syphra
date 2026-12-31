//! What to download and how: a format preset plus optional extras (resolution cap,
//! video codec, audio language, time range, subtitles, embedded metadata and cover
//! art, files beside the video, chapter files, SponsorBlock), and the preferences
//! every download follows (file names, speed limit, fragments at once).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{
    error::SyphraError,
    preset::{Preset, VideoCodec},
};

/// Longest clip range accepted (48 h: longer than any VOD we expect).
const MAX_SECONDS: f64 = 48.0 * 3600.0;
/// Shortest clip accepted. The UI's copy: the time range check in `OptionsPanel.svelte`.
const MIN_CLIP_SECONDS: f64 = 1.0;
/// The UI's copy: the subtitle language check in `OptionsPanel.svelte`.
const MAX_SUBTITLE_LANGS: usize = 10;
/// Audio languages one file may carry, and so the most a video lists
/// (`estimate::audio_languages`). YouTube dubs a video in up to about 30.
pub(crate) const MAX_AUDIO_TRACKS: usize = 40;
/// Largest file number accepted (playlists list at most a few thousand entries).
const MAX_FILE_NUMBER: u32 = 99_999;
/// Most digits a file number is padded to: enough for [`MAX_FILE_NUMBER`]. The
/// UI's copy: `fileNumberWidth` in `options.ts`.
const MAX_FILE_NUMBER_WIDTH: u8 = 5;

/// How saved files are named. The id keeps names unique per video; without it, a
/// second file with the same name gets " (1)" added instead of replacing the first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum FileNameStyle {
    /// `Title [id].mp4`
    #[default]
    TitleId,
    /// `Title.mp4`
    Title,
    /// `Channel - Title.mp4`
    ChannelTitle,
}

/// Sponsored parts of YouTube videos, as SponsorBlock's viewers mark them. Other
/// sites have no such marks: their downloads are not changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum SponsorBlock {
    /// Leave them as they are.
    #[default]
    Off,
    /// Keep them, marked as chapters.
    Mark,
    /// Cut them out of the file.
    Remove,
}

/// Preferences every download follows, taken from the settings when it starts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DownloadPrefs {
    pub file_names: FileNameStyle,
    /// The most one download may use, in KiB per second. `None`: no limit.
    pub speed_limit: Option<u32>,
    /// Fragments of a stream fetched at once (HLS / DASH). 1 or less: one at a time.
    pub concurrent_fragments: u32,
}

/// A number in front of the file name, so a playlist's files sort in its order:
/// `03 - Title.mp4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct FileNumber {
    /// Usually the video's 1-based position in its playlist.
    pub value: u32,
    /// Digits to pad to: enough for the playlist's last position (2 gives `03`).
    pub width: u8,
}

impl FileNumber {
    /// The text that goes in front of the name: `"03 - "`.
    pub fn prefix(self) -> String {
        format!("{:0width$} - ", self.value, width = usize::from(self.width))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct DownloadOptions {
    pub preset: Preset,
    /// Tallest video to download, in pixels (e.g. 720). `None`: the preset's own limit.
    pub max_height: Option<u32>,
    /// The video codec to prefer with the best-quality preset (`None`: whichever
    /// yt-dlp ranks first). Kept while another preset is chosen, which ignores it.
    pub video_codec: Option<VideoCodec>,
    /// The audio language to download where a video has several (dubbed tracks),
    /// as the site writes it ("th", "en-US"). `None`, or one a video lacks: the
    /// site's default track, usually the original. Kept as a preference with the
    /// other options.
    pub audio_language: Option<String>,
    /// The audio languages to keep, as checked against one video's own (the
    /// window does): one track each, the first played by default. Audio presets
    /// keep the first only. Empty: `audio_language`, where a video has it.
    /// Chosen for one video, never kept in the defaults.
    pub audio_tracks: Vec<String>,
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
    /// Also keep the subtitles as .srt files beside the video.
    pub subtitle_files: bool,
    /// Save the thumbnail as a .jpg file beside the download.
    pub thumbnail_file: bool,
    /// One file per chapter, in a folder.
    pub split_chapters: bool,
    /// What to do with the sponsored parts of YouTube videos.
    pub sponsor_block: SponsorBlock,
    /// Playlists saved in order: this number goes in front of the file name.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub number: Option<FileNumber>,
    /// Record a live stream instead of downloading a video.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub live: Option<LiveRecording>,
}

/// Recording a live stream until it ends or the recording is stopped, or waiting
/// for one that hasn't started (a premiere or a scheduled stream) and then
/// recording it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct LiveRecording {
    /// When one that hasn't started is due to, in milliseconds since the Unix
    /// epoch, as the site said. Shown while it waits: yt-dlp checks for itself.
    pub starts_at: Option<f64>,
}

impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            preset: Preset::default(),
            max_height: None,
            video_codec: None,
            audio_language: None,
            audio_tracks: Vec::new(),
            trim: None,
            subtitle_langs: Vec::new(),
            auto_subtitles: false,
            embed_metadata: true,
            embed_thumbnail: true,
            subtitle_files: false,
            thumbnail_file: false,
            split_chapters: false,
            sponsor_block: SponsorBlock::Off,
            number: None,
            live: None,
        }
    }
}

/// The audio a download asks for ([`DownloadOptions::audio_choice`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioChoice<'a> {
    /// The site's default track, usually the original language.
    Default,
    /// The track in this language where the video has one, else the default.
    Language(&'a str),
    /// A track in each of these languages, in this order, the first one played
    /// by default; the default track alone where the video lacks one of them.
    Tracks(&'a [String]),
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
            if t.end - t.start < MIN_CLIP_SECONDS {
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
        if self.audio_tracks.len() > MAX_AUDIO_TRACKS {
            return Err(SyphraError::invalid_options("too many audio languages"));
        }
        let audio = self.audio_language.iter().chain(&self.audio_tracks);
        if let Some(bad) = audio.clone().find(|l| !valid_lang(l)) {
            return Err(SyphraError::invalid_options(format!(
                "invalid audio language code: {bad:?}"
            )));
        }
        if let Some(twice) = self
            .audio_tracks
            .iter()
            .enumerate()
            .find_map(|(i, l)| self.audio_tracks[..i].contains(l).then_some(l))
        {
            return Err(SyphraError::invalid_options(format!(
                "audio language listed twice: {twice:?}"
            )));
        }
        if let Some(n) = self.number {
            let value_ok = (1..=MAX_FILE_NUMBER).contains(&n.value);
            let width_ok = (1..=MAX_FILE_NUMBER_WIDTH).contains(&n.width);
            if !(value_ok && width_ok) {
                return Err(SyphraError::invalid_options("invalid file number"));
            }
        }
        if let Some(live) = self.live {
            if self.trim.is_some() {
                return Err(SyphraError::invalid_options(
                    "a live recording can't be a clip",
                ));
            }
            if live.starts_at.is_some_and(|t| !t.is_finite()) {
                return Err(SyphraError::invalid_options("invalid start time"));
            }
        }
        Ok(())
    }

    /// A live recording, not a download (see [`LiveRecording`]).
    pub fn is_live(&self) -> bool {
        self.live.is_some()
    }

    /// The audio this download asks for. Audio presets make one track (the
    /// first of `audio_tracks`), and a live recording takes the stream's own
    /// sound.
    pub fn audio_choice(&self) -> AudioChoice<'_> {
        if self.is_live() {
            return AudioChoice::Default;
        }
        match self.audio_tracks.as_slice() {
            [_, _, ..] if !self.preset.is_audio_only() => AudioChoice::Tracks(&self.audio_tracks),
            [first, ..] => AudioChoice::Language(first),
            [] => self
                .audio_language
                .as_deref()
                .map_or(AudioChoice::Default, AudioChoice::Language),
        }
    }

    /// Subtitles apply to video presets only. A clip would carry the subtitles of the
    /// whole video, out of sync, so trimming turns them off too. A live stream has
    /// none to fetch yet (YouTube's chat passes for one, and would record as long
    /// as the stream). The UI's copies: the option summaries in
    /// `OptionsPanel.svelte` and `JobCard.svelte`.
    pub fn wants_subtitles(&self) -> bool {
        !self.preset.is_audio_only()
            && self.trim.is_none()
            && !self.is_live()
            && !self.subtitle_langs.is_empty()
    }

    /// Subtitles kept as files beside the video too, not only inside it.
    pub fn wants_subtitle_files(&self) -> bool {
        self.wants_subtitles() && self.subtitle_files
    }

    /// One file per chapter. Chapter times refer to the whole video, so a clip
    /// is never split, and a live stream has none.
    pub fn wants_chapter_split(&self) -> bool {
        self.split_chapters && self.trim.is_none() && !self.is_live()
    }

    /// What happens to sponsored parts. SponsorBlock's times refer to the whole
    /// video, so a clip leaves them alone, and a live stream has none yet.
    pub fn sponsor_block_action(&self) -> SponsorBlock {
        if self.trim.is_some() || self.is_live() {
            SponsorBlock::Off
        } else {
            self.sponsor_block
        }
    }
}

/// Language codes as sites use them: `th`, `en-US`, `zh-Hans`, `pt_BR`. They end up
/// in yt-dlp's `--sub-langs`, which treats its value as regular expressions (and a
/// leading `-` as "exclude"), and in format filters (`ba[language=th]`), so only
/// letters, digits, `-` and `_` are accepted, starting with a letter or digit.
/// The UI's copy: `LANG` in `OptionsPanel.svelte`.
pub(crate) fn valid_lang(code: &str) -> bool {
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
        // Options saved before the extra files, chapters and SponsorBlock existed.
        assert!(!o.subtitle_files && !o.thumbnail_file && !o.split_chapters);
        assert_eq!(o.sponsor_block, SponsorBlock::Off);
        assert_eq!(o.video_codec, None);
        assert!(o.validate().is_ok());

        let o: DownloadOptions = serde_json::from_str(
            r#"{"subtitleFiles":true,"thumbnailFile":true,"splitChapters":true,"sponsorBlock":"remove"}"#,
        )
        .unwrap();
        assert!(o.subtitle_files && o.thumbnail_file && o.split_chapters);
        assert_eq!(o.sponsor_block, SponsorBlock::Remove);
        let json = serde_json::to_string(&o).unwrap();
        assert!(json.contains(r#""sponsorBlock":"remove""#), "{json}");

        let o: DownloadOptions =
            serde_json::from_str(r#"{"preset":"best","videoCodec":"vp9"}"#).unwrap();
        assert_eq!(o.video_codec, Some(VideoCodec::Vp9));
        assert_eq!((&o.audio_language, o.audio_tracks.len()), (&None, 0));
        assert_eq!(o.audio_choice(), AudioChoice::Default);
    }

    #[test]
    fn audio_languages_are_chosen_and_checked() {
        let mut o = DownloadOptions {
            audio_language: Some("ja".into()),
            ..DownloadOptions::default()
        };
        assert!(o.validate().is_ok());
        assert_eq!(o.audio_choice(), AudioChoice::Language("ja"));
        let both = vec!["th".to_owned(), "en-US".to_owned()];
        o.audio_tracks = both.clone();
        assert!(o.validate().is_ok());
        assert_eq!(o.audio_choice(), AudioChoice::Tracks(&both));
        // Audio makes one track, the first; a live recording takes the stream's own.
        o.preset = Preset::Mp3;
        assert_eq!(o.audio_choice(), AudioChoice::Language("th"));
        o.preset = Preset::Best;
        o.live = Some(LiveRecording::default());
        assert_eq!(o.audio_choice(), AudioChoice::Default);
        o.live = None;
        // One track checked against the video is that language.
        o.audio_tracks = vec!["fr".into()];
        assert_eq!(o.audio_choice(), AudioChoice::Language("fr"));

        for bad in ["th]", "a/b", "en+th", "", "-desc", "ba[x]"] {
            o.audio_tracks = vec!["en".into(), bad.into()];
            assert!(o.validate().is_err(), "{bad:?}");
            o.audio_tracks.clear();
            o.audio_language = Some(bad.into());
            assert!(o.validate().is_err(), "{bad:?}");
            o.audio_language = None;
        }
        o.audio_tracks = vec!["en".into(), "th".into(), "en".into()];
        assert!(o.validate().is_err(), "listed twice");
        o.audio_tracks = (0..=MAX_AUDIO_TRACKS).map(|i| format!("l{i}")).collect();
        assert!(o.validate().is_err(), "too many");
        o.audio_tracks.truncate(MAX_AUDIO_TRACKS);
        assert!(o.validate().is_ok());

        let o: DownloadOptions =
            serde_json::from_str(r#"{"audioLanguage":"en-US-desc","audioTracks":["ja","th"]}"#)
                .unwrap();
        assert_eq!(o.audio_language.as_deref(), Some("en-US-desc"));
        assert_eq!(o.audio_tracks, ["ja", "th"]);
        assert!(o.validate().is_ok());
    }

    #[test]
    fn clips_turn_off_chapter_files_and_sponsor_block() {
        let mut o = DownloadOptions {
            subtitle_langs: vec!["en".into()],
            subtitle_files: true,
            split_chapters: true,
            sponsor_block: SponsorBlock::Mark,
            ..DownloadOptions::default()
        };
        assert!(o.wants_subtitle_files() && o.wants_chapter_split());
        assert_eq!(o.sponsor_block_action(), SponsorBlock::Mark);

        o.trim = Some(TrimRange {
            start: 0.0,
            end: 5.0,
            precise: false,
        });
        assert!(!o.wants_subtitle_files() && !o.wants_chapter_split());
        assert_eq!(o.sponsor_block_action(), SponsorBlock::Off);

        // Subtitle files need subtitles: none asked for, or an audio preset.
        o.trim = None;
        o.subtitle_langs.clear();
        assert!(!o.wants_subtitle_files());
        o.subtitle_langs = vec!["en".into()];
        o.preset = Preset::Mp3;
        assert!(!o.wants_subtitle_files());
        // Audio can still be split by chapter and have sponsors removed.
        assert!(o.wants_chapter_split());
        o.sponsor_block = SponsorBlock::Remove;
        assert_eq!(o.sponsor_block_action(), SponsorBlock::Remove);
    }

    #[test]
    fn a_live_recording_has_no_subtitles_chapters_or_sponsors() {
        let mut o = DownloadOptions {
            subtitle_langs: vec!["en".into()],
            subtitle_files: true,
            split_chapters: true,
            sponsor_block: SponsorBlock::Remove,
            live: Some(LiveRecording::default()),
            ..DownloadOptions::default()
        };
        assert!(o.is_live() && o.validate().is_ok());
        assert!(!o.wants_subtitles() && !o.wants_subtitle_files() && !o.wants_chapter_split());
        assert_eq!(o.sponsor_block_action(), SponsorBlock::Off);
        let json = serde_json::to_string(&o).unwrap();
        assert!(json.contains(r#""live":{"startsAt":null}"#), "{json}");
        // A download leaves it out of the saved options altogether.
        let plain = serde_json::to_string(&DownloadOptions::default()).unwrap();
        assert!(!plain.contains("live"), "{plain}");

        o.live = Some(LiveRecording {
            starts_at: Some(1.8e12),
        });
        assert!(o.validate().is_ok());
        o.trim = Some(TrimRange {
            start: 0.0,
            end: 10.0,
            precise: false,
        });
        assert!(o.validate().is_err());
        o.trim = None;
        o.live = Some(LiveRecording {
            starts_at: Some(f64::NAN),
        });
        assert!(o.validate().is_err());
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
    fn file_numbers_pad_and_validate() {
        let n = |value, width| FileNumber { value, width };
        assert_eq!(n(3, 2).prefix(), "03 - ");
        assert_eq!(n(12, 2).prefix(), "12 - ");
        assert_eq!(n(7, 3).prefix(), "007 - ");
        assert_eq!(n(1234, 2).prefix(), "1234 - ", "never cut short");
        let mut o = DownloadOptions {
            number: Some(n(3, 2)),
            ..DownloadOptions::default()
        };
        assert!(o.validate().is_ok());
        for bad in [n(0, 2), n(3, 0), n(3, 9), n(MAX_FILE_NUMBER + 1, 5)] {
            o.number = Some(bad);
            assert!(o.validate().is_err(), "{bad:?}");
        }
        // Left out of the JSON when there is none, so saved options stay as before.
        let json = serde_json::to_string(&DownloadOptions::default()).unwrap();
        assert!(!json.contains("number"));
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
