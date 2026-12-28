//! Everything specific to yt-dlp: command lines, output parsing, error mapping.

pub mod args;
pub mod channel;
pub mod errors;
pub mod estimate;
mod json;
pub mod metadata;
pub mod progress;

use std::{path::Path, time::Duration};

use url::Url;

use crate::{
    deps::Toolchain,
    error::{ErrorCode, SyphraError},
    fsutil, job,
    network::{self, NetworkOptions},
};
use metadata::ProbeResult;

/// Extraction can take several seconds (JS challenge solving, multiple player clients);
/// long playlists take longer still.
const PROBE_TIMEOUT: Duration = Duration::from_secs(180);

/// Result of fetching metadata, with the raw JSON kept so a download can reuse it
/// via `--load-info-json` instead of extracting the video a second time.
#[derive(Debug, Clone)]
pub struct Probe {
    pub result: ProbeResult,
    pub raw_json: String,
    /// The site only answered once cookies were sent.
    pub used_cookies: bool,
}

/// A new name for a probe's scratch folder in the jobs folder (see [`probe`]).
pub fn probe_dir_name() -> String {
    format!("probe-{}", job::new_job_id())
}

/// Run `yt-dlp -J` for `url` and parse the result. Cookies follow `net`: sent from
/// the start in "always" mode, or only after the site asks for a signed-in user in
/// "when needed" mode. `scratch_dir` is a private, empty folder (a cookies.txt copy
/// may be placed there); it is removed afterwards.
pub async fn probe(
    tools: &Toolchain,
    url: &Url,
    net: &NetworkOptions,
    scratch_dir: &Path,
) -> Result<Probe, SyphraError> {
    let started = std::time::Instant::now();
    let mut use_cookies = net.cookies_upfront(false);
    let mut result = probe_once(tools, url, net, use_cookies, false, scratch_dir).await;
    if let Err(e) = &result
        && !use_cookies
        && net.retry_with_cookies(e.code)
    {
        tracing::info!(code = ?e.code, "the site wants a signed-in user; fetching again with cookies");
        use_cookies = true;
        result = probe_once(tools, url, net, use_cookies, false, scratch_dir).await;
    }
    if let Err(e) = &result
        && e.code == ErrorCode::LiveNotSupported
    {
        // A premiere or stream that hasn't started: its details, to record it.
        tracing::info!("the stream hasn't started; fetching its details without formats");
        result = probe_once(tools, url, net, use_cookies, true, scratch_dir).await;
    }
    let _ = fsutil::remove_dir_all_retry(scratch_dir).await;
    match &result {
        Ok(_) => tracing::debug!(elapsed = ?started.elapsed(), use_cookies, "probe succeeded"),
        Err(e) => tracing::warn!(code = ?e.code, message = %e.message, "probe failed"),
    }
    result.map(|(result, raw_json)| Probe {
        result,
        raw_json,
        used_cookies: use_cookies,
    })
}

async fn probe_once(
    tools: &Toolchain,
    url: &Url,
    net: &NetworkOptions,
    use_cookies: bool,
    upcoming: bool,
    scratch_dir: &Path,
) -> Result<(ProbeResult, String), SyphraError> {
    let cookies = network::cookie_args(net, use_cookies, scratch_dir).await?;
    let args = args::probe_args(tools, url, &cookies, upcoming);
    tracing::debug!(args = ?args::redact_for_log(&args), "probing");
    let out = json::run_json(
        tools,
        &args,
        &network::proxy_env(net),
        PROBE_TIMEOUT,
        "fetching video information timed out",
    )
    .await?;

    for line in &out.stderr {
        tracing::debug!(%line, "yt-dlp probe stderr");
    }
    let result = json::answer(&out, metadata::parse_probe)?;
    Ok((result, out.stdout))
}
