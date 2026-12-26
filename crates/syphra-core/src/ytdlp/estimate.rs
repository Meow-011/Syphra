//! Download size estimates. For each preset and height cap this picks the formats
//! yt-dlp would pick (the `-f` / `-S` arguments in `preset.rs`, then yt-dlp's own
//! default sort order) and adds up their sizes. Only an estimate: sites often
//! report approximate sizes, and some report none, in which case there is none.

use std::cmp::Ordering;

use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;

use crate::preset::{COMPATIBLE_MAX_HEIGHT, Preset};

/// Height caps the UI offers when a video lists none of its own.
pub const STANDARD_HEIGHTS: [u32; 7] = [4320, 2160, 1440, 1080, 720, 480, 360];

/// Typical average bitrate of LAME's best VBR setting (`--audio-quality 0`), bits/s.
const MP3_V0_BITS_PER_SEC: f64 = 245_000.0;

/// Ranks of the limits in the compatible preset's sort (`vcodec:h264`, `acodec:aac`)
/// and of yt-dlp's default `hdr:12`.
const H264: f64 = 5.0;
const AAC: f64 = 8.0;
const HDR12: f64 = 7.0;
/// Rank of the codec "none" (no such stream).
const NO_CODEC: f64 = 0.5;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct SizeEstimate {
    pub preset: Preset,
    /// The height cap it is for (`None`: no cap). Audio presets have one entry, `None`.
    pub max_height: Option<u32>,
    /// Resolution (shorter side) of the video expected; `None` for audio.
    pub height: Option<u32>,
    /// Approximate size of the whole file, in bytes.
    pub bytes: f64,
}

/// What format selection needs to know about one entry of `formats`.
#[derive(Debug, Clone, Default)]
struct Format {
    /// Shorter side in pixels, like yt-dlp's `res` (0 when unknown).
    res: u32,
    has_video: bool,
    has_audio: bool,
    /// Codec ranks in yt-dlp's order (higher is better; `None`: not reported).
    vcodec: Option<f64>,
    acodec: Option<f64>,
    acodec_name: String,
    video_ext: f64,
    audio_ext: f64,
    fps: Option<f64>,
    hdr: Option<f64>,
    channels: Option<f64>,
    preference: f64,
    language_preference: f64,
    quality: f64,
    /// `filesize`, else `filesize_approx`: what yt-dlp sorts by.
    reported_size: Option<f64>,
    /// Kbit/s.
    tbr: Option<f64>,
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
}

fn starts_with_any(s: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|p| s.starts_with(p))
}

/// yt-dlp's `vcodec` order: av01 > vp9.2 > vp9 > h265 > h264 > vp8 > h263 > theora > other.
fn vcodec_rank(codec: &str) -> f64 {
    let c = codec.to_ascii_lowercase();
    if starts_with_any(&c, &["av01", "av1"]) {
        9.0
    } else if starts_with_any(&c, &["vp09.02", "vp9.2", "vp9.02", "vp09.2"]) {
        8.0
    } else if starts_with_any(&c, &["vp09", "vp9"]) {
        7.0
    } else if starts_with_any(&c, &["hev", "hvc", "h265", "x265"]) {
        6.0
    } else if starts_with_any(&c, &["avc", "h264", "x264"]) {
        H264
    } else if starts_with_any(&c, &["vp08", "vp8"]) {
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
    } else if starts_with_any(&c, &["ac-4", "ac4"]) {
        5.0
    } else if starts_with_any(&c, &["ec-3", "eac3", "e-ac-3", "eac-3", "ec3"]) {
        4.0
    } else if starts_with_any(&c, &["ac-3", "ac3"]) {
        3.0
    } else if c.starts_with("dts") {
        2.0
    } else {
        1.0
    }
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

fn num(f: &Value, key: &str) -> Option<f64> {
    f.get(key).and_then(Value::as_f64).filter(|n| n.is_finite())
}

fn string<'a>(f: &'a Value, key: &str) -> Option<&'a str> {
    f.get(key).and_then(Value::as_str)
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
    Some(Format {
        res: resolution(f).unwrap_or(0),
        has_video,
        has_audio,
        vcodec: rank_codec(vcodec, vcodec_rank),
        acodec: rank_codec(acodec, acodec_rank),
        acodec_name: acodec.unwrap_or("").to_owned(),
        video_ext: video_ext_rank(video_ext),
        audio_ext: audio_ext_rank(audio_ext),
        fps: num(f, "fps"),
        hdr: string(f, "dynamic_range").map(hdr_rank),
        channels: num(f, "audio_channels"),
        preference: num(f, "preference").unwrap_or(-1.0),
        language_preference: num(f, "language_preference").unwrap_or(-1.0),
        quality: num(f, "quality").unwrap_or(-1.0),
        reported_size: num(f, "filesize").or_else(|| num(f, "filesize_approx")),
        tbr: num(f, "tbr"),
        abr: num(f, "abr"),
        proto: proto_rank(string(f, "protocol").unwrap_or("")),
    })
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

/// The `-S` given to yt-dlp.
#[derive(Debug, Clone, Copy)]
struct Sort {
    /// `vcodec:h264,ext:mp4:m4a,res:N,acodec:aac` (the compatible preset).
    compatible: bool,
    /// `res:N`.
    max_res: Option<u32>,
}

fn sort_key(f: &Format, sort: Sort) -> Vec<f64> {
    let res = Some(f64::from(f.res));
    let mut fields = vec![
        // yt-dlp always sorts by these first.
        rank(Some(f64::from(u8::from(f.has_video))), None),
        rank(Some(f.preference), None),
    ];
    if sort.compatible {
        fields.extend([
            rank(f.vcodec, Some(H264)),
            rank(Some(f.video_ext), None),
            rank(Some(f.audio_ext), None),
            rank(res, sort.max_res.map(f64::from)),
            rank(f.acodec, Some(AAC)),
        ]);
    } else if let Some(cap) = sort.max_res {
        fields.push(rank(res, Some(f64::from(cap))));
    }
    // yt-dlp's default order.
    fields.extend([
        rank(Some(f.language_preference), None),
        rank(Some(f.quality), None),
        rank(res, None),
        rank(f.fps, None),
        rank(f.hdr, Some(HDR12)),
        rank(f.vcodec, None),
        rank(f.channels, None),
        rank(f.acodec, None),
        rank(f.reported_size, None),
        rank(f.tbr, None),
        rank(Some(f.proto), None),
        rank(Some(f.video_ext), None),
        rank(Some(f.audio_ext), None),
    ]);
    fields.into_iter().flatten().collect()
}

fn compare(a: &[f64], b: &[f64]) -> Ordering {
    a.iter()
        .zip(b)
        .map(|(x, y)| x.partial_cmp(y).unwrap_or(Ordering::Equal))
        .find(|o| o.is_ne())
        .unwrap_or(Ordering::Equal)
}

fn best(formats: &[Format], sort: Sort, accept: impl Fn(&Format) -> bool) -> Option<&Format> {
    formats
        .iter()
        .filter(|f| accept(f))
        .max_by(|a, b| compare(&sort_key(a, sort), &sort_key(b, sort)))
}

fn audio_only(f: &Format) -> bool {
    f.has_audio && !f.has_video
}

/// `-f bv*+ba/b`: the best video (with or without sound) plus the best audio-only
/// format; just the video when it already has sound; else the best single file.
fn video_and_audio(formats: &[Format], sort: Sort, duration: Option<f64>) -> Option<(f64, u32)> {
    let video = best(formats, sort, |f| f.has_video);
    let audio = best(formats, sort, audio_only);
    let chosen = match (video, audio) {
        (Some(v), Some(_)) if v.has_audio => vec![v],
        (Some(v), Some(a)) => vec![v, a],
        _ => vec![best(formats, sort, |f| f.has_video && f.has_audio)?],
    };
    let bytes = chosen
        .iter()
        .map(|f| f.size(duration))
        .sum::<Option<f64>>()?;
    Some((bytes, chosen[0].res))
}

fn audio_preset(
    preset: Preset,
    formats: &[Format],
    sort: Sort,
    duration: Option<f64>,
) -> Option<f64> {
    let any_audio = || best(formats, sort, audio_only);
    let single_file = || best(formats, sort, |f| f.has_video && f.has_audio);
    match preset {
        // `-f ba[acodec^=mp4a]/ba/b -x`: the stream is kept as it is.
        Preset::AudioOriginal => {
            match best(formats, sort, |f| {
                audio_only(f) && f.acodec_name.starts_with("mp4a")
            })
            .or_else(any_audio)
            {
                Some(f) => f.size(duration),
                None => single_file()?.audio_size(duration),
            }
        }
        // `-f ba/b -x --audio-format mp3 --audio-quality 0`: converted unless already MP3.
        _ => {
            let source = any_audio().or_else(single_file)?;
            if audio_only(source) && source.acodec_name.to_ascii_lowercase().starts_with("mp3") {
                return source.size(duration);
            }
            Some(duration? * MP3_V0_BITS_PER_SEC / 8.0).filter(|b| *b > 0.0)
        }
    }
}

/// Estimates for every preset, for no cap and for each of `heights` and the
/// standard caps. `formats` is the `formats` array of `yt-dlp -J`.
pub fn size_estimates(
    formats: Option<&Value>,
    duration: Option<f64>,
    heights: &[u32],
) -> Vec<SizeEstimate> {
    let formats: Vec<Format> = formats
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(parse_format)
        .collect();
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
    for preset in [Preset::Compatible, Preset::Best] {
        for &cap in &caps {
            let sort = match preset {
                Preset::Compatible => Sort {
                    compatible: true,
                    max_res: Some(
                        cap.map_or(COMPATIBLE_MAX_HEIGHT, |h| h.min(COMPATIBLE_MAX_HEIGHT)),
                    ),
                },
                _ => Sort {
                    compatible: false,
                    max_res: cap,
                },
            };
            if let Some((bytes, res)) = video_and_audio(&formats, sort, duration) {
                out.push(SizeEstimate {
                    preset,
                    max_height: cap,
                    height: (res > 0).then_some(res),
                    bytes,
                });
            }
        }
    }
    let plain = Sort {
        compatible: false,
        max_res: None,
    };
    for preset in [Preset::AudioOriginal, Preset::Mp3] {
        if let Some(bytes) = audio_preset(preset, &formats, plain, duration) {
            out.push(SizeEstimate {
                preset,
                max_height: None,
                height: None,
                bytes,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape of a YouTube format list (sizes made round).
    fn youtube() -> Value {
        serde_json::json!([
            {"format_id":"sb0","ext":"mhtml","vcodec":"none","acodec":"none","protocol":"mhtml"},
            {"format_id":"140","ext":"m4a","vcodec":"none","acodec":"mp4a.40.2","filesize":3_000_000,"tbr":129.5,"protocol":"https","audio_ext":"m4a","video_ext":"none"},
            {"format_id":"251","ext":"webm","vcodec":"none","acodec":"opus","filesize":3_200_000,"tbr":135.0,"protocol":"https","audio_ext":"webm","video_ext":"none"},
            {"format_id":"18","ext":"mp4","vcodec":"avc1.42001E","acodec":"mp4a.40.2","width":640,"height":360,"filesize_approx":10_000_000,"protocol":"https"},
            {"format_id":"134","ext":"mp4","vcodec":"avc1.4d401e","acodec":"none","width":640,"height":360,"filesize":5_000_000,"protocol":"https"},
            {"format_id":"243","ext":"webm","vcodec":"vp9","acodec":"none","width":640,"height":360,"filesize":4_000_000,"protocol":"https"},
            {"format_id":"136","ext":"mp4","vcodec":"avc1.4d401f","acodec":"none","width":1280,"height":720,"filesize":20_000_000,"protocol":"https"},
            {"format_id":"247","ext":"webm","vcodec":"vp9","acodec":"none","width":1280,"height":720,"filesize":15_000_000,"protocol":"https"},
            {"format_id":"137","ext":"mp4","vcodec":"avc1.640028","acodec":"none","width":1920,"height":1080,"filesize":40_000_000,"protocol":"https"},
            {"format_id":"248","ext":"webm","vcodec":"vp9","acodec":"none","width":1920,"height":1080,"filesize":30_000_000,"protocol":"https"},
            {"format_id":"399","ext":"mp4","vcodec":"av01.0.08M.08","acodec":"none","width":1920,"height":1080,"filesize":25_000_000,"protocol":"https"},
            {"format_id":"313","ext":"webm","vcodec":"vp9","acodec":"none","width":3840,"height":2160,"filesize":150_000_000,"protocol":"https"},
            {"format_id":"401","ext":"mp4","vcodec":"av01.0.12M.08","acodec":"none","width":3840,"height":2160,"filesize":120_000_000,"protocol":"https"}
        ])
    }

    fn find(list: &[SizeEstimate], preset: Preset, cap: Option<u32>) -> &SizeEstimate {
        list.iter()
            .find(|e| e.preset == preset && e.max_height == cap)
            .unwrap_or_else(|| panic!("no estimate for {preset:?} {cap:?}"))
    }

    #[test]
    fn mirrors_the_presets_format_choice() {
        let list = size_estimates(Some(&youtube()), Some(600.0), &[2160, 1080, 720, 360]);

        // Compatible: H.264 + AAC, never above 1080p.
        let e = find(&list, Preset::Compatible, None);
        assert_eq!((e.bytes, e.height), (43_000_000.0, Some(1080)));
        let e = find(&list, Preset::Compatible, Some(720));
        assert_eq!((e.bytes, e.height), (23_000_000.0, Some(720)));
        assert_eq!(
            find(&list, Preset::Compatible, Some(2160)).bytes,
            43_000_000.0
        );
        // At 360p the single file with sound (format 18) wins and nothing is merged.
        let e = find(&list, Preset::Compatible, Some(360));
        assert_eq!((e.bytes, e.height), (10_000_000.0, Some(360)));

        // Best: AV1 over VP9 at the same size, Opus audio.
        let e = find(&list, Preset::Best, None);
        assert_eq!((e.bytes, e.height), (123_200_000.0, Some(2160)));
        let e = find(&list, Preset::Best, Some(1080));
        assert_eq!((e.bytes, e.height), (28_200_000.0, Some(1080)));
        // A cap the video doesn't offer: the tallest below it.
        let e = find(&list, Preset::Best, Some(1440));
        assert_eq!(e.height, Some(1080));

        // Audio: the AAC stream as it is; MP3 from its bitrate and the length.
        assert_eq!(find(&list, Preset::AudioOriginal, None).bytes, 3_000_000.0);
        assert_eq!(
            find(&list, Preset::Mp3, None).bytes,
            600.0 * 245_000.0 / 8.0
        );
        assert!(
            list.iter()
                .filter(|e| e.preset.is_audio_only())
                .all(|e| e.max_height.is_none() && e.height.is_none())
        );
    }

    #[test]
    fn falls_back_to_bitrate_and_single_files() {
        // A site with one file and no reported size: bitrate × duration.
        let formats = serde_json::json!([
            {"format_id":"hd","ext":"mp4","vcodec":"avc1","acodec":"mp4a.40.2","width":1280,"height":720,"tbr":2000.0,"abr":128.0}
        ]);
        let list = size_estimates(Some(&formats), Some(100.0), &[720]);
        let e = find(&list, Preset::Compatible, None);
        assert_eq!((e.bytes, e.height), (25_000_000.0, Some(720)));
        assert_eq!(find(&list, Preset::Best, Some(720)).bytes, 25_000_000.0);
        // Only the audio part of the single file is kept.
        assert_eq!(find(&list, Preset::AudioOriginal, None).bytes, 1_600_000.0);
    }

    #[test]
    fn no_sizes_means_no_estimate() {
        let formats = serde_json::json!([
            {"format_id":"0","ext":"mp4","vcodec":"avc1","acodec":"none","height":720},
            {"format_id":"1","ext":"m4a","vcodec":"none","acodec":"mp4a.40.2"}
        ]);
        let list = size_estimates(Some(&formats), None, &[720]);
        assert!(list.is_empty(), "{list:?}");
        assert!(size_estimates(None, Some(10.0), &[]).is_empty());
    }

    #[test]
    fn resolution_is_the_shorter_side() {
        let portrait = serde_json::json!({"width":1080,"height":1920});
        assert_eq!(resolution(&portrait), Some(1080));
        assert_eq!(resolution(&serde_json::json!({"height":720})), Some(720));
        assert_eq!(resolution(&serde_json::json!({"height":null})), None);
    }
}
