use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use rayon::prelude::*;
use serde::Serialize;

use scrubber_core::{
    clean_jpeg, discover_jpegs, inspect_jpeg, verify_pixels, CleanReport, DiscoveredJpeg,
    InspectionReport, PixelVerification, SafeOutputWriter,
};

#[derive(Parser, Debug)]
#[command(
    name = "jpg-scrubber-cli",
    version,
    about = "Losslessly strip C2PA Content Credentials, AI tags, EXIF, XMP, and Photoshop metadata from JPEGs"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Losslessly clean metadata from one or more JPEGs or directories into a separate output folder
    Clean {
        /// Input JPEG files and/or directories (searched recursively)
        #[arg(required = true, value_name = "PATHS")]
        paths: Vec<PathBuf>,

        /// Output directory for cleaned JPEGs (defaults to <common_parent>/cleaned)
        #[arg(long, value_name = "DIR")]
        out_dir: Option<PathBuf>,

        /// Decode original and cleaned JPEGs in memory and verify identical SHA-256 pixels
        #[arg(long)]
        verify_pixels: bool,

        /// Emit structured JSON output
        #[arg(long)]
        json: bool,
    },

    /// Inspect JPEG marker segments, C2PA manifests, AI tags, and preserved color profiles
    Inspect {
        /// Input JPEG files and/or directories (searched recursively)
        #[arg(required = true, value_name = "PATHS")]
        paths: Vec<PathBuf>,

        /// Emit structured JSON output
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Serialize)]
struct CleanFileOutcome {
    input_path: PathBuf,
    output_path: Option<PathBuf>,
    success: bool,
    error: Option<String>,
    report: Option<CleanReport>,
    pixel_verification: Option<PixelVerification>,
}

#[derive(Debug, Serialize)]
struct CleanSummaryJson {
    total_files: usize,
    succeeded: usize,
    failed: usize,
    total_bytes_before: usize,
    total_bytes_after: usize,
    total_bytes_removed: usize,
    verify_pixels: bool,
    files: Vec<CleanFileOutcome>,
}

#[derive(Debug, Serialize)]
struct InspectFileOutcome {
    input_path: PathBuf,
    success: bool,
    error: Option<String>,
    report: Option<InspectionReport>,
}

#[derive(Debug, Serialize)]
struct InspectSummaryJson {
    total_files: usize,
    succeeded: usize,
    failed: usize,
    files: Vec<InspectFileOutcome>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Commands::Clean {
            paths,
            out_dir,
            verify_pixels,
            json,
        } => run_clean(paths, out_dir, verify_pixels, json),
        Commands::Inspect { paths, json } => run_inspect(paths, json),
    }
}

fn validate_input_paths(paths: &[PathBuf]) -> Result<(), String> {
    for p in paths {
        if !p.exists() {
            return Err(format!("Input path does not exist: {}", p.display()));
        }
    }
    Ok(())
}

/// Computes `<common_parent>/cleaned` if all input roots share a common directory prefix.
fn resolve_default_out_dir(paths: &[PathBuf]) -> Option<PathBuf> {
    if paths.is_empty() {
        return None;
    }

    let mut dirs = Vec::with_capacity(paths.len());
    for p in paths {
        let dir = if p.is_dir() {
            p.clone()
        } else {
            p.parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."))
                .to_path_buf()
        };
        dirs.push(fs::canonicalize(&dir).unwrap_or(dir));
    }

    let first_components: Vec<Component<'_>> = dirs[0].components().collect();
    let mut common_len = first_components.len();

    for dir in &dirs[1..] {
        let comps: Vec<Component<'_>> = dir.components().collect();
        let matched = first_components
            .iter()
            .zip(comps.iter())
            .take(common_len)
            .take_while(|(a, b)| a == b)
            .count();
        common_len = matched;
    }

    if common_len == 0 {
        return None;
    }

    let common: PathBuf = first_components.iter().take(common_len).collect();
    if common.parent().is_none()
        && common_len == 1
        && matches!(
            first_components[0],
            Component::RootDir | Component::Prefix(_)
        )
    {
        return None;
    }

    Some(common.join("cleaned"))
}

fn run_clean(
    paths: Vec<PathBuf>,
    out_dir: Option<PathBuf>,
    check_pixels: bool,
    json_output: bool,
) -> ExitCode {
    if let Err(err) = validate_input_paths(&paths) {
        if json_output {
            let summary = CleanSummaryJson {
                total_files: 0,
                succeeded: 0,
                failed: 1,
                total_bytes_before: 0,
                total_bytes_after: 0,
                total_bytes_removed: 0,
                verify_pixels: check_pixels,
                files: vec![CleanFileOutcome {
                    input_path: paths.into_iter().next().unwrap_or_default(),
                    output_path: None,
                    success: false,
                    error: Some(err),
                    report: None,
                    pixel_verification: None,
                }],
            };
            println!("{}", serde_json::to_string_pretty(&summary).unwrap());
        } else {
            eprintln!("Error: {err}");
        }
        return ExitCode::FAILURE;
    }

    let shared_out_dir = out_dir.or_else(|| resolve_default_out_dir(&paths));

    let discovered = match discover_jpegs(&paths, shared_out_dir.as_deref()) {
        Ok(items) => items,
        Err(err) => {
            eprintln!("Error discovering JPEGs: {err}");
            return ExitCode::FAILURE;
        }
    };

    if discovered.is_empty() {
        if json_output {
            let summary = CleanSummaryJson {
                total_files: 0,
                succeeded: 0,
                failed: 0,
                total_bytes_before: 0,
                total_bytes_after: 0,
                total_bytes_removed: 0,
                verify_pixels: check_pixels,
                files: Vec::new(),
            };
            println!("{}", serde_json::to_string_pretty(&summary).unwrap());
        } else {
            println!("No JPEG files found.");
        }
        return ExitCode::SUCCESS;
    }

    let outcomes: Vec<CleanFileOutcome> = discovered
        .par_iter()
        .map(|item| clean_single_item(item, shared_out_dir.as_deref(), check_pixels))
        .collect();

    let total_files = outcomes.len();
    let succeeded = outcomes.iter().filter(|o| o.success).count();
    let failed = total_files - succeeded;
    let total_bytes_before: usize = outcomes
        .iter()
        .filter_map(|o| o.report.as_ref().map(|r| r.bytes_before))
        .sum();
    let total_bytes_after: usize = outcomes
        .iter()
        .filter_map(|o| o.report.as_ref().map(|r| r.bytes_after))
        .sum();
    let total_bytes_removed: usize = outcomes
        .iter()
        .filter_map(|o| o.report.as_ref().map(|r| r.bytes_removed))
        .sum();

    if json_output {
        let summary = CleanSummaryJson {
            total_files,
            succeeded,
            failed,
            total_bytes_before,
            total_bytes_after,
            total_bytes_removed,
            verify_pixels: check_pixels,
            files: outcomes,
        };
        println!("{}", serde_json::to_string_pretty(&summary).unwrap());
    } else {
        print_clean_table(
            &outcomes,
            check_pixels,
            total_bytes_removed,
            succeeded,
            failed,
        );
    }

    if failed > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn clean_single_item(
    item: &DiscoveredJpeg,
    shared_out_dir: Option<&Path>,
    check_pixels: bool,
) -> CleanFileOutcome {
    let input_path = item.path.clone();

    let original_bytes = match fs::read(&input_path) {
        Ok(bytes) => bytes,
        Err(err) => {
            return CleanFileOutcome {
                input_path,
                output_path: None,
                success: false,
                error: Some(format!("Failed to read input file: {err}")),
                report: None,
                pixel_verification: None,
            };
        }
    };

    let clean_res = match clean_jpeg(&original_bytes) {
        Ok(res) => res,
        Err(err) => {
            return CleanFileOutcome {
                input_path,
                output_path: None,
                success: false,
                error: Some(err.to_string()),
                report: None,
                pixel_verification: None,
            };
        }
    };

    let pixel_verification = if check_pixels {
        match verify_pixels(&original_bytes, &clean_res.cleaned_bytes) {
            Ok(pv) if pv.identical => Some(pv),
            Ok(pv) => {
                return CleanFileOutcome {
                    input_path,
                    output_path: None,
                    success: false,
                    error: Some(format!(
                        "Pixel verification mismatch: before={} after={}",
                        pv.sha256_before, pv.sha256_after
                    )),
                    report: Some(clean_res.report),
                    pixel_verification: Some(pv),
                };
            }
            Err(err) => {
                return CleanFileOutcome {
                    input_path,
                    output_path: None,
                    success: false,
                    error: Some(err.to_string()),
                    report: Some(clean_res.report),
                    pixel_verification: None,
                };
            }
        }
    } else {
        None
    };

    let target_out_dir = match shared_out_dir {
        Some(dir) => dir.to_path_buf(),
        None => {
            SafeOutputWriter::default_output_dir(item.base_root.as_deref().unwrap_or(&input_path))
        }
    };

    match SafeOutputWriter::write_cleaned(
        &input_path,
        item.base_root.as_deref(),
        &target_out_dir,
        &clean_res.cleaned_bytes,
    ) {
        Ok(output_path) => CleanFileOutcome {
            input_path,
            output_path: Some(output_path),
            success: true,
            error: None,
            report: Some(clean_res.report),
            pixel_verification,
        },
        Err(err) => CleanFileOutcome {
            input_path,
            output_path: None,
            success: false,
            error: Some(err.to_string()),
            report: Some(clean_res.report),
            pixel_verification,
        },
    }
}

fn print_clean_table(
    outcomes: &[CleanFileOutcome],
    check_pixels: bool,
    total_bytes_removed: usize,
    succeeded: usize,
    failed: usize,
) {
    println!(
        "{:<40} {:<10} {:>12} {:>12} Output / Error",
        "Input", "Status", "Removed", "Pixels"
    );
    println!("{}", "-".repeat(100));

    for o in outcomes {
        let name = o
            .input_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("<unknown>");
        let status = if o.success { "CLEANED" } else { "FAILED" };
        let removed = o
            .report
            .as_ref()
            .map(|r| format_bytes(r.bytes_removed))
            .unwrap_or_else(|| "-".to_string());
        let pixels = if !check_pixels {
            "-".to_string()
        } else if let Some(pv) = &o.pixel_verification {
            if pv.identical {
                "MATCH".to_string()
            } else {
                "MISMATCH".to_string()
            }
        } else {
            "ERR".to_string()
        };
        let detail = if let Some(out) = &o.output_path {
            out.display().to_string()
        } else if let Some(err) = &o.error {
            err.clone()
        } else {
            String::new()
        };

        println!(
            "{:<40} {:<10} {:>12} {:>12} {}",
            truncate_str(name, 39),
            status,
            removed,
            pixels,
            detail
        );
    }

    println!("{}", "-".repeat(100));
    println!(
        "Summary: {} succeeded, {} failed, {} metadata stripped (originals untouched).",
        succeeded,
        failed,
        format_bytes(total_bytes_removed)
    );
}

fn run_inspect(paths: Vec<PathBuf>, json_output: bool) -> ExitCode {
    if let Err(err) = validate_input_paths(&paths) {
        if json_output {
            let summary = InspectSummaryJson {
                total_files: 0,
                succeeded: 0,
                failed: 1,
                files: vec![InspectFileOutcome {
                    input_path: paths.into_iter().next().unwrap_or_default(),
                    success: false,
                    error: Some(err),
                    report: None,
                }],
            };
            println!("{}", serde_json::to_string_pretty(&summary).unwrap());
        } else {
            eprintln!("Error: {err}");
        }
        return ExitCode::FAILURE;
    }

    let discovered = match discover_jpegs(&paths, None) {
        Ok(items) => items,
        Err(err) => {
            eprintln!("Error discovering JPEGs: {err}");
            return ExitCode::FAILURE;
        }
    };

    if discovered.is_empty() {
        if json_output {
            let summary = InspectSummaryJson {
                total_files: 0,
                succeeded: 0,
                failed: 0,
                files: Vec::new(),
            };
            println!("{}", serde_json::to_string_pretty(&summary).unwrap());
        } else {
            println!("No JPEG files found.");
        }
        return ExitCode::SUCCESS;
    }

    let outcomes: Vec<InspectFileOutcome> = discovered
        .par_iter()
        .map(|item| match fs::read(&item.path) {
            Ok(bytes) => match inspect_jpeg(&bytes) {
                Ok(report) => InspectFileOutcome {
                    input_path: item.path.clone(),
                    success: true,
                    error: None,
                    report: Some(report),
                },
                Err(err) => InspectFileOutcome {
                    input_path: item.path.clone(),
                    success: false,
                    error: Some(err.to_string()),
                    report: None,
                },
            },
            Err(err) => InspectFileOutcome {
                input_path: item.path.clone(),
                success: false,
                error: Some(format!("Failed to read input file: {err}")),
                report: None,
            },
        })
        .collect();

    let total_files = outcomes.len();
    let succeeded = outcomes.iter().filter(|o| o.success).count();
    let failed = total_files - succeeded;

    if json_output {
        let summary = InspectSummaryJson {
            total_files,
            succeeded,
            failed,
            files: outcomes,
        };
        println!("{}", serde_json::to_string_pretty(&summary).unwrap());
    } else {
        for (idx, outcome) in outcomes.iter().enumerate() {
            if idx > 0 {
                println!();
            }
            print_inspect_report(outcome);
        }
    }

    if failed > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn print_inspect_report(outcome: &InspectFileOutcome) {
    println!("=== {} ===", outcome.input_path.display());
    if let Some(err) = &outcome.error {
        println!("Error: {err}");
        return;
    }
    let Some(r) = &outcome.report else {
        return;
    };

    let dims = match (r.width, r.height) {
        (Some(w), Some(h)) => format!("{w}x{h}"),
        _ => "unknown".to_string(),
    };
    let mode = if r.is_progressive {
        "Progressive"
    } else {
        "Baseline"
    };
    let dpi = match r.jfif_dpi {
        Some((x, y)) => format!("{x}x{y} DPI"),
        None => "none".to_string(),
    };

    println!(
        "Size: {} | Dimensions: {} | Components: {} | Encoding: {} | JFIF DPI: {}",
        format_bytes(r.total_bytes),
        dims,
        r.components
            .map(|c| c.to_string())
            .unwrap_or_else(|| "?".to_string()),
        mode,
        dpi
    );
    println!(
        "Removable metadata: {} | Trailing post-EOI: {} bytes",
        format_bytes(r.estimated_removable_bytes),
        r.trailing_bytes_after_eoi
    );

    println!("Detected Metadata:");
    println!(
        "  - C2PA (APP11 JUMBF): {} ({} segments, {} bytes{})",
        if r.has_c2pa { "YES" } else { "no" },
        r.c2pa_segments,
        r.c2pa_bytes,
        if r.c2pa_indicators.is_empty() {
            String::new()
        } else {
            format!(", indicators: {}", r.c2pa_indicators.join(", "))
        }
    );
    println!(
        "  - AI DigitalSourceType: {}{}",
        if r.has_ai_source_tag { "YES" } else { "no" },
        r.digital_source_type
            .as_deref()
            .map(|s| format!(" ({s})"))
            .unwrap_or_default()
    );
    println!(
        "  - Photoshop 8BIM (APP13): {} | Ducky (APP12): {} | XMP: {} | EXIF: {} (Orientation: {:?})",
        if r.has_photoshop_irb { "YES" } else { "no" },
        if r.has_ducky { "YES" } else { "no" },
        if r.has_xmp { "YES" } else { "no" },
        if r.has_exif { "YES" } else { "no" },
        r.exif_orientation
    );
    println!(
        "  - Preserved ICC Profile: {} ({} bytes) | Adobe APP14: {} (transform: {:?})",
        if r.has_icc_profile { "YES" } else { "no" },
        r.icc_bytes,
        if r.has_adobe_app14 { "YES" } else { "no" },
        r.adobe_color_transform
    );

    println!("Segments ({}):", r.segments.len());
    println!(
        "  {:<8} {:<8} {:>10} {:>10}  {:<10} Category",
        "Hex", "Marker", "Offset", "RawBytes", "Action"
    );
    for seg in &r.segments {
        println!(
            "  {:<8} {:<8} {:>10} {:>10}  {:<10} {}",
            seg.marker_hex,
            seg.name,
            seg.offset,
            seg.raw_bytes,
            format!("{:?}", seg.planned_action).to_uppercase(),
            seg.category
        );
    }
}

fn format_bytes(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(3)).collect();
        out.push_str("...");
        out
    }
}
