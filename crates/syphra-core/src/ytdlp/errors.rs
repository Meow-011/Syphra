//! Mapping yt-dlp's error output to [`ErrorCode`]s the UI can explain.

use crate::error::{ErrorCode, SyphraError};

/// How many trailing stderr lines to keep as diagnostics.
const DETAIL_LINES: usize = 40;

/// A line of yt-dlp's output with secrets taken out, before it reaches the log
/// or an error's detail (which **Copy details** puts on the clipboard):
/// - yt-dlp's warning about a cookies.txt line it can't read quotes the whole
///   line, cookie value and all: `WARNING: skipping cookie file entry due to
///   invalid length 3: 'SID\t…'`. The warning and its reason stay; the line goes.
/// - The user name and password of any URL, such as a proxy address
///   (`socks5://user:password@host`), become `***`.
pub fn scrub(line: String) -> String {
    hide_url_logins(hide_cookie_line(line))
}

fn hide_cookie_line(line: String) -> String {
    const MARK: &str = "skipping cookie file entry due to ";
    let Some(at) = line.find(MARK) else {
        return line;
    };
    // The reason ends at the first ": ", where Python's repr() of the line
    // begins. Should a reason hold ": " itself, more is hidden, never less.
    let start = at + MARK.len();
    let end = line[start..].find(": ").map_or(start, |i| start + i);
    format!("{}: [line hidden]", &line[..end])
}

fn hide_url_logins(line: String) -> String {
    if !line.contains("://") || !line.contains('@') {
        return line;
    }
    let mut out = String::with_capacity(line.len());
    let mut rest = line.as_str();
    while let Some(i) = rest.find("://") {
        let (head, tail) = rest.split_at(i + 3);
        out.push_str(head);
        // The host part ends where the path, query or the surrounding text begins.
        let end = tail
            .find(|c: char| c.is_whitespace() || "/?#'\"<>()[]{},;|\\".contains(c))
            .unwrap_or(tail.len());
        let authority = &tail[..end];
        match authority.rfind('@') {
            Some(at) => {
                out.push_str("***");
                out.push_str(&authority[at..]);
            }
            None => out.push_str(authority),
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// Build an error from a failed yt-dlp run.
pub fn classify(stderr: &[String], exit_code: Option<i32>) -> SyphraError {
    let errors: Vec<&str> = stderr
        .iter()
        .map(String::as_str)
        .filter(|l| l.starts_with("ERROR:"))
        .collect();
    let haystack = if errors.is_empty() {
        stderr.join("\n")
    } else {
        errors.join("\n")
    }
    .to_lowercase();

    let headline = errors
        .last()
        .copied()
        .or_else(|| {
            stderr
                .iter()
                .rev()
                .map(String::as_str)
                .find(|l| !l.trim().is_empty())
        })
        .unwrap_or("yt-dlp failed without an error message");

    let tail = &stderr[stderr.len().saturating_sub(DETAIL_LINES)..];
    // No code means the process was ended by a signal, not by yt-dlp itself.
    let exit = exit_code.map_or_else(
        || "none (stopped by a signal)".to_owned(),
        |c| c.to_string(),
    );
    SyphraError::new(classify_text(&haystack), clean_message(headline))
        .with_detail(format!("exit code: {exit}\n{}", tail.join("\n")))
}

/// Classify lower-cased error text. Order matters: the first match wins.
fn classify_text(text: &str) -> ErrorCode {
    let has = |needle: &str| text.contains(needle);
    let any = |needles: &[&str]| needles.iter().any(|n| text.contains(n));

    // Problems with the user's own cookies or proxy come first: they explain any
    // failure that follows from them.
    if any(&[
        "cookie database",
        "cookies database",
        "failed to decrypt",
        "dpapi",
        "netscape format cookies",
        "cookies are no longer valid",
        "unsupported browser",
        "keyring",
    ]) {
        ErrorCode::CookiesUnavailable
    } else if any(&[
        "proxyerror",
        "unable to connect to proxy",
        "tunnel connection failed",
        "proxy connection",
        // Not "socks" alone: that's in titles and links too ("Wool socks").
        "socks4",
        "socks5",
        "sockshttp",
        "socks server",
        "socks proxy",
    ]) {
        ErrorCode::Proxy
    } else if any(&[
        "not a bot",
        "captcha",
        "http error 429",
        "too many requests",
        // YouTube's limit on one session, which can last an hour. Its text,
        // "Video unavailable. This content isn't available, try again later",
        // would otherwise read as a removed video, which retrying can't fix.
        "try again later",
        "rate-limited",
        "rate limited",
    ]) {
        ErrorCode::BotCheck
    } else if any(&[
        "confirm your age",
        "age-restricted",
        "inappropriate for some users",
    ]) {
        ErrorCode::AgeRestricted
    } else if any(&[
        "members-only",
        "members only",
        "join this channel",
        "channel's members",
    ]) {
        ErrorCode::MembersOnly
    } else if any(&[
        "in your country",
        "geo restrict",
        "geo-restrict",
        "from your location",
    ]) {
        ErrorCode::GeoBlocked
    } else if any(&[
        "live event will begin",
        "premieres in",
        "premiere will begin",
    ]) {
        ErrorCode::LiveNotSupported
    } else if any(&[
        "private video",
        "video unavailable",
        "is unavailable",
        "has been removed",
        "no longer available",
        "has been terminated",
        "does not exist",
        "http error 404",
    ]) {
        ErrorCode::Unavailable
    } else if any(&[
        "login required",
        "requires login",
        "log in to",
        "sign in",
        "--cookies",
        "requires authentication",
    ]) {
        ErrorCode::LoginRequired
    } else if has("unsupported url") {
        ErrorCode::UnsupportedUrl
    } else if any(&[
        "ffmpeg is not installed",
        "ffmpeg not found",
        "ffprobe not found",
    ]) {
        ErrorCode::FfmpegMissing
    } else if has("requested format is not available") {
        ErrorCode::FormatUnavailable
    } else if has("http error 403") || has("403: forbidden") {
        ErrorCode::Forbidden
    } else if any(&["no space left", "errno 28", "not enough space", "disk full"]) {
        ErrorCode::DiskFull
    } else if any(&["timed out", "timeout"]) {
        ErrorCode::Timeout
    } else if any(&[
        "unable to download",
        "getaddrinfo",
        "name resolution",
        "errno 11001",
        "network is unreachable",
        "connection",
        "remote end closed",
        "incompleteread",
        "ssl",
        "http error 5",
        // ffmpeg as the downloader (time ranges) runs silently; when it fails,
        // it is almost always the connection (our -rw_timeout, a dropped link).
        "ffmpeg exited with code",
    ]) {
        ErrorCode::Network
    } else {
        ErrorCode::Unknown
    }
}

/// `ERROR: [youtube] abc: Sign in to confirm... Use --cookies...` → `Sign in to confirm...`
fn clean_message(line: &str) -> String {
    let mut msg = line.trim().trim_start_matches("ERROR:").trim();
    // Drop the "[extractor] video-id: " prefix.
    if msg.starts_with('[')
        && let Some(close) = msg.find("] ")
    {
        let after = &msg[close + 2..];
        msg = after.split_once(": ").map_or(after, |(_, rest)| rest);
    }
    for cut in [
        " Use --cookies",
        "; please report this issue",
        " See  http",
        " See http",
        // yt-dlp's advice after a rate limit, about its own command line.
        " It is recommended to use",
        " For more information, refer to",
    ] {
        if let Some(i) = msg.find(cut) {
            msg = &msg[..i];
        }
    }
    let msg = msg.trim();
    if msg.chars().count() > 300 {
        msg.chars().take(300).collect::<String>() + "…"
    } else {
        msg.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_owned).collect()
    }

    #[test]
    fn real_bot_check_message() {
        // Captured from yt-dlp 2026.12.12.
        let stderr = lines(
            "WARNING: [youtube] No title found in player responses; falling back to title from initial data. Other metadata may also be missing\n\
             ERROR: [youtube] jNQXAC9IVRw: Sign in to confirm you’re not a bot. This helps protect our community. Use --cookies-from-browser or --cookies for the authentication. See  https://github.com/yt-dlp/yt-dlp/wiki/FAQ#how-do-i-pass-cookies-to-yt-dlp  for how to manually pass cookies.",
        );
        let err = classify(&stderr, Some(1));
        assert_eq!(err.code, ErrorCode::BotCheck);
        assert!(err.retryable);
        assert_eq!(
            err.message,
            "Sign in to confirm you’re not a bot. This helps protect our community."
        );
        assert!(err.detail.unwrap().starts_with("exit code: 1\n"));
    }

    #[test]
    fn scrub_hides_cookie_lines() {
        // What yt-dlp 2026.12.12 prints for a cookies.txt line with too few fields.
        let warning = "WARNING: skipping cookie file entry due to invalid length 3: '.youtube.com\\tTRUE\\tSID=g.a000secret\\n'";
        assert_eq!(
            scrub(warning.to_owned()),
            "WARNING: skipping cookie file entry due to invalid length 3: [line hidden]"
        );
        let expires = "WARNING: skipping cookie file entry due to invalid expires at soon: \".youtube.com\\tTRUE\\t/\\tTRUE\\tsoon\\tSID\\tit's-secret\\n\"";
        let out = scrub(expires.to_owned());
        assert_eq!(
            out,
            "WARNING: skipping cookie file entry due to invalid expires at soon: [line hidden]"
        );
        // The reason can't be split off: nothing after the warning is kept.
        assert_eq!(
            scrub("WARNING: skipping cookie file entry due to SID=secret".to_owned()),
            "WARNING: skipping cookie file entry due to : [line hidden]"
        );
    }

    #[test]
    fn scrub_hides_url_logins() {
        assert_eq!(
            scrub(
                "ERROR: Unable to connect to proxy socks5://me:hunter2@10.0.0.2:1080 (refused)"
                    .to_owned()
            ),
            "ERROR: Unable to connect to proxy socks5://***@10.0.0.2:1080 (refused)"
        );
        assert_eq!(
            scrub("proxies: {'all': 'http://user:p@ss@proxy.example:8080/'}".to_owned()),
            "proxies: {'all': 'http://***@proxy.example:8080/'}"
        );
        // A handle in a path is not a login.
        let plain = "[youtube:tab] Downloading https://www.youtube.com/@SkyStudio/videos";
        assert_eq!(scrub(plain.to_owned()), plain);
        assert_eq!(scrub("no links here".to_owned()), "no links here");
    }

    #[test]
    fn rate_limit_is_not_a_removed_video() {
        // As yt-dlp 2026.12.12 words YouTube's session limit.
        let stderr = lines(
            "ERROR: [youtube] jNQXAC9IVRw: Video unavailable. This content isn't available, try again later. The current session has been rate-limited by YouTube for up to an hour. It is recommended to use `-t sleep` to add a delay between video requests to avoid exceeding the rate limit. For more information, refer to  https://github.com/yt-dlp/yt-dlp/wiki/Extractors#this-content-isnt-available-try-again-later",
        );
        let err = classify(&stderr, Some(1));
        assert_eq!(err.code, ErrorCode::BotCheck);
        assert_eq!(
            err.message,
            "Video unavailable. This content isn't available, try again later. The current session has been rate-limited by YouTube for up to an hour."
        );
        let captcha = lines(
            "ERROR: [youtube] x: Video unavailable. YouTube is requiring a captcha challenge before playback",
        );
        assert_eq!(classify(&captcha, Some(1)).code, ErrorCode::BotCheck);
    }

    #[test]
    fn real_unavailable_message() {
        let err = classify(
            &lines("ERROR: [youtube] BaW_jenozKc: This video is unavailable"),
            Some(1),
        );
        assert_eq!(err.code, ErrorCode::Unavailable);
        assert!(!err.retryable);
        assert_eq!(err.message, "This video is unavailable");
    }

    #[test]
    fn classifies_common_failures() {
        for (text, code) in [
            (
                "ERROR: [youtube] x: Sign in to confirm your age. This video may be inappropriate for some users.",
                ErrorCode::AgeRestricted,
            ),
            (
                "ERROR: [youtube] x: Join this channel to get access to members-only content like this video",
                ErrorCode::MembersOnly,
            ),
            (
                "ERROR: [youtube] x: The uploader has not made this video available in your country",
                ErrorCode::GeoBlocked,
            ),
            (
                "ERROR: [youtube] x: This live event will begin in 3 hours.",
                ErrorCode::LiveNotSupported,
            ),
            (
                "ERROR: [youtube] x: Private video. Sign in if you've been granted access to this video",
                ErrorCode::Unavailable,
            ),
            (
                "ERROR: Unsupported URL: https://example.com/",
                ErrorCode::UnsupportedUrl,
            ),
            (
                "ERROR: You have requested merging of multiple formats but ffmpeg is not installed.",
                ErrorCode::FfmpegMissing,
            ),
            (
                "ERROR: [youtube] x: Requested format is not available. Use --list-formats",
                ErrorCode::FormatUnavailable,
            ),
            (
                "ERROR: unable to download video data: HTTP Error 403: Forbidden",
                ErrorCode::Forbidden,
            ),
            (
                "ERROR: Unable to download webpage: <urlopen error [Errno 11001] getaddrinfo failed>",
                ErrorCode::Network,
            ),
            (
                "ERROR: [Errno 28] No space left on device",
                ErrorCode::DiskFull,
            ),
            (
                "ERROR: Could not copy Chrome cookie database. See  https://github.com/yt-dlp/yt-dlp/issues/7271  for more info",
                ErrorCode::CookiesUnavailable,
            ),
            (
                "ERROR: Failed to decrypt with DPAPI. See  https://github.com/yt-dlp/yt-dlp/issues/10927  for more info",
                ErrorCode::CookiesUnavailable,
            ),
            (
                "ERROR: [youtube] x: The provided YouTube account cookies are no longer valid. They have likely been rotated in the browser as a security measure.",
                ErrorCode::CookiesUnavailable,
            ),
            (
                "ERROR: Unable to download webpage: ('Unable to connect to proxy', ConnectionRefusedError(10061))",
                ErrorCode::Proxy,
            ),
            (
                "ERROR: Unable to download webpage: Socks5Error: [Errno 1] general SOCKS server failure",
                ErrorCode::Proxy,
            ),
            (
                "ERROR: [youtube] abc: Video unavailable: Wool socks review is private",
                ErrorCode::Unavailable,
            ),
            (
                "ERROR: [vimeo] 123: This video requires login. Use --cookies-from-browser or --cookies for the authentication.",
                ErrorCode::LoginRequired,
            ),
            ("ERROR: ffmpeg exited with code 1", ErrorCode::Network),
            ("ERROR: something new and strange", ErrorCode::Unknown),
        ] {
            assert_eq!(classify(&lines(text), Some(1)).code, code, "{text}");
        }
    }
}
