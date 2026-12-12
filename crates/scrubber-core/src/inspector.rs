use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::jpeg_stream::{marker_name, parse_jpeg};
use crate::sanitizers::{
    build_orientation_app1, extract_exif_orientation, is_valid_icc_profile, sanitize_app0,
    sanitize_app14,
};

/// Planned cleaning action for an individual JPEG segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlannedAction {
    Keep,
    Sanitize,
    Strip,
}

/// Summary of a single JPEG marker segment in the stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkerInfo {
    pub marker_hex: String,
    pub name: String,
    pub offset: usize,
    pub raw_bytes: usize,
    pub payload_bytes: usize,
    pub category: String,
    pub planned_action: PlannedAction,
}

/// Read-only inspection report for a JPEG file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectionReport {
    pub total_bytes: usize,
    pub width: Option<u16>,
    pub height: Option<u16>,
    pub components: Option<u8>,
    pub is_progressive: bool,
    pub jfif_dpi: Option<(u16, u16)>,
    pub segments: Vec<MarkerInfo>,
    pub has_c2pa: bool,
    pub c2pa_bytes: usize,
    pub c2pa_segments: usize,
    pub c2pa_indicators: Vec<String>,
    pub has_ai_source_tag: bool,
    pub digital_source_type: Option<String>,
    pub has_photoshop_irb: bool,
    pub has_ducky: bool,
    pub has_xmp: bool,
    pub has_exif: bool,
    pub exif_orientation: Option<u16>,
    pub has_icc_profile: bool,
    pub icc_bytes: usize,
    pub has_adobe_app14: bool,
    pub adobe_color_transform: Option<u8>,
    pub trailing_bytes_after_eoi: usize,
    pub estimated_removable_bytes: usize,
}

/// Inspects a JPEG byte slice without modifying it, returning a detailed [`InspectionReport`].
pub fn inspect_jpeg(data: &[u8]) -> Result<InspectionReport> {
    let stream = parse_jpeg(data)?;

    let mut width = None;
    let mut height = None;
    let mut components = None;
    let mut is_progressive = false;
    let mut jfif_dpi = None;

    let mut segments = Vec::with_capacity(stream.segments.len());

    let mut has_c2pa = false;
    let mut c2pa_bytes = 0usize;
    let mut c2pa_segments = 0usize;
    let mut app11_reassembled = Vec::new();

    let mut has_ai_source_tag = false;
    let mut digital_source_type: Option<String> = None;
    let mut has_photoshop_irb = false;
    let mut has_ducky = false;
    let mut has_xmp = false;
    let mut has_exif = false;
    let mut exif_orientation: Option<u16> = None;
    let mut emitted_orientation = false;

    let mut has_icc_profile = false;
    let mut icc_bytes = 0usize;
    let mut has_adobe_app14 = false;
    let mut adobe_color_transform: Option<u8> = None;

    let mut estimated_removable_bytes = stream.trailing_bytes.len();

    for seg in &stream.segments {
        let m = seg.marker;
        let name = marker_name(m).to_string();
        let marker_hex = format!("0xFF{m:02X}");

        let (category, planned_action, removable) = match m {
            0xD8 | 0xD9 | 0x01 | 0xC8 | 0xD0..=0xD7 => {
                ("JPEG Stream".to_string(), PlannedAction::Keep, 0)
            }
            0xDB | 0xC4 | 0xCC | 0xDD | 0xDC | 0xDE | 0xDF => (
                "Compression Table / Frame".to_string(),
                PlannedAction::Keep,
                0,
            ),
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                if seg.payload.len() >= 6 && width.is_none() {
                    height = Some(u16::from_be_bytes([seg.payload[1], seg.payload[2]]));
                    width = Some(u16::from_be_bytes([seg.payload[3], seg.payload[4]]));
                    components = Some(seg.payload[5]);
                }
                if matches!(m, 0xC2 | 0xC6 | 0xCA | 0xCE) {
                    is_progressive = true;
                }
                ("Frame Header".to_string(), PlannedAction::Keep, 0)
            }
            0xDA => ("Compressed Pixel Scan".to_string(), PlannedAction::Keep, 0),
            0xE0 => {
                if let Some(sanitized) = sanitize_app0(seg.payload) {
                    if seg.payload[7] == 1 {
                        let xd = u16::from_be_bytes([seg.payload[8], seg.payload[9]]);
                        let yd = u16::from_be_bytes([seg.payload[10], seg.payload[11]]);
                        jfif_dpi = Some((xd, yd));
                    }
                    let rem = seg.raw.len().saturating_sub(sanitized.len());
                    (
                        "JFIF Header (DPI)".to_string(),
                        if rem > 0 {
                            PlannedAction::Sanitize
                        } else {
                            PlannedAction::Keep
                        },
                        rem,
                    )
                } else {
                    (
                        "Non-JFIF APP0".to_string(),
                        PlannedAction::Strip,
                        seg.raw.len(),
                    )
                }
            }
            0xE1 => {
                if seg.payload.starts_with(b"Exif\0\0") {
                    has_exif = true;
                    let orient = extract_exif_orientation(seg.payload);
                    if exif_orientation.is_none() {
                        exif_orientation = orient;
                    }
                    if !emitted_orientation {
                        if let Some(o) = orient {
                            if (2..=8).contains(&o) {
                                emitted_orientation = true;
                                let syn_len = build_orientation_app1(o).len();
                                let rem = seg.raw.len().saturating_sub(syn_len);
                                (
                                    "EXIF (Orientation Preserved)".to_string(),
                                    PlannedAction::Sanitize,
                                    rem,
                                )
                            } else {
                                (
                                    "EXIF Metadata".to_string(),
                                    PlannedAction::Strip,
                                    seg.raw.len(),
                                )
                            }
                        } else {
                            (
                                "EXIF Metadata".to_string(),
                                PlannedAction::Strip,
                                seg.raw.len(),
                            )
                        }
                    } else {
                        (
                            "EXIF Metadata".to_string(),
                            PlannedAction::Strip,
                            seg.raw.len(),
                        )
                    }
                } else if seg.payload.starts_with(b"http://ns.adobe.com/xap/1.0/\0")
                    || seg
                        .payload
                        .starts_with(b"http://ns.adobe.com/xmp/extension/\0")
                {
                    has_xmp = true;
                    if let Some(dst) = scan_ai_digital_source_type(seg.payload) {
                        has_ai_source_tag = true;
                        if digital_source_type.is_none() {
                            digital_source_type = Some(dst);
                        }
                    }
                    (
                        "XMP / Adobe History".to_string(),
                        PlannedAction::Strip,
                        seg.raw.len(),
                    )
                } else {
                    if let Some(dst) = scan_ai_digital_source_type(seg.payload) {
                        has_ai_source_tag = true;
                        if digital_source_type.is_none() {
                            digital_source_type = Some(dst);
                        }
                    }
                    (
                        "APP1 Metadata".to_string(),
                        PlannedAction::Strip,
                        seg.raw.len(),
                    )
                }
            }
            0xE2 => {
                if is_valid_icc_profile(seg.payload) {
                    has_icc_profile = true;
                    icc_bytes += seg.raw.len();
                    ("ICC Color Profile".to_string(), PlannedAction::Keep, 0)
                } else {
                    (
                        "APP2 Non-ICC (MPF/FPXR)".to_string(),
                        PlannedAction::Strip,
                        seg.raw.len(),
                    )
                }
            }
            0xEB => {
                has_c2pa = true;
                c2pa_bytes += seg.raw.len();
                c2pa_segments += 1;
                app11_reassembled.extend_from_slice(seg.payload);
                (
                    "C2PA / JUMBF Provenance".to_string(),
                    PlannedAction::Strip,
                    seg.raw.len(),
                )
            }
            0xEC => {
                has_ducky = true;
                (
                    "Photoshop Ducky".to_string(),
                    PlannedAction::Strip,
                    seg.raw.len(),
                )
            }
            0xED => {
                if seg.payload.starts_with(b"Photoshop 3.0\0")
                    || find_subslice(seg.payload, b"8BIM").is_some()
                {
                    has_photoshop_irb = true;
                }
                if let Some(dst) = scan_ai_digital_source_type(seg.payload) {
                    has_ai_source_tag = true;
                    if digital_source_type.is_none() {
                        digital_source_type = Some(dst);
                    }
                }
                (
                    "Photoshop 8BIM / IPTC".to_string(),
                    PlannedAction::Strip,
                    seg.raw.len(),
                )
            }
            0xEE => {
                if let Some(sanitized) = sanitize_app14(seg.payload) {
                    has_adobe_app14 = true;
                    adobe_color_transform = Some(seg.payload[11]);
                    let rem = seg.raw.len().saturating_sub(sanitized.len());
                    (
                        "Adobe Color Transform".to_string(),
                        if rem > 0 {
                            PlannedAction::Sanitize
                        } else {
                            PlannedAction::Keep
                        },
                        rem,
                    )
                } else {
                    (
                        "Malformed APP14".to_string(),
                        PlannedAction::Strip,
                        seg.raw.len(),
                    )
                }
            }
            0xFE => (
                "JPEG Comment".to_string(),
                PlannedAction::Strip,
                seg.raw.len(),
            ),
            _ => (
                "Vendor / Extension Metadata".to_string(),
                PlannedAction::Strip,
                seg.raw.len(),
            ),
        };

        estimated_removable_bytes += removable;
        segments.push(MarkerInfo {
            marker_hex,
            name,
            offset: seg.offset,
            raw_bytes: seg.raw.len(),
            payload_bytes: seg.payload.len(),
            category,
            planned_action,
        });
    }

    let c2pa_indicators = if !app11_reassembled.is_empty() {
        scan_c2pa_indicators(&app11_reassembled)
    } else {
        Vec::new()
    };

    Ok(InspectionReport {
        total_bytes: data.len(),
        width,
        height,
        components,
        is_progressive,
        jfif_dpi,
        segments,
        has_c2pa,
        c2pa_bytes,
        c2pa_segments,
        c2pa_indicators,
        has_ai_source_tag,
        digital_source_type,
        has_photoshop_irb,
        has_ducky,
        has_xmp,
        has_exif,
        exif_orientation,
        has_icc_profile,
        icc_bytes,
        has_adobe_app14,
        adobe_color_transform,
        trailing_bytes_after_eoi: stream.trailing_bytes.len(),
        estimated_removable_bytes,
    })
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn scan_c2pa_indicators(payload: &[u8]) -> Vec<String> {
    const INDICATORS: &[&str] = &[
        "c2pa.actions",
        "c2pa.claim",
        "c2pa",
        "jumb",
        "Adobe",
        "Firefly",
        "Photoshop",
        "Generative",
        "trainedAlgorithmicMedia",
        "compositeWithTrainedAlgorithmicMedia",
    ];
    let text = String::from_utf8_lossy(payload);
    INDICATORS
        .iter()
        .filter(|&&kw| text.contains(kw))
        .map(|&kw| kw.to_string())
        .collect()
}

fn scan_ai_digital_source_type(payload: &[u8]) -> Option<String> {
    const AI_VALUES: &[&str] = &[
        "compositeWithTrainedAlgorithmicMedia",
        "trainedAlgorithmicMedia",
        "algorithmicMedia",
        "digitalCapture",
    ];
    let text = String::from_utf8_lossy(payload);
    for &val in AI_VALUES {
        if text.contains(val) {
            return Some(val.to_string());
        }
    }
    if text.contains("DigitalSourceType") {
        return Some("DigitalSourceType".to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn detects_multi_segment_c2pa_ai_xmp_8bim_icc_and_adobe() {
        let mut jpeg = Vec::new();
        jpeg.extend_from_slice(&[0xFF, 0xD8]);
        // Two chained APP11 C2PA segments
        jpeg.extend_from_slice(&seg(0xEB, b"JP\x02\x11jumbc2pa.claim"));
        jpeg.extend_from_slice(&seg(0xEB, b"c2pa.actions Adobe Firefly"));
        // XMP with DigitalSourceType
        jpeg.extend_from_slice(&seg(
            0xE1,
            b"http://ns.adobe.com/xap/1.0/\0<iptcExt:DigitalSourceType>http://cv.iptc.org/newscodes/digitalsourcetype/compositeWithTrainedAlgorithmicMedia</iptcExt:DigitalSourceType>",
        ));
        // APP13 8BIM
        jpeg.extend_from_slice(&seg(0xED, b"Photoshop 3.0\08BIM"));
        // APP2 ICC
        jpeg.extend_from_slice(&seg(0xE2, b"ICC_PROFILE\0\x01\x01XYZ"));
        // APP14 Adobe
        jpeg.extend_from_slice(&seg(0xEE, b"Adobe\x00\x64\x00\x00\x00\x00\x01"));
        // SOF0 800x600 3 components
        jpeg.extend_from_slice(&seg(
            0xC0,
            &[
                8, 0x02, 0x58, 0x03, 0x20, 3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1,
            ],
        ));
        jpeg.extend_from_slice(&[
            0xFF, 0xDA, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x3F, 0x00, 0x7F,
        ]);
        jpeg.extend_from_slice(&[0xFF, 0xD9]);

        let report = inspect_jpeg(&jpeg).expect("inspect_jpeg should succeed");
        assert_eq!(report.width, Some(800));
        assert_eq!(report.height, Some(600));
        assert_eq!(report.components, Some(3));
        assert!(!report.is_progressive);
        assert!(report.has_c2pa);
        assert_eq!(report.c2pa_segments, 2);
        assert!(report.c2pa_indicators.contains(&"c2pa.actions".to_string()));
        assert!(report.c2pa_indicators.contains(&"Firefly".to_string()));
        assert!(report.has_ai_source_tag);
        assert_eq!(
            report.digital_source_type.as_deref(),
            Some("compositeWithTrainedAlgorithmicMedia")
        );
        assert!(report.has_photoshop_irb);
        assert!(report.has_xmp);
        assert!(report.has_icc_profile);
        assert!(report.has_adobe_app14);
        assert_eq!(report.adobe_color_transform, Some(1));
    }

    #[test]
    fn inspects_real_sample_if_present() {
        let sample_path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test_sample/IMG_7326.jpg");
        if !sample_path.exists() {
            return;
        }
        let data = std::fs::read(&sample_path).unwrap();
        let report = inspect_jpeg(&data).expect("inspect_jpeg failed on sample");
        assert!(report.has_c2pa);
        assert!(report.has_photoshop_irb);
        assert!(report.has_xmp);
        assert!(report.has_exif);
        assert!(report.has_icc_profile);
        assert!(report.has_adobe_app14);
        assert!(report.width.is_some() && report.height.is_some());
    }
}
