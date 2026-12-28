//! The pictures the window shows (thumbnails, channel pictures), fetched here
//! rather than by the webview, so that they go through the proxy set in Syphra
//! like everything else. Only `https` addresses, only pictures, at most 8 MB
//! each; the latest ones are kept in memory for rows that scroll back into view.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use reqwest::{Url, header, redirect};
use tokio::sync::Semaphore;

use crate::{
    error::{ErrorCode, SyphraError},
    updater,
};

/// The most a picture may be.
const MAX_BYTES: usize = 8 * 1024 * 1024;
/// The most the pictures kept in memory take together.
const CACHE_BYTES: usize = 48 * 1024 * 1024;
/// Pictures fetched at the same time; the rest wait their turn.
const AT_ONCE: usize = 6;
/// Redirects followed for one picture.
const MAX_REDIRECTS: usize = 5;

/// A picture, with the type to serve it as.
#[derive(Debug)]
pub struct Image {
    pub content_type: &'static str,
    pub bytes: Vec<u8>,
}

/// Fetches the window's pictures, through the proxy if one is set.
pub struct Images {
    /// The client, and the proxy it was made for.
    client: Mutex<Option<(Option<String>, reqwest::Client)>>,
    cache: Mutex<Cache>,
    permits: Semaphore,
}

#[derive(Default)]
struct Cache {
    /// Oldest first.
    entries: VecDeque<(String, Arc<Image>)>,
    bytes: usize,
}

impl Default for Images {
    fn default() -> Self {
        Self::new()
    }
}

impl Images {
    pub fn new() -> Self {
        Self {
            client: Mutex::new(None),
            cache: Mutex::new(Cache::default()),
            permits: Semaphore::new(AT_ONCE),
        }
    }

    /// The picture at `address` (an `https` URL), from memory or fetched
    /// through `proxy`.
    pub async fn get(&self, address: &str, proxy: Option<&str>) -> Result<Arc<Image>, SyphraError> {
        let url = image_url(address)?;
        if let Some(image) = self.cached(url.as_str()) {
            return Ok(image);
        }
        let client = self.client(proxy)?;
        let _turn = self
            .permits
            .acquire()
            .await
            .map_err(|_| SyphraError::new(ErrorCode::Cancelled, "Syphra is closing"))?;
        // Another request for it may have fetched it meanwhile.
        if let Some(image) = self.cached(url.as_str()) {
            return Ok(image);
        }
        let image = Arc::new(fetch(&client, url.clone()).await?);
        self.keep(url.as_str(), image.clone());
        Ok(image)
    }

    fn cached(&self, url: &str) -> Option<Arc<Image>> {
        let cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        cache
            .entries
            .iter()
            .find(|(u, _)| u == url)
            .map(|(_, image)| image.clone())
    }

    fn keep(&self, url: &str, image: Arc<Image>) {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.entries.iter().any(|(u, _)| u == url) {
            return;
        }
        cache.bytes += image.bytes.len();
        cache.entries.push_back((url.to_owned(), image));
        while cache.bytes > CACHE_BYTES {
            let Some((_, old)) = cache.entries.pop_front() else {
                break;
            };
            cache.bytes -= old.bytes.len();
        }
    }

    /// A client for `proxy`, made again only when the proxy changes.
    fn client(&self, proxy: Option<&str>) -> Result<reqwest::Client, SyphraError> {
        let mut slot = self.client.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((made_for, client)) = slot.as_ref()
            && made_for.as_deref() == proxy
        {
            return Ok(client.clone());
        }
        let client = updater::client_builder(proxy)?
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(30))
            .redirect(redirect::Policy::custom(|attempt| {
                if attempt.url().scheme() != "https" {
                    attempt.error("the picture's address led to one that isn't https")
                } else if attempt.previous().len() > MAX_REDIRECTS {
                    attempt.error("the picture's address led on too many times")
                } else {
                    attempt.follow()
                }
            }))
            .build()
            .map_err(|e| {
                SyphraError::new(ErrorCode::Network, format!("cannot set up HTTPS: {e}"))
            })?;
        *slot = Some((proxy.map(str::to_owned), client.clone()));
        Ok(client)
    }
}

/// `address` as a picture's URL: `https`, with a host and no user name.
pub fn image_url(address: &str) -> Result<Url, SyphraError> {
    let url = Url::parse(address).map_err(|_| not_allowed())?;
    if url.scheme() != "https"
        || url.host_str().is_none_or(str::is_empty)
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(not_allowed());
    }
    Ok(url)
}

fn not_allowed() -> SyphraError {
    SyphraError::invalid_options("only https pictures are shown")
}

async fn fetch(client: &reqwest::Client, url: Url) -> Result<Image, SyphraError> {
    let mut response = client
        .get(url)
        .header(
            header::ACCEPT,
            "image/avif,image/webp,image/png,image/jpeg,image/*;q=0.8",
        )
        .send()
        .await
        .map_err(|e| updater::network_error("cannot fetch the picture", e))?;
    let status = response.status();
    if !status.is_success() {
        return Err(SyphraError::new(
            ErrorCode::Network,
            format!("the picture's server answered {status}"),
        ));
    }
    if response
        .content_length()
        .is_some_and(|n| n > MAX_BYTES as u64)
    {
        return Err(too_big());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| updater::network_error("cannot fetch the picture", e))?
    {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return Err(too_big());
        }
        bytes.extend_from_slice(&chunk);
    }
    // Served as what it is, whatever the server called it: never as a page or
    // a script, and never SVG, which can hold one.
    let content_type = picture_type(&bytes).ok_or_else(|| {
        SyphraError::new(
            ErrorCode::Network,
            "the picture's server sent something else",
        )
    })?;
    Ok(Image {
        content_type,
        bytes,
    })
}

fn too_big() -> SyphraError {
    SyphraError::new(ErrorCode::Network, "the picture is too big to show")
}

/// The type of picture `bytes` hold, by their first bytes: the kinds sites use
/// for thumbnails.
fn picture_type(bytes: &[u8]) -> Option<&'static str> {
    let at = |i: usize, sig: &[u8]| bytes.get(i..i + sig.len()) == Some(sig);
    if at(0, &[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if at(0, b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if at(0, b"RIFF") && at(8, b"WEBP") {
        Some("image/webp")
    } else if at(0, b"GIF87a") || at(0, b"GIF89a") {
        Some("image/gif")
    } else if at(4, b"ftypavif") || at(4, b"ftypavis") {
        Some("image/avif")
    } else {
        None
    }
}

/// `%XX` escapes in `text` (as `encodeURIComponent` writes them) decoded;
/// `None` when they don't make UTF-8.
pub fn percent_decode(text: &str) -> Option<String> {
    let raw = text.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' {
            let hex = std::str::from_utf8(raw.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_pictures_are_fetched() {
        assert!(image_url("https://i.ytimg.com/vi/x/hqdefault.jpg").is_ok());
        for bad in [
            "http://i.ytimg.com/vi/x/hqdefault.jpg",
            "file:///C:/Windows/win.ini",
            "data:image/png;base64,AAAA",
            "https://user:secret@example.com/a.jpg",
            "https://",
            "not a link",
        ] {
            assert!(image_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn pictures_are_told_by_their_first_bytes() {
        assert_eq!(picture_type(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(picture_type(b"\x89PNG\r\n\x1a\n...."), Some("image/png"));
        assert_eq!(picture_type(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(picture_type(b"GIF89a.."), Some("image/gif"));
        assert_eq!(picture_type(b"\0\0\0\x1cftypavif"), Some("image/avif"));
        // A page, a script or an SVG is never served as a picture.
        assert_eq!(picture_type(b"<!DOCTYPE html>"), None);
        assert_eq!(picture_type(b"<svg xmlns="), None);
        assert_eq!(picture_type(b""), None);
    }

    #[test]
    fn addresses_from_the_window_are_decoded() {
        assert_eq!(
            percent_decode("https%3A%2F%2Fi.ytimg.com%2Fvi%2Fx%2Fhq.jpg%3Fa%3D1%26b%3D%C3%A9")
                .as_deref(),
            Some("https://i.ytimg.com/vi/x/hq.jpg?a=1&b=é")
        );
        assert_eq!(percent_decode("plain").as_deref(), Some("plain"));
        assert_eq!(percent_decode("bad%2"), None);
        assert_eq!(percent_decode("bad%zz"), None);
        assert_eq!(percent_decode("%FF"), None);
    }

    #[test]
    fn the_latest_pictures_are_kept_within_the_limit() {
        let images = Images::new();
        let picture = |len| {
            Arc::new(Image {
                content_type: "image/jpeg",
                bytes: vec![0; len],
            })
        };
        images.keep("https://a/1", picture(CACHE_BYTES / 2));
        images.keep("https://a/2", picture(CACHE_BYTES / 2));
        assert!(images.cached("https://a/1").is_some());
        images.keep("https://a/3", picture(1));
        assert!(images.cached("https://a/1").is_none());
        assert!(images.cached("https://a/2").is_some() && images.cached("https://a/3").is_some());
    }
}
