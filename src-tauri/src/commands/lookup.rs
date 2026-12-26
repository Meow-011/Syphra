//! Looking up a link, and finding links in text.

use syphra_core::{
    ChannelDetails, FetchResponse, ProbeResult,
    url::{find_links, normalize_url},
    ytdlp,
};
use tauri::State;

use super::{CmdResult, internal};
use crate::state::AppState;

#[tauri::command]
pub async fn fetch_info(state: State<'_, AppState>, url: String) -> CmdResult<FetchResponse> {
    let url = normalize_url(&url)?;
    let (tools, _in_use) = state.tools.acquire().await?;
    let network = state.network().await;
    let probe = {
        let scratch = state.probe_scratch(ytdlp::probe_dir_name());
        ytdlp::probe(&tools, &url, &network, &state.jobs_dir.join(scratch.name())).await
    };
    let probe = probe?;
    // A single video's JSON is kept so its download can skip a second extraction
    // (faster, and fewer requests to the site).
    let probe_id = match &probe.result {
        ProbeResult::Video(video) if !video.is_live_like() => {
            // The UI downloads `webpage_url`; normalize it the way enqueue will.
            let canonical = normalize_url(&video.webpage_url)
                .map(String::from)
                .unwrap_or_else(|_| video.webpage_url.clone());
            Some(state.remember_probe([url.as_str(), &canonical], probe.raw_json))
        }
        _ => None,
    };
    Ok(FetchResponse {
        probe_id,
        result: probe.result,
        used_cookies: probe.used_cookies,
    })
}

/// A YouTube channel's picture and badges, which its videos' information lacks.
/// Shown when it arrives; the UI treats a failure as "no picture".
#[tauri::command]
pub async fn fetch_channel(state: State<'_, AppState>, url: String) -> CmdResult<ChannelDetails> {
    let url = normalize_url(&url)?;
    let (tools, _in_use) = state.tools.acquire().await?;
    ytdlp::channel::fetch_channel(&tools, &url, &state.network().await).await
}

/// The links in pasted or dropped text.
#[tauri::command]
pub async fn extract_links(text: String) -> CmdResult<Vec<String>> {
    Ok(find_links(&text))
}

/// The links in the clipboard's text. Nothing else from the clipboard reaches the
/// page, and none of it is logged.
#[tauri::command]
pub async fn clipboard_links() -> CmdResult<Vec<String>> {
    let text = tauri::async_runtime::spawn_blocking(|| arboard::Clipboard::new()?.get_text())
        .await
        .map_err(internal)?;
    Ok(match text {
        Ok(text) => find_links(&text),
        Err(e) => {
            // Empty, an image, or held by another program: no links, then.
            tracing::debug!(error = %e, "no clipboard text");
            Vec::new()
        }
    })
}
