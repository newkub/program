//! Shared error type and `Result` alias for the whole crate.

use std::path::PathBuf;

/// Crate-wide error.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Underlying I/O failure.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    /// A path does not exist.
    #[error("not found: {}", .0.display())]
    NotFound(PathBuf),

    /// Operation is not permitted on this platform/path.
    #[error("permission denied: {}", .0.display())]
    PermissionDenied(PathBuf),

    /// Tool operation failed (run/update/check).
    #[error("tool error: {0}")]
    Tool(String),

    /// Terminal/UI failure.
    #[error("ui error: {0}")]
    Ui(String),
}

/// Crate-wide result alias.
pub type Result<T> = std::result::Result<T, Error>;
