use std::fs;
use std::process::Command;

use jpeg_encoder::{ColorType, Encoder};
use scrubber_core::inspect_jpeg;
use tempfile::TempDir;

fn cli_bin() -> &'static str {
    env!("CARGO_BIN_EXE_jpg-scrubber-cli")
}

fn make_base_jpeg(width: u16, height: u16) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for y in 0..height {
        for x in 0..width {
            rgb.push(((x * 13 + y * 5) % 256) as u8);
            rgb.push(((x * 7 + y * 17) % 256) as u8);
            rgb.push(((x * 3 + y * 23) % 256) as u8);
        }
    }
    let mut out = Vec::new();
    let encoder = Encoder::new(&mut out, 90);
    encoder
        .encode(&rgb, width, height, ColorType::Rgb)
        .expect("encode base jpeg");
    out
}

fn build_segment(marker: u8, payload: &[u8]) -> Vec<u8> {
    let len = (payload.len() + 2) as u16;
    let mut seg = Vec::with_capacity(2 + 2 + payload.len());
    seg.push(0xFF);
    seg.push(marker);
    seg.extend_from_slice(&len.to_be_bytes());
    seg.extend_from_slice(payload);
    seg
}

fn inject_segments(base_jpeg: &[u8], segments: &[Vec<u8>], trailing: &[u8]) -> Vec<u8> {
    assert!(base_jpeg.starts_with(&[0xFF, 0xD8]));
    let mut out = Vec::with_capacity(base_jpeg.len() + 4096);
    out.extend_from_slice(&[0xFF, 0xD8]);
    for seg in segments {
        out.extend_from_slice(seg);
    }
    out.extend_from_slice(&base_jpeg[2..]);
    out.extend_from_slice(trailing);
    out
}

fn make_synthetic_c2pa_photoshop_jpeg() -> Vec<u8> {
    let base = make_base_jpeg(32, 24);

    let mut c2pa_payload = b"JP\x00\x00jumbc2pa\x00c2pa.actions\x00Adobe Firefly".to_vec();
    c2pa_payload.resize(2048, 0xAA);
    let app11 = build_segment(0xEB, &c2pa_payload);

    let mut xmp_payload = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
    xmp_payload.extend_from_slice(
        br#"<x:xmpmeta><rdf:RDF><rdf:Description iptcExt:DigitalSourceType="http://cv.iptc.org/newscodes/digitalsourcetype/trainedAlgorithmicMedia"/></rdf:RDF></x:xmpmeta>"#,
    );
    let app1_xmp = build_segment(0xE1, &xmp_payload);

    let mut irb_payload = b"Photoshop 3.0\0".to_vec();
    irb_payload.extend_from_slice(b"8BIM\x04\x04\x00\x00\x00\x00\x00\x00");
    let app13 = build_segment(0xED, &irb_payload);

    let ducky = build_segment(0xEC, b"Ducky\x00\x01\x00\x04\x00\x00\x00\x50");

    let mut icc_payload = b"ICC_PROFILE\0".to_vec();
    icc_payload.push(1);
    icc_payload.push(1);
    icc_payload.extend_from_slice(b"FAKE_DISPLAY_P3_PROFILE_DATA");
    let app2_icc = build_segment(0xE2, &icc_payload);

    inject_segments(
        &base,
        &[app11, app1_xmp, app13, ducky, app2_icc],
        b"TRAILING",
    )
}

#[test]
fn cli_inspect_reports_c2pa_ai_and_icc_in_json_and_text() {
    let tmp = TempDir::new().unwrap();
    let img_path = tmp.path().join("sample.jpg");
    fs::write(&img_path, make_synthetic_c2pa_photoshop_jpeg()).unwrap();

    let json_out = Command::new(cli_bin())
        .args(["inspect", "--json"])
        .arg(&img_path)
        .output()
        .expect("run inspect --json");
    assert!(
        json_out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&json_out.stderr)
    );

    let parsed: serde_json::Value =
        serde_json::from_slice(&json_out.stdout).expect("valid json output");
    assert_eq!(parsed["total_files"], 1);
    assert_eq!(parsed["succeeded"], 1);
    assert_eq!(parsed["failed"], 0);
    let report = &parsed["files"][0]["report"];
    assert_eq!(report["has_c2pa"], true);
    assert_eq!(report["has_ai_source_tag"], true);
    assert_eq!(report["has_photoshop_irb"], true);
    assert_eq!(report["has_ducky"], true);
    assert_eq!(report["has_icc_profile"], true);
    assert_eq!(report["trailing_bytes_after_eoi"], 8);

    let text_out = Command::new(cli_bin())
        .arg("inspect")
        .arg(&img_path)
        .output()
        .expect("run inspect text");
    assert!(text_out.status.success());
    let stdout = String::from_utf8_lossy(&text_out.stdout);
    assert!(stdout.contains("C2PA (APP11 JUMBF): YES"));
    assert!(stdout.contains("AI DigitalSourceType: YES"));
    assert!(stdout.contains("Preserved ICC Profile: YES"));
}

#[test]
fn cli_clean_verify_pixels_and_preserves_directory_tree() {
    let tmp = TempDir::new().unwrap();
    let input_root = tmp.path().join("inputs");
    let nested = input_root.join("sub");
    fs::create_dir_all(&nested).unwrap();

    let img1 = input_root.join("one.jpg");
    let img2 = nested.join("two.jpeg");
    let orig_bytes = make_synthetic_c2pa_photoshop_jpeg();
    fs::write(&img1, &orig_bytes).unwrap();
    fs::write(&img2, &orig_bytes).unwrap();

    let out_dir = tmp.path().join("cleaned_out");

    let out = Command::new(cli_bin())
        .arg("clean")
        .arg(&input_root)
        .arg("--out-dir")
        .arg(&out_dir)
        .arg("--verify-pixels")
        .arg("--json")
        .output()
        .expect("run clean");

    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let parsed: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid json");
    assert_eq!(parsed["total_files"], 2);
    assert_eq!(parsed["succeeded"], 2);
    assert_eq!(parsed["failed"], 0);
    assert_eq!(parsed["verify_pixels"], true);
    for file in parsed["files"].as_array().unwrap() {
        assert_eq!(file["success"], true);
        assert_eq!(file["pixel_verification"]["identical"], true);
    }

    let cleaned1 = out_dir.join("one.jpg");
    let cleaned2 = out_dir.join("sub").join("two.jpeg");
    assert!(cleaned1.exists());
    assert!(cleaned2.exists());

    let reinspected = inspect_jpeg(&fs::read(&cleaned1).unwrap()).unwrap();
    assert!(!reinspected.has_c2pa);
    assert!(!reinspected.has_ai_source_tag);
    assert!(!reinspected.has_photoshop_irb);
    assert!(!reinspected.has_ducky);
    assert!(!reinspected.has_xmp);
    assert!(reinspected.has_icc_profile);
    assert_eq!(reinspected.trailing_bytes_after_eoi, 0);

    // Originals remain untouched
    assert_eq!(fs::read(&img1).unwrap(), orig_bytes);
    assert_eq!(fs::read(&img2).unwrap(), orig_bytes);
}

#[test]
fn cli_clean_defaults_to_cleaned_subdir_and_skips_it_on_rerun() {
    let tmp = TempDir::new().unwrap();
    let img = tmp.path().join("photo.jpg");
    fs::write(&img, make_synthetic_c2pa_photoshop_jpeg()).unwrap();

    let first = Command::new(cli_bin())
        .arg("clean")
        .arg(tmp.path())
        .arg("--verify-pixels")
        .output()
        .expect("run default clean");
    assert!(first.status.success());

    let default_cleaned = tmp.path().join("cleaned").join("photo.jpg");
    assert!(default_cleaned.exists());

    // Running again on tmp.path() should skip tmp.path()/cleaned and create photo_1.jpg
    let second = Command::new(cli_bin())
        .args(["clean", "--json"])
        .arg(tmp.path())
        .output()
        .expect("run second clean");
    assert!(second.status.success());
    let parsed: serde_json::Value = serde_json::from_slice(&second.stdout).unwrap();
    assert_eq!(parsed["total_files"], 1);
    assert!(tmp.path().join("cleaned").join("photo_1.jpg").exists());
}

#[test]
fn cli_clean_exits_nonzero_on_corrupt_jpeg() {
    let tmp = TempDir::new().unwrap();
    let bad_img = tmp.path().join("not_a_jpeg.jpg");
    fs::write(&bad_img, b"PNG_NOT_A_JPEG").unwrap();

    let out = Command::new(cli_bin())
        .args(["clean", "--out-dir"])
        .arg(tmp.path().join("out"))
        .arg(&bad_img)
        .output()
        .expect("run clean on corrupt jpeg");

    assert!(!out.status.success());
}
