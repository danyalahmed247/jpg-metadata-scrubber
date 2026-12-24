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

/// Decodes `original` and `cleaned` JPEG bytes sequentially in memory and verifies that
/// dimensions, pixel format/channels, and raw decoded pixel SHA-256 digests match 100%.
///
/// Each decoded pixel buffer is hashed and dropped before the next decode begins,
/// halving peak memory usage compared to holding both buffers simultaneously.
pub fn verify_pixels(original: &[u8], cleaned: &[u8]) -> Result<PixelVerification> {
    let (sha256_before, info_before) = decode_and_hash_pixels(original)?;
    let (sha256_after, info_after) = decode_and_hash_pixels(cleaned)?;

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

fn decode_and_hash_pixels(bytes: &[u8]) -> Result<(String, jpeg_decoder::ImageInfo)> {
    let mut decoder = jpeg_decoder::Decoder::new(Cursor::new(bytes));
    let pixels = decoder
        .decode()
        .map_err(|e| ScrubberError::DecodeError(e.to_string()))?;
    let info = decoder
        .info()
        .ok_or_else(|| ScrubberError::DecodeError("Missing decoded JPEG info".into()))?;
    let hash = sha256_hex(&pixels);
    drop(pixels);
    Ok((hash, info))
}

fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(64);
    for b in digest {
        let _ = write!(out, "{b:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use jpeg_encoder::{ColorType, Encoder};

    fn encode_rgb_jpeg(width: u16, height: u16, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let encoder = Encoder::new(&mut out, 95);
        encoder
            .encode(data, width, height, ColorType::Rgb)
            .expect("encode JPEG failed");
        out
    }

    #[test]
    fn identical_jpegs_verify_true() {
        let width = 16u16;
        let height = 16u16;
        let pixels: Vec<u8> = (0..(width as usize * height as usize * 3))
            .map(|i| (i % 256) as u8)
            .collect();
        let jpg = encode_rgb_jpeg(width, height, &pixels);

        let v = verify_pixels(&jpg, &jpg).expect("verify_pixels failed");
        assert!(v.identical);
        assert_eq!(v.sha256_before, v.sha256_after);
        assert_eq!(v.width, width);
        assert_eq!(v.height, height);
        assert_eq!(v.channels, 3);
    }

    #[test]
    fn single_pixel_change_fails_verification() {
        let width = 16u16;
        let height = 16u16;
        let mut pixels_a = vec![120u8; width as usize * height as usize * 3];
        let mut pixels_b = pixels_a.clone();
        // Change a single pixel starkly so JPEG quantization preserves the difference
        pixels_b[0] = 255;
        pixels_b[1] = 0;
        pixels_b[2] = 0;
        // Keep pixels_a untouched except using it
        pixels_a[0] = 0;

        let jpg_a = encode_rgb_jpeg(width, height, &pixels_a);
        let jpg_b = encode_rgb_jpeg(width, height, &pixels_b);

        let v = verify_pixels(&jpg_a, &jpg_b).expect("verify_pixels failed");
        assert!(!v.identical);
        assert_ne!(v.sha256_before, v.sha256_after);
    }

    #[test]
    fn dimension_mismatch_fails_verification() {
        let pixels_small = vec![64u8; 16 * 16 * 3];
        let pixels_large = vec![64u8; 24 * 16 * 3];
        let jpg_small = encode_rgb_jpeg(16, 16, &pixels_small);
        let jpg_large = encode_rgb_jpeg(24, 16, &pixels_large);

        let v = verify_pixels(&jpg_small, &jpg_large).expect("verify_pixels failed");
        assert!(!v.identical);
        assert_eq!(v.width, 16);
        assert_eq!(v.height, 16);
    }
}
