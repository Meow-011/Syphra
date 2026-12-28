//! Reading yt-dlp's JSON: running it for an answer, and lenient field access
//! (extractors differ in what they fill in, and how).

use std::{ffi::OsString, time::Duration};

use serde_json::Value;

use super::errors;
use crate::{
    deps::Toolchain,
    error::{ErrorCode, SyphraError},
    process::{self, Captured, ChildEnv},
};

/// Run yt-dlp for a JSON answer (`env`: the proxy). Timing out (`timeout_message`
/// says what timed out) or failing to start is an error; [`answer`] reads what it
/// printed. Its messages come back with secrets taken out ([`errors::scrub`]).
pub(super) async fn run_json(
    tools: &Toolchain,
    args: &[OsString],
    env: &ChildEnv,
    timeout: Duration,
    timeout_message: &str,
) -> Result<Captured, SyphraError> {
    process::run_capture(&tools.yt_dlp, args, env, timeout)
        .await
        .map(|mut out| {
            out.stderr = out.stderr.into_iter().map(errors::scrub).collect();
            out
        })
        .map_err(|e| match e {
            process::CaptureError::Timeout(_) => {
                SyphraError::new(ErrorCode::Timeout, timeout_message)
            }
            other => SyphraError::new(ErrorCode::DependencyMissing, other.to_string()),
        })
}

/// What a finished run answered: the error yt-dlp reported, or its output read by
/// `parse`, whose errors get yt-dlp's messages as their detail.
pub(super) fn answer<T>(
    out: &Captured,
    parse: impl FnOnce(&str) -> Result<T, SyphraError>,
) -> Result<T, SyphraError> {
    if !out.status.success() {
        return Err(errors::classify(&out.stderr, out.status.code()));
    }
    parse(&out.stdout).map_err(|e| e.with_detail(out.stderr.join("\n")))
}

pub(super) fn parse(json: &str) -> Result<Value, SyphraError> {
    serde_json::from_str(json.trim())
        .map_err(|e| SyphraError::new(ErrorCode::Unknown, format!("invalid JSON from yt-dlp: {e}")))
}

/// A string field, trimmed; `None` when it is missing or empty.
pub(super) fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(str::to_owned)
}

pub(super) fn http_url(s: Option<String>) -> Option<String> {
    s.filter(|u| u.starts_with("https://") || u.starts_with("http://"))
}

/// A count such as views or likes; sites send integers, now and then floats.
pub(super) fn count(v: &Value, key: &str) -> Option<u64> {
    let n = v.get(key)?.as_f64()?;
    (n.is_finite() && n >= 0.0).then(|| n.round() as u64)
}

pub(super) fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64).filter(|n| n.is_finite())
}

pub(super) fn string<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

/// The channel's "@handle": yt-dlp's `uploader_id`, when it is one.
pub(super) fn channel_handle(v: &Value) -> Option<String> {
    text(v, "uploader_id").filter(|h| h.starts_with('@') && h.chars().count() <= 64)
}
