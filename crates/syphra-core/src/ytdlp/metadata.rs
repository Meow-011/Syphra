//! Turning `yt-dlp -J` output into the small view the UI needs.

use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;

use crate::error::{ErrorCode, SyphraError};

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
    /// Tallest video rendition available.
    pub max_height: Option<u32>,
    /// False for audio-only sources.
    pub has_video: bool,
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
pub struct PlaylistSummary {
    pub id: Option<String>,
    pub title: Option<String>,
    pub count: Option<u32>,
    pub webpage_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "kind", content = "data", rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum ProbeResult {
    Video(VideoInfo),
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

    let s = |key: &str| {
        v.get(key)
            .and_then(Value::as_str)
            .filter(|x| !x.is_empty())
            .map(str::to_owned)
    };

    let kind = s("_type").unwrap_or_else(|| "video".to_owned());
    if matches!(kind.as_str(), "playlist" | "multi_video") {
        let count = v.get("playlist_count").and_then(Value::as_u64).or_else(|| {
            v.get("entries")
                .and_then(Value::as_array)
                .map(|e| e.len() as u64)
        });
        return Ok(ProbeResult::Playlist(PlaylistSummary {
            id: s("id"),
            title: s("title"),
            count: count.map(|c| u32::try_from(c).unwrap_or(u32::MAX)),
            webpage_url: s("webpage_url"),
        }));
    }

    let formats = v.get("formats").and_then(Value::as_array);
    let has_video_codec = |f: &Value| f.get("vcodec").and_then(Value::as_str) != Some("none");
    let max_height = formats
        .into_iter()
        .flatten()
        .filter(|f| has_video_codec(f))
        .filter_map(|f| f.get("height").and_then(Value::as_f64))
        .fold(None, |acc: Option<f64>, h| {
            Some(acc.map_or(h, |a| a.max(h)))
        })
        .map(|h| h as u32);
    let has_video = match formats {
        Some(list) if !list.is_empty() => list.iter().any(has_video_codec),
        _ => has_video_codec(&v),
    };

    let id = s("id").unwrap_or_default();
    let thumbnail = s("thumbnail").or_else(|| {
        v.get("thumbnails")?
            .as_array()?
            .iter()
            .rev()
            .find_map(|t| t.get("url").and_then(Value::as_str).map(str::to_owned))
    });
    let live_status = s("live_status").or_else(|| {
        v.get("is_live")
            .and_then(Value::as_bool)
            .map(|live| if live { "is_live" } else { "not_live" }.to_owned())
    });

    Ok(ProbeResult::Video(VideoInfo {
        title: s("title")
            .or_else(|| s("fulltitle"))
            .unwrap_or_else(|| id.clone()),
        channel: s("channel").or_else(|| s("uploader")),
        duration: v.get("duration").and_then(Value::as_f64),
        thumbnail,
        webpage_url: s("webpage_url")
            .or_else(|| s("original_url"))
            .unwrap_or_default(),
        extractor: s("extractor_key")
            .or_else(|| s("extractor"))
            .unwrap_or_else(|| "Generic".to_owned()),
        live_status,
        max_height,
        has_video,
        id,
    }))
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
              {"format_id":"395","vcodec":"av01.0.00M.08","acodec":"none","height":240}]}"#;
        let ProbeResult::Video(info) = parse_probe(json).unwrap() else {
            panic!("expected a video")
        };
        assert_eq!(info.title, "Me at the zoo");
        assert_eq!(info.max_height, Some(360));
        assert!(info.has_video);
        assert!(!info.is_live_like());
        assert_eq!(info.duration, Some(19.0));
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
    fn detects_playlists_and_live() {
        let json =
            r#"{"_type":"playlist","id":"PL1","title":"Mix","playlist_count":42,"entries":[]}"#;
        assert_eq!(
            parse_probe(json).unwrap(),
            ProbeResult::Playlist(PlaylistSummary {
                id: Some("PL1".into()),
                title: Some("Mix".into()),
                count: Some(42),
                webpage_url: None,
            })
        );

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
