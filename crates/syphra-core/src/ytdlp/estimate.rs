//! What each preset would download. For each preset and height cap this picks the
//! formats yt-dlp would pick (the `-f` / `-S` arguments in `preset.rs`, then the
//! site's own sort order and yt-dlp's default one), describes their streams and
//! adds up their sizes. Only an estimate: sites often report approximate sizes,
//! and some report none, in which case the size is unknown. Also sums up the
//! formats on offer, and the audio languages with each preset's track in them.

use std::{cmp::Ordering, collections::BTreeMap};

use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;

use super::json::{num, string};
use crate::{
    options::{MAX_AUDIO_TRACKS, valid_lang},
    preset::{Preset, VideoCodec, compatible_height},
};

/// Height caps the UI offers when a video lists none of its own. The UI's copy:
/// `HEIGHT_CHOICES` in `messages.ts`.
pub const STANDARD_HEIGHTS: [u32; 7] = [4320, 2160, 1440, 1080, 720, 480, 360];

/// Typical average bitrate of LAME's best VBR setting (`--audio-quality 0`), bits/s.
const MP3_V0_BITS_PER_SEC: f64 = 245_000.0;

/// Resolutions and audio tracks listed at most.
const MAX_VIDEO_OFFERS: usize = 12;
const MAX_AUDIO_OFFERS: usize = 12;

/// Ranks of the limits in the compatible preset's sort (`vcodec:h264`, `acodec:aac`)
/// and of yt-dlp's default `hdr:12`.
const H264: f64 = 5.0;
const AAC: f64 = 8.0;
const HDR12: f64 = 7.0;
/// Rank of the codec "none" (no such stream).
const NO_CODEC: f64 = 0.5;
/// `language_preference` of a video's original audio track on YouTube (yt-dlp's
/// `PREFERRED_LANG_VALUE`); its dubbed tracks have less.
const ORIGINAL_LANGUAGE: f64 = 10.0;

/// What a preset and height cap (and, for the best-quality preset, a codec
/// preference) are expected to download.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct FormatPick {
    pub preset: Preset,
    /// The height cap it is for (`None`: no cap). Audio presets have one entry, `None`.
    pub max_height: Option<u32>,
    /// The video codec preferred (`None`: none). Only the best-quality preset has
    /// entries for each; the others have `None` only.
    pub video_codec: Option<VideoCodec>,
    /// Resolution (shorter side) of the video expected; `None` for audio.
    pub height: Option<u32>,
    /// Approximate size of the whole file, in bytes; `None` when the site doesn't
    /// report enough to tell.
    pub bytes: Option<f64>,
    /// The video stream; `None` for audio presets.
    pub video: Option<VideoStream>,
    /// The audio stream as downloaded, before any conversion to MP3.
    pub audio: Option<AudioStream>,
    /// Extension of the finished file ("mp4", "mkv", "m4a", "opus", "mp3"…), when known.
    pub ext: Option<String>,
    /// The best video-only format under the same cap and codec: what an audio
    /// language chosen comes with (`bv+ba[language=…]`, see `preset.rs`).
    /// `None` for audio presets, and where every format with video has sound.
    pub video_only: Option<VideoOnly>,
}

/// A video-only format a preset would take.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct VideoOnly {
    /// Resolution (shorter side), when the site says.
    pub height: Option<u32>,
    /// Approximate size in bytes, when the site reports enough to tell.
    pub bytes: Option<f64>,
    pub video: VideoStream,
}

/// One audio language of a video with several (dubbed tracks).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct AudioLanguage {
    /// The site's code for it ("en-US", "th", "zh-Hans", "en-US-desc"…), as
    /// `DownloadOptions::audio_language` takes it.
    pub code: String,
    /// The video's original language, as the site marks it.
    pub original: bool,
    /// The track each preset would download in this language.
    pub tracks: Vec<LanguageTrack>,
}

/// The audio track a preset would download in one language.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct LanguageTrack {
    pub preset: Preset,
    /// Approximate size in bytes (as MP3 for that preset), when known.
    pub bytes: Option<f64>,
    /// The stream as downloaded, before any conversion to MP3.
    pub audio: AudioStream,
    /// Extension of an audio preset's file ("m4a", "opus", "mp3"…); `None` for
    /// video presets, which merge it with the video.
    pub ext: Option<String>,
}

/// A video stream as the site describes it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct VideoStream {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    /// Codec family ("av1", "vp9", "h265", "h264"…), or the site's own name for others.
    pub codec: Option<String>,
    /// "SDR", "HDR10", "HLG", "DV"…, when the site says.
    pub dynamic_range: Option<String>,
    /// Kbit/s.
    pub bitrate: Option<f64>,
}

/// An audio stream as the site describes it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct AudioStream {
    /// Codec family ("opus", "aac", "mp3"…), or the site's own name for others.
    pub codec: Option<String>,
    /// Kbit/s.
    pub bitrate: Option<f64>,
    /// Hz.
    pub sample_rate: Option<f64>,
    pub channels: Option<u32>,
    /// Language code of the track, when the site says (videos with dubbed tracks).
    pub language: Option<String>,
}

/// One resolution on offer.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct VideoOffer {
    /// Shorter side in pixels.
    pub height: u32,
    /// Highest frame rate at this resolution.
    pub fps: Option<f64>,
    /// Codec families at this resolution, best first (empty when the site doesn't say).
    pub codecs: Vec<String>,
    /// Some rendition at this resolution is HDR.
    pub hdr: bool,
}

/// One audio codec on offer (per language, for videos with several audio tracks).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct AudioOffer {
    pub codec: String,
    /// Highest bitrate on offer, kbit/s.
    pub bitrate: Option<f64>,
    pub channels: Option<u32>,
    pub language: Option<String>,
}

/// What format selection needs to know about one entry of `formats`, plus what
/// describes its streams.
#[derive(Debug, Clone, Default)]
pub(super) struct Format {
    /// Shorter side in pixels, like yt-dlp's `res` (0 when unknown).
    res: u32,
    has_video: bool,
    has_audio: bool,
    /// Codec ranks in yt-dlp's order (higher is better; `None`: not reported).
    vcodec: Option<f64>,
    acodec: Option<f64>,
    vcodec_name: String,
    acodec_name: String,
    ext: String,
    video_ext: f64,
    audio_ext: f64,
    width: Option<u32>,
    height: Option<u32>,
    fps: Option<f64>,
    hdr: Option<f64>,
    dynamic_range: Option<String>,
    channels: Option<f64>,
    /// Hz.
    asr: Option<f64>,
    language: Option<String>,
    preference: f64,
    language_preference: f64,
    /// Where the stream comes from, as the site ranks it (YouTube ranks its
    /// "Premium" streams first).
    source_preference: f64,
    quality: f64,
    /// `filesize`, else `filesize_approx`: what yt-dlp sorts by.
    reported_size: Option<f64>,
    /// Kbit/s.
    tbr: Option<f64>,
    vbr: Option<f64>,
    abr: Option<f64>,
    proto: f64,
}

impl Format {
    /// Bytes: as reported, else from the average bitrate and the duration.
    fn size(&self, duration: Option<f64>) -> Option<f64> {
        self.reported_size
            .or_else(|| Some(self.tbr? * 125.0 * duration?))
            .filter(|s| *s > 0.0)
    }

    /// Bytes of the audio stream alone, for a format that also carries video.
    fn audio_size(&self, duration: Option<f64>) -> Option<f64> {
        Some(self.abr? * 125.0 * duration?).filter(|s| *s > 0.0)
    }

    fn video_stream(&self) -> VideoStream {
        VideoStream {
            width: self.width,
            height: self.height,
            fps: self.fps.filter(|n| *n > 0.0),
            codec: codec_family(&self.vcodec_name),
            dynamic_range: self.dynamic_range.clone(),
            // A file with sound reports its total bitrate, not the video's.
            bitrate: self.vbr.or(if self.has_audio { None } else { self.tbr }),
        }
    }

    fn audio_stream(&self) -> AudioStream {
        AudioStream {
            codec: codec_family(&self.acodec_name),
            bitrate: self.abr.or(if self.has_video { None } else { self.tbr }),
            sample_rate: self.asr,
            channels: self.channel_count(),
            language: self.language.clone(),
        }
    }

    fn channel_count(&self) -> Option<u32> {
        self.channels
            .map(|c| c.round())
            .filter(|c| *c >= 1.0 && *c <= 64.0)
            .map(|c| c as u32)
    }

    /// Its value for one sort field, as yt-dlp reads it (`None`: unknown).
    fn value(&self, field: Field) -> Option<f64> {
        let flag = |on: bool| Some(f64::from(u8::from(on)));
        match field {
            Field::HasVideo => flag(self.has_video),
            Field::HasAudio => flag(self.has_audio),
            Field::Preference => Some(self.preference),
            Field::Language => Some(self.language_preference),
            Field::Quality => Some(self.quality),
            Field::Res => Some(f64::from(self.res)),
            Field::Fps => self.fps,
            Field::DynamicRange => self.hdr,
            Field::Source => Some(self.source_preference),
            Field::VideoCodec => self.vcodec,
            Field::Channels => self.channels,
            Field::AudioCodec => self.acodec,
            Field::Size => self.reported_size,
            // The first of them that is reported.
            Field::Bitrate => self.tbr.filter(|n| *n > 0.0).or(self.vbr).or(self.abr),
            Field::SampleRate => self.asr,
            Field::Proto => Some(self.proto),
            Field::VideoExt => Some(self.video_ext),
            Field::AudioExt => Some(self.audio_ext),
        }
    }
}

// Codec names as sites write them (prefixes), where the ranks and the families
// below group them alike.
const AV1_NAMES: &[&str] = &["av01", "av1"];
const VP9_NAMES: &[&str] = &["vp09", "vp9"];
const H265_NAMES: &[&str] = &["hev", "hvc", "h265", "x265"];
const H264_NAMES: &[&str] = &["avc", "h264", "x264"];
const VP8_NAMES: &[&str] = &["vp08", "vp8"];
const AC4_NAMES: &[&str] = &["ac-4", "ac4"];
const EAC3_NAMES: &[&str] = &["ec-3", "eac3", "e-ac-3", "eac-3", "ec3"];
const AC3_NAMES: &[&str] = &["ac-3", "ac3"];

fn starts_with_any(s: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|p| s.starts_with(p))
}

/// yt-dlp's `vcodec` order: av01 > vp9.2 > vp9 > h265 > h264 > vp8 > h263 > theora > other.
fn vcodec_rank(codec: &str) -> f64 {
    let c = codec.to_ascii_lowercase();
    if starts_with_any(&c, AV1_NAMES) {
        9.0
    } else if starts_with_any(&c, &["vp09.02", "vp9.2", "vp9.02", "vp09.2"]) {
        8.0
    } else if starts_with_any(&c, VP9_NAMES) {
        7.0
    } else if starts_with_any(&c, H265_NAMES) {
        6.0
    } else if starts_with_any(&c, H264_NAMES) {
        H264
    } else if starts_with_any(&c, VP8_NAMES) {
        4.0
    } else if starts_with_any(&c, &["mp4v", "h263"]) {
        3.0
    } else if c.starts_with("theora") {
        2.0
    } else {
        1.0
    }
}

/// yt-dlp's `acodec` order: flac > wav > opus > vorbis > aac > mp4a > mp3 > ac4 > eac3 > ac3 > dts.
fn acodec_rank(codec: &str) -> f64 {
    let c = codec.to_ascii_lowercase();
    if starts_with_any(&c, &["flac", "alac"]) {
        12.0
    } else if starts_with_any(&c, &["wav", "aiff"]) {
        11.0
    } else if c.starts_with("opus") {
        10.0
    } else if starts_with_any(&c, &["vorbis", "ogg"]) {
        9.0
    } else if c.starts_with("aac") {
        AAC
    } else if starts_with_any(&c, &["mp4a", "m4a", "mp4"]) {
        7.0
    } else if c.starts_with("mp3") {
        6.0
    } else if starts_with_any(&c, AC4_NAMES) {
        5.0
    } else if starts_with_any(&c, EAC3_NAMES) {
        4.0
    } else if starts_with_any(&c, AC3_NAMES) {
        3.0
    } else if c.starts_with("dts") {
        2.0
    } else {
        1.0
    }
}

/// The family of a codec as sites write it ("avc1.640028" → "h264", "mp4a.40.2" →
/// "aac"); the name's first part for others; `None` for "none" or no codec.
fn codec_family(raw: &str) -> Option<String> {
    let c = raw.trim().to_ascii_lowercase();
    if c.is_empty() || c == "none" {
        return None;
    }
    let family = if starts_with_any(&c, AV1_NAMES) {
        "av1"
    } else if starts_with_any(&c, VP9_NAMES) {
        "vp9"
    } else if starts_with_any(&c, H265_NAMES) {
        "h265"
    } else if starts_with_any(&c, H264_NAMES) {
        "h264"
    } else if starts_with_any(&c, VP8_NAMES) {
        "vp8"
    } else if c.starts_with("mp4v") {
        "mpeg4"
    } else if c.starts_with("theora") {
        "theora"
    } else if c.starts_with("opus") {
        "opus"
    } else if c.starts_with("vorbis") {
        "vorbis"
    } else if starts_with_any(&c, &["mp4a", "aac"]) {
        "aac"
    } else if c.starts_with("mp3") {
        "mp3"
    } else if c.starts_with("flac") {
        "flac"
    } else if c.starts_with("alac") {
        "alac"
    } else if starts_with_any(&c, EAC3_NAMES) {
        "eac3"
    } else if starts_with_any(&c, AC4_NAMES) {
        "ac4"
    } else if starts_with_any(&c, AC3_NAMES) {
        "ac3"
    } else if c.starts_with("dts") {
        "dts"
    } else if starts_with_any(&c, &["pcm", "wav", "lpcm"]) {
        "pcm"
    } else {
        let name: String = c.split('.').next().unwrap_or(&c).chars().take(16).collect();
        return Some(name);
    };
    Some(family.to_owned())
}

/// The file `-x` makes from an audio stream it keeps as it is (yt-dlp's
/// `FFmpegExtractAudio` with the "best" codec); other codecs become MP3.
fn extracted_ext(codec: Option<&str>) -> Option<String> {
    let ext = match codec? {
        "aac" | "alac" => "m4a",
        "opus" => "opus",
        "vorbis" => "ogg",
        "flac" => "flac",
        _ => "mp3",
    };
    Some(ext.to_owned())
}

fn video_ext_rank(ext: &str) -> f64 {
    match ext {
        "mp4" => 5.0,
        "mov" => 4.0,
        "webm" => 3.0,
        "flv" => 2.0,
        "none" => 0.0,
        _ => 1.0,
    }
}

fn audio_ext_rank(ext: &str) -> f64 {
    match ext {
        "m4a" => 7.0,
        "aac" => 6.0,
        "mp3" => 5.0,
        "ogg" => 4.0,
        "opus" => 3.0,
        "webm" => 2.0,
        "none" => 0.0,
        _ => 1.0,
    }
}

/// yt-dlp's `dynamic_range` order: dv > hdr12 > hdr10+ > hdr10 > hlg > other > sdr.
fn hdr_rank(range: &str) -> f64 {
    match range.to_ascii_lowercase().as_str() {
        "dv" => 8.0,
        "hdr12" | "12" => HDR12,
        "hdr10+" | "10+" => 6.0,
        "hdr10" | "10" => 5.0,
        "hlg" => 4.0,
        "sdr" => 2.0,
        _ => 3.0,
    }
}

/// yt-dlp's `proto` order: https > http > m3u8 > dash > others.
fn proto_rank(proto: &str) -> f64 {
    let p = proto.to_ascii_lowercase();
    if p == "https" || p == "ftps" {
        10.0
    } else if p == "http" || p == "ftp" {
        9.0
    } else if p.starts_with("m3u8") {
        8.0
    } else if p.ends_with("dash") || p.contains("dash_") {
        7.0
    } else {
        4.0
    }
}

fn pixels(f: &Value, key: &str) -> Option<u32> {
    num(f, key)
        .filter(|n| *n > 0.0 && *n < 100_000.0)
        .map(|n| n.round() as u32)
}

/// The shorter side of a rendition, as yt-dlp's `res` sort field measures it.
pub(crate) fn resolution(f: &Value) -> Option<u32> {
    let dims: Vec<f64> = ["height", "width"]
        .into_iter()
        .filter_map(|k| num(f, k))
        .filter(|n| *n > 0.0)
        .collect();
    dims.into_iter().reduce(f64::min).map(|n| n.round() as u32)
}

fn parse_format(f: &Value) -> Option<Format> {
    if f.get("has_drm").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    // A missing codec counts as present (yt-dlp: anything but "none").
    let vcodec = string(f, "vcodec");
    let acodec = string(f, "acodec");
    let has_video = vcodec != Some("none");
    let has_audio = acodec != Some("none");
    if !has_video && !has_audio {
        return None; // storyboards and other images
    }
    let ext = string(f, "ext").unwrap_or("");
    let video_ext = string(f, "video_ext").unwrap_or(if has_video { ext } else { "none" });
    let audio_ext =
        string(f, "audio_ext").unwrap_or(if has_audio && !has_video { ext } else { "none" });
    let rank_codec = |codec: Option<&str>, rank: fn(&str) -> f64| match codec {
        None => None,
        Some("none") => Some(NO_CODEC),
        Some(c) => Some(rank(c)),
    };
    let dynamic_range = string(f, "dynamic_range")
        .map(str::trim)
        .filter(|d| !d.is_empty() && d.len() <= 16);
    let language = string(f, "language")
        .map(str::trim)
        .filter(|l| !l.is_empty() && l.len() <= 16);
    Some(Format {
        res: resolution(f).unwrap_or(0),
        has_video,
        has_audio,
        vcodec: rank_codec(vcodec, vcodec_rank),
        acodec: rank_codec(acodec, acodec_rank),
        vcodec_name: vcodec.unwrap_or("").to_owned(),
        acodec_name: acodec.unwrap_or("").to_owned(),
        ext: ext.trim().to_ascii_lowercase(),
        video_ext: video_ext_rank(video_ext),
        audio_ext: audio_ext_rank(audio_ext),
        width: pixels(f, "width"),
        height: pixels(f, "height"),
        fps: num(f, "fps"),
        hdr: dynamic_range.map(hdr_rank),
        dynamic_range: dynamic_range.map(str::to_owned),
        channels: num(f, "audio_channels"),
        asr: num(f, "asr").filter(|n| *n > 0.0),
        language: language.map(str::to_owned),
        preference: num(f, "preference").unwrap_or(-1.0),
        language_preference: num(f, "language_preference").unwrap_or(-1.0),
        source_preference: num(f, "source_preference").unwrap_or(-1.0),
        quality: num(f, "quality").unwrap_or(-1.0),
        reported_size: num(f, "filesize").or_else(|| num(f, "filesize_approx")),
        tbr: num(f, "tbr"),
        vbr: num(f, "vbr").filter(|n| *n > 0.0),
        abr: num(f, "abr").filter(|n| *n > 0.0),
        proto: proto_rank(string(f, "protocol").unwrap_or("")),
    })
}

/// The usable formats of `yt-dlp -J`'s `formats` array.
pub(super) fn parse_formats(formats: Option<&Value>) -> Vec<Format> {
    formats
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(parse_format)
        .collect()
}

/// One sort field in yt-dlp's manner: unknown values last; with a limit, values at
/// or below it first (largest first), then the rest (smallest first).
fn rank(value: Option<f64>, limit: Option<f64>) -> [f64; 2] {
    match (value, limit) {
        (None, _) => [-1.0, 0.0],
        (Some(v), Some(l)) if v > l => [0.0, -v],
        (Some(v), _) => [1.0, v],
    }
}

/// One of yt-dlp's sort fields (`-S`), those the estimate follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    /// `hasvid`
    HasVideo,
    /// `ie_pref`: the site's own preference.
    Preference,
    /// `lang`: the site's preference among audio languages.
    Language,
    Quality,
    Res,
    Fps,
    /// `hdr`
    DynamicRange,
    /// `source`
    Source,
    VideoCodec,
    Channels,
    AudioCodec,
    /// `size`: `filesize`, else `filesize_approx`.
    Size,
    /// `br`: `tbr`, else `vbr`, else `abr`.
    Bitrate,
    /// `asr`
    SampleRate,
    Proto,
    /// `vext`
    VideoExt,
    /// `aext`
    AudioExt,
    /// `hasaud`
    HasAudio,
}

/// A sort field and its limit (`res:720`), in [`rank`]'s scale.
#[derive(Debug, Clone, Copy)]
struct SortField(Field, Option<f64>);

/// What yt-dlp sorts by after the `-S` given and the site's own fields: its
/// `FormatSorter.default`, but for `hidden`, `aud_or_vid` and `id`.
const DEFAULT_ORDER: [SortField; 16] = [
    SortField(Field::Language, None),
    SortField(Field::Quality, None),
    SortField(Field::Res, None),
    SortField(Field::Fps, None),
    SortField(Field::DynamicRange, Some(HDR12)),
    SortField(Field::VideoCodec, None),
    SortField(Field::Channels, None),
    SortField(Field::AudioCodec, None),
    SortField(Field::Size, None),
    SortField(Field::Bitrate, None),
    SortField(Field::SampleRate, None),
    SortField(Field::Proto, None),
    SortField(Field::VideoExt, None),
    SortField(Field::AudioExt, None),
    SortField(Field::HasAudio, None),
    SortField(Field::Source, None),
];

/// The site's own sort fields (`_format_sort_fields` in `yt-dlp -J`), which come
/// after the `-S` given and before yt-dlp's default order. YouTube's put the
/// stream's source before its codec (its "Premium" streams first) and the audio
/// language after the audio codec.
#[derive(Debug, Clone, Default)]
pub(super) struct SiteOrder(Vec<SortField>);

/// The site's sort fields, from `_format_sort_fields`. Those the estimate doesn't
/// follow are left out (as are reversed `+field` and closest `~field` ones).
pub(super) fn site_order(fields: Option<&Value>) -> SiteOrder {
    let fields = fields
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .flat_map(sort_fields)
        .collect();
    SiteOrder(fields)
}

/// The fields one `-S` entry ("res:720", "hdr:12", "codec:avc:m4a") stands for.
fn sort_fields(entry: &str) -> Vec<SortField> {
    let entry = entry.trim();
    if entry.starts_with(['+', '~']) {
        return Vec::new();
    }
    let (name, limit) = match entry.split_once(':') {
        Some((name, limit)) => (name, Some(limit)),
        None => (entry, None),
    };
    let plain = |field| vec![SortField(field, None)];
    match name {
        "hasvid" => plain(Field::HasVideo),
        "hasaud" => plain(Field::HasAudio),
        "ie_pref" => plain(Field::Preference),
        "lang" => plain(Field::Language),
        "quality" => plain(Field::Quality),
        "res" | "height" | "width" => vec![SortField(
            Field::Res,
            limit.and_then(|l| l.parse::<f64>().ok()),
        )],
        "fps" => plain(Field::Fps),
        "hdr" => vec![SortField(Field::DynamicRange, limit.map(hdr_rank))],
        "source" => plain(Field::Source),
        "vcodec" => vec![SortField(Field::VideoCodec, limit.map(vcodec_rank))],
        "acodec" => vec![SortField(Field::AudioCodec, limit.map(acodec_rank))],
        // Video, then audio: "codec:avc:m4a".
        "codec" => {
            let mut limits = limit.into_iter().flat_map(|l| l.split(':'));
            let video = limits.next().map(vcodec_rank);
            let audio = limits.next().map(acodec_rank);
            vec![
                SortField(Field::VideoCodec, video),
                SortField(Field::AudioCodec, audio),
            ]
        }
        // The extensions' order is fixed here; a limit makes no difference to the
        // ones Syphra's presets give (the best of each).
        "ext" => vec![
            SortField(Field::VideoExt, None),
            SortField(Field::AudioExt, None),
        ],
        "vext" => plain(Field::VideoExt),
        "aext" => plain(Field::AudioExt),
        "channels" => plain(Field::Channels),
        "size" | "filesize" | "fs_approx" => plain(Field::Size),
        "br" | "tbr" | "vbr" | "abr" => plain(Field::Bitrate),
        "asr" => plain(Field::SampleRate),
        "proto" => plain(Field::Proto),
        _ => Vec::new(),
    }
}

/// The order yt-dlp sorts formats in for one download.
#[derive(Debug, Clone)]
struct Sort(Vec<SortField>);

impl Sort {
    /// `hasvid` and `ie_pref` first (yt-dlp's priority fields), then `given` (the
    /// preset's `-S`), the site's own fields and yt-dlp's default order. A field
    /// counts where it first appears, so `res:720` given outranks the site's `res`.
    fn new(given: &[SortField], site: &SiteOrder) -> Self {
        let first = [
            SortField(Field::HasVideo, None),
            SortField(Field::Preference, None),
        ];
        let mut fields: Vec<SortField> = Vec::new();
        for field in first
            .iter()
            .chain(given)
            .chain(&site.0)
            .chain(&DEFAULT_ORDER)
        {
            if !fields.iter().any(|seen| seen.0 == field.0) {
                fields.push(*field);
            }
        }
        Self(fields)
    }

    /// The `-S` `preset` gives yt-dlp under the height cap `cap`, preferring
    /// `codec` (preset.rs).
    fn for_preset(
        preset: Preset,
        cap: Option<u32>,
        codec: Option<VideoCodec>,
        site: &SiteOrder,
    ) -> Self {
        let given = match preset {
            Preset::Compatible => vec![
                SortField(Field::VideoCodec, Some(H264)),
                SortField(Field::VideoExt, None),
                SortField(Field::AudioExt, None),
                SortField(Field::Res, Some(f64::from(compatible_height(cap)))),
                SortField(Field::AudioCodec, Some(AAC)),
            ],
            Preset::Best => codec
                .map(|c| SortField(Field::VideoCodec, Some(vcodec_rank(c.sort_name()))))
                .into_iter()
                .chain(cap.map(|h| SortField(Field::Res, Some(f64::from(h)))))
                .collect(),
            Preset::AudioOriginal | Preset::Mp3 => Vec::new(),
        };
        Self::new(&given, site)
    }

    fn key(&self, f: &Format) -> Vec<f64> {
        self.0
            .iter()
            .flat_map(|&SortField(field, limit)| rank(f.value(field), limit))
            .collect()
    }
}

fn compare(a: &[f64], b: &[f64]) -> Ordering {
    a.iter()
        .zip(b)
        .map(|(x, y)| x.partial_cmp(y).unwrap_or(Ordering::Equal))
        .find(|o| o.is_ne())
        .unwrap_or(Ordering::Equal)
}

fn best<'a>(
    formats: &'a [Format],
    sort: &Sort,
    accept: impl Fn(&Format) -> bool,
) -> Option<&'a Format> {
    formats
        .iter()
        .filter(|f| accept(f))
        .max_by(|a, b| compare(&sort.key(a), &sort.key(b)))
}

fn audio_only(f: &Format) -> bool {
    f.has_audio && !f.has_video
}

fn video_only(f: &Format) -> bool {
    f.has_video && !f.has_audio
}

/// `-f bv*+ba/b`: the best video (with or without sound) plus the best audio-only
/// format; just the video when it already has sound; else the best single file.
/// When every format lacks video, or every one lacks sound, `b` takes the best of
/// them all (yt-dlp's rule for such "incomplete" format lists).
fn video_and_audio<'a>(formats: &'a [Format], sort: &Sort) -> Option<Vec<&'a Format>> {
    let video = best(formats, sort, |f| f.has_video);
    let audio = best(formats, sort, audio_only);
    Some(match (video, audio) {
        (Some(v), Some(_)) if v.has_audio => vec![v],
        (Some(v), Some(a)) => vec![v, a],
        _ => {
            let incomplete =
                formats.iter().all(|f| !f.has_video) || formats.iter().all(|f| !f.has_audio);
            let single = best(formats, sort, |f| f.has_video && f.has_audio)
                .or_else(|| incomplete.then(|| best(formats, sort, |_| true)).flatten())?;
            vec![single]
        }
    })
}

fn video_pick(
    preset: Preset,
    cap: Option<u32>,
    codec: Option<VideoCodec>,
    chosen: &[&Format],
    duration: Option<f64>,
) -> FormatPick {
    let video = chosen.iter().find(|f| f.has_video);
    // The audio-only format when two are merged, else the single file's sound.
    let audio = chosen.iter().rev().find(|f| f.has_audio);
    let ext = if chosen.len() > 1 {
        Some(
            if preset == Preset::Compatible {
                "mp4"
            } else {
                "mkv"
            }
            .to_owned(),
        )
    } else {
        chosen
            .first()
            .map(|f| f.ext.clone())
            .filter(|e| !e.is_empty())
    };
    FormatPick {
        preset,
        max_height: cap,
        video_codec: codec,
        height: video.map(|f| f.res).filter(|r| *r > 0),
        bytes: chosen.iter().map(|f| f.size(duration)).sum::<Option<f64>>(),
        video: video.map(|f| f.video_stream()),
        audio: audio.map(|f| f.audio_stream()),
        ext,
        video_only: None,
    }
}

/// Bytes of `source` converted to MP3 at LAME's best VBR setting, or as it is
/// when it already is MP3.
fn mp3_bytes(source: &Format, duration: Option<f64>) -> Option<f64> {
    if audio_only(source) && source.acodec_name.to_ascii_lowercase().starts_with("mp3") {
        source.size(duration)
    } else {
        duration
            .map(|d| d * MP3_V0_BITS_PER_SEC / 8.0)
            .filter(|b| *b > 0.0)
    }
}

fn audio_pick(
    preset: Preset,
    formats: &[Format],
    sort: &Sort,
    duration: Option<f64>,
) -> Option<FormatPick> {
    let any_audio = || best(formats, sort, audio_only);
    let single_file = || best(formats, sort, |f| f.has_video && f.has_audio);
    let (source, bytes, ext) = match preset {
        // `-f ba[acodec^=mp4a]/ba/b -x`: the stream is kept as it is.
        Preset::AudioOriginal => {
            let source = best(formats, sort, |f| {
                audio_only(f) && f.acodec_name.starts_with("mp4a")
            })
            .or_else(any_audio)
            .or_else(single_file)?;
            let bytes = if audio_only(source) {
                source.size(duration)
            } else {
                source.audio_size(duration)
            };
            let ext = extracted_ext(codec_family(&source.acodec_name).as_deref());
            (source, bytes, ext)
        }
        // `-f ba/b -x --audio-format mp3 --audio-quality 0`: converted unless already MP3.
        _ => {
            let source = any_audio().or_else(single_file)?;
            (source, mp3_bytes(source, duration), Some("mp3".to_owned()))
        }
    };
    Some(FormatPick {
        preset,
        max_height: None,
        video_codec: None,
        height: None,
        bytes,
        video: None,
        audio: source.has_audio.then(|| source.audio_stream()),
        ext,
        video_only: None,
    })
}

/// What every preset would download, for no cap and for each of `heights` and the
/// standard caps, and with each codec preferred for the best-quality preset.
/// `formats` comes from [`parse_formats`], `site` from [`site_order`].
pub(super) fn format_picks(
    formats: &[Format],
    site: &SiteOrder,
    duration: Option<f64>,
    heights: &[u32],
) -> Vec<FormatPick> {
    if formats.is_empty() {
        return Vec::new();
    }
    let duration = duration.filter(|d| d.is_finite() && *d > 0.0);

    let mut caps: Vec<u32> = heights.iter().chain(&STANDARD_HEIGHTS).copied().collect();
    caps.sort_unstable_by(|a, b| b.cmp(a));
    caps.dedup();
    let caps: Vec<Option<u32>> = std::iter::once(None)
        .chain(caps.into_iter().map(Some))
        .collect();

    let mut out = Vec::new();
    let best_codecs = [
        None,
        Some(VideoCodec::Av1),
        Some(VideoCodec::Vp9),
        Some(VideoCodec::H264),
    ];
    for (preset, codecs) in [
        (Preset::Compatible, &best_codecs[..1]),
        (Preset::Best, &best_codecs[..]),
    ] {
        for &codec in codecs {
            for &cap in &caps {
                let sort = Sort::for_preset(preset, cap, codec, site);
                if let Some(chosen) = video_and_audio(formats, &sort) {
                    let mut pick = video_pick(preset, cap, codec, &chosen, duration);
                    pick.video_only = best(formats, &sort, video_only).map(|f| VideoOnly {
                        height: (f.res > 0).then_some(f.res),
                        bytes: f.size(duration),
                        video: f.video_stream(),
                    });
                    out.push(pick);
                }
            }
        }
    }
    for preset in [Preset::AudioOriginal, Preset::Mp3] {
        let sort = Sort::for_preset(preset, None, None, site);
        out.extend(audio_pick(preset, formats, &sort, duration));
    }
    out
}

/// The audio languages of `formats`' audio-only tracks, when there are two or
/// more: the original first (as the site marks it), then by code, at most as
/// many as one file may carry. Each comes with every preset's track in it.
/// Codes a format filter can't take are left out (`options::valid_lang`).
pub(super) fn audio_languages(
    formats: &[Format],
    site: &SiteOrder,
    duration: Option<f64>,
) -> Vec<AudioLanguage> {
    let duration = duration.filter(|d| d.is_finite() && *d > 0.0);
    let mut found: Vec<(&str, bool)> = Vec::new();
    for f in formats.iter().filter(|f| audio_only(f)) {
        let Some(code) = f.language.as_deref().filter(|c| valid_lang(c)) else {
            continue;
        };
        let original = f.language_preference >= ORIGINAL_LANGUAGE;
        match found.iter_mut().find(|(c, _)| *c == code) {
            Some(seen) => seen.1 |= original,
            None => found.push((code, original)),
        }
    }
    if found.len() < 2 {
        return Vec::new();
    }
    found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    found.truncate(MAX_AUDIO_TRACKS);
    found
        .into_iter()
        .map(|(code, original)| AudioLanguage {
            code: code.to_owned(),
            original,
            tracks: language_tracks(formats, code, site, duration),
        })
        .collect()
}

/// The track each preset would take in the language `code` (see
/// `Preset::format`), sorted as that preset sorts. Video presets sort audio-only
/// formats alike under any height cap or codec: those fields are the same for
/// all of them.
fn language_tracks(
    formats: &[Format],
    code: &str,
    site: &SiteOrder,
    duration: Option<f64>,
) -> Vec<LanguageTrack> {
    let in_language = |f: &Format| audio_only(f) && f.language.as_deref() == Some(code);
    let presets = [
        Preset::Compatible,
        Preset::Best,
        Preset::AudioOriginal,
        Preset::Mp3,
    ];
    presets
        .into_iter()
        .filter_map(|preset| {
            let sort = Sort::for_preset(preset, None, None, site);
            let source = match preset {
                Preset::AudioOriginal => best(formats, &sort, |f| {
                    in_language(f) && f.acodec_name.starts_with("mp4a")
                })
                .or_else(|| best(formats, &sort, in_language)),
                _ => best(formats, &sort, in_language),
            }?;
            let (bytes, ext) = match preset {
                Preset::Compatible | Preset::Best => (source.size(duration), None),
                Preset::AudioOriginal => (
                    source.size(duration),
                    extracted_ext(codec_family(&source.acodec_name).as_deref()),
                ),
                Preset::Mp3 => (mp3_bytes(source, duration), Some("mp3".to_owned())),
            };
            Some(LanguageTrack {
                preset,
                bytes,
                audio: source.audio_stream(),
                ext,
            })
        })
        .collect()
}

/// What one resolution offers, gathered over its formats.
#[derive(Default)]
struct Rendition {
    fps: Option<f64>,
    /// Codec families with their ranks.
    codecs: Vec<(f64, String)>,
    hdr: bool,
}

/// One audio track (codec and language), gathered over its formats.
struct Track {
    codec: String,
    language: Option<String>,
    rank: f64,
    bitrate: Option<f64>,
    channels: Option<u32>,
}

/// The resolutions (highest first) and audio codecs (best first) on offer.
pub(super) fn offers(formats: &[Format]) -> (Vec<VideoOffer>, Vec<AudioOffer>) {
    let mut by_res: BTreeMap<u32, Rendition> = BTreeMap::new();
    for f in formats.iter().filter(|f| f.has_video && f.res > 0) {
        let seen = by_res.entry(f.res).or_default();
        let rate = f.fps.filter(|n| *n > 0.0);
        if rate > seen.fps {
            seen.fps = rate;
        }
        if let Some(family) = codec_family(&f.vcodec_name)
            && !seen.codecs.iter().any(|(_, c)| *c == family)
        {
            seen.codecs.push((vcodec_rank(&f.vcodec_name), family));
        }
        seen.hdr |= f
            .dynamic_range
            .as_deref()
            .is_some_and(|d| !d.eq_ignore_ascii_case("sdr"));
    }
    let video = by_res
        .into_iter()
        .rev()
        .take(MAX_VIDEO_OFFERS)
        .map(|(height, mut seen)| {
            seen.codecs.sort_by(|a, b| b.0.total_cmp(&a.0));
            VideoOffer {
                height,
                fps: seen.fps,
                codecs: seen.codecs.into_iter().map(|(_, c)| c).collect(),
                hdr: seen.hdr,
            }
        })
        .collect();

    // DRC and other variants of a codec merge into one track per language.
    let mut tracks: Vec<Track> = Vec::new();
    for f in formats.iter().filter(|f| f.has_audio) {
        let Some(codec) = codec_family(&f.acodec_name) else {
            continue;
        };
        let stream = f.audio_stream();
        match tracks
            .iter_mut()
            .find(|t| t.codec == codec && t.language == f.language)
        {
            Some(track) => {
                if stream.bitrate > track.bitrate {
                    track.bitrate = stream.bitrate;
                }
                if stream.channels > track.channels {
                    track.channels = stream.channels;
                }
            }
            None => tracks.push(Track {
                codec,
                language: f.language.clone(),
                rank: acodec_rank(&f.acodec_name),
                bitrate: stream.bitrate,
                channels: stream.channels,
            }),
        }
    }
    tracks.sort_by(|a, b| {
        a.language
            .cmp(&b.language)
            .then(b.rank.total_cmp(&a.rank))
            .then(b.bitrate.partial_cmp(&a.bitrate).unwrap_or(Ordering::Equal))
    });
    let audio = tracks
        .into_iter()
        .take(MAX_AUDIO_OFFERS)
        .map(|t| AudioOffer {
            codec: t.codec,
            bitrate: t.bitrate,
            channels: t.channels,
            language: t.language,
        })
        .collect();
    (video, audio)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape of a YouTube format list (sizes made round).
    fn youtube() -> Value {
        serde_json::json!([
            {"format_id":"sb0","ext":"mhtml","vcodec":"none","acodec":"none","protocol":"mhtml"},
            {"format_id":"140","ext":"m4a","vcodec":"none","acodec":"mp4a.40.2","filesize":3_000_000,"tbr":129.5,"abr":129.5,"asr":44100,"audio_channels":2,"protocol":"https","audio_ext":"m4a","video_ext":"none"},
            {"format_id":"251","ext":"webm","vcodec":"none","acodec":"opus","filesize":3_200_000,"tbr":135.0,"abr":135.0,"asr":48000,"audio_channels":2,"protocol":"https","audio_ext":"webm","video_ext":"none"},
            {"format_id":"251-drc","ext":"webm","vcodec":"none","acodec":"opus","filesize":3_100_000,"tbr":132.0,"abr":132.0,"asr":48000,"audio_channels":2,"protocol":"https","audio_ext":"webm","video_ext":"none","preference":-10},
            {"format_id":"18","ext":"mp4","vcodec":"avc1.42001E","acodec":"mp4a.40.2","width":640,"height":360,"fps":30,"filesize_approx":10_000_000,"protocol":"https"},
            {"format_id":"134","ext":"mp4","vcodec":"avc1.4d401e","acodec":"none","width":640,"height":360,"fps":30,"filesize":5_000_000,"protocol":"https"},
            {"format_id":"243","ext":"webm","vcodec":"vp9","acodec":"none","width":640,"height":360,"fps":30,"filesize":4_000_000,"protocol":"https"},
            {"format_id":"136","ext":"mp4","vcodec":"avc1.4d401f","acodec":"none","width":1280,"height":720,"fps":30,"filesize":20_000_000,"protocol":"https"},
            {"format_id":"247","ext":"webm","vcodec":"vp9","acodec":"none","width":1280,"height":720,"fps":30,"filesize":15_000_000,"protocol":"https"},
            {"format_id":"137","ext":"mp4","vcodec":"avc1.640028","acodec":"none","width":1920,"height":1080,"fps":30,"vbr":4500.0,"filesize":40_000_000,"protocol":"https"},
            {"format_id":"248","ext":"webm","vcodec":"vp9","acodec":"none","width":1920,"height":1080,"fps":30,"filesize":30_000_000,"protocol":"https"},
            {"format_id":"399","ext":"mp4","vcodec":"av01.0.08M.08","acodec":"none","width":1920,"height":1080,"fps":30,"vbr":2600.0,"filesize":25_000_000,"protocol":"https"},
            {"format_id":"313","ext":"webm","vcodec":"vp9","acodec":"none","width":3840,"height":2160,"fps":30,"filesize":150_000_000,"protocol":"https"},
            {"format_id":"401","ext":"mp4","vcodec":"av01.0.12M.08","acodec":"none","width":3840,"height":2160,"fps":30,"filesize":120_000_000,"protocol":"https"}
        ])
    }

    /// What each preset would download of `formats`, sorted as by yt-dlp alone.
    fn picks(formats: &Value, duration: Option<f64>, heights: &[u32]) -> Vec<FormatPick> {
        format_picks(
            &parse_formats(Some(formats)),
            &SiteOrder::default(),
            duration,
            heights,
        )
    }

    fn find(list: &[FormatPick], preset: Preset, cap: Option<u32>) -> &FormatPick {
        find_codec(list, preset, cap, None)
    }

    fn find_codec(
        list: &[FormatPick],
        preset: Preset,
        cap: Option<u32>,
        codec: Option<VideoCodec>,
    ) -> &FormatPick {
        list.iter()
            .find(|e| e.preset == preset && e.max_height == cap && e.video_codec == codec)
            .unwrap_or_else(|| panic!("no pick for {preset:?} {cap:?} {codec:?}"))
    }

    #[test]
    fn mirrors_the_presets_format_choice() {
        let list = picks(&youtube(), Some(600.0), &[2160, 1080, 720, 360]);

        // Compatible: H.264 + AAC, never above 1080p.
        let e = find(&list, Preset::Compatible, None);
        assert_eq!((e.bytes, e.height), (Some(43_000_000.0), Some(1080)));
        let e = find(&list, Preset::Compatible, Some(720));
        assert_eq!((e.bytes, e.height), (Some(23_000_000.0), Some(720)));
        assert_eq!(
            find(&list, Preset::Compatible, Some(2160)).bytes,
            Some(43_000_000.0)
        );
        // At 360p the single file with sound (format 18) wins and nothing is merged.
        let e = find(&list, Preset::Compatible, Some(360));
        assert_eq!((e.bytes, e.height), (Some(10_000_000.0), Some(360)));

        // Best: AV1 over VP9 at the same size, Opus audio.
        let e = find(&list, Preset::Best, None);
        assert_eq!((e.bytes, e.height), (Some(123_200_000.0), Some(2160)));
        let e = find(&list, Preset::Best, Some(1080));
        assert_eq!((e.bytes, e.height), (Some(28_200_000.0), Some(1080)));
        // A cap the video doesn't offer: the tallest below it.
        let e = find(&list, Preset::Best, Some(1440));
        assert_eq!(e.height, Some(1080));

        // Audio: the AAC stream as it is; MP3 from its bitrate and the length.
        assert_eq!(
            find(&list, Preset::AudioOriginal, None).bytes,
            Some(3_000_000.0)
        );
        assert_eq!(
            find(&list, Preset::Mp3, None).bytes,
            Some(600.0 * 245_000.0 / 8.0)
        );
        assert!(
            list.iter()
                .filter(|e| e.preset.is_audio_only())
                .all(|e| e.max_height.is_none() && e.height.is_none() && e.video.is_none())
        );
    }

    #[test]
    fn follows_the_sites_own_order() {
        let formats = serde_json::json!([
            {"format_id":"399","ext":"mp4","vcodec":"av01.0.08M.08","acodec":"none","width":1920,"height":1080,"fps":24,"quality":9,"filesize":300_000_000,"protocol":"https"},
            {"format_id":"616","ext":"mp4","vcodec":"vp09.00.40.08","acodec":"none","width":1920,"height":1080,"fps":24,"quality":9,"source_preference":99,"tbr":4800.0,"protocol":"m3u8_native"},
            {"format_id":"140","ext":"m4a","vcodec":"none","acodec":"mp4a.40.2","quality":3,"language":"en","language_preference":10,"filesize":25_000_000,"protocol":"https"},
            {"format_id":"251-1","ext":"webm","vcodec":"none","acodec":"opus","quality":3,"language":"ja","filesize":24_000_000,"protocol":"https"}
        ]);
        let parsed = parse_formats(Some(&formats));
        // YouTube's own order: a stream's source before its codec (its "Premium"
        // stream first), and the audio codec before the audio language.
        let youtube = serde_json::json!([
            "quality", "res", "fps", "hdr:12", "source", "vcodec", "channels", "acodec", "lang",
            "proto"
        ]);
        let list = format_picks(&parsed, &site_order(Some(&youtube)), Some(1000.0), &[1080]);
        let e = find(&list, Preset::Best, None);
        assert_eq!(e.video.as_ref().unwrap().codec.as_deref(), Some("vp9"));
        assert_eq!(e.audio.as_ref().unwrap().language.as_deref(), Some("ja"));
        // The Premium stream reports no size: its bitrate for the length, and the audio.
        assert_eq!(e.bytes, Some(4800.0 * 125.0 * 1000.0 + 24_000_000.0));

        // yt-dlp's order alone: AV1 at the same size, and the audio language first.
        let list = format_picks(&parsed, &SiteOrder::default(), Some(1000.0), &[1080]);
        let e = find(&list, Preset::Best, None);
        assert_eq!(e.video.as_ref().unwrap().codec.as_deref(), Some("av1"));
        assert_eq!(e.audio.as_ref().unwrap().language.as_deref(), Some("en"));

        // Entries it can't follow are left out: reversed, closest, the id, not text.
        let order = site_order(Some(&serde_json::json!([
            "+res",
            "~fps",
            "id",
            3,
            "codec:avc:m4a",
            "res:720"
        ])));
        let fields: Vec<(Field, Option<f64>)> = order.0.iter().map(|f| (f.0, f.1)).collect();
        assert_eq!(
            fields,
            [
                (Field::VideoCodec, Some(H264)),
                (Field::AudioCodec, Some(7.0)),
                (Field::Res, Some(720.0)),
            ]
        );
    }

    #[test]
    fn a_codec_preference_outranks_the_height() {
        let list = picks(&youtube(), Some(600.0), &[2160, 1080, 720, 360]);
        let codec = |e: &FormatPick| e.video.as_ref().unwrap().codec.clone().unwrap();
        // H.264 goes no higher than 1080p here, so that is what it gets.
        let e = find_codec(&list, Preset::Best, None, Some(VideoCodec::H264));
        assert_eq!((codec(e).as_str(), e.height), ("h264", Some(1080)));
        assert_eq!(e.bytes, Some(43_200_000.0), "with Opus, the best audio");
        let e = find_codec(&list, Preset::Best, Some(720), Some(VideoCodec::H264));
        assert_eq!((codec(e).as_str(), e.height), ("h264", Some(720)));
        let e = find_codec(&list, Preset::Best, None, Some(VideoCodec::Vp9));
        assert_eq!((codec(e).as_str(), e.height), ("vp9", Some(2160)));
        let e = find_codec(&list, Preset::Best, Some(1080), Some(VideoCodec::Av1));
        assert_eq!((codec(e).as_str(), e.height), ("av1", Some(1080)));

        // A codec the video doesn't have: the next one yt-dlp ranks.
        let formats = serde_json::json!([
            {"format_id":"248","ext":"webm","vcodec":"vp9","acodec":"none","height":1080,"filesize":30_000_000},
            {"format_id":"137","ext":"mp4","vcodec":"avc1.640028","acodec":"none","height":1080,"filesize":40_000_000},
            {"format_id":"251","ext":"webm","vcodec":"none","acodec":"opus","filesize":3_000_000}
        ]);
        let list = picks(&formats, Some(600.0), &[1080]);
        let e = find_codec(&list, Preset::Best, None, Some(VideoCodec::Av1));
        assert_eq!(codec(e), "vp9");

        // Only the best-quality preset has a codec dimension.
        assert!(
            list.iter()
                .filter(|e| e.video_codec.is_some())
                .all(|e| e.preset == Preset::Best)
        );
    }

    #[test]
    fn describes_the_streams_and_the_file() {
        let list = picks(&youtube(), Some(600.0), &[2160, 1080, 720, 360]);

        // Compatible at 1080p: H.264 video merged with AAC into MP4.
        let e = find(&list, Preset::Compatible, None);
        let video = e.video.as_ref().unwrap();
        assert_eq!(
            (video.codec.as_deref(), video.width, video.height),
            (Some("h264"), Some(1920), Some(1080))
        );
        assert_eq!((video.fps, video.bitrate), (Some(30.0), Some(4500.0)));
        let audio = e.audio.as_ref().unwrap();
        assert_eq!(audio.codec.as_deref(), Some("aac"));
        assert_eq!(
            (audio.bitrate, audio.sample_rate),
            (Some(129.5), Some(44100.0))
        );
        assert_eq!(audio.channels, Some(2));
        assert_eq!(e.ext.as_deref(), Some("mp4"));

        // Best at 1080p: AV1 + Opus, merged into MKV.
        let e = find(&list, Preset::Best, Some(1080));
        assert_eq!(e.video.as_ref().unwrap().codec.as_deref(), Some("av1"));
        assert_eq!(e.audio.as_ref().unwrap().codec.as_deref(), Some("opus"));
        assert_eq!(e.ext.as_deref(), Some("mkv"));

        // A single file keeps its own container; its sound has no bitrate of its own.
        let e = find(&list, Preset::Compatible, Some(360));
        assert_eq!(e.ext.as_deref(), Some("mp4"));
        assert_eq!(e.video.as_ref().unwrap().bitrate, None);
        assert_eq!(e.audio.as_ref().unwrap().codec.as_deref(), Some("aac"));

        // Audio: AAC kept as it is ends up as M4A; MP3 says what it converts.
        let e = find(&list, Preset::AudioOriginal, None);
        assert_eq!(e.ext.as_deref(), Some("m4a"));
        let e = find(&list, Preset::Mp3, None);
        assert_eq!(e.ext.as_deref(), Some("mp3"));
        assert_eq!(e.audio.as_ref().unwrap().codec.as_deref(), Some("opus"));
    }

    #[test]
    fn falls_back_to_bitrate_and_single_files() {
        // A site with one file and no reported size: bitrate × duration.
        let formats = serde_json::json!([
            {"format_id":"hd","ext":"mp4","vcodec":"avc1","acodec":"mp4a.40.2","width":1280,"height":720,"tbr":2000.0,"abr":128.0}
        ]);
        let list = picks(&formats, Some(100.0), &[720]);
        let e = find(&list, Preset::Compatible, None);
        assert_eq!((e.bytes, e.height), (Some(25_000_000.0), Some(720)));
        assert_eq!(
            find(&list, Preset::Best, Some(720)).bytes,
            Some(25_000_000.0)
        );
        // Only the audio part of the single file is kept.
        let e = find(&list, Preset::AudioOriginal, None);
        assert_eq!(e.bytes, Some(1_600_000.0));
        assert_eq!(e.audio.as_ref().unwrap().bitrate, Some(128.0));
    }

    #[test]
    fn no_sizes_means_no_size() {
        let formats = serde_json::json!([
            {"format_id":"0","ext":"mp4","vcodec":"avc1","acodec":"none","height":720},
            {"format_id":"1","ext":"m4a","vcodec":"none","acodec":"mp4a.40.2"}
        ]);
        let list = picks(&formats, None, &[720]);
        assert!(!list.is_empty(), "the formats are still described");
        assert!(list.iter().all(|e| e.bytes.is_none()), "{list:?}");
        assert!(
            format_picks(&parse_formats(None), &SiteOrder::default(), Some(10.0), &[]).is_empty()
        );
    }

    #[test]
    fn sources_without_pictures() {
        // Audio-only sites: `b` falls back to the best audio format.
        let formats = serde_json::json!([
            {"format_id":"mp3","ext":"mp3","vcodec":"none","acodec":"mp3","abr":128.0,"filesize":4_000_000},
            {"format_id":"opus","ext":"opus","vcodec":"none","acodec":"opus","abr":64.0,"filesize":2_000_000}
        ]);
        let list = picks(&formats, Some(250.0), &[]);
        let e = find(&list, Preset::Best, None);
        assert_eq!((e.height, e.video.as_ref()), (None, None));
        assert_eq!(e.audio.as_ref().unwrap().codec.as_deref(), Some("opus"));
        assert_eq!(e.ext.as_deref(), Some("opus"));
        // MP3 converts the best stream (Opus ranks above MP3), sized from the length.
        assert_eq!(
            find(&list, Preset::Mp3, None).bytes,
            Some(250.0 * 245_000.0 / 8.0)
        );

        // A stream that is MP3 already is kept as it is, at its own size.
        let mp3 = serde_json::json!([
            {"format_id":"mp3","ext":"mp3","vcodec":"none","acodec":"mp3","abr":128.0,"filesize":4_000_000}
        ]);
        let list = picks(&mp3, Some(250.0), &[]);
        assert_eq!(find(&list, Preset::Mp3, None).bytes, Some(4_000_000.0));
        assert_eq!(
            find(&list, Preset::AudioOriginal, None).ext.as_deref(),
            Some("mp3")
        );
    }

    #[test]
    fn sums_up_the_formats_on_offer() {
        let mut formats = youtube();
        formats.as_array_mut().unwrap().extend([
            serde_json::json!({"format_id":"337","ext":"webm","vcodec":"vp09.02.51.10","acodec":"none","width":3840,"height":2160,"fps":60,"dynamic_range":"HDR10"}),
            serde_json::json!({"format_id":"251-1","ext":"webm","vcodec":"none","acodec":"opus","abr":120.0,"language":"ja"}),
        ]);
        let (video, audio) = offers(&parse_formats(Some(&formats)));
        let heights: Vec<u32> = video.iter().map(|v| v.height).collect();
        assert_eq!(heights, [2160, 1080, 720, 360]);
        let top = &video[0];
        assert_eq!(top.codecs, ["av1", "vp9"]);
        assert_eq!((top.fps, top.hdr), (Some(60.0), true));
        assert_eq!(video[1].codecs, ["av1", "vp9", "h264"]);
        assert!(!video[1].hdr);

        // DRC variants merge into their codec; another language is its own track.
        let tracks: Vec<(&str, Option<&str>, Option<f64>)> = audio
            .iter()
            .map(|a| (a.codec.as_str(), a.language.as_deref(), a.bitrate))
            .collect();
        assert_eq!(
            tracks,
            [
                ("opus", None, Some(135.0)),
                ("aac", None, Some(129.5)),
                ("opus", Some("ja"), Some(120.0)),
            ]
        );
    }

    /// A video in its original English with two dubbed tracks, the way YouTube
    /// lists them (sizes made round), plus a track whose code no filter takes.
    fn dubbed() -> Value {
        serde_json::json!([
            {"format_id":"18","ext":"mp4","vcodec":"avc1.42001E","acodec":"mp4a.40.2","width":640,"height":360,"fps":30,"language":"en-US","filesize_approx":10_000_000,"protocol":"https"},
            {"format_id":"134","ext":"mp4","vcodec":"avc1.4d401e","acodec":"none","width":640,"height":360,"fps":30,"filesize":5_000_000,"protocol":"https"},
            {"format_id":"137","ext":"mp4","vcodec":"avc1.640028","acodec":"none","width":1920,"height":1080,"fps":30,"filesize":40_000_000,"protocol":"https"},
            {"format_id":"248","ext":"webm","vcodec":"vp9","acodec":"none","width":1920,"height":1080,"fps":30,"filesize":30_000_000,"protocol":"https"},
            {"format_id":"140-0","ext":"m4a","vcodec":"none","acodec":"mp4a.40.2","language":"en-US","language_preference":10,"filesize":3_000_000,"protocol":"https"},
            {"format_id":"251-0","ext":"webm","vcodec":"none","acodec":"opus","language":"en-US","language_preference":10,"filesize":3_200_000,"protocol":"https"},
            {"format_id":"140-1","ext":"m4a","vcodec":"none","acodec":"mp4a.40.2","language":"th","language_preference":-1,"filesize":2_900_000,"protocol":"https"},
            {"format_id":"251-1","ext":"webm","vcodec":"none","acodec":"opus","language":"th","language_preference":-1,"filesize":3_100_000,"protocol":"https"},
            {"format_id":"251-2","ext":"webm","vcodec":"none","acodec":"opus","language":"ja","language_preference":-1,"filesize":3_050_000,"protocol":"https"},
            {"format_id":"251-3","ext":"webm","vcodec":"none","acodec":"opus","language":"pt BR","filesize":3_000_000,"protocol":"https"}
        ])
    }

    #[test]
    fn each_audio_language_has_each_presets_track() {
        let parsed = parse_formats(Some(&dubbed()));
        let languages = audio_languages(&parsed, &SiteOrder::default(), Some(600.0));
        let codes: Vec<(&str, bool)> = languages
            .iter()
            .map(|l| (l.code.as_str(), l.original))
            .collect();
        assert_eq!(codes, [("en-US", true), ("ja", false), ("th", false)]);

        let track = |code: &str, preset: Preset| {
            let language = languages.iter().find(|l| l.code == code).unwrap();
            let t = language.tracks.iter().find(|t| t.preset == preset).unwrap();
            (t.bytes, t.audio.codec.clone(), t.ext.clone())
        };
        let track_of = |bytes: f64, codec: &str, ext: Option<&str>| {
            (Some(bytes), Some(codec.to_owned()), ext.map(str::to_owned))
        };
        // MP4 prefers AAC (m4a); best quality and MP3 take the best codec, Opus.
        assert_eq!(
            track("th", Preset::Compatible),
            track_of(2_900_000.0, "aac", None)
        );
        assert_eq!(
            track("th", Preset::Best),
            track_of(3_100_000.0, "opus", None)
        );
        assert_eq!(
            track("th", Preset::AudioOriginal),
            track_of(2_900_000.0, "aac", Some("m4a"))
        );
        assert_eq!(
            track("th", Preset::Mp3),
            track_of(600.0 * 245_000.0 / 8.0, "opus", Some("mp3"))
        );
        // Without AAC in the language, original audio keeps what there is.
        assert_eq!(
            track("ja", Preset::AudioOriginal),
            track_of(3_050_000.0, "opus", Some("opus"))
        );
        assert_eq!(
            track("ja", Preset::Compatible),
            track_of(3_050_000.0, "opus", None)
        );

        // One language is no choice.
        let english: Vec<Format> = parsed
            .iter()
            .filter(|f| f.language.as_deref().is_none_or(|l| l == "en-US"))
            .cloned()
            .collect();
        assert!(audio_languages(&english, &SiteOrder::default(), Some(600.0)).is_empty());
        assert!(
            audio_languages(
                &parse_formats(Some(&youtube())),
                &SiteOrder::default(),
                None
            )
            .is_empty()
        );
    }

    #[test]
    fn a_language_comes_with_the_best_video_only_format() {
        let list = picks(&dubbed(), Some(600.0), &[1080, 360]);
        let only = |e: &FormatPick| e.video_only.as_ref().map(|v| (v.height, v.bytes));
        // At 360p MP4 takes the single file with sound, which is in English. With
        // a language chosen it takes the video-only format instead.
        let e = find(&list, Preset::Compatible, Some(360));
        assert_eq!(e.bytes, Some(10_000_000.0));
        assert_eq!(only(e), Some((Some(360), Some(5_000_000.0))));
        assert_eq!(
            only(find(&list, Preset::Compatible, None)),
            Some((Some(1080), Some(40_000_000.0)))
        );
        assert_eq!(
            only(find(&list, Preset::Best, None)),
            Some((Some(1080), Some(30_000_000.0)))
        );
        assert!(
            list.iter()
                .filter(|e| e.preset.is_audio_only())
                .all(|e| e.video_only.is_none())
        );
    }

    #[test]
    fn codec_families() {
        for (raw, family) in [
            ("avc1.640028", Some("h264")),
            ("vp09.00.40.08", Some("vp9")),
            ("av01.0.08M.08", Some("av1")),
            ("hvc1.2.4.L153", Some("h265")),
            ("mp4a.40.2", Some("aac")),
            ("opus", Some("opus")),
            ("ec-3", Some("eac3")),
            ("ac-3", Some("ac3")),
            ("none", None),
            ("", None),
            ("prores.ks", Some("prores")),
        ] {
            assert_eq!(codec_family(raw).as_deref(), family, "{raw}");
        }
    }

    #[test]
    fn resolution_is_the_shorter_side() {
        let portrait = serde_json::json!({"width":1080,"height":1920});
        assert_eq!(resolution(&portrait), Some(1080));
        assert_eq!(resolution(&serde_json::json!({"height":720})), Some(720));
        assert_eq!(resolution(&serde_json::json!({"height":null})), None);
    }
}
