use std::fmt::Write as _;
use std::io::Cursor;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Result, ScrubberError};

/// Result of in-memory bit-exact decoded pixel verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PixelVerification {
    pub identical: bool,
    pub sha256_before: String,
    pub sha256_after: String,
    pub width: u16,
    pub height: u16,
    pub channels: usize,
}

/// Decodes `original` and `cleaned` JPEG bytes in memory and verifies that
/// dimensions, pixel format/channels, and raw decoded pixel SHA-256 digests match 100%.
pub fn verify_pixels(original: &[u8], cleaned: &[u8]) -> Result<PixelVerification> {
    let (pixels_before, info_before) = decode_raw_pixels(original)?;
    let (pixels_after, info_after) = decode_raw_pixels(cleaned)?;

    let sha256_before = sha256_hex(&pixels_before);
    let sha256_after = sha256_hex(&pixels_after);

    let identical = info_before.width == info_after.width
        && info_before.height == info_after.height
        && info_before.pixel_format == info_after.pixel_format
        && sha256_before == sha256_after;

    Ok(PixelVerification {
        identical,
        sha256_before,
        sha256_after,
        width: info_before.width,
        height: info_before.height,
        channels: info_before.pixel_format.pixel_bytes(),
    })
}

fn decode_raw_pixels(bytes: &[u8]) -> Result<(Vec<u8>, jpeg_decoder::ImageInfo)> {
    let mut decoder = jpeg_decoder::Decoder::new(Cursor::new(bytes));
    let pixels = decoder
        .decode()
        .map_err(|e| ScrubberError::DecodeError(e.to_string()))?;
    let info = decoder
        .info()
        .ok_or_else(|| ScrubberError::DecodeError("Missing decoded JPEG info".into()))?;
    Ok((pixels, info))
}

fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(64);
    for b in digest {
        let _ = write!(out, "{b:02x}");
    }
    out
}
