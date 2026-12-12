#![forbid(unsafe_code)]

//! Core lossless JPEG metadata & C2PA Content Credentials scrubber.

pub mod cleaner;
pub mod error;
pub mod inspector;
pub mod jpeg_stream;
pub mod output;
pub mod sanitizers;
pub mod verifier;

pub use cleaner::{clean_jpeg, CleanReport, CleanResult};
pub use error::{Result, ScrubberError};
pub use inspector::{inspect_jpeg, InspectionReport, MarkerInfo, PlannedAction};
pub use jpeg_stream::{parse_jpeg, JpegSegment, JpegStream, SegmentKind};
pub use output::{discover_jpegs, is_jpeg_path, DiscoveredJpeg, SafeOutputWriter};
pub use verifier::{verify_pixels, PixelVerification};
