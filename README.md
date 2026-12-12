# Windows JPEG Metadata & C2PA Scrubber

A fast, offline, portable Windows 10/11 desktop application (`jpg-scrubber.exe`) and companion CLI (`jpg-scrubber-cli.exe`) that **losslessly removes metadata—including C2PA Content Credentials ("AI watermarks" / provenance manifests), Adobe Photoshop editing history, IPTC AI source tags, EXIF, XMP, comments, and embedded preview thumbnails—from JPEG (`.jpg` / `.jpeg`) files**.

---

## Quick Start (Windows 10 / 11)

No installer or external runtime DLLs are required.

### Desktop GUI (`dist/jpg-scrubber.exe`)
1. Copy `dist/jpg-scrubber.exe` anywhere on your Windows PC (e.g., Desktop or a Tools folder).
2. Double-click `jpg-scrubber.exe` (or drag JPEGs/folders directly onto `jpg-scrubber.exe`).
3. Drag & drop `.jpg` / `.jpeg` files or folders into the window (or click **Add JPEGs...** / **Add Folder...**).
4. Review detected metadata badges (`C2PA`, `AI Tag`, `Photoshop 8BIM`, `Ducky`, `EXIF/XMP`) and click any row to open the **Metadata Inspector** side panel.
5. Click **Clean All to Output Folder** (with **Verify Bit-Exact Pixels (SHA-256)** enabled by default).

### Command-Line Utility (`dist/jpg-scrubber-cli.exe`)
```powershell
# Inspect C2PA, AI tags, EXIF, ICC profiles, and marker segments without modifying files
.\jpg-scrubber-cli.exe inspect photo.jpg

# Clean a folder recursively into .\cleaned_out\ and verify bit-exact decoded pixels
.\jpg-scrubber-cli.exe clean .\photos\ --out-dir .\cleaned_out\ --verify-pixels

# Emit structured JSON output
.\jpg-scrubber-cli.exe clean photo.jpg --verify-pixels --json
```

---

## Non-Destructive Output Guarantee

**Originals are never overwritten.**
- Input JPEGs are opened strictly read-only (`File::open`).
- Cleaned files are always written to a separate output folder (default `<input_folder>/cleaned/`, or any folder you choose).
- Output files are created using OS-level `OpenOptions::create_new(true)` with automatic collision suffixing (`photo.jpg` → `photo_1.jpg` → `photo_2.jpg`) and canonical source-path checks, ensuring no existing file on disk can ever be overwritten or truncated.
- When scanning folders recursively, the active output directory is automatically excluded.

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

## Developer Build & Verification (Linux → Windows Cross-Compilation)

### Prerequisites (Ubuntu 24.04 LTS)
- Rust stable toolchain (`rustup`) with target `x86_64-pc-windows-gnu`
- MinGW-w64 cross-compiler (`gcc-mingw-w64-x86-64`)

### Run Tests & Rebuild Windows Binaries
```bash
# Run all core and CLI tests natively on Linux
cargo test -p scrubber-core -p scrubber-cli

# Run tests, cross-compile release .exe binaries, and verify PE32+ headers & DLL imports
./scripts/build_windows.sh
```

Output binaries are written to:
- `dist/jpg-scrubber.exe` (Windows GUI)
- `dist/jpg-scrubber-cli.exe` (Windows CLI)
