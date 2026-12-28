//! Cookies and proxy, both set by the user and used only where needed.
//!
//! Cookies stay out of Syphra's code and logs: a browser is named and yt-dlp reads
//! its cookie store directly, or a cookies.txt file is copied into the job's private
//! folder for one run (yt-dlp writes cookies back to the file it is given, and the
//! user's own file must not change) and deleted with that folder.
//!
//! The proxy reaches yt-dlp through its environment, not its command line, which
//! other programs on the computer can read: the address may hold a password (see
//! [`crate::proxy_auth`] for where that's kept).

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use url::Url;

use crate::{
    error::{ErrorCode, SyphraError},
    process::ChildEnv,
};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct NetworkOptions {
    pub cookie_mode: CookieMode,
    pub cookie_source: CookieSource,
    /// `http://`, `https://`, `socks5://`... applied to yt-dlp and tool downloads.
    pub proxy: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum CookieMode {
    /// Never send cookies.
    #[default]
    Off,
    /// Try without cookies first; retry with them only when the site asks for a
    /// signed-in user (bot check, age gate, members-only).
    WhenNeeded,
    /// Every request uses the cookies.
    Always,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum CookieSource {
    /// Read the cookies of a browser profile (`--cookies-from-browser`).
    Browser {
        browser: Browser,
        /// Profile name or folder; empty for the default profile.
        profile: Option<String>,
    },
    /// A Netscape-format cookies.txt exported by the user.
    File { path: String },
}

impl Default for CookieSource {
    fn default() -> Self {
        Self::Browser {
            browser: Browser::Firefox,
            profile: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum Browser {
    Firefox,
    Chrome,
    Edge,
    Brave,
    Chromium,
    Opera,
    Vivaldi,
    Safari,
    Whale,
}

impl Browser {
    fn ytdlp_name(self) -> &'static str {
        match self {
            Self::Firefox => "firefox",
            Self::Chrome => "chrome",
            Self::Edge => "edge",
            Self::Brave => "brave",
            Self::Chromium => "chromium",
            Self::Opera => "opera",
            Self::Vivaldi => "vivaldi",
            Self::Safari => "safari",
            Self::Whale => "whale",
        }
    }
}

const PROXY_SCHEMES: [&str; 6] = ["http", "https", "socks4", "socks4a", "socks5", "socks5h"];

impl NetworkOptions {
    pub fn validate(&self) -> Result<(), SyphraError> {
        if let Some(proxy) = self.proxy.as_deref() {
            parse_proxy(proxy)?;
        }
        match &self.cookie_source {
            CookieSource::Browser { profile, .. } => {
                if let Some(p) = profile
                    && (p.len() > 260 || p.chars().any(char::is_control) || p.contains("::"))
                {
                    return Err(SyphraError::invalid_options("invalid browser profile"));
                }
            }
            CookieSource::File { path } => {
                if self.cookie_mode != CookieMode::Off && !Path::new(path.trim()).is_absolute() {
                    return Err(SyphraError::invalid_options(
                        "choose the cookies.txt file to use",
                    ));
                }
            }
        }
        Ok(())
    }

    fn cookies_enabled(&self) -> bool {
        self.cookie_mode != CookieMode::Off
    }

    /// Whether a run should send cookies from its first attempt. `known_needed`:
    /// fetching the video's details already showed that the site wants them.
    pub fn cookies_upfront(&self, known_needed: bool) -> bool {
        match self.cookie_mode {
            CookieMode::Off => false,
            CookieMode::Always => true,
            CookieMode::WhenNeeded => known_needed,
        }
    }

    /// Whether a failed run without cookies should be repeated with them.
    pub fn retry_with_cookies(&self, code: ErrorCode) -> bool {
        self.cookie_mode == CookieMode::WhenNeeded && code.needs_login()
    }

    /// The proxy, if any, normalised.
    pub fn proxy_url(&self) -> Option<&str> {
        self.proxy
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty())
    }

    /// Whether FFmpeg can use the proxy; true when there's none. yt-dlp hands
    /// FFmpeg the downloads it can't do itself (time ranges above all), and
    /// FFmpeg reads only an `http_proxy` that starts with `http://`, for http
    /// and https sites alike. Through any other kind of proxy, it would connect
    /// to the site directly.
    pub fn ffmpeg_can_use_proxy(&self) -> bool {
        self.proxy_url().is_none_or(|p| p.starts_with("http://"))
    }
}

fn parse_proxy(text: &str) -> Result<Url, SyphraError> {
    let text = text.trim();
    let url = Url::parse(text).map_err(|_| {
        SyphraError::invalid_options("the proxy must be a URL like http://host:port")
    })?;
    if !PROXY_SCHEMES.contains(&url.scheme()) || url.host_str().is_none_or(str::is_empty) {
        return Err(SyphraError::invalid_options(
            "the proxy must start with http://, https://, socks4:// or socks5://",
        ));
    }
    Ok(url)
}

/// Environment variables that point yt-dlp, and the ffmpeg it starts, at the
/// user's proxy; nothing when there's none. yt-dlp uses these when it isn't given
/// `--proxy`, the lower-case names first, and `no_proxy` is removed so that, as
/// with `--proxy`, every site goes through the proxy.
pub fn proxy_env(net: &NetworkOptions) -> ChildEnv {
    let Some(proxy) = net.proxy_url() else {
        return ChildEnv::default();
    };
    let names = [
        "http_proxy",
        "https_proxy",
        "all_proxy",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
    ];
    ChildEnv {
        set: names.map(|name| (name, OsString::from(proxy))).into(),
        remove: vec!["no_proxy", "NO_PROXY"],
    }
}

/// Cookie arguments for one yt-dlp run. With `use_cookies`, a cookies.txt source
/// is first copied into `scratch_dir` (the job's private folder), and the copy is
/// used.
pub async fn cookie_args(
    net: &NetworkOptions,
    use_cookies: bool,
    scratch_dir: &Path,
) -> Result<Vec<OsString>, SyphraError> {
    let mut args = Vec::new();
    if use_cookies && net.cookies_enabled() {
        match &net.cookie_source {
            CookieSource::Browser { browser, profile } => {
                let mut spec = OsString::from(browser.ytdlp_name());
                if let Some(p) = profile.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
                    spec.push(":");
                    spec.push(p);
                }
                args.push("--cookies-from-browser".into());
                args.push(spec);
            }
            CookieSource::File { path } => {
                let copy = copy_cookie_file(Path::new(path.trim()), scratch_dir).await?;
                args.push("--cookies".into());
                args.push(copy.into());
            }
        }
    }
    Ok(args)
}

async fn copy_cookie_file(source: &Path, scratch_dir: &Path) -> Result<PathBuf, SyphraError> {
    let unavailable = |why: String| SyphraError::new(ErrorCode::CookiesUnavailable, why);
    let meta = tokio::fs::metadata(source)
        .await
        .map_err(|e| unavailable(format!("cannot read the cookies file: {e}")))?;
    if !meta.is_file() || meta.len() > 16 * 1024 * 1024 {
        return Err(unavailable(
            "the cookies file is not a regular text file".into(),
        ));
    }
    tokio::fs::create_dir_all(scratch_dir)
        .await
        .map_err(|e| SyphraError::io("cannot create the job directory", e))?;
    let copy = scratch_dir.join("cookies.txt");
    tokio::fs::copy(source, &copy)
        .await
        .map_err(|e| unavailable(format!("cannot copy the cookies file: {e}")))?;
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(args: &[OsString]) -> Vec<String> {
        args.iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn validates_proxies() {
        let mut net = NetworkOptions::default();
        for ok in [
            "http://10.0.0.1:8080",
            "socks5://user:pw@host:1080",
            " https://p.example ",
        ] {
            net.proxy = Some(ok.into());
            assert!(net.validate().is_ok(), "{ok}");
        }
        for bad in [
            "10.0.0.1:8080",
            "ftp://host",
            "file:///etc/passwd",
            "http://",
        ] {
            net.proxy = Some(bad.into());
            assert!(net.validate().is_err(), "{bad}");
        }
    }

    #[test]
    fn only_http_proxies_reach_ffmpeg() {
        let mut net = NetworkOptions::default();
        assert!(net.ffmpeg_can_use_proxy());
        for (proxy, usable) in [
            (" http://10.0.0.1:8080", true),
            ("http://user:pw@proxy:3128", true),
            ("https://p.example", false),
            ("socks5://127.0.0.1:9050", false),
            ("socks4a://host:1080", false),
            // FFmpeg compares the scheme as written.
            ("HTTP://10.0.0.1:8080", false),
        ] {
            net.proxy = Some(proxy.into());
            assert_eq!(net.ffmpeg_can_use_proxy(), usable, "{proxy}");
        }
    }

    #[test]
    fn cookie_policy() {
        let mut net = NetworkOptions::default();
        assert!(!net.cookies_upfront(true));
        assert!(!net.retry_with_cookies(ErrorCode::BotCheck));
        net.cookie_mode = CookieMode::WhenNeeded;
        assert!(!net.cookies_upfront(false) && net.cookies_upfront(true));
        assert!(net.retry_with_cookies(ErrorCode::BotCheck));
        assert!(!net.retry_with_cookies(ErrorCode::Network));
        net.cookie_mode = CookieMode::Always;
        assert!(net.cookies_upfront(false));
        assert!(!net.retry_with_cookies(ErrorCode::BotCheck));
    }

    #[tokio::test]
    async fn builds_arguments_and_copies_cookie_files() {
        let tmp = tempfile::tempdir().unwrap();
        let mut net = NetworkOptions {
            cookie_mode: CookieMode::WhenNeeded,
            cookie_source: CookieSource::Browser {
                browser: Browser::Firefox,
                profile: Some("work".into()),
            },
            proxy: Some("socks5://127.0.0.1:9050".into()),
        };
        assert!(
            cookie_args(&net, false, tmp.path())
                .await
                .unwrap()
                .is_empty()
        );
        let args = strings(&cookie_args(&net, true, tmp.path()).await.unwrap());
        assert_eq!(args, ["--cookies-from-browser", "firefox:work"]);

        let source = tmp.path().join("my-cookies.txt");
        std::fs::write(&source, "# Netscape HTTP Cookie File\n").unwrap();
        net.cookie_source = CookieSource::File {
            path: source.display().to_string(),
        };
        let scratch = tmp.path().join("job");
        let args = strings(&cookie_args(&net, true, &scratch).await.unwrap());
        let copy = scratch.join("cookies.txt");
        assert_eq!(args[args.len() - 1], copy.display().to_string());
        assert!(copy.is_file());

        net.cookie_source = CookieSource::File {
            path: tmp.path().join("missing.txt").display().to_string(),
        };
        let err = cookie_args(&net, true, &scratch).await.unwrap_err();
        assert_eq!(err.code, ErrorCode::CookiesUnavailable);
    }

    #[test]
    fn hands_the_proxy_over_in_the_environment() {
        let mut net = NetworkOptions::default();
        assert_eq!(proxy_env(&net), ChildEnv::default());
        net.proxy = Some(" http://ann:s3cret@10.0.0.1:3128 ".into());
        let env = proxy_env(&net);
        for name in ["http_proxy", "https_proxy", "all_proxy", "HTTPS_PROXY"] {
            let value = env.set.iter().find(|(n, _)| *n == name).map(|(_, v)| v);
            assert_eq!(
                value,
                Some(&OsString::from("http://ann:s3cret@10.0.0.1:3128")),
                "{name}"
            );
        }
        assert_eq!(env.remove, ["no_proxy", "NO_PROXY"]);
    }
}
