//! Validation of user-supplied links before they reach yt-dlp.

use url::Url;

use crate::error::{ErrorCode, SyphraError};

/// Validate and normalize user input into an http(s) URL that is safe to pass to yt-dlp.
///
/// Input starting with `-` is rejected so it can never be parsed as a yt-dlp option
/// (`--exec=...` would run a command). Callers must still put `--` before the URL.
pub fn normalize_url(input: &str) -> Result<Url, SyphraError> {
    let s = input.trim();
    let invalid = |why: &str| SyphraError::new(ErrorCode::InvalidUrl, format!("{why}: {s:?}"));

    if s.is_empty() {
        return Err(invalid("empty input"));
    }
    if s.starts_with('-') {
        return Err(invalid("looks like a command-line option"));
    }
    if s.chars().any(char::is_whitespace) {
        return Err(invalid("contains whitespace (one link at a time)"));
    }

    let parsed = match Url::parse(s) {
        Ok(url) => url,
        // "youtu.be/xyz" or "www.youtube.com/watch?v=..." typed without a scheme.
        Err(url::ParseError::RelativeUrlWithoutBase) => {
            Url::parse(&format!("https://{s}")).map_err(|_| invalid("not a link"))?
        }
        Err(_) => return Err(invalid("not a link")),
    };

    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(invalid("only http(s) links are supported"));
    }
    if parsed.host_str().is_none_or(str::is_empty) {
        return Err(invalid("missing host"));
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_common_links() {
        for (input, expected) in [
            (
                "https://www.youtube.com/watch?v=jNQXAC9IVRw",
                "https://www.youtube.com/watch?v=jNQXAC9IVRw",
            ),
            (
                "  https://youtu.be/jNQXAC9IVRw  ",
                "https://youtu.be/jNQXAC9IVRw",
            ),
            ("youtu.be/jNQXAC9IVRw", "https://youtu.be/jNQXAC9IVRw"),
            (
                "www.youtube.com/shorts/abc123",
                "https://www.youtube.com/shorts/abc123",
            ),
            (
                "http://example.com/video.mp4",
                "http://example.com/video.mp4",
            ),
        ] {
            assert_eq!(normalize_url(input).unwrap().as_str(), expected, "{input}");
        }
    }

    #[test]
    fn rejects_option_injection_and_bad_schemes() {
        for input in [
            "",
            "   ",
            "--exec=calc.exe",
            "-o C:/evil",
            "https://a.com https://b.com",
            "javascript:alert(1)",
            "file:///C:/Windows/win.ini",
            "ftp://example.com/x",
            "localhost:8080/x",
        ] {
            let err = normalize_url(input).unwrap_err();
            assert_eq!(err.code, ErrorCode::InvalidUrl, "{input}");
        }
    }
}
