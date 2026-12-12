use crate::error::{Result, ScrubberError};

/// Classification of a parsed JPEG marker segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentKind {
    /// Standalone marker with no 2-byte length prefix (`SOI`, `EOI`, `TEM`, `RST0`–`RST7`).
    Standalone,
    /// Length-prefixed marker segment (`APPn`, `DQT`, `DHT`, `SOFn`, `COM`, etc.).
    MarkerSegment,
    /// Start of Scan (`0xFFDA`): scan header + entropy-coded bitstream up to the next marker.
    Scan,
}

/// A single parsed segment from an ITU-T T.81 JPEG byte stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JpegSegment<'a> {
    /// The marker code byte `M` in `0xFF M` (e.g., `0xD8` for `SOI`, `0xEB` for `APP11`).
    pub marker: u8,
    /// Byte offset in the input slice where this segment's `0xFF M` begins.
    pub offset: usize,
    /// Structural kind of this segment.
    pub kind: SegmentKind,
    /// Segment payload bytes (excluding `0xFF M` and the 2-byte `Lp` length for `MarkerSegment`;
    /// empty for `Standalone`; scan header + entropy bitstream for `Scan`).
    pub payload: &'a [u8],
    /// Exact raw bytes of the segment starting at `0xFF M` (without leading `0xFF` fill bytes).
    pub raw: &'a [u8],
}

/// A parsed ITU-T T.81 JPEG stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JpegStream<'a> {
    /// Ordered list of segments from `SOI` (`0xFFD8`) through `EOI` (`0xFFD9`).
    pub segments: Vec<JpegSegment<'a>>,
    /// Any trailing bytes present after `EOI` (`0xFFD9`), which are stripped during cleaning.
    pub trailing_bytes: &'a [u8],
}

/// Returns `true` if `marker` is a standalone ITU-T T.81 marker with no length field.
#[inline]
pub const fn is_standalone_marker(marker: u8) -> bool {
    matches!(marker, 0x01 | 0xD0..=0xD9)
}

/// Returns a human-readable ITU-T T.81 marker name for a marker code byte.
pub const fn marker_name(marker: u8) -> &'static str {
    match marker {
        0x01 => "TEM",
        0xC0 => "SOF0",
        0xC1 => "SOF1",
        0xC2 => "SOF2",
        0xC3 => "SOF3",
        0xC4 => "DHT",
        0xC5 => "SOF5",
        0xC6 => "SOF6",
        0xC7 => "SOF7",
        0xC8 => "JPG",
        0xC9 => "SOF9",
        0xCA => "SOF10",
        0xCB => "SOF11",
        0xCC => "DAC",
        0xCD => "SOF13",
        0xCE => "SOF14",
        0xCF => "SOF15",
        0xD0 => "RST0",
        0xD1 => "RST1",
        0xD2 => "RST2",
        0xD3 => "RST3",
        0xD4 => "RST4",
        0xD5 => "RST5",
        0xD6 => "RST6",
        0xD7 => "RST7",
        0xD8 => "SOI",
        0xD9 => "EOI",
        0xDA => "SOS",
        0xDB => "DQT",
        0xDC => "DNL",
        0xDD => "DRI",
        0xDE => "DHP",
        0xDF => "EXP",
        0xE0 => "APP0",
        0xE1 => "APP1",
        0xE2 => "APP2",
        0xE3 => "APP3",
        0xE4 => "APP4",
        0xE5 => "APP5",
        0xE6 => "APP6",
        0xE7 => "APP7",
        0xE8 => "APP8",
        0xE9 => "APP9",
        0xEA => "APP10",
        0xEB => "APP11",
        0xEC => "APP12",
        0xED => "APP13",
        0xEE => "APP14",
        0xEF => "APP15",
        0xFE => "COM",
        _ => "UNKNOWN",
    }
}

/// Parses a JPEG byte slice according to ITU-T T.81 (ISO/IEC 10918-1).
///
/// Handles `0xFF` fill bytes, `0xFF00` byte stuffing inside entropy-coded scans,
/// `RST0`–`RST7` restart markers, multi-scan progressive JPEGs, and records any
/// trailing bytes after `EOI` (`0xFFD9`).
pub fn parse_jpeg(data: &[u8]) -> Result<JpegStream<'_>> {
    if data.len() < 2 || data[0] != 0xFF || data[1] != 0xD8 {
        return Err(ScrubberError::InvalidJpeg(
            "File does not start with JPEG SOI marker (0xFFD8)".into(),
        ));
    }

    let mut segments = Vec::new();
    segments.push(JpegSegment {
        marker: 0xD8,
        offset: 0,
        kind: SegmentKind::Standalone,
        payload: &[],
        raw: &data[0..2],
    });

    let mut pos = 2;

    while pos < data.len() {
        // Every marker begins with one or more 0xFF fill bytes (ITU-T T.81 §B.1.1.2).
        if data[pos] != 0xFF {
            return Err(ScrubberError::InvalidJpeg(format!(
                "Expected 0xFF marker prefix at offset {pos}, found 0x{:02X}",
                data[pos]
            )));
        }

        while pos < data.len() && data[pos] == 0xFF {
            pos += 1;
        }

        if pos >= data.len() {
            return Err(ScrubberError::InvalidJpeg(
                "Unexpected EOF after 0xFF marker prefix".into(),
            ));
        }

        let marker = data[pos];
        if marker == 0x00 {
            return Err(ScrubberError::InvalidJpeg(format!(
                "Invalid stuffed byte 0xFF00 outside entropy scan at offset {}",
                pos - 1
            )));
        }

        let marker_offset = pos - 1;
        pos += 1; // Advance past marker byte.

        if marker == 0xD9 {
            // EOI: end of JPEG image; any remaining bytes are trailing data.
            segments.push(JpegSegment {
                marker,
                offset: marker_offset,
                kind: SegmentKind::Standalone,
                payload: &[],
                raw: &data[marker_offset..pos],
            });
            return Ok(JpegStream {
                segments,
                trailing_bytes: &data[pos..],
            });
        }

        if is_standalone_marker(marker) {
            segments.push(JpegSegment {
                marker,
                offset: marker_offset,
                kind: SegmentKind::Standalone,
                payload: &[],
                raw: &data[marker_offset..pos],
            });
            continue;
        }

        // Length-prefixed marker segment (including SOS header).
        if pos + 2 > data.len() {
            return Err(ScrubberError::TruncatedSegment {
                marker,
                offset: marker_offset,
                expected_len: 2,
                available: data.len() - pos,
            });
        }

        let lp = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        if lp < 2 {
            return Err(ScrubberError::InvalidJpeg(format!(
                "Invalid segment length {lp} (< 2) for marker 0xFF{marker:02X} at offset {marker_offset}"
            )));
        }

        if pos + lp > data.len() {
            return Err(ScrubberError::TruncatedSegment {
                marker,
                offset: marker_offset,
                expected_len: lp,
                available: data.len() - pos,
            });
        }

        if marker == 0xDA {
            // SOS: scan header ends at `pos + lp`, followed by entropy-coded bitstream.
            let scan_data_start = pos + lp;
            let scan_end = find_entropy_scan_end(data, scan_data_start)?;
            segments.push(JpegSegment {
                marker,
                offset: marker_offset,
                kind: SegmentKind::Scan,
                payload: &data[pos..scan_end],
                raw: &data[marker_offset..scan_end],
            });
            pos = scan_end;
        } else {
            let payload_start = pos + 2;
            let segment_end = pos + lp;
            segments.push(JpegSegment {
                marker,
                offset: marker_offset,
                kind: SegmentKind::MarkerSegment,
                payload: &data[payload_start..segment_end],
                raw: &data[marker_offset..segment_end],
            });
            pos = segment_end;
        }
    }

    Err(ScrubberError::InvalidJpeg(
        "Unexpected EOF: missing JPEG EOI marker (0xFFD9)".into(),
    ))
}

/// Scans an entropy-coded bitstream starting at `start` until the next real marker.
///
/// Returns the byte offset of the first `0xFF` byte of the terminating marker so
/// that any `0xFF` fill bytes preceding that marker are not attached to the scan.
fn find_entropy_scan_end(data: &[u8], start: usize) -> Result<usize> {
    let mut i = start;
    while i < data.len() {
        if data[i] != 0xFF {
            i += 1;
            continue;
        }

        let ff_start = i;
        while i < data.len() && data[i] == 0xFF {
            i += 1;
        }

        if i >= data.len() {
            return Err(ScrubberError::InvalidJpeg(
                "Unexpected EOF inside entropy-coded scan before EOI".into(),
            ));
        }

        let next = data[i];
        if next == 0x00 || (0xD0..=0xD7).contains(&next) {
            // 0xFF00 is a byte-stuffed literal 0xFF; 0xFFD0..0xFFD7 are RST0..RST7.
            i += 1;
            continue;
        }

        // Any other 0xFF <M> terminates the entropy scan; rewind to the marker start.
        return Ok(ff_start);
    }

    Err(ScrubberError::InvalidJpeg(
        "Unexpected EOF inside entropy-coded scan: missing EOI (0xFFD9)".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_minimal_jpeg(body: &[u8], trailing: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&[0xFF, 0xD8]); // SOI
        out.extend_from_slice(body);
        out.extend_from_slice(&[0xFF, 0xD9]); // EOI
        out.extend_from_slice(trailing);
        out
    }

    #[test]
    fn rejects_non_jpeg() {
        let err = parse_jpeg(b"PNG\r\n\x1a\n").unwrap_err();
        assert!(matches!(err, ScrubberError::InvalidJpeg(_)));
        assert!(matches!(
            parse_jpeg(&[0xFF]),
            Err(ScrubberError::InvalidJpeg(_))
        ));
    }

    #[test]
    fn parses_fill_bytes_and_standalone_markers() {
        // SOI + fill 0xFFs before APP0 + TEM + fill 0xFFs before EOI + trailing
        let mut data = vec![0xFF, 0xD8];
        data.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xE0, 0x00, 0x04, 0xAA, 0xBB]);
        data.extend_from_slice(&[0xFF, 0x01]); // TEM standalone
        data.extend_from_slice(&[0xFF, 0xFF, 0xD9]); // fill + EOI
        data.extend_from_slice(b"TRAILING");

        let stream = parse_jpeg(&data).expect("should parse valid stream with fill bytes");
        assert_eq!(stream.segments.len(), 4);
        assert_eq!(stream.segments[0].marker, 0xD8);
        assert_eq!(stream.segments[1].marker, 0xE0);
        assert_eq!(stream.segments[1].payload, &[0xAA, 0xBB]);
        assert_eq!(
            stream.segments[1].raw,
            &[0xFF, 0xE0, 0x00, 0x04, 0xAA, 0xBB]
        );
        assert_eq!(stream.segments[2].marker, 0x01);
        assert_eq!(stream.segments[2].kind, SegmentKind::Standalone);
        assert_eq!(stream.segments[3].marker, 0xD9);
        assert_eq!(stream.trailing_bytes, b"TRAILING");
    }

    #[test]
    fn handles_byte_stuffing_and_restart_markers_in_scan() {
        // SOS (Ls = 6) + entropy with 0xFF00, multiple 0xFF + 0x00, RST0..RST7, and fill 0xFF before EOI
        let mut body = Vec::new();
        body.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x06, 0x01, 0x01, 0x00, 0x3F]); // SOS header (6 bytes)
        body.extend_from_slice(&[
            0x12, 0xFF, 0x00, 0x34, // normal 0xFF00 stuffing
            0xFF, 0xFF, 0x00, 0x56, // fill 0xFF + 0xFF00 stuffing
            0xFF, 0xD0, 0x78, // RST0
            0xFF, 0xD7, 0x9A, // RST7
            0xFF, 0xFF, // fill bytes right before EOI
        ]);
        let data = make_minimal_jpeg(&body, &[]);
        let stream = parse_jpeg(&data).expect("should parse scan with stuffing and RSTn");

        assert_eq!(stream.segments.len(), 3);
        let scan = &stream.segments[1];
        assert_eq!(scan.marker, 0xDA);
        assert_eq!(scan.kind, SegmentKind::Scan);
        // Trailing fill 0xFFs before EOI should NOT be included in the scan slice
        assert!(!scan.raw.ends_with(&[0xFF, 0xFF]));
        assert_eq!(scan.raw.last().copied(), Some(0x9A));
        assert_eq!(stream.segments[2].marker, 0xD9);
        assert!(stream.trailing_bytes.is_empty());
    }

    #[test]
    fn parses_progressive_multi_sos_and_mid_stream_metadata() {
        let mut body = Vec::new();
        // First DHT + SOS
        body.extend_from_slice(&[0xFF, 0xC4, 0x00, 0x04, 0x00, 0x01]);
        body.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x04, 0x01, 0x00]);
        body.extend_from_slice(&[0x11, 0x22, 0xFF, 0x00, 0x33]);
        // Mid-stream COM segment
        body.extend_from_slice(&[0xFF, 0xFE, 0x00, 0x06, b'T', b'E', b'S', b'T']);
        // Second DHT + SOS
        body.extend_from_slice(&[0xFF, 0xC4, 0x00, 0x04, 0x10, 0x02]);
        body.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x04, 0x02, 0x00]);
        body.extend_from_slice(&[0x44, 0x55]);

        let data = make_minimal_jpeg(&body, &[0xDE, 0xAD, 0xBE, 0xEF]);
        let stream = parse_jpeg(&data).expect("should parse progressive multi-SOS JPEG");

        let markers: Vec<u8> = stream.segments.iter().map(|s| s.marker).collect();
        assert_eq!(markers, vec![0xD8, 0xC4, 0xDA, 0xFE, 0xC4, 0xDA, 0xD9]);
        assert_eq!(stream.trailing_bytes, &[0xDE, 0xAD, 0xBE, 0xEF]);
    }

    #[test]
    fn rejects_truncated_segment_and_missing_eoi() {
        // Segment claims Lp = 10, only 4 bytes available
        let truncated = vec![0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x0A, 0x01, 0x02];
        let err = parse_jpeg(&truncated).unwrap_err();
        assert!(matches!(
            err,
            ScrubberError::TruncatedSegment {
                marker: 0xE1,
                expected_len: 10,
                available: 4,
                ..
            }
        ));

        // Missing EOI after valid segment
        let no_eoi = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x01, 0x02];
        assert!(matches!(
            parse_jpeg(&no_eoi),
            Err(ScrubberError::InvalidJpeg(_))
        ));

        // EOF inside entropy scan
        let eof_scan = vec![0xFF, 0xD8, 0xFF, 0xDA, 0x00, 0x04, 0x01, 0x00, 0x12, 0xFF];
        assert!(matches!(
            parse_jpeg(&eof_scan),
            Err(ScrubberError::InvalidJpeg(_))
        ));
    }

    #[test]
    fn parses_real_sample_if_present() {
        let sample_path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test_sample/IMG_7326.jpg");
        if !sample_path.exists() {
            return;
        }
        let data = std::fs::read(&sample_path).expect("failed to read sample JPEG");
        let stream = parse_jpeg(&data).expect("parse_jpeg failed on sample JPEG");
        assert_eq!(stream.segments.first().map(|s| s.marker), Some(0xD8));
        assert_eq!(stream.segments.last().map(|s| s.marker), Some(0xD9));
        println!(
            "Parsed {} ({} bytes): {} segments, {} trailing bytes after EOI",
            sample_path.display(),
            data.len(),
            stream.segments.len(),
            stream.trailing_bytes.len()
        );
        for seg in &stream.segments {
            let prefix = if seg.payload.len() >= 16 {
                String::from_utf8_lossy(&seg.payload[..16]).replace('\0', "\\0")
            } else {
                String::new()
            };
            println!(
                "  offset={:#08x} marker=0xFF{:02X} ({}) raw={}B payload={}B prefix={:?}",
                seg.offset,
                seg.marker,
                marker_name(seg.marker),
                seg.raw.len(),
                seg.payload.len(),
                prefix
            );
        }
    }
}
