use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::options::AudioChoice;

/// User-facing download presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum Preset {
    /// MP4 with H.264 + AAC, up to 1080p (YouTube only serves H.264 up to 1080p).
    #[default]
    Compatible,
    /// Best available quality (usually AV1/VP9 + Opus) merged into MKV.
    Best,
    /// Original audio stream, no re-encode; prefers AAC (m4a).
    AudioOriginal,
    /// Audio converted to MP3 (VBR, best quality setting).
    Mp3,
}

/// A video codec to prefer with the best-quality preset. A preference, not a
/// filter: a video without it comes in the next best codec yt-dlp ranks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum VideoCodec {
    /// The smallest files for their quality; older devices can't play it.
    Av1,
    Vp9,
    /// Plays almost anywhere; YouTube offers it up to 1080p.
    H264,
}

impl VideoCodec {
    /// Its name in yt-dlp's `-S vcodec:…`.
    pub(crate) fn sort_name(self) -> &'static str {
        match self {
            Self::Av1 => "av01",
            Self::Vp9 => "vp9",
            Self::H264 => "h264",
        }
    }
}

/// Tallest video the compatible preset aims for. The UI's copy:
/// `COMPATIBLE_MAX_HEIGHT` in `messages.ts`.
pub const COMPATIBLE_MAX_HEIGHT: u32 = 1080;

/// The height the compatible preset aims for under the cap `max_height`.
pub(crate) fn compatible_height(max_height: Option<u32>) -> u32 {
    max_height.map_or(COMPATIBLE_MAX_HEIGHT, |h| h.min(COMPATIBLE_MAX_HEIGHT))
}

impl Preset {
    /// The UI's copy: `isAudioPreset` in `messages.ts`.
    pub fn is_audio_only(self) -> bool {
        matches!(self, Self::AudioOriginal | Self::Mp3)
    }

    /// yt-dlp arguments selecting formats and the output container. `max_height`
    /// caps the video height; it is a preference (`-S res:N`), so a video that has
    /// nothing at or below the cap still downloads, in the closest size above it.
    /// `codec` is preferred above the height (`-S vcodec:…,res:N`) by the
    /// best-quality preset; the others ignore it. `audio` picks the audio track
    /// or tracks by language (see [`Preset::format`]).
    pub fn ytdlp_args(
        self,
        max_height: Option<u32>,
        codec: Option<VideoCodec>,
        audio: AudioChoice<'_>,
    ) -> Vec<String> {
        let mut args = vec!["-f".to_owned(), self.format(audio)];
        let mut push = |items: &[&str]| args.extend(items.iter().map(|s| (*s).to_owned()));
        match self {
            Self::Compatible => {
                let height = compatible_height(max_height);
                // Many sites don't report codecs; the mp4/m4a container is then the
                // best hint of H.264/AAC, and outranks a taller WebM or Ogg file.
                let sort = format!("vcodec:h264,ext:mp4:m4a,res:{height},acodec:aac");
                push(&["-S", &sort, "--merge-output-format", "mp4"]);
            }
            Self::Best => {
                let sort: Vec<String> = codec
                    .map(|c| format!("vcodec:{}", c.sort_name()))
                    .into_iter()
                    .chain(max_height.map(|h| format!("res:{h}")))
                    .collect();
                if !sort.is_empty() {
                    push(&["-S", &sort.join(",")]);
                }
                push(&["--merge-output-format", "mkv"]);
            }
            Self::AudioOriginal => push(&["-x"]),
            Self::Mp3 => push(&["-x", "--audio-format", "mp3", "--audio-quality", "0"]),
        }
        if matches!(audio, AudioChoice::Tracks(_)) && !self.is_audio_only() {
            push(&[
                "--audio-multistreams",
                "--postprocessor-args",
                FIRST_TRACK_DEFAULT,
            ]);
        }
        args
    }

    /// The `-f` format selection. A language that a video lacks, or one of
    /// several, falls back to the default selection, as if none was asked for.
    /// - Video: the best video (with or without sound) plus the best audio-only
    ///   format; with a language, the best video-only format plus the language's
    ///   track (several tracks: one for each language).
    /// - Original audio: AAC (m4a) if offered, else the best audio; with a
    ///   language, the same in that language.
    /// - MP3: the best audio; with a language, the best in that language.
    fn format(self, audio: AudioChoice<'_>) -> String {
        const VIDEO: &str = "bv*+ba/b";
        let track = |language: &str| format!("ba[language={language}]");
        match (self, audio) {
            (Self::Compatible | Self::Best, AudioChoice::Default) => VIDEO.to_owned(),
            (Self::Compatible | Self::Best, AudioChoice::Language(l)) => {
                format!("bv+{}/{VIDEO}", track(l))
            }
            (Self::Compatible | Self::Best, AudioChoice::Tracks(languages)) => {
                let tracks: Vec<String> = languages.iter().map(|l| track(l)).collect();
                format!("bv+{}/{VIDEO}", tracks.join("+"))
            }
            (Self::AudioOriginal, AudioChoice::Language(l)) => {
                format!("ba[acodec^=mp4a][language={l}]/ba[language={l}]/ba[acodec^=mp4a]/ba/b")
            }
            (Self::AudioOriginal, _) => "ba[acodec^=mp4a]/ba/b".to_owned(),
            (Self::Mp3, AudioChoice::Language(l)) => format!("{}/ba/b", track(l)),
            (Self::Mp3, _) => "ba/b".to_owned(),
        }
    }
}

/// FFmpeg marks every audio track it merges as a default one, and players then
/// play any of them. Only the first (the language listed first) should be.
const FIRST_TRACK_DEFAULT: &str = "Merger+ffmpeg_o:-disposition:a 0 -disposition:a:0 default";

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(args: &[String], key: &str, value: &str) -> bool {
        args.windows(2).any(|w| w == [key, value])
    }

    #[test]
    fn height_caps() {
        let args = |preset: Preset, cap| preset.ytdlp_args(cap, None, AudioChoice::Default);
        let compat = args(Preset::Compatible, Some(720));
        assert!(pair(&compat, "-f", "bv*+ba/b"));
        assert!(pair(
            &compat,
            "-S",
            "vcodec:h264,ext:mp4:m4a,res:720,acodec:aac"
        ));
        assert!(pair(&compat, "--merge-output-format", "mp4"));
        // H.264 tops out at 1080p on YouTube, so a higher cap stays at 1080.
        let compat = args(Preset::Compatible, Some(2160));
        assert!(pair(
            &compat,
            "-S",
            "vcodec:h264,ext:mp4:m4a,res:1080,acodec:aac"
        ));

        let best = args(Preset::Best, None);
        assert_eq!(best, ["-f", "bv*+ba/b", "--merge-output-format", "mkv"]);
        let best = args(Preset::Best, Some(1440));
        assert!(pair(&best, "-S", "res:1440"));

        assert_eq!(args(Preset::Mp3, Some(720)), args(Preset::Mp3, None));
        assert_eq!(
            args(Preset::Mp3, None),
            [
                "-f",
                "ba/b",
                "-x",
                "--audio-format",
                "mp3",
                "--audio-quality",
                "0"
            ]
        );
        assert_eq!(
            args(Preset::AudioOriginal, None),
            ["-f", "ba[acodec^=mp4a]/ba/b", "-x"]
        );
    }

    #[test]
    fn a_codec_comes_before_the_height_for_best_quality_only() {
        let args = |preset: Preset, cap, codec| preset.ytdlp_args(cap, codec, AudioChoice::Default);
        let best = args(Preset::Best, Some(1080), Some(VideoCodec::H264));
        assert!(pair(&best, "-S", "vcodec:h264,res:1080"));
        let best = args(Preset::Best, None, Some(VideoCodec::Av1));
        assert!(pair(&best, "-S", "vcodec:av01"));
        let best = args(Preset::Best, None, Some(VideoCodec::Vp9));
        assert!(pair(&best, "-S", "vcodec:vp9"));
        // MP4 is H.264 whatever is chosen, and audio has no video codec.
        for preset in [Preset::Compatible, Preset::AudioOriginal, Preset::Mp3] {
            assert_eq!(
                args(preset, Some(720), Some(VideoCodec::Av1)),
                args(preset, Some(720), None),
                "{preset:?}"
            );
        }
        let json =
            serde_json::to_string(&[VideoCodec::Av1, VideoCodec::Vp9, VideoCodec::H264]).unwrap();
        assert_eq!(json, r#"["av1","vp9","h264"]"#);
    }

    #[test]
    fn an_audio_language_picks_its_track() {
        let thai = AudioChoice::Language("th");
        for preset in [Preset::Compatible, Preset::Best] {
            let args = preset.ytdlp_args(None, None, thai);
            // The best video-only format: a single file's sound would be in
            // another language.
            assert!(pair(&args, "-f", "bv+ba[language=th]/bv*+ba/b"), "{args:?}");
            assert!(!args.contains(&"--audio-multistreams".to_owned()));
        }
        let original = Preset::AudioOriginal.ytdlp_args(None, None, thai);
        assert!(pair(
            &original,
            "-f",
            "ba[acodec^=mp4a][language=th]/ba[language=th]/ba[acodec^=mp4a]/ba/b"
        ));
        let mp3 = Preset::Mp3.ytdlp_args(None, None, thai);
        assert!(pair(&mp3, "-f", "ba[language=th]/ba/b"));

        // Several languages: one track each, the first one played by default.
        let languages = ["th".to_owned(), "en-US".to_owned(), "ja".to_owned()];
        let tracks = AudioChoice::Tracks(&languages);
        let best = Preset::Best.ytdlp_args(Some(1080), None, tracks);
        assert!(pair(
            &best,
            "-f",
            "bv+ba[language=th]+ba[language=en-US]+ba[language=ja]/bv*+ba/b"
        ));
        assert!(best.contains(&"--audio-multistreams".to_owned()));
        assert!(pair(&best, "--postprocessor-args", FIRST_TRACK_DEFAULT));
        assert!(pair(&best, "-S", "res:1080"));
    }
}
