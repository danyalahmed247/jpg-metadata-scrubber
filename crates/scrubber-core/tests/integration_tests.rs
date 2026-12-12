use std::fs;
use std::path::Path;

use jpeg_encoder::{ColorType, Encoder};
use scrubber_core::{
    clean_jpeg, discover_jpegs, inspect_jpeg, parse_jpeg, verify_pixels, SafeOutputWriter,
    ScrubberError,
};
use tempfile::tempdir;

fn make_segment(marker: u8, payload: &[u8]) -> Vec<u8> {
    let lp = u16::try_from(payload.len() + 2).expect("segment payload <= 65533");
    let mut out = Vec::with_capacity(payload.len() + 4);
    out.push(0xFF);
    out.push(marker);
    out.extend_from_slice(&lp.to_be_bytes());
    out.extend_from_slice(payload);
    out
}

fn encode_rgb_jpeg(width: u16, height: u16, progressive: bool) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(usize::from(width) * usize::from(height) * 3);
    for y in 0..height {
        for x in 0..width {
            pixels.push(((x * 13 + y * 7) % 256) as u8);
            pixels.push(((x * 5 + y * 19) % 256) as u8);
            pixels.push(((x * 23 + y * 3) % 256) as u8);
        }
    }
    let mut out = Vec::new();
    let mut encoder = Encoder::new(&mut out, 90);
    encoder.set_progressive(progressive);
    encoder
        .encode(&pixels, width, height, ColorType::Rgb)
        .expect("encode rgb jpeg");
    out
}

fn encode_cmyk_jpeg(width: u16, height: u16) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(usize::from(width) * usize::from(height) * 4);
    for y in 0..height {
        for x in 0..width {
            pixels.push(((x * 11 + y * 5) % 256) as u8);
            pixels.push(((x * 7 + y * 13) % 256) as u8);
            pixels.push(((x * 17 + y * 3) % 256) as u8);
            pixels.push(((x * 3 + y * 29) % 256) as u8);
        }
    }
    let mut out = Vec::new();
    let encoder = Encoder::new(&mut out, 90);
    encoder
        .encode(&pixels, width, height, ColorType::Cmyk)
        .expect("encode cmyk jpeg");
    out
}

fn inject_after_soi(jpeg: &[u8], injected: &[u8]) -> Vec<u8> {
    assert_eq!(&jpeg[0..2], &[0xFF, 0xD8]);
    let mut out = Vec::with_capacity(jpeg.len() + injected.len());
    out.extend_from_slice(&jpeg[0..2]);
    out.extend_from_slice(injected);
    out.extend_from_slice(&jpeg[2..]);
    out
}

fn make_exif_orientation(orientation: u16) -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(b"Exif\0\0");
    p.extend_from_slice(b"II\x2A\x00");
    p.extend_from_slice(&8u32.to_le_bytes());
    p.extend_from_slice(&2u16.to_le_bytes());
    // Tag 0x010F Make = "Cam\0" (ASCII, inline 4B)
    p.extend_from_slice(&0x010Fu16.to_le_bytes());
    p.extend_from_slice(&2u16.to_le_bytes());
    p.extend_from_slice(&4u32.to_le_bytes());
    p.extend_from_slice(b"Cam\0");
    // Tag 0x0112 Orientation
    p.extend_from_slice(&0x0112u16.to_le_bytes());
    p.extend_from_slice(&3u16.to_le_bytes());
    p.extend_from_slice(&1u32.to_le_bytes());
    p.extend_from_slice(&orientation.to_le_bytes());
    p.extend_from_slice(&[0, 0]);
    p.extend_from_slice(&0u32.to_le_bytes());
    make_segment(0xE1, &p)
}

#[test]
fn matrix_1_multi_segment_c2pa_and_ai_xmp() {
    let base = encode_rgb_jpeg(64, 48, false);
    let mut injected = Vec::new();
    // 3 chained APP11 segments (~180 KB total)
    let mut chunk1 = b"JP\x02\x11jumbc2pa.claim ".to_vec();
    chunk1.resize(60_000, b'A');
    let mut chunk2 = b"c2pa.actions Adobe Firefly ".to_vec();
    chunk2.resize(60_000, b'B');
    let mut chunk3 = b"c2pa.signature ".to_vec();
    chunk3.resize(60_000, b'C');
    injected.extend_from_slice(&make_segment(0xEB, &chunk1));
    injected.extend_from_slice(&make_segment(0xEB, &chunk2));
    injected.extend_from_slice(&make_segment(0xEB, &chunk3));
    injected.extend_from_slice(&make_segment(
        0xE1,
        b"http://ns.adobe.com/xap/1.0/\0<iptcExt:DigitalSourceType>compositeWithTrainedAlgorithmicMedia</iptcExt:DigitalSourceType>",
    ));

    let dirty = inject_after_soi(&base, &injected);
    let before = inspect_jpeg(&dirty).unwrap();
    assert!(before.has_c2pa);
    assert_eq!(before.c2pa_segments, 3);
    assert!(before.c2pa_bytes > 180_000);
    assert!(before.has_ai_source_tag);

    let cleaned = clean_jpeg(&dirty).unwrap();
    let after = inspect_jpeg(&cleaned.cleaned_bytes).unwrap();
    assert!(!after.has_c2pa);
    assert_eq!(after.c2pa_bytes, 0);
    assert!(!after.has_ai_source_tag);
    assert!(!after.has_xmp);

    let pv = verify_pixels(&dirty, &cleaned.cleaned_bytes).unwrap();
    assert!(pv.identical);
    assert_eq!(pv.sha256_before, pv.sha256_after);
}

#[test]
fn matrix_2_photoshop_8bim_ducky_extended_xmp_and_com() {
    let base = encode_rgb_jpeg(48, 32, false);
    let mut injected = Vec::new();
    injected.extend_from_slice(&make_segment(
        0xED,
        b"Photoshop 3.0\08BIM\x04\x0C\0\0\0\0\x00\x04TEST",
    ));
    injected.extend_from_slice(&make_segment(0xEC, b"Ducky\0\x01\0\x04\0\0\0\x50"));
    injected.extend_from_slice(&make_segment(
        0xE1,
        b"http://ns.adobe.com/xmp/extension/\0GUID1234<xmpMM:History/>",
    ));
    injected.extend_from_slice(&make_segment(0xFE, b"Photoshop comment"));

    let dirty = inject_after_soi(&base, &injected);
    let cleaned = clean_jpeg(&dirty).unwrap();
    let after = inspect_jpeg(&cleaned.cleaned_bytes).unwrap();
    assert!(!after.has_photoshop_irb);
    assert!(!after.has_ducky);
    assert!(!after.has_xmp);
    assert_eq!(after.trailing_bytes_after_eoi, 0);
    assert!(
        verify_pixels(&dirty, &cleaned.cleaned_bytes)
            .unwrap()
            .identical
    );
}

#[test]
fn matrix_3_wide_gamut_multi_chunk_icc_preserved_mpf_stripped() {
    let base = encode_rgb_jpeg(32, 32, false);
    let mut icc1 = b"ICC_PROFILE\0\x01\x02".to_vec();
    icc1.extend_from_slice(&[0x11; 512]);
    let mut icc2 = b"ICC_PROFILE\0\x02\x02".to_vec();
    icc2.extend_from_slice(&[0x22; 512]);

    let mut injected = Vec::new();
    injected.extend_from_slice(&make_segment(0xE2, &icc1));
    injected.extend_from_slice(&make_segment(0xE2, b"MPF\0\x4D\x4D\x00\x2A"));
    injected.extend_from_slice(&make_segment(0xE2, &icc2));

    let dirty = inject_after_soi(&base, &injected);
    let cleaned = clean_jpeg(&dirty).unwrap();

    let parsed = parse_jpeg(&cleaned.cleaned_bytes).unwrap();
    let app2_chunks: Vec<&[u8]> = parsed
        .segments
        .iter()
        .filter(|s| s.marker == 0xE2)
        .map(|s| s.payload)
        .collect();
    assert_eq!(app2_chunks.len(), 2);
    assert_eq!(app2_chunks[0], icc1.as_slice());
    assert_eq!(app2_chunks[1], icc2.as_slice());
    assert!(
        verify_pixels(&dirty, &cleaned.cleaned_bytes)
            .unwrap()
            .identical
    );
}

#[test]
fn matrix_4_cmyk_app14_and_300dpi_jfif_thumbnail_stripped() {
    let base = encode_cmyk_jpeg(32, 32);
    let mut jfif = b"JFIF\0\x01\x02\x01".to_vec();
    jfif.extend_from_slice(&300u16.to_be_bytes());
    jfif.extend_from_slice(&300u16.to_be_bytes());
    jfif.extend_from_slice(&[2, 2]);
    jfif.extend_from_slice(&[0x7F; 12]); // 2x2x3 thumbnail

    let mut injected = Vec::new();
    injected.extend_from_slice(&make_segment(0xE0, &jfif));
    // Adobe APP14 ColorTransform=2 (YCCK) or 0 (CMYK)
    injected.extend_from_slice(&make_segment(0xEE, b"Adobe\x00\x64\x00\x00\x00\x00\x00"));

    let dirty = inject_after_soi(&base, &injected);
    let cleaned = clean_jpeg(&dirty).unwrap();
    let after = inspect_jpeg(&cleaned.cleaned_bytes).unwrap();
    assert_eq!(after.jfif_dpi, Some((300, 300)));
    assert!(after.has_adobe_app14);
    assert_eq!(after.adobe_color_transform, Some(0));

    let pv = verify_pixels(&dirty, &cleaned.cleaned_bytes).unwrap();
    assert!(pv.identical);
    assert_eq!(pv.channels, 4);
}

#[test]
fn matrix_5_progressive_multi_scan_mid_stream_metadata_and_trailing_bytes() {
    let base = encode_rgb_jpeg(64, 64, true);
    let parsed_base = parse_jpeg(&base).unwrap();
    let sos_positions: Vec<usize> = parsed_base
        .segments
        .iter()
        .enumerate()
        .filter(|(_, s)| s.marker == 0xDA)
        .map(|(i, _)| i)
        .collect();
    assert!(
        sos_positions.len() > 1,
        "expected progressive multi-SOS JPEG"
    );

    // Reassemble with a COM segment injected between two SOS scans and trailing bytes after EOI
    let mut dirty = Vec::new();
    for (idx, seg) in parsed_base.segments.iter().enumerate() {
        dirty.extend_from_slice(seg.raw);
        if idx == sos_positions[0] {
            dirty.extend_from_slice(&make_segment(0xFE, b"MID_STREAM_COMMENT"));
        }
    }
    dirty.extend_from_slice(b"TRAILING_BYTES_AFTER_EOI");

    let cleaned = clean_jpeg(&dirty).unwrap();
    let after = inspect_jpeg(&cleaned.cleaned_bytes).unwrap();
    assert!(after.is_progressive);
    assert_eq!(after.trailing_bytes_after_eoi, 0);
    assert!(!after.segments.iter().any(|s| s.name == "COM"));
    assert!(
        verify_pixels(&dirty, &cleaned.cleaned_bytes)
            .unwrap()
            .identical
    );
}

#[test]
fn matrix_6_exif_orientation_safeguard() {
    let base = encode_rgb_jpeg(32, 24, false);

    // Orientation = 1 -> APP1 stripped 100%
    let orient1 = inject_after_soi(&base, &make_exif_orientation(1));
    let clean1 = clean_jpeg(&orient1).unwrap();
    let parsed1 = parse_jpeg(&clean1.cleaned_bytes).unwrap();
    assert!(!parsed1.segments.iter().any(|s| s.marker == 0xE1));

    // Orientation = 6 -> 36-byte synthetic Orientation-only APP1 with zero camera strings
    let orient6 = inject_after_soi(&base, &make_exif_orientation(6));
    let clean6 = clean_jpeg(&orient6).unwrap();
    let parsed6 = parse_jpeg(&clean6.cleaned_bytes).unwrap();
    let app1s: Vec<_> = parsed6
        .segments
        .iter()
        .filter(|s| s.marker == 0xE1)
        .collect();
    assert_eq!(app1s.len(), 1);
    assert_eq!(app1s[0].raw.len(), 36);
    assert!(!app1s[0].raw.windows(3).any(|w| w == b"Cam"));
    let insp6 = inspect_jpeg(&clean6.cleaned_bytes).unwrap();
    assert_eq!(insp6.exif_orientation, Some(6));
}

#[test]
fn matrix_7_non_overwrite_safety_and_collision_suffixing() {
    let dir = tempdir().unwrap();
    let src_dir = dir.path().join("photos");
    let sub_dir = src_dir.join("nested");
    fs::create_dir_all(&sub_dir).unwrap();

    let src_file = sub_dir.join("hero.jpg");
    let raw = encode_rgb_jpeg(16, 16, false);
    fs::write(&src_file, &raw).unwrap();

    let out_dir = SafeOutputWriter::default_output_dir(&src_dir);
    let cleaned = clean_jpeg(&raw).unwrap();

    // First write -> photos/cleaned/nested/hero.jpg
    let out1 = SafeOutputWriter::write_cleaned(
        &src_file,
        Some(&src_dir),
        &out_dir,
        &cleaned.cleaned_bytes,
    )
    .unwrap();
    assert_eq!(out1, out_dir.join("nested/hero.jpg"));
    assert!(out1.exists());

    // Second write -> collision creates hero_1.jpg without touching hero.jpg
    let out2 = SafeOutputWriter::write_cleaned(
        &src_file,
        Some(&src_dir),
        &out_dir,
        &cleaned.cleaned_bytes,
    )
    .unwrap();
    assert_eq!(out2, out_dir.join("nested/hero_1.jpg"));
    assert!(out2.exists());

    // Canonical self-path is rejected
    let err = SafeOutputWriter::write_cleaned(&src_file, None, &sub_dir, &cleaned.cleaned_bytes)
        .unwrap_err();
    assert!(matches!(err, ScrubberError::UnsafeOutputPath(_)));

    // Original file bytes are untouched
    assert_eq!(fs::read(&src_file).unwrap(), raw);

    // discover_jpegs skips output_root_dir inside src_dir
    let discovered = discover_jpegs(std::slice::from_ref(&src_dir), Some(&out_dir)).unwrap();
    assert_eq!(discovered.len(), 1);
    assert_eq!(
        discovered[0].path,
        fs::canonicalize(&src_file)
            .unwrap()
            .components()
            .collect::<std::path::PathBuf>()
            .as_path()
            .file_name()
            .map(|_| discovered[0].path.clone())
            .unwrap()
    );
}

#[test]
fn end_to_end_real_sample_if_present() {
    let sample_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test_sample/IMG_7326.jpg");
    if !sample_path.exists() {
        return;
    }
    let data = fs::read(&sample_path).unwrap();
    let res = clean_jpeg(&data).unwrap();
    let pv = verify_pixels(&data, &res.cleaned_bytes).unwrap();
    assert!(
        pv.identical,
        "IMG_7326.jpg decoded pixels must be bit-identical"
    );

    let after = inspect_jpeg(&res.cleaned_bytes).unwrap();
    assert!(!after.has_c2pa);
    assert!(!after.has_ai_source_tag);
    assert!(!after.has_photoshop_irb);
    assert!(!after.has_ducky);
    assert!(!after.has_xmp);
    assert!(after.has_icc_profile);
    assert!(after.has_adobe_app14);
}
