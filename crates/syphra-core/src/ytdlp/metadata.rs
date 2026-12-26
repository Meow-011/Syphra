//! Turning `yt-dlp -J` output into the small view the UI needs.

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use serde_json::{Map, Value};
use ts_rs::TS;

use super::estimate::{self, SizeEstimate};
use crate::error::{ErrorCode, SyphraError};

/// Playlists longer than this are cut (the UI lists every entry).
pub const MAX_PLAYLIST_ENTRIES: usize = 5000;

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
    /// Approximate file size per preset and height cap (missing when unknown).
    pub size_estimates: Vec<SizeEstimate>,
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

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(str::to_owned)
}

fn http_url(s: Option<String>) -> Option<String> {
    s.filter(|u| u.starts_with("https://") || u.starts_with("http://"))
}

/// Parse `yt-dlp -J` output. Field access is lenient: extractors differ in what they fill in.
pub fn parse_probe(json: &str) -> Result<ProbeResult, SyphraError> {
    let v: Value = serde_json::from_str(json.trim()).map_err(|e| {
        SyphraError::new(ErrorCode::Unknown, format!("invalid JSON from yt-dlp: {e}"))
    })?;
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
    let size_estimates = estimate::size_estimates(v.get("formats"), duration, &heights);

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
        extractor: text(v, "extractor_key")
            .or_else(|| text(v, "extractor"))
            .unwrap_or_else(|| "Generic".to_owned()),
        live_status,
        max_height: heights.first().copied(),
        heights,
        has_video,
        subtitle_langs: subtitle_langs(v.get("subtitles")),
        auto_caption_langs: auto_caption_langs(v.get("automatic_captions")),
        license: text(v, "license").and_then(|raw| parse_license(&raw)),
        size_estimates,
        id,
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
        .filter_map(|(pos, e)| Some((pos, parse_entry(pos, e.as_object()?)?)))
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

fn parse_entry(position: usize, e: &Map<String, Value>) -> Option<PlaylistEntry> {
    let v = Value::Object(e.clone());
    let url = http_url(text(&v, "webpage_url")).or_else(|| http_url(text(&v, "url")))?;
    let id = text(&v, "id").unwrap_or_else(|| url.clone());
    let title = text(&v, "title").unwrap_or_else(|| id.clone());
    let nested = text(&v, "_type").as_deref() == Some("playlist")
        || text(&v, "ie_key").as_deref() == Some("YoutubeTab");
    let gone = matches!(title.as_str(), "[Private video]" | "[Deleted video]")
        || text(&v, "availability").as_deref() == Some("private");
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
        thumbnail: entry_thumbnail(&v),
        channel: text(&v, "channel").or_else(|| text(&v, "uploader")),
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
    }

    #[test]
    fn null_means_failure() {
        assert!(parse_probe("null").is_err());
        assert!(parse_probe("not json").is_err());
    }
}
