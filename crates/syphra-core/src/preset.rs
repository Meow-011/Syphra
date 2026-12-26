use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// User-facing download presets; the raw format picker comes later (advanced mode).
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

impl Preset {
    pub fn is_audio_only(self) -> bool {
        matches!(self, Self::AudioOriginal | Self::Mp3)
    }

    /// yt-dlp arguments selecting formats and output containers for this preset.
    pub fn ytdlp_args(self) -> &'static [&'static str] {
        match self {
            Self::Compatible => &[
                "-f",
                "bv*+ba/b",
                "-S",
                "vcodec:h264,res:1080,acodec:aac",
                "--merge-output-format",
                "mp4",
            ],
            Self::Best => &["-f", "bv*+ba/b", "--merge-output-format", "mkv"],
            Self::AudioOriginal => &["-f", "ba[acodec^=mp4a]/ba/b", "-x"],
            Self::Mp3 => &[
                "-f",
                "ba/b",
                "-x",
                "--audio-format",
                "mp3",
                "--audio-quality",
                "0",
            ],
        }
    }
}
