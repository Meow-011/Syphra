//! A channel's picture and badges, read from its own page: a video's information
//! names the channel but carries no picture. YouTube only (one quick request);
//! no cookies are ever sent for it.

use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;
use url::Url;

use super::{args, errors};
use crate::{
    deps::Toolchain,
    error::{ErrorCode, SyphraError},
    network::{self, NetworkOptions},
    process,
};

const CHANNEL_TIMEOUT: Duration = Duration::from_secs(45);
/// Picture size asked for: twice the largest size the UI shows it at.
const AVATAR_PX: u32 = 176;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct ChannelDetails {
    /// The channel's picture, square.
    pub avatar: Option<String>,
    pub verified: bool,
    /// "@handle".
    pub handle: Option<String>,
    #[ts(type = "number | null")]
    pub followers: Option<u64>,
}

/// A YouTube channel page: `/channel/UC…` or `/@handle`, over https.
pub fn is_channel_url(url: &Url) -> bool {
    let host = matches!(
        url.host_str(),
        Some("www.youtube.com" | "youtube.com" | "m.youtube.com")
    );
    let path = url.path();
    url.scheme() == "https"
        && host
        && (path.starts_with("/channel/UC") || (path.starts_with("/@") && path.len() > 2))
}

/// Google's image links carry their size ("…=s900-c-k-…", "…=s0"); this asks for
/// `px` instead, so a 40px picture doesn't cost a 900px download.
fn resized(url: &str, px: u32) -> String {
    if let Some(at) = url.rfind("=s") {
        let rest = &url[at + 2..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && (digits == rest.len() || rest.as_bytes()[digits] == b'-') {
            return format!("{}=s{px}{}", &url[..at], &rest[digits..]);
        }
    }
    url.to_owned()
}

pub fn parse_channel(json: &str) -> Result<ChannelDetails, SyphraError> {
    let v: Value = serde_json::from_str(json.trim()).map_err(|e| {
        SyphraError::new(ErrorCode::Unknown, format!("invalid JSON from yt-dlp: {e}"))
    })?;
    let thumbnails = v.get("thumbnails").and_then(Value::as_array);
    let size = |t: &Value, key: &str| t.get(key).and_then(Value::as_u64);
    // The banner comes in wide sizes; the picture is the square one.
    let square = thumbnails
        .into_iter()
        .flatten()
        .filter(|t| size(t, "width").is_some() && size(t, "width") == size(t, "height"))
        .max_by_key(|t| size(t, "width"));
    let uncropped = || {
        thumbnails
            .into_iter()
            .flatten()
            .find(|t| t.get("id").and_then(Value::as_str) == Some("avatar_uncropped"))
    };
    let avatar = square
        .or_else(uncropped)
        .and_then(|t| t.get("url")?.as_str())
        .filter(|u| u.starts_with("https://") && u.len() <= 2000)
        .map(|u| resized(u, AVATAR_PX));
    let followers = v
        .get("channel_follower_count")
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite() && *n >= 0.0)
        .map(|n| n.round() as u64);
    let handle = v
        .get("uploader_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|h| h.starts_with('@') && h.chars().count() <= 64)
        .map(str::to_owned);
    Ok(ChannelDetails {
        avatar,
        verified: v.get("channel_is_verified").and_then(Value::as_bool) == Some(true),
        handle,
        followers,
    })
}

/// Reads the channel page at `url` (see [`is_channel_url`]) through yt-dlp.
pub async fn fetch_channel(
    tools: &Toolchain,
    url: &Url,
    net: &NetworkOptions,
) -> Result<ChannelDetails, SyphraError> {
    if !is_channel_url(url) {
        return Err(SyphraError::new(
            ErrorCode::UnsupportedUrl,
            "not a YouTube channel page",
        ));
    }
    let args = args::channel_args(tools, url, &network::proxy_args(net));
    tracing::debug!(args = ?args::redact_for_log(&args), "fetching channel details");
    let out = process::run_capture(&tools.yt_dlp, &args, CHANNEL_TIMEOUT)
        .await
        .map_err(|e| match e {
            process::CaptureError::Timeout(_) => {
                SyphraError::new(ErrorCode::Timeout, "fetching channel details timed out")
            }
            other => SyphraError::new(ErrorCode::DependencyMissing, other.to_string()),
        })?;
    if !out.status.success() {
        return Err(errors::classify(&out.stderr, out.status.code()));
    }
    parse_channel(&out.stdout).map_err(|e| e.with_detail(out.stderr.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_channel_pages() {
        for (link, ok) in [
            (
                "https://www.youtube.com/channel/UCSMOQeBJ2RAnuFungnQOxLg",
                true,
            ),
            ("https://www.youtube.com/@BlenderOfficial", true),
            ("https://m.youtube.com/@abc", true),
            ("https://www.youtube.com/@", false),
            ("http://www.youtube.com/@abc", false),
            ("https://www.youtube.com/watch?v=abc", false),
            ("https://www.youtube.com/user/abc", false),
            ("https://youtube.com.evil.example/@abc", false),
            ("https://vimeo.com/channels/staffpicks", false),
        ] {
            assert_eq!(is_channel_url(&Url::parse(link).unwrap()), ok, "{link}");
        }
    }

    #[test]
    fn asks_for_a_small_picture() {
        assert_eq!(
            resized(
                "https://yt3.googleusercontent.com/ytc/AIdro=s900-c-k-c0x00ffffff-no-rj",
                176
            ),
            "https://yt3.googleusercontent.com/ytc/AIdro=s176-c-k-c0x00ffffff-no-rj"
        );
        assert_eq!(
            resized("https://yt3.googleusercontent.com/ytc/AIdro=s0", 176),
            "https://yt3.googleusercontent.com/ytc/AIdro=s176"
        );
        // Not a size: left alone.
        assert_eq!(resized("https://e.com/a=sx-1", 176), "https://e.com/a=sx-1");
        assert_eq!(resized("https://e.com/a.jpg", 176), "https://e.com/a.jpg");
    }

    #[test]
    fn picks_the_square_picture_not_the_banner() {
        // The shape of `yt-dlp -J --playlist-items 0` for a channel.
        let json = r#"{"id":"UCSMOQeBJ2RAnuFungnQOxLg","channel":"Blender","_type":"playlist",
            "uploader_id":"@BlenderOfficial","channel_is_verified":true,"channel_follower_count":null,
            "thumbnails":[
              {"url":"https://yt3.googleusercontent.com/banner=w1060-fcrop64=1,00005a57ffffa5a8-k-c0xffffffff-no-nd-rj","height":175,"width":1060,"id":"0"},
              {"url":"https://yt3.googleusercontent.com/banner=s0","id":"banner_uncropped","preference":-5},
              {"url":"https://yt3.googleusercontent.com/ytc/AIdro_avatar=s900-c-k-c0x00ffffff-no-rj","height":900,"width":900,"id":"7"},
              {"url":"https://yt3.googleusercontent.com/ytc/AIdro_avatar=s0","id":"avatar_uncropped","preference":1}],
            "entries":[]}"#;
        let details = parse_channel(json).unwrap();
        assert_eq!(
            details.avatar.as_deref(),
            Some("https://yt3.googleusercontent.com/ytc/AIdro_avatar=s176-c-k-c0x00ffffff-no-rj")
        );
        assert!(details.verified);
        assert_eq!(details.handle.as_deref(), Some("@BlenderOfficial"));
        assert_eq!(details.followers, None);

        // Only the uncropped picture listed.
        let json = r#"{"thumbnails":[{"url":"https://yt3.ggpht.com/x=s0","id":"avatar_uncropped"}],"channel_follower_count":1250000}"#;
        let details = parse_channel(json).unwrap();
        assert_eq!(
            details.avatar.as_deref(),
            Some("https://yt3.ggpht.com/x=s176")
        );
        assert_eq!(details.followers, Some(1_250_000));
        assert!(!details.verified);

        // No pictures, or a link that isn't https: none.
        let details =
            parse_channel(r#"{"thumbnails":[{"url":"http://e.com/a","width":9,"height":9}]}"#)
                .unwrap();
        assert_eq!(details.avatar, None);
        assert!(parse_channel("null").is_ok());
        assert!(parse_channel("not json").is_err());
    }
}
