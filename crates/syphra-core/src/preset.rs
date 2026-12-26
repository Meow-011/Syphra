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
    pub fn ytdlp_args(self, max_height: Option<u32>) -> Vec<String> {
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
                if let Some(h) = max_height {
                    args.extend(["-S".to_owned(), format!("res:{h}")]);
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
        let compat = Preset::Compatible.ytdlp_args(Some(720));
        assert!(compat.contains(&"vcodec:h264,ext:mp4:m4a,res:720,acodec:aac".to_owned()));
        // H.264 tops out at 1080p on YouTube, so a higher cap stays at 1080.
        let compat = Preset::Compatible.ytdlp_args(Some(2160));
        assert!(compat.contains(&"vcodec:h264,ext:mp4:m4a,res:1080,acodec:aac".to_owned()));

        let best = Preset::Best.ytdlp_args(None);
        assert!(!best.contains(&"-S".to_owned()));
        let best = Preset::Best.ytdlp_args(Some(1440));
        assert!(best.windows(2).any(|w| w == ["-S", "res:1440"]));

        assert_eq!(
            Preset::Mp3.ytdlp_args(Some(720)),
            Preset::Mp3.ytdlp_args(None)
        );
    }
}
