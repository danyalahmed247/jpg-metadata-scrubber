use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::jpeg_stream::parse_jpeg;
use crate::sanitizers::{
    build_orientation_app1, extract_exif_orientation, is_valid_icc_profile, sanitize_app0,
    sanitize_app14,
};

/// Detailed summary of a lossless JPEG cleaning operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanReport {
    pub bytes_before: usize,
    pub bytes_after: usize,
    pub bytes_removed: usize,
    pub segments_kept: usize,
    pub segments_stripped: usize,
    pub segments_sanitized: usize,
    pub c2pa_bytes_removed: usize,
    pub app1_bytes_removed: usize,
    pub app13_bytes_removed: usize,
    pub app12_bytes_removed: usize,
    pub com_bytes_removed: usize,
    pub other_metadata_bytes_removed: usize,
    pub trailing_bytes_removed: usize,
    pub icc_bytes_preserved: usize,
    pub orientation_preserved: Option<u16>,
}

/// Output of [`clean_jpeg`]: cleaned JPEG bytes and a structured [`CleanReport`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanResult {
    pub cleaned_bytes: Vec<u8>,
    pub report: CleanReport,
}

/// Losslessly strips provenance, AI, camera, and editing metadata from a JPEG byte slice
/// using the **Standard Functional Clean** policy.
///
/// Compressed DCT pixel scans (`SOS`), quantization/Huffman tables (`DQT`, `DHT`, `DRI`, `DAC`),
/// frame headers (`SOFn`), `ICC_PROFILE` (`APP2`), sanitized `APP0` JFIF DPI, sanitized `APP14`
/// Adobe color transform, and non-upright EXIF Orientation (`2..=8`) are preserved without
/// decoding or re-encoding pixel data.
pub fn clean_jpeg(data: &[u8]) -> Result<CleanResult> {
    let stream = parse_jpeg(data)?;
    let mut out = Vec::with_capacity(data.len());

    let mut segments_kept = 0usize;
    let mut segments_stripped = 0usize;
    let mut segments_sanitized = 0usize;
    let mut c2pa_bytes_removed = 0usize;
    let mut app1_bytes_removed = 0usize;
    let mut app13_bytes_removed = 0usize;
    let mut app12_bytes_removed = 0usize;
    let mut com_bytes_removed = 0usize;
    let mut other_metadata_bytes_removed = 0usize;
    let mut icc_bytes_preserved = 0usize;
    let mut orientation_preserved: Option<u16> = None;
    let mut emitted_orientation = false;

    for seg in &stream.segments {
        match seg.marker {
            // Required JPEG structural markers, tables, frame headers, and entropy scans: KEEP verbatim
            0xD8
            | 0xD9
            | 0x01
            | 0xC8
            | 0xD0..=0xD7
            | 0xDB
            | 0xC4
            | 0xCC
            | 0xDD
            | 0xDC
            | 0xDE
            | 0xDF
            | 0xC0..=0xC3
            | 0xC5..=0xC7
            | 0xC9..=0xCB
            | 0xCD..=0xCF
            | 0xDA => {
                out.extend_from_slice(seg.raw);
                segments_kept += 1;
            }

            // APP0: sanitize JFIF (keep DPI, strip thumbnail); drop JFXX / unknown
            0xE0 => {
                if let Some(sanitized) = sanitize_app0(seg.payload) {
                    let removed = seg.raw.len().saturating_sub(sanitized.len());
                    other_metadata_bytes_removed += removed;
                    out.extend_from_slice(&sanitized);
                    segments_sanitized += 1;
                } else {
                    other_metadata_bytes_removed += seg.raw.len();
                    segments_stripped += 1;
                }
            }

            // APP1: strip EXIF/XMP/ExtendedXMP; preserve only synthetic Orientation (2..=8) once
            0xE1 => {
                if !emitted_orientation && seg.payload.starts_with(b"Exif\0\0") {
                    if let Some(orient) = extract_exif_orientation(seg.payload) {
                        if (2..=8).contains(&orient) {
                            let synthetic = build_orientation_app1(orient);
                            app1_bytes_removed += seg.raw.len().saturating_sub(synthetic.len());
                            out.extend_from_slice(&synthetic);
                            emitted_orientation = true;
                            orientation_preserved = Some(orient);
                            segments_sanitized += 1;
                            continue;
                        }
                    }
                }
                app1_bytes_removed += seg.raw.len();
                segments_stripped += 1;
            }

            // APP2: keep valid ICC_PROFILE chunks verbatim; strip MPF / FPXR / unknown
            0xE2 => {
                if is_valid_icc_profile(seg.payload) {
                    out.extend_from_slice(seg.raw);
                    icc_bytes_preserved += seg.raw.len();
                    segments_kept += 1;
                } else {
                    other_metadata_bytes_removed += seg.raw.len();
                    segments_stripped += 1;
                }
            }

            // APP11: C2PA / JUMBF Content Credentials
            0xEB => {
                c2pa_bytes_removed += seg.raw.len();
                segments_stripped += 1;
            }

            // APP12: Photoshop Ducky / info
            0xEC => {
                app12_bytes_removed += seg.raw.len();
                segments_stripped += 1;
            }

            // APP13: Photoshop 3.0 8BIM / IPTC / IRB
            0xED => {
                app13_bytes_removed += seg.raw.len();
                segments_stripped += 1;
            }

            // APP14: Adobe color transform (preserve validated 14-byte segment)
            0xEE => {
                if let Some(sanitized) = sanitize_app14(seg.payload) {
                    let removed = seg.raw.len().saturating_sub(sanitized.len());
                    other_metadata_bytes_removed += removed;
                    out.extend_from_slice(&sanitized);
                    if removed > 0 {
                        segments_sanitized += 1;
                    } else {
                        segments_kept += 1;
                    }
                } else {
                    other_metadata_bytes_removed += seg.raw.len();
                    segments_stripped += 1;
                }
            }

            // COM: JPEG comments
            0xFE => {
                com_bytes_removed += seg.raw.len();
                segments_stripped += 1;
            }

            // APP3..APP10, APP15, and any other unknown non-image markers: STRIP
            _ => {
                other_metadata_bytes_removed += seg.raw.len();
                segments_stripped += 1;
            }
        }
    }

    let bytes_before = data.len();
    let bytes_after = out.len();
    let bytes_removed = bytes_before.saturating_sub(bytes_after);
    let trailing_bytes_removed = stream.trailing_bytes.len();

    Ok(CleanResult {
        cleaned_bytes: out,
        report: CleanReport {
            bytes_before,
            bytes_after,
            bytes_removed,
            segments_kept,
            segments_stripped,
            segments_sanitized,
            c2pa_bytes_removed,
            app1_bytes_removed,
            app13_bytes_removed,
            app12_bytes_removed,
            com_bytes_removed,
            other_metadata_bytes_removed,
            trailing_bytes_removed,
            icc_bytes_preserved,
            orientation_preserved,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jpeg_stream::parse_jpeg;

    fn seg(marker: u8, payload: &[u8]) -> Vec<u8> {
        let lp = u16::try_from(payload.len() + 2).unwrap();
        let mut v = Vec::with_capacity(payload.len() + 4);
        v.push(0xFF);
        v.push(marker);
        v.extend_from_slice(&lp.to_be_bytes());
        v.extend_from_slice(payload);
        v
    }

    #[test]
    fn strips_c2pa_xmp_8bim_ducky_com_and_trailing_while_keeping_icc_and_adobe() {
        let mut jpeg = Vec::new();
        jpeg.extend_from_slice(&[0xFF, 0xD8]); // SOI
                                               // APP0 JFIF + thumbnail
        let mut jfif = b"JFIF\0\x01\x01\x01\x01\x2C\x01\x2C\x01\x01".to_vec();
        jfif.extend_from_slice(&[0x11, 0x22, 0x33]);
        jpeg.extend_from_slice(&seg(0xE0, &jfif));
        // APP11 C2PA
        jpeg.extend_from_slice(&seg(0xEB, b"JP\x02\x11c2pa_manifest"));
        // APP1 XMP
        jpeg.extend_from_slice(&seg(0xE1, b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta/>"));
        // APP13 8BIM
        jpeg.extend_from_slice(&seg(0xED, b"Photoshop 3.0\08BIM"));
        // APP12 Ducky
        jpeg.extend_from_slice(&seg(0xEC, b"Ducky\0\x01"));
        // APP2 MPF (strip) and ICC_PROFILE (keep)
        jpeg.extend_from_slice(&seg(0xE2, b"MPF\0\x00\x00\x00\x00"));
        jpeg.extend_from_slice(&seg(0xE2, b"ICC_PROFILE\0\x01\x01DATA"));
        // APP14 Adobe ColorTransform=1
        jpeg.extend_from_slice(&seg(0xEE, b"Adobe\x00\x64\x00\x00\x00\x00\x01"));
        // COM
        jpeg.extend_from_slice(&seg(0xFE, b"Created by AI"));
        // Minimal DQT + SOF0 + DHT + SOS + EOI
        jpeg.extend_from_slice(&seg(0xDB, &[0x00; 65]));
        jpeg.extend_from_slice(&seg(0xC0, &[8, 0, 1, 0, 1, 1, 1, 0x11, 0]));
        jpeg.extend_from_slice(&seg(0xC4, &[0x00; 20]));
        jpeg.extend_from_slice(&[
            0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00, 0x7F,
        ]);
        jpeg.extend_from_slice(&[0xFF, 0xD9]);
        jpeg.extend_from_slice(b"TRAILING_JUNK");

        let res = clean_jpeg(&jpeg).expect("clean_jpeg should succeed");
        let parsed = parse_jpeg(&res.cleaned_bytes).expect("cleaned output must be valid JPEG");

        let markers: Vec<u8> = parsed.segments.iter().map(|s| s.marker).collect();
        assert_eq!(
            markers,
            vec![0xD8, 0xE0, 0xE2, 0xEE, 0xDB, 0xC0, 0xC4, 0xDA, 0xD9]
        );
        assert!(parsed.trailing_bytes.is_empty());
        assert!(res.report.c2pa_bytes_removed > 0);
        assert!(res.report.app1_bytes_removed > 0);
        assert!(res.report.app13_bytes_removed > 0);
        assert!(res.report.app12_bytes_removed > 0);
        assert!(res.report.com_bytes_removed > 0);
        assert_eq!(res.report.trailing_bytes_removed, 13);
        assert!(res.report.icc_bytes_preserved > 0);
    }

    #[test]
    fn cleans_real_sample_if_present() {
        let sample_path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test_sample/IMG_7326.jpg");
        if !sample_path.exists() {
            return;
        }
        let data = std::fs::read(&sample_path).unwrap();
        let res = clean_jpeg(&data).expect("clean_jpeg failed on sample");
        let parsed = parse_jpeg(&res.cleaned_bytes).expect("cleaned sample is not valid JPEG");
        let markers: Vec<u8> = parsed.segments.iter().map(|s| s.marker).collect();
        assert!(!markers.contains(&0xEB), "APP11 C2PA must be stripped");
        assert!(!markers.contains(&0xED), "APP13 8BIM must be stripped");
        assert!(markers.contains(&0xE2), "APP2 ICC_PROFILE must be kept");
        assert!(markers.contains(&0xEE), "APP14 Adobe must be kept");
        assert!(res.report.c2pa_bytes_removed > 0);
        assert!(res.report.bytes_after < res.report.bytes_before);
    }
}
