//! Turning `yt-dlp -J` output into the small view the UI needs.

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;

use super::{
    estimate::{self, AudioLanguage, AudioOffer, FormatPick, VideoOffer},
    json::{self, channel_handle, count, http_url, num, text},
};
use crate::{
    error::{ErrorCode, SyphraError},
    time::day_from_unix,
};

/// Playlists longer than this are cut (the UI lists every entry).
pub const MAX_PLAYLIST_ENTRIES: usize = 5000;
/// Longer descriptions are cut (YouTube allows 5000 characters).
pub const MAX_DESCRIPTION_CHARS: usize = 5000;
const MAX_CHAPTERS: usize = 300;
const MAX_TAGS: usize = 30;
const MAX_CATEGORIES: usize = 5;
/// YouTube sends 100 stretches; more would only slow the graph down.
const MAX_HEAT_POINTS: usize = 400;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct VideoInfo {
    pub id: String,
    pub title: String,
    pub channel: Option<String>,
    /// Seconds.
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    /// Canonical page URL (used for downloads instead of whatever the user pasted).
    pub webpage_url: String,
    pub extractor: String,
    /// yt-dlp `live_status`: not_live, is_live, is_upcoming, was_live, post_live.
    pub live_status: Option<String>,
    /// When a stream or premiere that hasn't started is due to, in milliseconds
    /// since the Unix epoch, as the site said.
    pub starts_at: Option<f64>,
    /// Highest resolution available (see `heights`).
    pub max_height: Option<u32>,
    /// Distinct resolutions on offer, highest first. Measured on the shorter side, as
    /// yt-dlp's `res:N` cap does: a 1080×1920 portrait video counts as 1080.
    pub heights: Vec<u32>,
    /// False for audio-only sources.
    pub has_video: bool,
    /// Languages with real (uploaded) subtitles.
    pub subtitle_langs: Vec<String>,
    /// Languages of auto-generated captions in the spoken language (not translations).
    pub auto_caption_langs: Vec<String>,
    /// The licence the uploader chose, when the site states one.
    pub license: Option<License>,
    /// What each preset and height cap would download, and its approximate size.
    pub picks: Vec<FormatPick>,
    /// Resolutions on offer, highest first, with their frame rates and codecs.
    pub video_offers: Vec<VideoOffer>,
    /// Audio codecs (and languages) on offer.
    pub audio_offers: Vec<AudioOffer>,
    /// The audio languages to choose from when there are two or more (dubbed
    /// tracks), the original first, with each preset's track in each.
    pub audio_languages: Vec<AudioLanguage>,
    /// Publication day as YYYY-MM-DD, when the site says.
    pub published: Option<String>,
    // Counts arrive as JSON numbers, exact far beyond any real count (2^53).
    #[ts(type = "number | null")]
    pub view_count: Option<u64>,
    #[ts(type = "number | null")]
    pub like_count: Option<u64>,
    #[ts(type = "number | null")]
    pub comment_count: Option<u64>,
    /// Subscribers or followers of the channel.
    #[ts(type = "number | null")]
    pub channel_followers: Option<u64>,
    /// The uploader's description, at most [`MAX_DESCRIPTION_CHARS`] characters.
    pub description: Option<String>,
    pub chapters: Vec<Chapter>,
    pub categories: Vec<String>,
    pub tags: Vec<String>,
    /// Viewers must be at least this old (`None`: no limit).
    pub age_limit: Option<u32>,
    /// yt-dlp `availability`: public, unlisted, private, needs_auth,
    /// subscriber_only or premium_only.
    pub availability: Option<String>,
    /// The video's language as a code ("en", "ja"), when the site says.
    pub language: Option<String>,
    /// The channel's own page, when the site has one.
    pub channel_url: Option<String>,
    /// The channel's @handle (YouTube).
    pub channel_handle: Option<String>,
    /// The site marks the channel as verified.
    pub channel_verified: bool,
    /// Sites that still show dislikes (YouTube stopped in 2021).
    #[ts(type = "number | null")]
    pub dislike_count: Option<u64>,
    /// Song details, for music the site recognises.
    pub music: Option<Music>,
    /// How often each part is replayed (YouTube's "most replayed" graph).
    pub heatmap: Vec<HeatPoint>,
}

/// Song details some sites attach (YouTube's "Music" section, Bandcamp…).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct Music {
    pub track: Option<String>,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub release_year: Option<u32>,
    pub genres: Vec<String>,
}

/// One stretch of the "most replayed" graph.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct HeatPoint {
    /// Seconds from the start.
    pub start: f64,
    pub end: f64,
    /// 0 to 1, where 1 is the most replayed stretch.
    pub value: f64,
}

/// A named part of a video.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct Chapter {
    /// Seconds from the start.
    pub start: f64,
    pub end: f64,
    pub title: String,
}

/// A video's licence as the site reports it.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct License {
    /// Short name: "CC BY 4.0", "CC0", "Public Domain", or the site's own words.
    pub label: String,
    /// The licence in the site's words.
    pub raw: String,
    /// A Creative Commons licence or public domain: reuse is allowed on its terms.
    pub reusable: bool,
}

impl VideoInfo {
    /// Live streams and unfinished premieres can't be saved as a regular file yet.
    pub fn is_live_like(&self) -> bool {
        matches!(
            self.live_status.as_deref(),
            Some("is_live" | "is_upcoming" | "post_live")
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct PlaylistEntry {
    /// 1-based position in the playlist.
    pub index: u32,
    pub id: String,
    pub title: String,
    /// URL to download the entry from: its own page, or the playlist's URL when
    /// `playlist_item` is set.
    pub url: String,
    /// The entry has no page of its own (files of an archive.org item, videos of
    /// one post): download the playlist URL limited to this position.
    pub playlist_item: Option<u32>,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    pub channel: Option<String>,
    /// False for private or deleted videos and for nested playlists (channel tabs).
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct PlaylistSummary {
    pub id: Option<String>,
    pub title: Option<String>,
    pub channel: Option<String>,
    pub count: Option<u32>,
    pub webpage_url: Option<String>,
    pub entries: Vec<PlaylistEntry>,
    /// More than [`MAX_PLAYLIST_ENTRIES`] entries: the list was cut.
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", content = "data", rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum ProbeResult {
    /// Boxed: a video carries its size estimates, much more than a playlist summary.
    Video(Box<VideoInfo>),
    Playlist(PlaylistSummary),
}

/// What the app returns for "fetch info": the result plus a handle to the cached
/// raw metadata, which a download can reuse instead of extracting again.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct FetchResponse {
    pub probe_id: Option<String>,
    pub result: ProbeResult,
    /// The site only answered with cookies; downloads from it should use them too.
    pub used_cookies: bool,
}

/// Distinct, non-empty strings of a list field, each cut to `max_chars`.
fn strings(v: &Value, key: &str, max: usize, max_chars: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    v.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| clip(s, max_chars))
        .filter(|s| seen.insert(s.to_lowercase()))
        .take(max)
        .collect()
}

/// "20110701" → "2011-07-01".
fn iso_day(yyyymmdd: &str) -> Option<String> {
    let s = yyyymmdd.trim();
    if s.len() != 8 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (month, day) = (&s[4..6], &s[6..]);
    let valid = ("01"..="12").contains(&month) && ("01"..="31").contains(&day);
    valid.then(|| format!("{}-{month}-{day}", &s[..4]))
}

/// When the video came out: `upload_date`, else `release_date`, else the day of
/// `timestamp` / `release_timestamp`.
fn published(v: &Value) -> Option<String> {
    ["upload_date", "release_date"]
        .into_iter()
        .find_map(|key| iso_day(v.get(key)?.as_str()?))
        .or_else(|| {
            let secs = ["timestamp", "release_timestamp"]
                .into_iter()
                .find_map(|key| v.get(key)?.as_f64())
                .filter(|s| s.is_finite() && s.abs() < 1e12)?;
            Some(day_from_unix(secs.floor() as i64))
        })
}

/// Song details; `None` unless the site names the track, artist or album
/// (`release_year` alone is set for all sorts of videos).
fn music(v: &Value) -> Option<Music> {
    let one = |key: &str, max_chars: usize| -> Vec<String> {
        text(v, key)
            .map(|s| vec![clip(&s, max_chars)])
            .unwrap_or_default()
    };
    let mut artists = strings(v, "artists", 10, 100);
    if artists.is_empty() {
        artists = one("artist", 200);
    }
    let mut genres = strings(v, "genres", 5, 60);
    if genres.is_empty() {
        genres = one("genre", 60);
    }
    let music = Music {
        track: text(v, "track").map(|t| clip(&t, 200)),
        artists,
        album: text(v, "album").map(|a| clip(&a, 200)),
        release_year: v
            .get("release_year")
            .and_then(Value::as_u64)
            .and_then(|y| u32::try_from(y).ok())
            .filter(|y| (1000..=9999).contains(y)),
        genres,
    };
    let named = music.track.is_some() || !music.artists.is_empty() || music.album.is_some();
    named.then_some(music)
}

fn heatmap(v: &Value) -> Vec<HeatPoint> {
    v.get("heatmap")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_HEAT_POINTS)
        .filter_map(|p| {
            let (start, end, value) =
                (num(p, "start_time")?, num(p, "end_time")?, num(p, "value")?);
            (start >= 0.0 && end > start).then(|| HeatPoint {
                start,
                end,
                value: value.clamp(0.0, 1.0),
            })
        })
        .collect()
}

fn chapters(v: &Value, duration: Option<f64>) -> Vec<Chapter> {
    let Some(list) = v.get("chapters").and_then(Value::as_array) else {
        return Vec::new();
    };
    list.iter()
        .take(MAX_CHAPTERS)
        .enumerate()
        .filter_map(|(i, c)| {
            let start = c
                .get("start_time")
                .and_then(Value::as_f64)
                .filter(|s| s.is_finite() && *s >= 0.0)?;
            let end = c
                .get("end_time")
                .and_then(Value::as_f64)
                .or(duration)
                .filter(|e| e.is_finite() && *e > start)?;
            let title = text(c, "title")
                .map(|t| clip(&t, 200))
                .unwrap_or_else(|| format!("Chapter {}", i + 1));
            Some(Chapter { start, end, title })
        })
        .collect()
}

/// Parse `yt-dlp -J` output. Field access is lenient: extractors differ in what they fill in.
pub fn parse_probe(json: &str) -> Result<ProbeResult, SyphraError> {
    let v = json::parse(json)?;
    if v.is_null() {
        // `-J` prints `null` when extraction failed.
        return Err(SyphraError::new(
            ErrorCode::Unknown,
            "yt-dlp returned no information",
        ));
    }

    let kind = text(&v, "_type").unwrap_or_else(|| "video".to_owned());
    if matches!(kind.as_str(), "playlist" | "multi_video") {
        return Ok(ProbeResult::Playlist(parse_playlist(&v)));
    }
    Ok(ProbeResult::Video(Box::new(parse_video(&v))))
}

fn parse_video(v: &Value) -> VideoInfo {
    let formats = v.get("formats").and_then(Value::as_array);
    let has_video_codec = |f: &Value| f.get("vcodec").and_then(Value::as_str) != Some("none");
    let mut heights: Vec<u32> = formats
        .into_iter()
        .flatten()
        .filter(|f| has_video_codec(f))
        .filter_map(estimate::resolution)
        .collect();
    heights.sort_unstable_by(|a, b| b.cmp(a));
    heights.dedup();
    let has_video = match formats {
        Some(list) if !list.is_empty() => list.iter().any(has_video_codec),
        _ => has_video_codec(v),
    };
    let duration = v.get("duration").and_then(Value::as_f64);
    let parsed = estimate::parse_formats(v.get("formats"));
    let site = estimate::site_order(v.get("_format_sort_fields"));
    let picks = estimate::format_picks(&parsed, &site, duration, &heights);
    let (video_offers, audio_offers) = estimate::offers(&parsed);
    let audio_languages = estimate::audio_languages(&parsed, &site, duration);

    let id = text(v, "id").unwrap_or_default();
    let thumbnail = text(v, "thumbnail").or_else(|| {
        v.get("thumbnails")?
            .as_array()?
            .iter()
            .rev()
            .find_map(|t| t.get("url").and_then(Value::as_str).map(str::to_owned))
    });
    let live_status = text(v, "live_status").or_else(|| {
        v.get("is_live")
            .and_then(Value::as_bool)
            .map(|live| if live { "is_live" } else { "not_live" }.to_owned())
    });
    let extractor = text(v, "extractor_key")
        .or_else(|| text(v, "extractor"))
        .unwrap_or_else(|| "Generic".to_owned());
    let channel_followers = channel_followers(v, &extractor);

    VideoInfo {
        title: text(v, "title")
            .or_else(|| text(v, "fulltitle"))
            .unwrap_or_else(|| id.clone()),
        channel: text(v, "channel").or_else(|| text(v, "uploader")),
        duration,
        thumbnail,
        webpage_url: text(v, "webpage_url")
            .or_else(|| text(v, "original_url"))
            .unwrap_or_default(),
        extractor,
        starts_at: starts_at(v, live_status.as_deref()),
        live_status,
        max_height: heights.first().copied(),
        heights,
        has_video,
        subtitle_langs: subtitle_langs(v.get("subtitles")),
        auto_caption_langs: auto_caption_langs(v.get("automatic_captions")),
        license: text(v, "license").and_then(|raw| parse_license(&raw)),
        picks,
        video_offers,
        audio_offers,
        audio_languages,
        published: published(v),
        view_count: count(v, "view_count"),
        like_count: count(v, "like_count"),
        comment_count: count(v, "comment_count"),
        channel_followers,
        description: text(v, "description").map(|d| clip(&d, MAX_DESCRIPTION_CHARS)),
        chapters: chapters(v, duration),
        categories: strings(v, "categories", MAX_CATEGORIES, 60),
        tags: strings(v, "tags", MAX_TAGS, 60),
        age_limit: v
            .get("age_limit")
            .and_then(Value::as_u64)
            .and_then(|a| u32::try_from(a).ok())
            .filter(|a| *a > 0),
        availability: text(v, "availability"),
        language: text(v, "language").filter(|l| l.len() <= 16),
        channel_url: http_url(text(v, "channel_url")).or_else(|| http_url(text(v, "uploader_url"))),
        channel_handle: channel_handle(v),
        channel_verified: v
            .get("channel_is_verified")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        dislike_count: count(v, "dislike_count"),
        music: music(v),
        heatmap: heatmap(v),
        id,
    }
}

/// When a stream that hasn't started is due to: `release_timestamp` (seconds),
/// as milliseconds. Nothing once it's under way or for a video.
fn starts_at(v: &Value, live_status: Option<&str>) -> Option<f64> {
    if live_status != Some("is_upcoming") {
        return None;
    }
    let secs = v.get("release_timestamp")?.as_f64()?;
    (secs.is_finite() && secs > 0.0 && secs < 1e11).then_some(secs * 1000.0)
}

/// The channel's follower count. On a YouTube video that several channels made
/// together, yt-dlp reads it from a label such as "6.74 million subscribers"
/// and keeps only the digits: 674. YouTube spells out exact counts only below
/// 1,000, so a figure under 1,000 on such a video may be a misread one, and is
/// left out rather than shown wrong.
fn channel_followers(v: &Value, extractor: &str) -> Option<u64> {
    let followers = count(v, "channel_follower_count")?;
    let youtube = extractor.to_ascii_lowercase().starts_with("youtube");
    let creators = v
        .get("creators")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    if youtube && creators > 1 && followers < 1000 {
        None
    } else {
        Some(followers)
    }
}

fn clip(s: &str, max_chars: usize) -> String {
    match s.char_indices().nth(max_chars) {
        Some((cut, _)) => format!("{}…", s[..cut].trim_end()),
        None => s.to_owned(),
    }
}

/// "by-nc-sa" (and a version) → "CC BY-NC-SA 4.0".
fn cc_label(code: &str, version: Option<&str>) -> String {
    let code = code
        .trim_start_matches("cc-")
        .trim_start_matches("cc ")
        .to_ascii_uppercase();
    match version {
        Some(v) => format!("CC {code} {v}"),
        None => format!("CC {code}"),
    }
}

/// A version such as "4.0" among the words of `text`.
fn cc_version(text: &str) -> Option<&str> {
    text.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .find(|w| w.len() >= 3 && w.contains('.') && w.starts_with(|c: char| c.is_ascii_digit()))
}

/// Terms spelled out ("Attribution-NonCommercial-ShareAlike") → "BY-NC-SA".
fn cc_terms(lower: &str) -> Option<String> {
    let squashed: String = lower.chars().filter(|c| c.is_ascii_alphabetic()).collect();
    if !squashed.contains("attribution") {
        return None;
    }
    let mut code = String::from("by");
    if squashed.contains("noncommercial") {
        code.push_str("-nc");
    }
    if squashed.contains("noderiv") {
        code.push_str("-nd");
    }
    if squashed.contains("sharealike") {
        code.push_str("-sa");
    }
    Some(code)
}

const CC_CODES: [&str; 6] = ["by", "by-sa", "by-nd", "by-nc", "by-nc-sa", "by-nc-nd"];

/// Normalize a site's `license` text: Creative Commons links, codes and spelled-out
/// names become short labels; anything else is kept (shortened) as it is.
fn parse_license(raw: &str) -> Option<License> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let lower = raw.to_ascii_lowercase();
    let cc_code = lower.trim_start_matches("cc-").trim_start_matches("cc ");
    let (label, reusable) = if let Some((_, rest)) =
        lower.split_once("creativecommons.org/licenses/")
    {
        let mut parts = rest.split('/');
        let code = parts.next().unwrap_or_default();
        let version = parts
            .next()
            .filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit() || c == '.'));
        (cc_label(code, version), true)
    } else if lower.contains("publicdomain/zero") || lower == "cc0" || lower.starts_with("cc0 ") {
        ("CC0".to_owned(), true)
    } else if lower.contains("publicdomain/mark") || lower.contains("public domain") {
        ("Public Domain".to_owned(), true)
    } else if let Some(code) = cc_terms(&lower) {
        (cc_label(&code, cc_version(&lower)), true)
    } else if let Some(code) = CC_CODES
        .iter()
        .find(|c| cc_code.split_whitespace().next() == Some(**c))
    {
        (cc_label(code, cc_version(cc_code)), true)
    } else {
        (clip(raw, 40), false)
    };
    Some(License {
        label,
        raw: clip(raw, 200),
        reusable,
    })
}

/// Keys of yt-dlp's `subtitles` map, minus non-subtitle tracks (live chat replays).
fn subtitle_langs(map: Option<&Value>) -> Vec<String> {
    let Some(map) = map.and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut langs: Vec<String> = map
        .keys()
        .filter(|k| *k != "live_chat" && k.len() <= 24)
        .cloned()
        .collect();
    langs.sort();
    langs
}

/// YouTube lists every translation as an "automatic caption"; the spoken language
/// is the one marked `-orig` (`en-orig` → `en`). Other sites have no such marker,
/// so their (usually few) languages are taken as they are.
fn auto_caption_langs(map: Option<&Value>) -> Vec<String> {
    let Some(map) = map.and_then(Value::as_object) else {
        return Vec::new();
    };
    let originals: Vec<String> = map
        .keys()
        .filter_map(|k| k.strip_suffix("-orig"))
        .map(str::to_owned)
        .collect();
    if !originals.is_empty() {
        return originals;
    }
    if map.len() <= 5 {
        let mut langs: Vec<String> = map.keys().cloned().collect();
        langs.sort();
        return langs;
    }
    Vec::new()
}

fn parse_playlist(v: &Value) -> PlaylistSummary {
    let all = v.get("entries").and_then(Value::as_array);
    let total = all.map_or(0, Vec::len);
    let webpage_url = text(v, "webpage_url");
    let parsed: Vec<(usize, PlaylistEntry)> = all
        .into_iter()
        .flatten()
        .take(MAX_PLAYLIST_ENTRIES)
        .enumerate()
        .filter(|(_, e)| e.is_object())
        .filter_map(|(pos, e)| Some((pos, parse_entry(pos, e)?)))
        .collect();
    // The UI keys rows by index: if yt-dlp ever repeats a number, use positions.
    let mut used = HashSet::new();
    let unique = parsed.iter().all(|(_, e)| used.insert(e.index));
    let mut entries: Vec<PlaylistEntry> = parsed
        .into_iter()
        .map(|(pos, mut e)| {
            if !unique {
                e.index = pos as u32 + 1;
            }
            e
        })
        .collect();

    // Entries extracted in full (not as links) may point at the playlist's own page
    // (files of an archive.org item, videos of one post), and that page downloads
    // every entry. Such entries are fetched from the playlist URL limited to their
    // position instead. So are entries sharing one URL: it can't tell them apart.
    let own_pages = [webpage_url.clone(), text(v, "original_url")];
    let mut seen: HashMap<String, usize> = HashMap::new();
    for e in &entries {
        *seen.entry(e.url.clone()).or_default() += 1;
    }
    if let Some(page) = webpage_url.as_deref() {
        for e in &mut entries {
            if seen[&e.url] > 1 || own_pages.iter().flatten().any(|p| *p == e.url) {
                e.url = page.to_owned();
                e.playlist_item = Some(e.index);
            }
        }
    }

    let count = v
        .get("playlist_count")
        .and_then(Value::as_u64)
        .or((total > 0).then_some(total as u64));
    PlaylistSummary {
        id: text(v, "id"),
        title: text(v, "title"),
        channel: text(v, "channel").or_else(|| text(v, "uploader")),
        count: count.map(|c| u32::try_from(c).unwrap_or(u32::MAX)),
        webpage_url,
        entries,
        truncated: total > MAX_PLAYLIST_ENTRIES,
    }
}

/// One entry of a playlist, a JSON object.
fn parse_entry(position: usize, v: &Value) -> Option<PlaylistEntry> {
    let url = http_url(text(v, "webpage_url")).or_else(|| http_url(text(v, "url")))?;
    let id = text(v, "id").unwrap_or_else(|| url.clone());
    let title = text(v, "title").unwrap_or_else(|| id.clone());
    let nested = text(v, "_type").as_deref() == Some("playlist")
        || text(v, "ie_key").as_deref() == Some("YoutubeTab");
    let gone = matches!(title.as_str(), "[Private video]" | "[Deleted video]")
        || text(v, "availability").as_deref() == Some("private");
    // yt-dlp's own numbering is what `--playlist-items` understands.
    let index = v
        .get("playlist_index")
        .and_then(Value::as_u64)
        .and_then(|i| u32::try_from(i).ok())
        .filter(|i| *i > 0)
        .unwrap_or(position as u32 + 1);
    Some(PlaylistEntry {
        index,
        id,
        title,
        url,
        playlist_item: None,
        duration: v.get("duration").and_then(Value::as_f64),
        thumbnail: entry_thumbnail(v),
        channel: text(v, "channel").or_else(|| text(v, "uploader")),
        available: !nested && !gone,
    })
}

/// The smallest thumbnail at least 160 px wide (list rows are small), else any.
fn entry_thumbnail(v: &Value) -> Option<String> {
    let thumbs = v.get("thumbnails").and_then(Value::as_array);
    let pick = thumbs.and_then(|list| {
        list.iter()
            .filter_map(|t| {
                let url = http_url(text(t, "url"))?;
                let width = t.get("width").and_then(Value::as_f64).unwrap_or(0.0);
                Some((width, url))
            })
            .filter(|(w, _)| *w >= 160.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, url)| url)
    });
    pick.or_else(|| thumbs?.iter().find_map(|t| http_url(text(t, "url"))))
        .or_else(|| http_url(text(v, "thumbnail")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_video() {
        let json = r#"{"_type":"video","id":"jNQXAC9IVRw","title":"Me at the zoo",
            "channel":"jawed","duration":19,"thumbnail":"https://i.ytimg.com/vi/jNQXAC9IVRw/hq.jpg",
            "webpage_url":"https://www.youtube.com/watch?v=jNQXAC9IVRw","extractor_key":"Youtube",
            "live_status":"not_live","formats":[
              {"format_id":"140","vcodec":"none","acodec":"mp4a.40.2","height":null},
              {"format_id":"134","vcodec":"avc1.4d401e","acodec":"none","height":360},
              {"format_id":"396","vcodec":"av01.0.01M.08","acodec":"none","height":360},
              {"format_id":"395","vcodec":"av01.0.00M.08","acodec":"none","height":240}],
            "subtitles":{"en":[],"live_chat":[],"th":[]},
            "automatic_captions":{"en-orig":[],"en":[],"th":[],"de":[],"fr":[],"ja":[],"ko":[]}}"#;
        let ProbeResult::Video(info) = parse_probe(json).unwrap() else {
            panic!("expected a video")
        };
        assert_eq!(info.title, "Me at the zoo");
        assert_eq!(info.max_height, Some(360));
        assert_eq!(info.heights, [360, 240]);
        assert!(info.has_video);
        assert!(!info.is_live_like());
        assert_eq!(info.duration, Some(19.0));
        assert_eq!(info.subtitle_langs, ["en", "th"]);
        assert_eq!(info.auto_caption_langs, ["en"]);
    }

    #[test]
    fn leaves_out_a_misread_follower_count() {
        let followers = |extractor: &str, creators: &str, n: u64| {
            let json = format!(
                r#"{{"id":"c","title":"Collab","extractor_key":"{extractor}",
                "creators":{creators},"channel_follower_count":{n},"formats":[]}}"#
            );
            let ProbeResult::Video(info) = parse_probe(&json).unwrap() else {
                panic!("expected a video")
            };
            info.channel_followers
        };
        // A collaboration: "6.74 million subscribers" came back as 674.
        assert_eq!(followers("Youtube", r#"["STARSHIP","IVE"]"#, 674), None);
        // Read right, made by one channel, or another site: kept.
        assert_eq!(
            followers("Youtube", r#"["STARSHIP","IVE"]"#, 6_740_000),
            Some(6_740_000)
        );
        assert_eq!(followers("Youtube", r#"["jawed"]"#, 674), Some(674));
        assert_eq!(followers("Vimeo", r#"["A","B"]"#, 674), Some(674));
    }

    #[test]
    fn parses_video_details() {
        let json = r#"{"id":"d","title":"Details","duration":300,
            "upload_date":"20130312","timestamp":1363046400,
            "view_count":52345678,"like_count":312000.0,"comment_count":4210,
            "channel_follower_count":1250000,
            "description":"  First line\nSecond line  ",
            "chapters":[
              {"start_time":0.0,"end_time":42.5,"title":"Intro"},
              {"start_time":42.5,"end_time":180.0,"title":""},
              {"start_time":180.0,"title":"Outro"},
              {"start_time":200.0,"end_time":150.0,"title":"Backwards"}],
            "categories":["Music"],
            "tags":["J-pop"," j-pop ","Anime","",null,"Live"],
            "age_limit":0,"availability":"unlisted","language":"ja","formats":[]}"#;
        let ProbeResult::Video(info) = parse_probe(json).unwrap() else {
            panic!()
        };
        assert_eq!(info.published.as_deref(), Some("2013-03-12"));
        assert_eq!(info.view_count, Some(52_345_678));
        assert_eq!(info.like_count, Some(312_000));
        assert_eq!(info.comment_count, Some(4210));
        assert_eq!(info.channel_followers, Some(1_250_000));
        assert_eq!(info.description.as_deref(), Some("First line\nSecond line"));
        let chapters: Vec<(f64, f64, &str)> = info
            .chapters
            .iter()
            .map(|c| (c.start, c.end, c.title.as_str()))
            .collect();
        // Untitled chapters get a number; a missing end is the video's end; a
        // chapter ending before it starts is dropped.
        assert_eq!(
            chapters,
            [
                (0.0, 42.5, "Intro"),
                (42.5, 180.0, "Chapter 2"),
                (180.0, 300.0, "Outro"),
            ]
        );
        assert_eq!(info.categories, ["Music"]);
        assert_eq!(
            info.tags,
            ["J-pop", "Anime", "Live"],
            "repeats and blanks go"
        );
        assert_eq!(info.age_limit, None, "0 means no limit");
        assert_eq!(info.availability.as_deref(), Some("unlisted"));
        assert_eq!(info.language.as_deref(), Some("ja"));
    }

    #[test]
    fn parses_channel_music_and_replays() {
        let json = r#"{"id":"m","title":"Song","duration":240,
            "channel_url":"https://www.youtube.com/channel/UCabc","uploader_url":"https://www.youtube.com/@abc",
            "uploader_id":"@abc","channel_is_verified":true,"dislike_count":12,
            "track":"Into the Sky","artists":["SawanoHiroyuki[nZk]","Tielle"],"album":"UNICORN",
            "release_year":2014,
            "heatmap":[
              {"start_time":0.0,"end_time":2.4,"value":1.0},
              {"start_time":2.4,"end_time":4.8,"value":0.25},
              {"start_time":4.8,"end_time":4.8,"value":0.5},
              {"start_time":4.8,"end_time":7.2,"value":1.7}]}"#;
        let ProbeResult::Video(info) = parse_probe(json).unwrap() else {
            panic!()
        };
        assert_eq!(
            info.channel_url.as_deref(),
            Some("https://www.youtube.com/channel/UCabc")
        );
        assert_eq!(info.channel_handle.as_deref(), Some("@abc"));
        assert!(info.channel_verified);
        assert_eq!(info.dislike_count, Some(12));
        let music = info.music.unwrap();
        assert_eq!(music.track.as_deref(), Some("Into the Sky"));
        assert_eq!(music.artists, ["SawanoHiroyuki[nZk]", "Tielle"]);
        assert_eq!(music.album.as_deref(), Some("UNICORN"));
        assert_eq!(music.release_year, Some(2014));
        // Empty stretches go; values stay within 0–1.
        let values: Vec<f64> = info.heatmap.iter().map(|p| p.value).collect();
        assert_eq!(values, [1.0, 0.25, 1.0]);

        // A handle that isn't one, a year without a song: neither shown.
        let json =
            r#"{"id":"n","uploader_id":"UCxyz","release_year":2020,"artist":"Someone, Else"}"#;
        let ProbeResult::Video(info) = parse_probe(json).unwrap() else {
            panic!()
        };
        assert_eq!(info.channel_handle, None);
        assert!(!info.channel_verified);
        assert_eq!(info.music.unwrap().artists, ["Someone, Else"]);
        let json = r#"{"id":"o","release_year":2020}"#;
        let ProbeResult::Video(info) = parse_probe(json).unwrap() else {
            panic!()
        };
        assert_eq!(info.music, None);
    }

    #[test]
    fn publication_day_falls_back_to_the_timestamp() {
        let day = |json: &str| {
            let ProbeResult::Video(info) = parse_probe(json).unwrap() else {
                panic!()
            };
            info.published
        };
        // archive.org: both; the date wins.
        assert_eq!(
            day(r#"{"id":"a","upload_date":"20110701","timestamp":1309554623}"#).as_deref(),
            Some("2011-07-01")
        );
        assert_eq!(
            day(r#"{"id":"b","timestamp":1309554623}"#).as_deref(),
            Some("2011-07-01")
        );
        assert_eq!(
            day(r#"{"id":"c","upload_date":"2011-07","release_timestamp":951782400}"#).as_deref(),
            Some("2000-02-29"),
            "a malformed date gives way to the release time"
        );
        assert_eq!(day(r#"{"id":"d","upload_date":"20111340"}"#), None);
    }

    #[test]
    fn long_descriptions_are_cut() {
        let long = "word ".repeat(3000);
        let json = serde_json::json!({"id":"l","title":"Long","description":long}).to_string();
        let ProbeResult::Video(info) = parse_probe(&json).unwrap() else {
            panic!()
        };
        let description = info.description.unwrap();
        assert!(description.chars().count() <= MAX_DESCRIPTION_CHARS + 1);
        assert!(description.ends_with('…'));
    }

    #[test]
    fn unicode_titles_survive_ascii_escaping() {
        // yt-dlp's -J escapes non-ASCII; serde must restore it.
        let json = r#"{"id":"x","title":"\u0e40\u0e1e\u0e25\u0e07 \ud83c\udfb5","formats":[]}"#;
        let ProbeResult::Video(info) = parse_probe(json).unwrap() else {
            panic!()
        };
        assert_eq!(info.title, "เพลง 🎵");
    }

    #[test]
    fn parses_flat_playlists() {
        let json = r#"{"_type":"playlist","id":"PL1","title":"Mix","channel":"Someone",
            "playlist_count":4,"entries":[
              {"_type":"url","ie_key":"Youtube","id":"a1","url":"https://www.youtube.com/watch?v=a1",
               "title":"First","duration":61.0,"thumbnails":[
                 {"url":"https://i.ytimg.com/vi/a1/hq1.jpg","width":120},
                 {"url":"https://i.ytimg.com/vi/a1/hq2.jpg","width":168},
                 {"url":"https://i.ytimg.com/vi/a1/hq3.jpg","width":336}]},
              {"_type":"url","ie_key":"Youtube","id":"a2","url":"https://www.youtube.com/watch?v=a2",
               "title":"[Private video]","duration":null},
              {"_type":"url","ie_key":"YoutubeTab","id":"tab","url":"https://www.youtube.com/@x/videos",
               "title":"Videos"},
              {"_type":"url","ie_key":"Generic","id":"bad","url":"bad-relative-url"}]}"#;
        let ProbeResult::Playlist(p) = parse_probe(json).unwrap() else {
            panic!()
        };
        assert_eq!(p.title.as_deref(), Some("Mix"));
        assert_eq!(p.count, Some(4));
        assert!(!p.truncated);
        // The entry without a usable URL is dropped; the others keep their positions.
        assert_eq!(p.entries.len(), 3);
        let first = &p.entries[0];
        assert_eq!((first.index, first.id.as_str()), (1, "a1"));
        assert_eq!(
            first.thumbnail.as_deref(),
            Some("https://i.ytimg.com/vi/a1/hq2.jpg")
        );
        assert!(first.available);
        assert!(
            !p.entries[1].available,
            "private videos can't be downloaded"
        );
        assert!(
            !p.entries[2].available,
            "channel tabs are playlists themselves"
        );
        assert!(p.entries.iter().all(|e| e.playlist_item.is_none()));
    }

    #[test]
    fn entries_without_own_pages_use_playlist_items() {
        // Shape of archive.org items: full entries whose webpage_url is the item page.
        let json = r#"{"_type":"playlist","id":"Election_Ads","title":"Ads",
            "webpage_url":"https://archive.org/details/Election_Ads","entries":[
              {"id":"Election_Ads/a.mpg","title":"a.mpg","playlist_index":1,
               "webpage_url":"https://archive.org/details/Election_Ads",
               "url":"https://archive.org/download/Election_Ads/a.mpg","duration":59.8},
              null,
              {"id":"Election_Ads/b.avi","title":"b.avi","playlist_index":3,
               "webpage_url":"https://archive.org/details/Election_Ads",
               "url":"https://archive.org/download/Election_Ads/b.avi"}]}"#;
        let ProbeResult::Playlist(p) = parse_probe(json).unwrap() else {
            panic!()
        };
        assert_eq!(p.entries.len(), 2);
        for (entry, item) in p.entries.iter().zip([1, 3]) {
            assert_eq!(entry.index, item);
            assert_eq!(entry.playlist_item, Some(item));
            assert_eq!(entry.url, "https://archive.org/details/Election_Ads");
        }
    }

    #[test]
    fn portrait_videos_count_their_shorter_side() {
        let json = r#"{"id":"s","title":"Short","formats":[
              {"format_id":"a","vcodec":"avc1","acodec":"none","width":1080,"height":1920},
              {"format_id":"b","vcodec":"avc1","acodec":"none","width":720,"height":1280}]}"#;
        let ProbeResult::Video(info) = parse_probe(json).unwrap() else {
            panic!()
        };
        assert_eq!(info.heights, [1080, 720]);
        assert_eq!(info.max_height, Some(1080));
    }

    #[test]
    fn normalizes_licences() {
        for (raw, label, reusable) in [
            (
                "Creative Commons Attribution license (reuse allowed)",
                "CC BY",
                true,
            ),
            (
                "http://creativecommons.org/licenses/by-nc-sa/3.0/",
                "CC BY-NC-SA 3.0",
                true,
            ),
            (
                "https://creativecommons.org/licenses/by/4.0/deed.en",
                "CC BY 4.0",
                true,
            ),
            (
                "https://creativecommons.org/publicdomain/zero/1.0/",
                "CC0",
                true,
            ),
            (
                "http://creativecommons.org/publicdomain/mark/1.0/",
                "Public Domain",
                true,
            ),
            (
                "Attribution - Non Commercial - No Derivatives",
                "CC BY-NC-ND",
                true,
            ),
            (
                "Creative Commons Attribution-ShareAlike 4.0 International",
                "CC BY-SA 4.0",
                true,
            ),
            ("by-nc", "CC BY-NC", true),
            ("CC BY-SA 2.0", "CC BY-SA 2.0", true),
            ("Standard License", "Standard License", false),
        ] {
            let license = parse_license(raw).unwrap();
            assert_eq!(
                (license.label.as_str(), license.reusable),
                (label, reusable),
                "{raw}"
            );
            assert_eq!(license.raw, raw);
        }
        assert!(parse_license("   ").is_none());
        let long = parse_license(&"x".repeat(80)).unwrap();
        assert_eq!(
            long.label.chars().count(),
            41,
            "40 characters and an ellipsis"
        );
    }

    #[test]
    fn detects_live() {
        let live = r#"{"id":"l","title":"Live","is_live":true}"#;
        let ProbeResult::Video(info) = parse_probe(live).unwrap() else {
            panic!()
        };
        assert!(info.is_live_like());
        assert_eq!(info.starts_at, None);

        let upcoming = r#"{"id":"u","title":"Premiere","live_status":"is_upcoming","release_timestamp":1798800000}"#;
        let ProbeResult::Video(info) = parse_probe(upcoming).unwrap() else {
            panic!()
        };
        assert!(info.is_live_like());
        assert_eq!(info.starts_at, Some(1_798_800_000_000.0));
        // Once it's on, the start time is history.
        let started = upcoming.replace("is_upcoming", "is_live");
        let ProbeResult::Video(info) = parse_probe(&started).unwrap() else {
            panic!()
        };
        assert_eq!(info.starts_at, None);
    }

    #[test]
    fn null_means_failure() {
        assert!(parse_probe("null").is_err());
        assert!(parse_probe("not json").is_err());
    }
}
