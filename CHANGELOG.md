# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.1.0-beta.1] - 2026-12-24
### Added
- **Android phone app (`app.jpgscrubber`):** Native Jetpack Compose Material 3 app (Android 10+ / API 29+) producing direct release-signed `arm64-v8a` and `universal` `.apk` builds with **zero `INTERNET` and zero broad storage permissions**.
  - Batch queue UI with dynamic Material 3 theming, metadata badges (`C2PA`, `AI Tag`, `Photoshop 8BIM`, `Ducky`, `EXIF/XMP`), preserved color/DPI pills, and live progress/verification status.
  - Binary JPEG Segment Inspector bottom sheet and Settings/Diagnostics sheet displaying exact version name, `versionCode`, and native engine version with clipboard copy.
  - Instant OS Share-Sheet scrubbing overlay (`ShareScrubActivity`) for one-tap clean & re-share or save to `Pictures/JPGScrubber`.
  - Read-only `Uri` ingestion (Photo Picker, SAF files, recursive SAF folders) and non-destructive outputs (`MediaStore` `IS_PENDING = 1 -> 0`, collision-suffixed SAF writer, ephemeral `FileProvider` share cache).
- **Format-aware UniFFI native bridge (`crates/scrubber-ffi`):** Exports `engine_version`, `detect_media_format`, `inspect_media`, and `clean_media` to Kotlin via UniFFI with 16 KB ELF `LOAD` segment alignment (`-Wl,-z,max-page-size=16384`) for Android 15/16 compatibility.
- **CI/CD & release automation:** Added `scripts/bump_version.sh` (deterministic SemVer ↔ Android `versionCode` sync), `scripts/generate_keystore.sh`, `scripts/build_android.sh` (16 KB ELF alignment, zero-permission `aapt2` audit, `apksigner` verification), Android instrumentation test suite (`ScrubberInstrumentationTest`), and GitHub Actions workflows (`.github/workflows/ci.yml` and `release.yml`).

### Changed
- **Peak memory optimization (`scrubber-core/src/verifier.rs`):** Reduced peak RAM during bit-exact SHA-256 pixel verification by ~50% by hashing and dropping the first decoded buffer before decoding the cleaned output.
- **Documentation (`README.md`):** Updated with multi-platform quick start (Windows GUI, Windows/Linux CLI, Android APK sideloading/upgrade guide), signing setup, and release instructions.

## [1.0.0] - 2026-12-12

### Added
- **`scrubber-core`:** Pure safe Rust (`#![forbid(unsafe_code)]`) ITU-T T.81 JPEG binary marker parser, metadata/C2PA/AI-tag inspector, lossless sanitizer, and SHA-256 raw pixel verifier (`MSE = 0`).
  - Strips `APP11` (C2PA/JUMBF), `APP1` (EXIF/XMP/ExtendedXMP/IPTC AI tags, preserving only a synthetic 36-byte Orientation-only `APP1` when `Orientation` is `2..=8`), `APP13` (`8BIM`), `APP12` (`Ducky`), `APP2` non-ICC (`MPF`/`FPXR`), `APP0` `JFXX` & thumbnails, `APP3`–`APP10`, `APP15`, `COM`, and post-`EOI` trailing bytes.
  - Preserves `APP2` `ICC_PROFILE\0` color profiles, sanitized 14-byte `APP14` `Adobe` color transform headers, sanitized 16-byte `APP0` `JFIF\0` DPI headers, and all DCT scan data untouched.
- **`scrubber-cli`:** Non-destructive batch CLI (`--inspect`, `--verify-pixels`, `--out-dir`, recursive directory traversal, collision-safe `_1`/`_2` output naming).
- **`scrubber-gui`:** Portable Windows x86_64 GUI (`eframe`/`egui`) with drag-and-drop queue, binary segment inspector drawer, non-destructive output folder controls, and SHA-256 pixel verification toggle.
- **`scripts/build_windows.sh`:** Cross-compilation and verification script producing standalone Windows `.exe` binaries and `SHA256SUMS.txt` in `dist/`.
