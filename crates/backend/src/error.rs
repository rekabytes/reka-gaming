//! One error shape for every crate. Commands return `Result<T, Error>` and the
//! shell serialises it, so the frontend receives `{code, message, action, detail}`
//! instead of a bare string it has to guess about.
//!
//! Add a variant here rather than inventing a per-feature error type.

use serde::Serialize;

/// Stable codes the UI branches on. Keep this list small.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Code {
    /// The caller supplied something unusable.
    InvalidInput,
    /// A path or file could not be read or written.
    Io,
    /// Storage rejected the operation.
    Storage,
    /// A remote service is throttling us. Waiting is the fix, not retrying now.
    RateLimited,
    /// The build target is not one we ship for.
    UnsupportedPlatform,
    /// The user stopped a running download.
    Cancelled,
    /// An online-fix game needs the Steam client running and it is not.
    /// The Play screen offers to start Steam, not a bare failure.
    SteamNotRunning,
    /// Anything not yet classified.
    Internal,
}

impl Code {
    /// What the user can do next. Every failure must offer a next step.
    pub fn action(self) -> &'static str {
        match self {
            Code::InvalidInput => "Check the value and try again.",
            Code::Io => "Check the folder exists and that Reka can write to it.",
            Code::Storage => "Restart Reka. If it persists, the library index may be damaged.",
            Code::RateLimited => "Wait a few seconds. Reka will load the rest as the limit clears.",
            Code::UnsupportedPlatform => "Reka ships for Windows and macOS only.",
            Code::Cancelled => "Start the download again when you are ready.",
            Code::SteamNotRunning => "Start Steam, sign in, then press Play again.",
            Code::Internal => "Try again. If it keeps failing, restart Reka.",
        }
    }
}

/// The error every command returns. `message` is shown to the user; `detail` is
/// for the log and may carry specifics the UI does not need.
#[derive(Debug, Clone, Serialize)]
pub struct Error {
    pub code: Code,
    pub message: String,
    pub action: String,
    pub detail: String,
}

impl Error {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        let message = message.into();
        Self {
            code,
            action: code.action().into(),
            detail: message.clone(),
            message,
        }
    }

    /// Keep the user-facing message but record more for the log.
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for Error {}

/// Io errors keep their kind in the log without leaking a raw OS string as the
/// only explanation the user gets.
impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        let detail = err.to_string();
        Self::new(Code::Io, format!("Could not access a file: {err}")).with_detail(detail)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_ids_match_the_frontend_mirror() {
        // lib/errors.js keeps a RUST_CODES set with these exact strings. If a
        // variant is renamed here, that set must change too or the UI silently
        // downgrades the failure to a generic command error.
        let ids: Vec<String> = [
            Code::InvalidInput,
            Code::Io,
            Code::Storage,
            Code::RateLimited,
            Code::UnsupportedPlatform,
            Code::Cancelled,
            Code::SteamNotRunning,
            Code::Internal,
        ]
        .iter()
        .map(|c| {
            serde_json::to_value(c)
                .unwrap()
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
        assert_eq!(
            ids,
            [
                "invalid-input",
                "io",
                "storage",
                "rate-limited",
                "unsupported-platform",
                "cancelled",
                "steam-not-running",
                "internal"
            ]
        );
    }

    #[test]
    fn every_code_offers_a_next_step() {
        for code in [
            Code::InvalidInput,
            Code::Io,
            Code::Storage,
            Code::RateLimited,
            Code::UnsupportedPlatform,
            Code::Cancelled,
            Code::SteamNotRunning,
            Code::Internal,
        ] {
            assert!(!code.action().is_empty(), "{code:?} has no action");
        }
    }

    #[test]
    fn a_cancelled_download_tells_the_user_to_restart_it() {
        let err = Error::new(Code::Cancelled, "The download was cancelled.");
        assert!(!err.action.is_empty());
        assert!(serde_json::to_string(&err)
            .unwrap()
            .contains("\"cancelled\""));
    }

    #[test]
    fn new_defaults_detail_to_the_message() {
        let err = Error::new(Code::InvalidInput, "Pick a folder.");
        assert_eq!(err.message, "Pick a folder.");
        assert_eq!(err.detail, "Pick a folder.");
        assert_eq!(err.action, Code::InvalidInput.action());
    }

    #[test]
    fn with_detail_keeps_the_user_message() {
        let err = Error::new(Code::Io, "Could not read the library.").with_detail("os error 5");
        assert_eq!(err.message, "Could not read the library.");
        assert_eq!(err.detail, "os error 5");
    }

    #[test]
    fn serializes_to_the_shape_the_frontend_reads() {
        let json = serde_json::to_string(&Error::new(Code::Storage, "Index is locked."))
            .expect("serialization failed");
        assert!(json.contains("\"code\":\"storage\""), "{json}");
        assert!(json.contains("\"message\""));
        assert!(json.contains("\"action\""));
        assert!(json.contains("\"detail\""));
    }

    #[test]
    fn io_error_becomes_an_io_code_not_internal() {
        let raw = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
        let err = Error::from(raw);
        assert_eq!(err.code, Code::Io);
        assert!(err.detail.contains("denied"));
        assert!(!err.message.is_empty());
    }
}
