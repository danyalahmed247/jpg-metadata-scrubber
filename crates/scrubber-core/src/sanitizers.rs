/// Sanitizes an `APP0` (`0xFFE0`) payload.
///
/// If the payload is a valid `JFIF\0` header (at least 14 payload bytes, `Lp >= 16`),
/// returns a clean 16-byte `APP0` segment (`18` bytes total including `0xFF 0xE0`)
/// preserving `version`, `units`, `Xdensity`, and `Ydensity`, with `0x0` thumbnail.
/// Drops `JFXX\0` and any non-JFIF `APP0` payloads.
pub fn sanitize_app0(payload: &[u8]) -> Option<Vec<u8>> {
    if payload.len() < 14 || !payload.starts_with(b"JFIF\0") {
        return None;
    }

    let mut out = Vec::with_capacity(18);
    out.extend_from_slice(&[0xFF, 0xE0, 0x00, 0x10]); // Marker + Lp = 16
    out.extend_from_slice(b"JFIF\0");
    out.push(payload[5]); // version major
    out.push(payload[6]); // version minor
    out.push(payload[7]); // units
    out.push(payload[8]); // Xdensity hi
    out.push(payload[9]); // Xdensity lo
    out.push(payload[10]); // Ydensity hi
    out.push(payload[11]); // Ydensity lo
    out.push(0); // Xthumbnail = 0
    out.push(0); // Ythumbnail = 0
    Some(out)
}

/// Extracts EXIF `Orientation` (`0x0112`, type `SHORT`, count `1`) from an `APP1` `Exif\0\0` payload.
///
/// Supports both little-endian (`II\x2A\x00`) and big-endian (`MM\x00\x2A`) TIFF headers.
/// Returns `Some(1..=8)` if a valid Orientation tag is found in IFD0, or `None` otherwise.
pub fn extract_exif_orientation(payload: &[u8]) -> Option<u16> {
    if payload.len() < 6 + 8 || !payload.starts_with(b"Exif\0\0") {
        return None;
    }

    let tiff = &payload[6..];
    let little_endian = match &tiff[0..4] {
        b"II\x2A\x00" => true,
        b"MM\x00\x2A" => false,
        _ => return None,
    };

    let read_u16 = |off: usize| -> Option<u16> {
        let bytes: [u8; 2] = tiff.get(off..off + 2)?.try_into().ok()?;
        Some(if little_endian {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        })
    };

    let read_u32 = |off: usize| -> Option<u32> {
        let bytes: [u8; 4] = tiff.get(off..off + 4)?.try_into().ok()?;
        Some(if little_endian {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    };

    let ifd0_offset = usize::try_from(read_u32(4)?).ok()?;
    if ifd0_offset < 8 {
        return None;
    }

    let entry_count = usize::from(read_u16(ifd0_offset)?);
    let entries_start = ifd0_offset.checked_add(2)?;

    for i in 0..entry_count {
        let entry_off = entries_start.checked_add(i.checked_mul(12)?)?;
        if entry_off.checked_add(12)? > tiff.len() {
            break;
        }
        let tag = read_u16(entry_off)?;
        let field_type = read_u16(entry_off + 2)?;
        let count = read_u32(entry_off + 4)?;

        // Tag 0x0112 (Orientation), Type 3 (SHORT), Count 1
        if tag == 0x0112 && field_type == 3 && count == 1 {
            let val = read_u16(entry_off + 8)?;
            if (1..=8).contains(&val) {
                return Some(val);
            }
            return None;
        }
    }

    None
}

/// Builds a minimal, deterministic big-endian `APP1` EXIF segment containing only `Orientation`.
///
/// Total segment size: `36` bytes (`0xFFE1` + `Lp = 34` + `Exif\0\0` + 8-byte TIFF header + 18-byte IFD0).
/// Should only be called for non-upright orientations (`2..=8`).
pub fn build_orientation_app1(orientation: u16) -> Vec<u8> {
    let mut out = Vec::with_capacity(36);
    out.extend_from_slice(&[0xFF, 0xE1, 0x00, 0x22]); // APP1, Lp = 34
    out.extend_from_slice(b"Exif\0\0"); // 6 bytes
                                        // Big-endian TIFF header (8 bytes)
    out.extend_from_slice(b"MM\x00\x2A");
    out.extend_from_slice(&8u32.to_be_bytes());
    // IFD0: 1 entry (2 bytes)
    out.extend_from_slice(&1u16.to_be_bytes());
    // Tag 0x0112 (Orientation), Type 3 (SHORT), Count 1, Value left-aligned in 4 bytes (12 bytes)
    out.extend_from_slice(&0x0112u16.to_be_bytes());
    out.extend_from_slice(&3u16.to_be_bytes());
    out.extend_from_slice(&1u32.to_be_bytes());
    out.extend_from_slice(&orientation.to_be_bytes());
    out.extend_from_slice(&[0x00, 0x00]);
    // Next IFD offset = 0 (4 bytes)
    out.extend_from_slice(&0u32.to_be_bytes());
    out
}

/// Returns `true` if an `APP2` (`0xFFE2`) payload is a valid `ICC_PROFILE\0` chunk.
pub fn is_valid_icc_profile(payload: &[u8]) -> bool {
    if payload.len() < 14 || !payload.starts_with(b"ICC_PROFILE\0") {
        return false;
    }
    let chunk_no = payload[12];
    let total_chunks = payload[13];
    chunk_no >= 1 && total_chunks >= chunk_no
}

/// Sanitizes an `APP14` (`0xFFEE`) `"Adobe"` color transform segment.
///
/// If valid (`b"Adobe"` prefix, payload `>= 12` bytes, `ColorTransform` in `{0, 1, 2}`),
/// returns an exact 14-byte `APP14` segment (`16` bytes total including `0xFF 0xEE`).
pub fn sanitize_app14(payload: &[u8]) -> Option<Vec<u8>> {
    if payload.len() < 12 || !payload.starts_with(b"Adobe") {
        return None;
    }
    let color_transform = payload[11];
    if !matches!(color_transform, 0..=2) {
        return None;
    }

    let mut out = Vec::with_capacity(16);
    out.extend_from_slice(&[0xFF, 0xEE, 0x00, 0x0E]); // Marker + Lp = 14
    out.extend_from_slice(&payload[0..12]); // "Adobe" (5B) + version (2B) + flags0 (2B) + flags1 (2B) + transform (1B)
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app0_sanitizer_keeps_dpi_and_strips_thumbnail() {
        // JFIF 1.02, units=1 (DPI), 300x300, 2x2 RGB thumbnail (12 extra bytes)
        let mut payload = Vec::new();
        payload.extend_from_slice(b"JFIF\0");
        payload.extend_from_slice(&[1, 2, 1]);
        payload.extend_from_slice(&300u16.to_be_bytes());
        payload.extend_from_slice(&300u16.to_be_bytes());
        payload.extend_from_slice(&[2, 2]);
        payload.extend_from_slice(&[0xAA; 12]);

        let sanitized = sanitize_app0(&payload).expect("valid JFIF should sanitize");
        assert_eq!(sanitized.len(), 18); // 2B marker + 16B Lp
        assert_eq!(&sanitized[0..4], &[0xFF, 0xE0, 0x00, 0x10]);
        assert_eq!(&sanitized[4..9], b"JFIF\0");
        assert_eq!(&sanitized[9..12], &[1, 2, 1]);
        assert_eq!(&sanitized[12..16], &[0x01, 0x2C, 0x01, 0x2C]); // 300x300
        assert_eq!(&sanitized[16..18], &[0, 0]); // 0x0 thumbnail

        assert!(sanitize_app0(b"JFXX\0\x10\x00").is_none());
    }

    #[test]
    fn exif_orientation_extracts_both_endiannesses_and_rebuilds() {
        // Little-endian TIFF with Orientation = 6
        let mut le = Vec::new();
        le.extend_from_slice(b"Exif\0\0");
        le.extend_from_slice(b"II\x2A\x00");
        le.extend_from_slice(&8u32.to_le_bytes());
        le.extend_from_slice(&1u16.to_le_bytes());
        le.extend_from_slice(&0x0112u16.to_le_bytes());
        le.extend_from_slice(&3u16.to_le_bytes());
        le.extend_from_slice(&1u32.to_le_bytes());
        le.extend_from_slice(&6u16.to_le_bytes());
        le.extend_from_slice(&[0, 0]);
        le.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(extract_exif_orientation(&le), Some(6));

        // Big-endian TIFF with Orientation = 8
        let be = build_orientation_app1(8);
        assert_eq!(be.len(), 36);
        assert_eq!(&be[0..4], &[0xFF, 0xE1, 0x00, 0x22]);
        assert_eq!(extract_exif_orientation(&be[4..]), Some(8));
    }

    #[test]
    fn icc_and_app14_filters_work() {
        let mut icc = b"ICC_PROFILE\0\x01\x02".to_vec();
        icc.extend_from_slice(&[0x11, 0x22, 0x33]);
        assert!(is_valid_icc_profile(&icc));
        assert!(!is_valid_icc_profile(
            b"MPF\0\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00"
        ));
        assert!(!is_valid_icc_profile(b"ICC_PROFILE\0\x02\x01\x00")); // chunk_no > total

        let mut adobe = b"Adobe".to_vec();
        adobe.extend_from_slice(&100u16.to_be_bytes());
        adobe.extend_from_slice(&[0, 0, 0, 0, 2]); // ColorTransform = 2 (YCCK)
        adobe.extend_from_slice(&[0xFF, 0xFF]); // trailing junk
        let sanitized = sanitize_app14(&adobe).expect("valid Adobe APP14");
        assert_eq!(sanitized.len(), 16);
        assert_eq!(&sanitized[0..4], &[0xFF, 0xEE, 0x00, 0x0E]);
        assert_eq!(sanitized[15], 2);

        let mut bad_adobe = adobe.clone();
        bad_adobe[11] = 9;
        assert!(sanitize_app14(&bad_adobe).is_none());
    }
}
