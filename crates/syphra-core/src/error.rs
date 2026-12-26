use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What went wrong, in a form the UI can translate.
///
/// The UI maps each code to a localized message; `SyphraError::message`
/// keeps the technical English text for logs and "copy debug info".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum ErrorCode {
    InvalidUrl,
    UnsupportedUrl,
    DependencyMissing,
    FfmpegMissing,
    /// Private, removed or otherwise unavailable.
    Unavailable,
    AgeRestricted,
    MembersOnly,
    GeoBlocked,
    /// "Sign in to confirm you're not a bot" or HTTP 429: rate limited.
    BotCheck,
    LiveNotSupported,
    PlaylistNotSupported,
    /// HTTP 403, usually expired or rejected stream URLs.
    Forbidden,
    FormatUnavailable,
    Network,
    DiskFull,
    FileSystem,
    Timeout,
    Cancelled,
    Unknown,
}

impl ErrorCode {
    /// Whether retrying (now or a bit later) has a reasonable chance of working.
    pub fn is_retryable(self) -> bool {
        matches!(
            self,
            Self::Network | Self::Forbidden | Self::Timeout | Self::BotCheck | Self::Unknown
        )
    }
}

#[derive(Debug, Clone, Serialize, TS, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
#[error("{code:?}: {message}")]
pub struct SyphraError {
    pub code: ErrorCode,
    /// Short technical message in English.
    pub message: String,
    /// Raw diagnostics (e.g. the tail of yt-dlp's stderr).
    pub detail: Option<String>,
    pub retryable: bool,
}

impl SyphraError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            detail: None,
            retryable: code.is_retryable(),
        }
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        let detail = detail.into();
        self.detail = (!detail.trim().is_empty()).then_some(detail);
        self
    }

    /// Wrap a filesystem error, recognising a full disk.
    pub fn io(context: &str, err: std::io::Error) -> Self {
        let code = if err.kind() == std::io::ErrorKind::StorageFull {
            ErrorCode::DiskFull
        } else {
            ErrorCode::FileSystem
        };
        Self::new(code, format!("{context}: {err}"))
    }
}
