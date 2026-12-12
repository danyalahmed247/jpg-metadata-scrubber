# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.0.0] - 2026-12-12

### Added
- **`scrubber-core`:** Pure safe Rust (`#![forbid(unsafe_code)]`) ITU-T T.81 JPEG binary marker parser, metadata/C2PA/AI-tag inspector, lossless sanitizer, and SHA-256 raw pixel verifier (`MSE = 0`).
  - Strips `APP11` (C2PA/JUMBF), `APP1` (EXIF/XMP/ExtendedXMP/IPTC AI tags, preserving only a synthetic 36-byte Orientation-only `APP1` when `Orientation` is `2..=8`), `APP13` (`8BIM`), `APP12` (`Ducky`), `APP2` non-ICC (`MPF`/`FPXR`), `APP0` `JFXX` & thumbnails, `APP3`–`APP10`, `APP15`, `COM`, and post-`EOI` trailing bytes.
  - Preserves `APP2` `ICC_PROFILE\0` color profiles, sanitized 14-byte `APP14` `Adobe` color transform headers, sanitized 16-byte `APP0` `JFIF\0` DPI headers, and all DCT scan data untouched.
- **`scrubber-cli`:** Non-destructive batch CLI (`--inspect`, `--verify-pixels`, `--out-dir`, recursive directory traversal, collision-safe `_1`/`_2` output naming).
- **`scrubber-gui`:** Portable Windows x86_64 GUI (`eframe`/`egui`) with drag-and-drop queue, binary segment inspector drawer, non-destructive output folder controls, and SHA-256 pixel verification toggle.
- **`scripts/build_windows.sh`:** Cross-compilation and verification script producing standalone Windows `.exe` binaries and `SHA256SUMS.txt` in `dist/`.
