//! Validation of user-supplied links before they reach yt-dlp.

use std::collections::HashSet;

use url::Url;

use crate::error::{ErrorCode, SyphraError};

/// At most this many links are taken from one paste, drop or clipboard.
pub const MAX_LINKS: usize = 100;

/// Strip what surrounds a link in prose: quotes, brackets, trailing punctuation.
/// A closing parenthesis stays when it closes one inside the link (Wikipedia).
fn trim_link(word: &str) -> &str {
    let mut w = word.trim_start_matches(['<', '(', '[', '"', '\'', '“', '‘']);
    loop {
        let before = w;
        w = w.trim_end_matches(['>', ']', '"', '\'', '”', '’', '.', ',', ';', ':', '!', '?']);
        if w.ends_with(')') && w.matches(')').count() > w.matches('(').count() {
            w = &w[..w.len() - 1];
        }
        if w == before {
            return w;
        }
    }
}

/// Whether a word reads as a link: a scheme, `www.`, or a host followed by a path
/// (`youtu.be/abc`). A bare `name.ext` doesn't count: prose is full of those.
fn looks_like_link(word: &str) -> bool {
    let lower = word.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("www.") {
        return true;
    }
    let Some((host, path)) = lower.split_once('/') else {
        return false;
    };
    let host_ok = host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'));
    host_ok && !path.is_empty()
}

/// The distinct links in `text`, normalized, in order, at most [`MAX_LINKS`].
/// Used for pasted and dropped text and the clipboard, which may hold prose.
/// Only the first megabyte is searched.
pub fn find_links(text: &str) -> Vec<String> {
    let end = (0..=text.len().min(1 << 20))
        .rev()
        .find(|&i| text.is_char_boundary(i))
        .unwrap_or(0);
    let mut seen = HashSet::new();
    text[..end]
        .split_whitespace()
        .map(trim_link)
        .filter(|w| looks_like_link(w))
        .filter_map(|w| normalize_url(w).ok())
        .map(String::from)
        .filter(|u| seen.insert(u.clone()))
        .take(MAX_LINKS)
        .collect()
}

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
    fn finds_links_in_prose() {
        let text = "ดูคลิปนี้ https://youtu.be/abc, แล้วก็ (https://www.youtube.com/watch?v=xyz).\n\
            youtu.be/abc ซ้ำ · www.example.com/clip \"https://vimeo.com/123\" e.g. file.txt\n\
            https://en.wikipedia.org/wiki/Tauri_(software) javascript:alert(1) --exec=x";
        assert_eq!(
            find_links(text),
            [
                "https://youtu.be/abc",
                "https://www.youtube.com/watch?v=xyz",
                "https://www.example.com/clip",
                "https://vimeo.com/123",
                "https://en.wikipedia.org/wiki/Tauri_(software)",
            ]
        );
        assert!(find_links("no links here, just words.").is_empty());
        let many = (0..150)
            .map(|i| format!("https://a.com/{i}"))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(find_links(&many).len(), MAX_LINKS);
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
