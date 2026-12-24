//! Format-aware UniFFI bridge exposing `scrubber-core` to Android (Kotlin).

use scrubber_core::{
    clean_jpeg, inspect_jpeg, verify_pixels as core_verify_pixels, CleanReport, InspectionReport,
    MarkerInfo, PixelVerification, PlannedAction, ScrubberError,
};

uniffi::setup_scaffolding!();

/// Supported media container formats.
/// Designed to expand cleanly (e.g., `Png`, `Webp`, `Heic`) without breaking FFI callers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MediaFormat {
    Jpeg,
}

/// Planned cleaning action for a single metadata or stream segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FfiPlannedAction {
    Keep,
    Sanitize,
    Strip,
}

/// Summary of an individual segment in the media stream.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiMarkerInfo {
    pub marker_hex: String,
    pub name: String,
    pub offset: u64,
    pub raw_bytes: u64,
    pub payload_bytes: u64,
    pub category: String,
    pub planned_action: FfiPlannedAction,
}

/// Read-only inspection report for a media file.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiInspectionReport {
    pub format: MediaFormat,
    pub total_bytes: u64,
    pub width: Option<u16>,
    pub height: Option<u16>,
    pub components: Option<u8>,
    pub is_progressive: bool,
    pub jfif_x_dpi: Option<u16>,
    pub jfif_y_dpi: Option<u16>,
    pub segments: Vec<FfiMarkerInfo>,
    pub has_c2pa: bool,
    pub c2pa_bytes: u64,
    pub c2pa_segments: u64,
    pub c2pa_indicators: Vec<String>,
    pub has_ai_source_tag: bool,
    pub digital_source_type: Option<String>,
    pub has_photoshop_irb: bool,
    pub has_ducky: bool,
    pub has_xmp: bool,
    pub has_exif: bool,
    pub exif_orientation: Option<u16>,
    pub has_icc_profile: bool,
    pub icc_bytes: u64,
    pub has_adobe_app14: bool,
    pub adobe_color_transform: Option<u8>,
    pub trailing_bytes_after_eoi: u64,
    pub estimated_removable_bytes: u64,
}

/// Detailed summary of a lossless cleaning operation.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiCleanReport {
    pub bytes_before: u64,
    pub bytes_after: u64,
    pub bytes_removed: u64,
    pub segments_kept: u64,
    pub segments_stripped: u64,
    pub segments_sanitized: u64,
    pub c2pa_bytes_removed: u64,
    pub app1_bytes_removed: u64,
    pub app13_bytes_removed: u64,
    pub app12_bytes_removed: u64,
    pub com_bytes_removed: u64,
    pub other_metadata_bytes_removed: u64,
    pub trailing_bytes_removed: u64,
    pub icc_bytes_preserved: u64,
    pub orientation_preserved: Option<u16>,
}

/// Result of in-memory bit-exact decoded pixel verification.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiPixelVerification {
    pub identical: bool,
    pub sha256_before: String,
    pub sha256_after: String,
    pub width: u16,
    pub height: u16,
    pub channels: u8,
}

/// Combined output of [`clean_media`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FfiCleanOutput {
    pub format: MediaFormat,
    pub cleaned_bytes: Vec<u8>,
    pub report: FfiCleanReport,
    pub verification: Option<FfiPixelVerification>,
}

/// Errors exposed across the UniFFI boundary to Kotlin callers.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum FfiScrubberError {
    #[error("Unsupported media format: {reason}")]
    UnsupportedFormat { reason: String },

    #[error("Invalid media data: {reason}")]
    InvalidMedia { reason: String },

    #[error("Truncated media data: {reason}")]
    TruncatedData { reason: String },

    #[error("Failed to decode media for pixel verification: {reason}")]
    DecodeFailed { reason: String },

    #[error("Pixel verification mismatch: {reason}")]
    VerificationMismatch { reason: String },

    #[error("Internal scrubber error: {reason}")]
    Internal { reason: String },
}

/// Returns the semantic version of the underlying Rust scrubber engine.
#[uniffi::export]
pub fn engine_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Detects the media format from raw magic bytes.
#[uniffi::export]
pub fn detect_media_format(data: Vec<u8>) -> Result<MediaFormat, FfiScrubberError> {
    detect_media_format_slice(&data)
}

/// Inspects a media byte buffer without modifying it.
#[uniffi::export]
pub fn inspect_media(data: Vec<u8>) -> Result<FfiInspectionReport, FfiScrubberError> {
    let format = detect_media_format_slice(&data)?;
    match format {
        MediaFormat::Jpeg => {
            let report = inspect_jpeg(&data).map_err(map_core_error)?;
            Ok(map_inspection_report(format, report))
        }
    }
}

/// Losslessly strips metadata from a media byte buffer.
///
/// When `verify_pixels` is `true`, both the original and cleaned buffers are decoded
/// sequentially in memory and their raw pixel SHA-256 digests are compared. If they
/// do not match, `Err(FfiScrubberError::VerificationMismatch)` is returned so callers
/// never persist an unverified output.
#[uniffi::export]
pub fn clean_media(data: Vec<u8>, verify_pixels: bool) -> Result<FfiCleanOutput, FfiScrubberError> {
    let format = detect_media_format_slice(&data)?;
    match format {
        MediaFormat::Jpeg => {
            let res = clean_jpeg(&data).map_err(map_core_error)?;
            let verification = if verify_pixels {
                let v = core_verify_pixels(&data, &res.cleaned_bytes).map_err(map_core_error)?;
                if !v.identical {
                    return Err(FfiScrubberError::VerificationMismatch {
                        reason: format!(
                            "Decoded pixel SHA-256 mismatch (before: {}, after: {})",
                            v.sha256_before, v.sha256_after
                        ),
                    });
                }
                Some(map_verification(v))
            } else {
                None
            };

            Ok(FfiCleanOutput {
                format,
                cleaned_bytes: res.cleaned_bytes,
                report: map_clean_report(res.report),
                verification,
            })
        }
    }
}

fn detect_media_format_slice(data: &[u8]) -> Result<MediaFormat, FfiScrubberError> {
    if data.len() < 2 {
        return Err(FfiScrubberError::UnsupportedFormat {
            reason: "File is too small to identify a supported media format".to_string(),
        });
    }

    // JPEG SOI marker: 0xFF 0xD8
    if data[0] == 0xFF && data[1] == 0xD8 {
        return Ok(MediaFormat::Jpeg);
    }

    // Give clear diagnostics for common unsupported image formats
    if data.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        return Err(FfiScrubberError::UnsupportedFormat {
            reason: "PNG is not yet supported (currently JPEG only)".to_string(),
        });
    }
    if data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        return Err(FfiScrubberError::UnsupportedFormat {
            reason: "WebP is not yet supported (currently JPEG only)".to_string(),
        });
    }
    if data.len() >= 12 && &data[4..8] == b"ftyp" {
        return Err(FfiScrubberError::UnsupportedFormat {
            reason: "HEIC/AVIF/ISOBMFF is not yet supported (currently JPEG only)".to_string(),
        });
    }

    Err(FfiScrubberError::UnsupportedFormat {
        reason: "Only JPEG files are currently supported".to_string(),
    })
}

fn map_core_error(err: ScrubberError) -> FfiScrubberError {
    match err {
        ScrubberError::InvalidJpeg(reason) => FfiScrubberError::InvalidMedia { reason },
        ScrubberError::TruncatedSegment { .. } => FfiScrubberError::TruncatedData {
            reason: err.to_string(),
        },
        ScrubberError::DecodeError(reason) => FfiScrubberError::DecodeFailed { reason },
        ScrubberError::VerificationFailed(reason) => {
            FfiScrubberError::VerificationMismatch { reason }
        }
        ScrubberError::UnsafeOutputPath(path) => FfiScrubberError::Internal {
            reason: format!("Unsafe output path rejected: {}", path.display()),
        },
        ScrubberError::Io(e) => FfiScrubberError::Internal {
            reason: e.to_string(),
        },
    }
}

fn map_planned_action(action: PlannedAction) -> FfiPlannedAction {
    match action {
        PlannedAction::Keep => FfiPlannedAction::Keep,
        PlannedAction::Sanitize => FfiPlannedAction::Sanitize,
        PlannedAction::Strip => FfiPlannedAction::Strip,
    }
}

fn map_marker_info(info: MarkerInfo) -> FfiMarkerInfo {
    FfiMarkerInfo {
        marker_hex: info.marker_hex,
        name: info.name,
        offset: info.offset as u64,
        raw_bytes: info.raw_bytes as u64,
        payload_bytes: info.payload_bytes as u64,
        category: info.category,
        planned_action: map_planned_action(info.planned_action),
    }
}

fn map_inspection_report(format: MediaFormat, r: InspectionReport) -> FfiInspectionReport {
    let (jfif_x_dpi, jfif_y_dpi) = match r.jfif_dpi {
        Some((x, y)) => (Some(x), Some(y)),
        None => (None, None),
    };
    FfiInspectionReport {
        format,
        total_bytes: r.total_bytes as u64,
        width: r.width,
        height: r.height,
        components: r.components,
        is_progressive: r.is_progressive,
        jfif_x_dpi,
        jfif_y_dpi,
        segments: r.segments.into_iter().map(map_marker_info).collect(),
        has_c2pa: r.has_c2pa,
        c2pa_bytes: r.c2pa_bytes as u64,
        c2pa_segments: r.c2pa_segments as u64,
        c2pa_indicators: r.c2pa_indicators,
        has_ai_source_tag: r.has_ai_source_tag,
        digital_source_type: r.digital_source_type,
        has_photoshop_irb: r.has_photoshop_irb,
        has_ducky: r.has_ducky,
        has_xmp: r.has_xmp,
        has_exif: r.has_exif,
        exif_orientation: r.exif_orientation,
        has_icc_profile: r.has_icc_profile,
        icc_bytes: r.icc_bytes as u64,
        has_adobe_app14: r.has_adobe_app14,
        adobe_color_transform: r.adobe_color_transform,
        trailing_bytes_after_eoi: r.trailing_bytes_after_eoi as u64,
        estimated_removable_bytes: r.estimated_removable_bytes as u64,
    }
}

fn map_clean_report(r: CleanReport) -> FfiCleanReport {
    FfiCleanReport {
        bytes_before: r.bytes_before as u64,
        bytes_after: r.bytes_after as u64,
        bytes_removed: r.bytes_removed as u64,
        segments_kept: r.segments_kept as u64,
        segments_stripped: r.segments_stripped as u64,
        segments_sanitized: r.segments_sanitized as u64,
        c2pa_bytes_removed: r.c2pa_bytes_removed as u64,
        app1_bytes_removed: r.app1_bytes_removed as u64,
        app13_bytes_removed: r.app13_bytes_removed as u64,
        app12_bytes_removed: r.app12_bytes_removed as u64,
        com_bytes_removed: r.com_bytes_removed as u64,
        other_metadata_bytes_removed: r.other_metadata_bytes_removed as u64,
        trailing_bytes_removed: r.trailing_bytes_removed as u64,
        icc_bytes_preserved: r.icc_bytes_preserved as u64,
        orientation_preserved: r.orientation_preserved,
    }
}

fn map_verification(v: PixelVerification) -> FfiPixelVerification {
    FfiPixelVerification {
        identical: v.identical,
        sha256_before: v.sha256_before,
        sha256_after: v.sha256_after,
        width: v.width,
        height: v.height,
        channels: v.channels as u8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jpeg_encoder::{ColorType, Encoder};

    fn seg(marker: u8, payload: &[u8]) -> Vec<u8> {
        let lp = u16::try_from(payload.len() + 2).unwrap();
        let mut v = Vec::with_capacity(payload.len() + 4);
        v.push(0xFF);
        v.push(marker);
        v.extend_from_slice(&lp.to_be_bytes());
        v.extend_from_slice(payload);
        v
    }

    fn build_c2pa_jpeg() -> Vec<u8> {
        let pixels = vec![100u8; 16 * 16 * 3];
        let mut base = Vec::new();
        Encoder::new(&mut base, 90)
            .encode(&pixels, 16, 16, ColorType::Rgb)
            .expect("encode failed");

        // Inject APP11 C2PA and APP13 8BIM immediately after SOI
        let mut out = Vec::with_capacity(base.len() + 128);
        out.extend_from_slice(&base[..2]);
        out.extend_from_slice(&seg(0xEB, b"JP\x02\x11jumbc2pa.actions Firefly"));
        out.extend_from_slice(&seg(0xED, b"Photoshop 3.0\08BIM"));
        out.extend_from_slice(&base[2..]);
        out
    }

    #[test]
    fn engine_version_matches_workspace() {
        assert_eq!(engine_version(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn detects_jpeg_and_rejects_png_webp() {
        let jpg = build_c2pa_jpeg();
        assert_eq!(detect_media_format(jpg).unwrap(), MediaFormat::Jpeg);

        let png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        assert!(matches!(
            detect_media_format(png.clone()),
            Err(FfiScrubberError::UnsupportedFormat { .. })
        ));
        assert!(matches!(
            inspect_media(png.clone()),
            Err(FfiScrubberError::UnsupportedFormat { .. })
        ));
        assert!(matches!(
            clean_media(png, true),
            Err(FfiScrubberError::UnsupportedFormat { .. })
        ));

        let webp = b"RIFF\x00\x00\x00\x00WEBPVP8 ".to_vec();
        assert!(matches!(
            detect_media_format(webp),
            Err(FfiScrubberError::UnsupportedFormat { .. })
        ));
    }

    #[test]
    fn inspects_and_cleans_c2pa_jpeg_with_verification() {
        let jpg = build_c2pa_jpeg();
        let inspection = inspect_media(jpg.clone()).expect("inspect_media failed");
        assert_eq!(inspection.format, MediaFormat::Jpeg);
        assert!(inspection.has_c2pa);
        assert!(inspection.has_photoshop_irb);
        assert_eq!(inspection.width, Some(16));
        assert_eq!(inspection.height, Some(16));

        let output = clean_media(jpg, true).expect("clean_media failed");
        assert_eq!(output.format, MediaFormat::Jpeg);
        assert!(output.report.c2pa_bytes_removed > 0);
        assert!(output.report.app13_bytes_removed > 0);
        assert!(output.report.bytes_after < output.report.bytes_before);

        let verification = output.verification.expect("verification should be present");
        assert!(verification.identical);
        assert_eq!(verification.sha256_before, verification.sha256_after);
        assert_eq!(verification.width, 16);
        assert_eq!(verification.height, 16);
        assert_eq!(verification.channels, 3);
    }

    #[test]
    fn cleans_without_verification_when_disabled() {
        let jpg = build_c2pa_jpeg();
        let output = clean_media(jpg, false).expect("clean_media failed");
        assert!(output.verification.is_none());
        assert!(output.report.c2pa_bytes_removed > 0);
    }
}
