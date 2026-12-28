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
    /// Download options or settings that can't be used (bad time range, proxy URL...).
    InvalidOptions,
    UnsupportedUrl,
    DependencyMissing,
    FfmpegMissing,
    /// Private, removed or otherwise unavailable.
    Unavailable,
    AgeRestricted,
    MembersOnly,
    /// The site wants a signed-in user (cookies).
    LoginRequired,
    GeoBlocked,
    /// "Sign in to confirm you're not a bot" or HTTP 429: rate limited.
    BotCheck,
    /// The browser's cookies (or the cookies file) could not be read.
    CookiesUnavailable,
    /// The configured proxy refused or could not be reached.
    Proxy,
    LiveNotSupported,
    /// HTTP 403, usually expired or rejected stream URLs.
    Forbidden,
    FormatUnavailable,
    Network,
    DiskFull,
    FileSystem,
    /// The download finished but couldn't be moved into its folder (the drive
    /// is full, gone or read-only). Its files are kept, for the job's next run
    /// to move instead of downloading again.
    NotSaved,
    /// The history database could not be read or written.
    Storage,
    Timeout,
    Cancelled,
    /// The action doesn't fit the job's current state (e.g. pausing a finished job).
    InvalidState,
    /// The tools are in use (a download is running), so they can't be replaced now.
    Busy,
    /// A downloaded tool did not match the SHA-256 digest its publisher lists.
    ChecksumMismatch,
    /// No build of the tool exists for this operating system / CPU.
    UnsupportedPlatform,
    Unknown,
}

impl ErrorCode {
    /// Whether retrying (now or a bit later) has a reasonable chance of working.
    pub fn is_retryable(self) -> bool {
        matches!(
            self,
            Self::Network
                | Self::Forbidden
                | Self::Timeout
                | Self::BotCheck
                | Self::Proxy
                | Self::Busy
                | Self::Unknown
        )
    }

    /// Errors that a signed-in session (browser cookies) can get past. The UI's
    /// copy: `COOKIE_ERRORS` in `messages.ts`.
    pub fn needs_login(self) -> bool {
        matches!(
            self,
            Self::BotCheck | Self::AgeRestricted | Self::MembersOnly | Self::LoginRequired
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS, thiserror::Error)]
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

    pub fn invalid_options(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidOptions, message)
    }

    pub fn invalid_state(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidState, message)
    }
}

impl From<rusqlite::Error> for SyphraError {
    fn from(err: rusqlite::Error) -> Self {
        Self::new(ErrorCode::Storage, format!("database error: {err}"))
    }
}
