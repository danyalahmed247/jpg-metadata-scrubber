# JPG Scrubber — Multi-Platform JPEG Metadata & C2PA Scrubber

[![CI](https://github.com/danyalahmed247/jpg-metadata-scrubber/actions/workflows/ci.yml/badge.svg)](https://github.com/danyalahmed247/jpg-metadata-scrubber/actions/workflows/ci.yml)
[![Latest Release](https://img.shields.io/github/v/release/danyalahmed247/jpg-metadata-scrubber?include_prereleases&label=release)](https://github.com/danyalahmed247/jpg-metadata-scrubber/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A fast, offline, privacy-first utility for **Windows 10/11**, **Linux (CLI)**, and **Android phones (`app.jpgscrubber`)** that **losslessly removes metadata—including C2PA Content Credentials ("AI watermarks" / provenance manifests), Adobe Photoshop editing history, IPTC AI source tags, EXIF, XMP, comments, and embedded preview thumbnails—from JPEG (`.jpg` / `.jpeg`) files**.

Download prebuilt binaries and signed Android APKs from the **[GitHub Releases](https://github.com/danyalahmed247/jpg-metadata-scrubber/releases)** page.

---

## Quick Start

### Windows 10 / 11 Portable GUI (`jpg-scrubber.exe`)
No installer or external runtime DLLs are required.
1. Download `jpg-scrubber-v<VER>-windows-x86_64.exe` (or build locally to `dist/jpg-scrubber.exe`).
2. Double-click `jpg-scrubber.exe` (or drag JPEGs/folders directly onto the executable).
3. Drag & drop `.jpg` / `.jpeg` files or folders into the window (or click **Add JPEGs...** / **Add Folder...**).
4. Review detected metadata badges (`C2PA`, `AI Tag`, `Photoshop 8BIM`, `Ducky`, `EXIF/XMP`) and click any row to open the **Metadata Inspector** side panel.
5. Click **Clean All to Output Folder** (with **Verify Bit-Exact Pixels (SHA-256)** enabled by default).

### Windows / Linux CLI (`jpg-scrubber-cli`)
```bash
# Inspect C2PA, AI tags, EXIF, ICC profiles, and marker segments without modifying files
jpg-scrubber-cli inspect photo.jpg

# Clean a folder recursively into ./cleaned_out/ and verify bit-exact decoded pixels
jpg-scrubber-cli clean ./photos/ --out-dir ./cleaned_out/ --verify-pixels

# Emit structured JSON output
jpg-scrubber-cli clean photo.jpg --verify-pixels --json
```

### Android Phone App (`app.jpgscrubber`)
Direct release-signed `.apk` builds (no Google Play Store dependency, **100% offline**, **zero `INTERNET` or storage permissions**):
- **`jpg-scrubber-v<VER>-android-arm64-v8a.apk`** — Slim APK recommended for modern 64-bit ARM phones (Android 10+ / API 29+).
- **`jpg-scrubber-v<VER>-android-universal.apk`** — Universal APK bundling `arm64-v8a`, `armeabi-v7a`, and `x86_64`.

#### Sideloading & In-Place Updates (Testers)
1. Download the `.apk` matching your device (`arm64-v8a` for almost all modern phones) from the GitHub Releases page and verify its checksum against `SHA256SUMS.txt` if desired.
2. Open the downloaded `.apk` on your phone. If prompted, allow **Install unknown apps** for your browser or file manager (one-time Android setting).
3. If **Google Play Protect** shows an "unrecognized developer" warning, tap **More details → Install anyway**.
4. **Upgrading:** When a new release (e.g., `v1.1.0-beta.2` or `v1.1.0`) is published, simply download and tap the new `.apk`. Because every release uses the same signing key and a strictly increasing `versionCode`, Android upgrades in place and keeps your preferences.

#### Android Workflows
- **Select Photos** — Uses the system Photo Picker (`PickMultipleVisualMedia`) with zero gallery permissions.
- **Select Files / Select Folder** — Uses the Storage Access Framework (`OpenMultipleDocuments` / `OpenDocumentTree`).
- **Share-Sheet Scrubbing** — Share any JPEG directly from your Gallery or another app to **JPG Scrubber** to inspect, scrub, verify SHA-256 pixels, and either **Share Clean Copy...** or **Save to Pictures/JPGScrubber**.
- **Non-Destructive Outputs** — Cleaned files are saved as brand-new entries in `Pictures/JPGScrubber` (via `MediaStore` `IS_PENDING = 1 → 0`), collision-suffixed new files in a custom SAF folder, or ephemeral cache copies via `FileProvider`. Original photos are never modified.
- **Zero-Network Guarantee** — `AndroidManifest.xml` declares **zero `INTERNET` permission** and **zero broad storage permissions** (`READ_MEDIA_IMAGES`, `READ_EXTERNAL_STORAGE`, `WRITE_EXTERNAL_STORAGE`, `MANAGE_EXTERNAL_STORAGE`).

---

## Non-Destructive Output Guarantee

**Originals are never overwritten.**
- **Desktop:** Input JPEGs are opened strictly read-only (`File::open`). Cleaned files are always written to a separate output folder (default `<input_folder>/cleaned/`) using OS-level `OpenOptions::create_new(true)` with automatic collision suffixing (`photo.jpg` → `photo_1.jpg` → `photo_2.jpg`). When scanning folders recursively, the active output directory is automatically excluded.
- **Android:** Input `Uri`s are opened strictly read-only (`contentResolver.openInputStream(uri)`). Outputs write exclusively to brand-new `MediaStore` entries, collision-suffixed SAF files, or isolated cache files (`cacheDir/shared_cleaned/`).

---

## What Is Removed vs. Preserved (Standard Functional Clean)

The engine (`scrubber-core`) operates strictly at the binary **ITU-T T.81 JPEG marker stream level**. It **never decodes or re-encodes** compressed DCT pixel data.

### Removed Metadata
- **`APP11` (`0xFFEB`)**: All single and multi-segment **C2PA / JUMBF Content Credentials** manifests.
- **`APP1` (`0xFFE1`)**: All **XMP**, **ExtendedXMP**, **IPTC `DigitalSourceType`** AI tags, and **EXIF** metadata (camera, software, GPS, timestamps, IFD1 thumbnail) — *except* a minimal synthetic 36-byte Orientation-only `APP1` when source EXIF `Orientation` is `2..=8`.
- **`APP13` (`0xFFED`)**: **Photoshop `8BIM` Image Resource Blocks**, IPTC-NAA datasets, and embedded IRB thumbnails.
- **`APP12` (`0xFFEC`)**: Photoshop Save-for-Web **`Ducky`** tags.
- **`APP2` (`0xFFE2`) non-ICC**: `MPF`, `FPXR`, and unknown `APP2` payloads.
- **`APP0` (`0xFFE0`) thumbnails & `JFXX`**: Embedded JFIF preview thumbnails and `JFXX` extensions.
- **`APP3`–`APP10`, `APP15`, `COM` (`0xFFFE`), and post-`EOI` bytes**: Vendor metadata blocks, JPEG comments, and any trailing bytes appended after `0xFFD9`.

### Preserved Image Functionality
- **Bit-Exact Pixels**: `DQT`, `DHT`, `DAC`, `DRI`, `SOFn`, and all `SOS` entropy-coded bitstreams (including progressive multi-scan structures) are copied verbatim (`MSE = 0`, identical decoded `SHA-256`).
- **Wide-Gamut & Print Color (`APP2` `ICC_PROFILE\0`)**: Single and multi-chunk ICC profiles (Adobe RGB 1998, Display P3, ProPhoto RGB, CMYK) are kept verbatim.
- **CMYK / YCCK Color Transform (`APP14` `"Adobe"`)**: Sanitized to the exact 14-byte header preserving `ColorTransform` (`0`, `1`, or `2`).
- **Print DPI (`APP0` `JFIF\0`)**: Sanitized to the exact 16-byte header preserving version, units, `Xdensity`, and `Ydensity` with `0×0` thumbnail.
- **Display Orientation**: Upright images (`Orientation = 1` or absent) have `APP1` stripped 100%; rotated camera JPEGs (`Orientation` `2..=8`) retain a minimal synthetic Orientation-only `APP1` with zero camera/software/thumbnail tags.

### Scope Note: Metadata vs. Pixel-Level Watermarks
This tool removes 100% of container/cryptographic metadata (`APP11` C2PA manifests, XMP/IPTC AI tags, Photoshop `8BIM`, EXIF). Imperceptible pixel-domain steganography (e.g., TrustMark/SynthID) or remote cloud perceptual-hash registries cannot be altered without modifying pixel values and re-encoding, which is out of scope by design to preserve zero quality loss.

---

## Developer Build, Signing & Release Guide

### Prerequisites (Ubuntu 24.04 LTS)
- Rust stable toolchain (`rustup`) with targets:
  - `x86_64-pc-windows-gnu` (Windows cross-compile)
  - `aarch64-linux-android`, `armv7-linux-androideabi`, `x86_64-linux-android` (Android NDK)
- MinGW-w64 cross-compiler (`gcc-mingw-w64-x86-64`)
- OpenJDK 21 (`openjdk-21-jdk-headless`)
- Android SDK (`platforms;android-35`, `build-tools;35.0.0`, `ndk;27.*` LTS, `platform-tools`) + `cargo-ndk`

### Local Builds & Checks
```bash
# Version script self-test & workspace consistency check
./scripts/bump_version.sh --self-test
./scripts/bump_version.sh --check

# Rust formatting, clippy & tests
cargo fmt --all -- --check
cargo clippy --workspace --exclude scrubber-gui --all-targets -- -D warnings
cargo clippy -p scrubber-gui --target x86_64-pc-windows-gnu -- -D warnings
cargo test -p scrubber-core -p scrubber-cli -p scrubber-ffi

# Build Windows portable GUI & CLI into dist/
./scripts/build_windows.sh

# Build Android debug APKs (arm64-v8a + universal) with 16 KB ELF & zero-permission audits
./scripts/build_android.sh --debug

# Build Android release APKs (export ANDROID_KEYSTORE_* env vars to sign)
./scripts/build_android.sh --release
```

### Android Release Signing Setup (One-Time)
```bash
# Generate a git-ignored 4096-bit RSA release keystore (10,000-day validity)
./scripts/generate_keystore.sh

# Base64-encode for GitHub Actions secret ANDROID_KEYSTORE_BASE64
base64 -w0 jpgscrubber-release.jks
```
Configure these 4 GitHub Repository Secrets for automated signed releases in `.github/workflows/release.yml`:
- `ANDROID_KEYSTORE_BASE64`
- `ANDROID_KEYSTORE_PASSWORD`
- `ANDROID_KEY_ALIAS`
- `ANDROID_KEY_PASSWORD`

### Cutting a Release
```bash
# 1. Bump Cargo.toml, android/app/build.gradle.kts (versionName + versionCode), and promote CHANGELOG.md
./scripts/bump_version.sh 1.1.0-beta.1 --promote-changelog

# 2. Commit on a branch, open a PR to main, verify ci.yml passes, and merge to main.
# 3. After merging, sync main and push the annotated tag to trigger release.yml:
git checkout main && git pull origin main
git tag -a v1.1.0-beta.1 -m "Release v1.1.0-beta.1"
git push origin main --follow-tags
```

The deterministic Android `versionCode` formula enforced by `scripts/bump_version.sh` is:
`MAJOR * 1_000_000 + MINOR * 10_000 + PATCH * 100 + STAGE`
(`alpha.N` → `01..49`, `beta.N` → `51..79`, `rc.N` → `81..98`, stable → `99`).

---

## Contributing, Security & License

- **Contributing:** See [CONTRIBUTING.md](CONTRIBUTING.md) for local checks and non-negotiable invariants.
- **Security:** Report vulnerabilities privately via [GitHub Security Advisories](SECURITY.md).
- **License:** Licensed under the [MIT License](LICENSE).
