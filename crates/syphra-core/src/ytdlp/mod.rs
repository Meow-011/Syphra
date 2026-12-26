//! Everything specific to yt-dlp: command lines, output parsing, error mapping.

pub mod args;
pub mod errors;
pub mod metadata;
pub mod progress;

use std::time::Duration;

use url::Url;

use crate::{
    deps::Toolchain,
    error::{ErrorCode, SyphraError},
    process,
};
use metadata::ProbeResult;

/// Extraction can take several seconds (JS challenge solving, multiple player clients).
const PROBE_TIMEOUT: Duration = Duration::from_secs(120);

/// Result of fetching metadata, with the raw JSON kept so a download can reuse it
/// via `--load-info-json` instead of extracting the video a second time.
#[derive(Debug, Clone)]
pub struct Probe {
    pub result: ProbeResult,
    pub raw_json: String,
}

/// Run `yt-dlp -J` for `url` and parse the result.
pub async fn probe(tools: &Toolchain, url: &Url) -> Result<Probe, SyphraError> {
    let started = std::time::Instant::now();
    let result = probe_inner(tools, url).await;
    match &result {
        Ok(_) => tracing::debug!(elapsed = ?started.elapsed(), "probe succeeded"),
        Err(e) => tracing::warn!(code = ?e.code, message = %e.message, "probe failed"),
    }
    result
}

async fn probe_inner(tools: &Toolchain, url: &Url) -> Result<Probe, SyphraError> {
    let args = args::probe_args(tools, url);
    let out = process::run_capture(&tools.yt_dlp, &args, PROBE_TIMEOUT)
        .await
        .map_err(|e| match e {
            process::CaptureError::Timeout(_) => {
                SyphraError::new(ErrorCode::Timeout, "fetching video information timed out")
            }
            other => SyphraError::new(ErrorCode::DependencyMissing, other.to_string()),
        })?;

    for line in &out.stderr {
        tracing::debug!(%line, "yt-dlp probe stderr");
    }
    if !out.status.success() {
        return Err(errors::classify(&out.stderr, out.status.code()));
    }
    let result =
        metadata::parse_probe(&out.stdout).map_err(|e| e.with_detail(out.stderr.join("\n")))?;
    Ok(Probe {
        result,
        raw_json: out.stdout,
    })
}
