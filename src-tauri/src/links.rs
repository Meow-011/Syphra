//! Links sent to Syphra from a browser, as `syphra://add?url=<link>`: by the
//! Firefox add-on (`extension/firefox`) or the bookmarklet in Settings. Any web
//! page can open a `syphra://` link, so a link only goes into the link box:
//! nothing is looked up or downloaded until the person asks.
//!
//! The installers register the scheme (`plugins.deep-link` in tauri.conf.json).
//! A link that starts Syphra comes as its only argument; one that comes while
//! Syphra runs goes to the running copy (the single-instance plugin), or on macOS
//! straight to it.

use std::sync::Mutex;

use syphra_core::sync::lock;
use tauri::{AppHandle, Manager, Url, ipc::Channel};
use tauri_plugin_deep_link::DeepLinkExt;

use crate::desktop;

/// The scheme of the links, as tauri.conf.json registers it.
pub const SCHEME: &str = "syphra";
/// What a link asks for: `syphra://add?url=<link>` puts a link in the link box.
const ADD: &str = "add";
/// Longer links are ignored: no video page's address comes near it.
const MAX_LENGTH: usize = 8 * 1024;

/// Where links go: the window's channel, or, until the window listens, the
/// latest link (one that started Syphra comes before the page has loaded).
#[derive(Default)]
pub struct Inbox(Mutex<Mailbox>);

#[derive(Default)]
struct Mailbox {
    window: Option<Channel<String>>,
    waiting: Option<String>,
}

impl Inbox {
    /// The window listens on `channel` (a reload replaces it), and gets the link
    /// that came before it did.
    pub fn subscribe(&self, channel: Channel<String>) {
        let mut mailbox = lock(&self.0);
        if let Some(link) = mailbox.waiting.take() {
            send(&channel, link);
        }
        mailbox.window = Some(channel);
    }

    fn deliver(&self, link: String) {
        let mut mailbox = lock(&self.0);
        match &mailbox.window {
            Some(channel) => send(channel, link),
            None => mailbox.waiting = Some(link),
        }
    }
}

fn send(channel: &Channel<String>, link: String) {
    if let Err(e) = channel.send(link) {
        tracing::warn!(error = %e, "couldn't pass a link from the browser to the window");
    }
}

/// Starts taking links: the one that started Syphra, if one did, and those that
/// come while it runs, which also bring the window to the front.
pub fn listen(app: &AppHandle) {
    app.manage(Inbox::default());
    let handle = app.clone();
    app.deep_link().on_open_url(move |event| {
        receive(&handle, event.urls());
        desktop::show_main_window(&handle);
    });
    match app.deep_link().get_current() {
        Ok(Some(links)) => receive(app, links),
        Ok(None) => {}
        Err(e) => tracing::warn!(error = %e, "couldn't read the link Syphra was started with"),
    }
    // An AppImage isn't installed, so it registers the scheme itself, in
    // ~/.local/share/applications. The deb and rpm packages do it on install.
    #[cfg(target_os = "linux")]
    if app.env().appimage.is_some()
        && let Err(e) = app.deep_link().register_all()
    {
        tracing::warn!(error = %e, "couldn't register syphra:// links");
    }
}

fn receive(app: &AppHandle, links: impl IntoIterator<Item = Url>) {
    let inbox = app.state::<Inbox>();
    for link in links {
        // Not the link itself: what someone watches is theirs, not the log's.
        match web_link(&link) {
            Some(web) => {
                tracing::info!("a link came from the browser");
                inbox.deliver(web);
            }
            None => tracing::warn!("ignored a syphra:// link without a web link in it"),
        }
    }
}

/// The web link a `syphra://add?url=<link>` link carries, checked as the link
/// box checks one, or None for any other link.
fn web_link(link: &Url) -> Option<String> {
    if link.scheme() != SCHEME
        || link.host_str() != Some(ADD)
        || !matches!(link.path(), "" | "/")
        || link.as_str().len() > MAX_LENGTH
    {
        return None;
    }
    let (_, web) = link.query_pairs().find(|(key, _)| key == "url")?;
    syphra_core::url::normalize_url(&web).ok().map(String::from)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tauri::ipc::InvokeResponseBody;

    use super::*;

    fn web(link: &str) -> Option<String> {
        web_link(&Url::parse(link).unwrap())
    }

    #[test]
    fn only_a_web_link_to_add_is_taken() {
        let youtube = "https://www.youtube.com/watch?v=jNQXAC9IVRw&t=5";
        let encoded = "https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DjNQXAC9IVRw%26t%3D5";
        assert_eq!(
            web(&format!("syphra://add?url={encoded}")).as_deref(),
            Some(youtube)
        );
        // Some browsers add a slash; other keys are ignored.
        assert_eq!(
            web(&format!("syphra://add/?from=firefox&url={encoded}")).as_deref(),
            Some(youtube)
        );
        // Typed without its scheme, as the link box takes it.
        assert_eq!(
            web("syphra://add?url=youtu.be%2FjNQXAC9IVRw").as_deref(),
            Some("https://youtu.be/jNQXAC9IVRw")
        );

        for link in [
            "syphra://download?url=https%3A%2F%2Fexample.org%2Fv",
            "syphra://add/more?url=https%3A%2F%2Fexample.org%2Fv",
            "syphra://add",
            "syphra://add?link=https%3A%2F%2Fexample.org%2Fv",
            "syphra://add?url=",
            "syphra://add?url=javascript%3Aalert(1)",
            "syphra://add?url=file%3A%2F%2F%2FC%3A%2FWindows%2Fwin.ini",
            "syphra://add?url=--exec%3Dcalc",
            "syphra://add?url=https%3A%2F%2Fexample.org%2Fa%20b",
            "other://add?url=https%3A%2F%2Fexample.org%2Fv",
        ] {
            assert_eq!(web(link), None, "{link}");
        }
        let long = format!(
            "syphra://add?url=https%3A%2F%2Fexample.org%2F{}",
            "a".repeat(MAX_LENGTH)
        );
        assert_eq!(web(&long), None);
    }

    /// A channel that keeps what it's sent, as the window would get it.
    fn channel() -> (Channel<String>, Arc<Mutex<Vec<String>>>) {
        let got = Arc::new(Mutex::new(Vec::new()));
        let keep = got.clone();
        let channel = Channel::new(move |body| {
            let InvokeResponseBody::Json(json) = body else {
                panic!("not JSON");
            };
            lock(&keep).push(serde_json::from_str(&json).unwrap());
            Ok(())
        });
        (channel, got)
    }

    #[test]
    fn a_link_waits_for_the_window() {
        let inbox = Inbox::default();
        // Before the page listens, the latest link waits.
        inbox.deliver("https://example.org/1".into());
        inbox.deliver("https://example.org/2".into());
        let (window, got) = channel();
        inbox.subscribe(window);
        assert_eq!(*lock(&got), ["https://example.org/2"]);
        inbox.deliver("https://example.org/3".into());
        assert_eq!(
            *lock(&got),
            ["https://example.org/2", "https://example.org/3"]
        );

        // A reload listens again: only new links come.
        let (reloaded, again) = channel();
        inbox.subscribe(reloaded);
        inbox.deliver("https://example.org/4".into());
        assert_eq!(*lock(&again), ["https://example.org/4"]);
        assert_eq!(lock(&got).len(), 2);
    }

    #[test]
    fn the_installers_register_the_scheme() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(
            config["plugins"]["deep-link"]["desktop"]["schemes"],
            serde_json::json!([SCHEME])
        );
    }
}
