//! Stable domain errors shared by the CLI and MCP boundary.
use thiserror::Error;
/// A context operation failure; transport layers must not expose internal paths or secrets.
#[derive(Debug, Error)]
pub enum Error {
    #[error("{code}: {message}")]
    Domain { code: &'static str, message: String },
    #[error("File operation failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid JSON data")]
    Json(#[from] serde_json::Error),
}
/// Result of a workspace operation.
pub type Result<T> = std::result::Result<T, Error>;
impl Error {
    /// Construct a failure with a stable machine-readable code.
    pub fn domain(code: &'static str, message: impl Into<String>) -> Self {
        Self::Domain {
            code,
            message: message.into(),
        }
    }
    /// Rebuild a failure reported by the owner process. Unknown codes stay uncertain.
    pub fn received(code: &str, message: impl Into<String>) -> Self {
        let code = match code {
            "INVALID_INPUT" => "INVALID_INPUT",
            "UNSUPPORTED_VERSION" => "UNSUPPORTED_VERSION",
            "UNSUPPORTED_EXTENSION" => "UNSUPPORTED_EXTENSION",
            "LIMIT_EXCEEDED" => "LIMIT_EXCEEDED",
            "INVALID_ENDPOINT" => "INVALID_ENDPOINT",
            "UNAUTHORIZED" => "UNAUTHORIZED",
            "FORBIDDEN" => "FORBIDDEN",
            "WORKSPACE_MISMATCH" => "WORKSPACE_MISMATCH",
            "NOT_FOUND" => "NOT_FOUND",
            "CONFLICT" => "CONFLICT",
            "OPERATION_REUSED" => "OPERATION_REUSED",
            "GENERATION_MISMATCH" => "GENERATION_MISMATCH",
            "RESTART_REQUIRED" => "RESTART_REQUIRED",
            "RECALL_PROFILE_UNAVAILABLE" => "RECALL_PROFILE_UNAVAILABLE",
            "CONVERSATION_REQUIRED" => "CONVERSATION_REQUIRED",
            "CONTEXT_PATH_UNAVAILABLE" => "CONTEXT_PATH_UNAVAILABLE",
            "MEMORY_SAVING_OFF" => "MEMORY_SAVING_OFF",
            "MEMORY_APPROVAL_REQUIRED" => "MEMORY_APPROVAL_REQUIRED",
            "DESTINATION_REQUIRED" => "DESTINATION_REQUIRED",
            "REVISION_CONFLICT" => "REVISION_CONFLICT",
            "INVALID_CURSOR" => "INVALID_CURSOR",
            "STALE_GENERATION" => "STALE_GENERATION",
            "RESOURCE_LIMIT" => "RESOURCE_LIMIT",
            "REFERENCE_NOT_FOUND" => "REFERENCE_NOT_FOUND",
            "KIND_MISMATCH" => "KIND_MISMATCH",
            "DUPLICATE_RECORD" => "DUPLICATE_RECORD",
            "COMPAT_NOT_INITIALIZED" => "COMPAT_NOT_INITIALIZED",
            "MIGRATION_FENCED" => "MIGRATION_FENCED",
            "MODEL_UNAVAILABLE" => "MODEL_UNAVAILABLE",
            "MODEL_BUSY" => "MODEL_BUSY",
            "OWNER_BUSY" => "OWNER_BUSY",
            "SEARCH_CACHE" => "SEARCH_CACHE",
            "FULL_BACKUP_REQUIRED" => "FULL_BACKUP_REQUIRED",
            "CURSOR_STALE" => "CURSOR_STALE",
            "READ_RESULT_TOO_LARGE" => "READ_RESULT_TOO_LARGE",
            _ => "STORE_UNAVAILABLE",
        };
        Self::domain(code, message)
    }
    /// Return the message without its code.
    pub fn into_message(self) -> String {
        match self {
            Self::Domain { message, .. } => message,
            other => other.to_string(),
        }
    }
    /// Return the stable protocol error category.
    pub fn code(&self) -> &str {
        match self {
            Self::Domain { code, .. } => code,
            Self::Json(_) => "INVALID_INPUT",
            _ => "STORE_UNAVAILABLE",
        }
    }
}
pub(crate) fn invalid(message: impl Into<String>) -> Error {
    Error::domain("INVALID_INPUT", message)
}
