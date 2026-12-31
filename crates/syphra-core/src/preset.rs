use serde::{Deserialize, Serialize};
use ts_rs::TS;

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
    /// best-quality preset; the others ignore it.
    pub fn ytdlp_args(self, max_height: Option<u32>, codec: Option<VideoCodec>) -> Vec<String> {
        let args: Vec<&str> = match self {
            Self::Compatible => {
                let height = compatible_height(max_height);
                return vec![
                    "-f".into(),
                    "bv*+ba/b".into(),
                    "-S".into(),
                    // Many sites don't report codecs; the mp4/m4a container is then the
                    // best hint of H.264/AAC, and outranks a taller WebM or Ogg file.
                    format!("vcodec:h264,ext:mp4:m4a,res:{height},acodec:aac"),
                    "--merge-output-format".into(),
                    "mp4".into(),
                ];
            }
            Self::Best => {
                let mut args = vec!["-f".to_owned(), "bv*+ba/b".to_owned()];
                let sort: Vec<String> = codec
                    .map(|c| format!("vcodec:{}", c.sort_name()))
                    .into_iter()
                    .chain(max_height.map(|h| format!("res:{h}")))
                    .collect();
                if !sort.is_empty() {
                    args.extend(["-S".to_owned(), sort.join(",")]);
                }
                args.extend(["--merge-output-format".to_owned(), "mkv".to_owned()]);
                return args;
            }
            Self::AudioOriginal => vec!["-f", "ba[acodec^=mp4a]/ba/b", "-x"],
            Self::Mp3 => vec![
                "-f",
                "ba/b",
                "-x",
                "--audio-format",
                "mp3",
                "--audio-quality",
                "0",
            ],
        };
        args.into_iter().map(str::to_owned).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn height_caps() {
        let compat = Preset::Compatible.ytdlp_args(Some(720), None);
        assert!(compat.contains(&"vcodec:h264,ext:mp4:m4a,res:720,acodec:aac".to_owned()));
        // H.264 tops out at 1080p on YouTube, so a higher cap stays at 1080.
        let compat = Preset::Compatible.ytdlp_args(Some(2160), None);
        assert!(compat.contains(&"vcodec:h264,ext:mp4:m4a,res:1080,acodec:aac".to_owned()));

        let best = Preset::Best.ytdlp_args(None, None);
        assert!(!best.contains(&"-S".to_owned()));
        let best = Preset::Best.ytdlp_args(Some(1440), None);
        assert!(best.windows(2).any(|w| w == ["-S", "res:1440"]));

        assert_eq!(
            Preset::Mp3.ytdlp_args(Some(720), None),
            Preset::Mp3.ytdlp_args(None, None)
        );
    }

    #[test]
    fn a_codec_comes_before_the_height_for_best_quality_only() {
        let best = Preset::Best.ytdlp_args(Some(1080), Some(VideoCodec::H264));
        assert!(best.windows(2).any(|w| w == ["-S", "vcodec:h264,res:1080"]));
        let best = Preset::Best.ytdlp_args(None, Some(VideoCodec::Av1));
        assert!(best.windows(2).any(|w| w == ["-S", "vcodec:av01"]));
        let best = Preset::Best.ytdlp_args(None, Some(VideoCodec::Vp9));
        assert!(best.windows(2).any(|w| w == ["-S", "vcodec:vp9"]));
        // MP4 is H.264 whatever is chosen, and audio has no video codec.
        for preset in [Preset::Compatible, Preset::AudioOriginal, Preset::Mp3] {
            assert_eq!(
                preset.ytdlp_args(Some(720), Some(VideoCodec::Av1)),
                preset.ytdlp_args(Some(720), None),
                "{preset:?}"
            );
        }
        let json =
            serde_json::to_string(&[VideoCodec::Av1, VideoCodec::Vp9, VideoCodec::H264]).unwrap();
        assert_eq!(json, r#"["av1","vp9","h264"]"#);
    }
}
