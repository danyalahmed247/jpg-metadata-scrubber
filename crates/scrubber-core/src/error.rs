use std::path::PathBuf;
use thiserror::Error;

/// Result alias for `scrubber-core` operations.
pub type Result<T> = std::result::Result<T, ScrubberError>;

/// Typed errors returned by the JPEG parser, cleaner, verifier, and safe writer.
#[derive(Debug, Error)]
pub enum ScrubberError {
    #[error("Invalid JPEG data: {0}")]
    InvalidJpeg(String),

    #[error(
        "Truncated JPEG segment 0xFF{marker:02X} at offset {offset}: needed {expected_len} bytes, only {available} available"
    )]
    TruncatedSegment {
        marker: u8,
        offset: usize,
        expected_len: usize,
        available: usize,
    },

    #[error("Unsafe output path rejected (would alias or overwrite source): {0}")]
    UnsafeOutputPath(PathBuf),

    #[error("Failed to decode JPEG for pixel verification: {0}")]
    DecodeError(String),

    #[error("Pixel verification failed: {0}")]
    VerificationFailed(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}
