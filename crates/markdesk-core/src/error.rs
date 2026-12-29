use thiserror::Error;

/// Errors returned by MarkDesk conversion, detection, and batch operations.
#[derive(Debug, Error)]
pub enum MarkDeskError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Unsupported or unrecognized document format: {0}")]
    UnsupportedFormat(String),

    #[error("Failed to parse {format} document: {message}")]
    Parse { format: String, message: String },

    #[error("Invalid archive structure: {0}")]
    InvalidArchive(String),

    #[error("Invalid UTF-8 or text encoding: {0}")]
    Encoding(String),

    #[error("Invalid configuration or option: {0}")]
    InvalidOption(String),

    #[error("Conversion cancelled")]
    Cancelled,

    #[error("Internal error: {0}")]
    Internal(String),
}

impl MarkDeskError {
    /// Convenience constructor for format parse errors.
    pub fn parse(format: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Parse {
            format: format.into(),
            message: message.into(),
        }
    }
}

/// Standard Result alias for MarkDesk operations.
pub type Result<T> = std::result::Result<T, MarkDeskError>;
