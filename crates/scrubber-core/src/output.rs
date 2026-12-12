use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::error::{Result, ScrubberError};

/// Non-destructive output writer that guarantees originals are never overwritten
/// and existing files in the output directory are never truncated (`create_new(true)`).
pub struct SafeOutputWriter;

impl SafeOutputWriter {
    /// Computes the default output folder (`<parent>/cleaned`) for a given input path.
    pub fn default_output_dir(input_path: &Path) -> PathBuf {
        if input_path.is_dir() {
            input_path.join("cleaned")
        } else {
            input_path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."))
                .join("cleaned")
        }
    }

    /// Writes `cleaned_bytes` into `output_root_dir` (mirroring relative subpaths if
    /// `base_input_root` is provided) using `OpenOptions::create_new(true)` with automatic
    /// `_1`, `_2`, ... collision suffixing.
    pub fn write_cleaned(
        input_path: &Path,
        base_input_root: Option<&Path>,
        output_root_dir: &Path,
        cleaned_bytes: &[u8],
    ) -> Result<PathBuf> {
        let file_name = input_path
            .file_name()
            .ok_or_else(|| ScrubberError::UnsafeOutputPath(input_path.to_path_buf()))?;

        let target_rel = match base_input_root {
            Some(root) => input_path
                .strip_prefix(root)
                .map(Path::to_path_buf)
                .unwrap_or_else(|_| PathBuf::from(file_name)),
            None => PathBuf::from(file_name),
        };

        let target_path = output_root_dir.join(&target_rel);
        let target_parent = target_path
            .parent()
            .ok_or_else(|| ScrubberError::UnsafeOutputPath(target_path.clone()))?;

        fs::create_dir_all(target_parent)?;

        let canonical_input = fs::canonicalize(input_path)?;
        let canonical_parent = fs::canonicalize(target_parent)?;

        if canonical_parent == canonical_input {
            return Err(ScrubberError::UnsafeOutputPath(target_path));
        }

        let stem = Path::new(file_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("cleaned");
        let ext = Path::new(file_name).extension().and_then(|s| s.to_str());

        let mut suffix = 0usize;
        loop {
            let candidate_name = if suffix == 0 {
                file_name.to_os_string()
            } else {
                match ext {
                    Some(e) => format!("{stem}_{suffix}.{e}").into(),
                    None => format!("{stem}_{suffix}").into(),
                }
            };

            let canonical_candidate = canonical_parent.join(&candidate_name);
            if canonical_candidate == canonical_input {
                return Err(ScrubberError::UnsafeOutputPath(canonical_candidate));
            }

            let candidate_path = target_parent.join(&candidate_name);
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&candidate_path)
            {
                Ok(mut file) => {
                    if let Err(err) = file.write_all(cleaned_bytes).and_then(|()| file.sync_all()) {
                        drop(file);
                        let _ = fs::remove_file(&candidate_path);
                        return Err(ScrubberError::Io(err));
                    }
                    return Ok(candidate_path);
                }
                Err(err) if err.kind() == ErrorKind::AlreadyExists => {
                    suffix += 1;
                }
                Err(err) => return Err(ScrubberError::Io(err)),
            }
        }
    }
}

/// Discovered JPEG input with its optional root folder for relative path mirroring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredJpeg {
    pub path: PathBuf,
    pub base_root: Option<PathBuf>,
}

/// Recursively discovers `.jpg` / `.jpeg` files from `inputs`, excluding `output_root_dir`
/// if it exists inside any traversed directory.
pub fn discover_jpegs(
    inputs: &[PathBuf],
    output_root_dir: Option<&Path>,
) -> Result<Vec<DiscoveredJpeg>> {
    let excluded_out = output_root_dir.and_then(|p| fs::canonicalize(p).ok());
    let mut seen = HashSet::new();
    let mut results = Vec::new();

    for input in inputs {
        if input.is_file() {
            if is_jpeg_path(input) {
                let canon = fs::canonicalize(input)?;
                if seen.insert(canon) {
                    results.push(DiscoveredJpeg {
                        path: input.clone(),
                        base_root: None,
                    });
                }
            }
        } else if input.is_dir() {
            walk_dir_jpegs(
                input,
                input,
                excluded_out.as_deref(),
                &mut seen,
                &mut results,
            )?;
        }
    }

    Ok(results)
}

fn walk_dir_jpegs(
    dir: &Path,
    base_root: &Path,
    excluded_out: Option<&Path>,
    seen: &mut HashSet<PathBuf>,
    results: &mut Vec<DiscoveredJpeg>,
) -> Result<()> {
    if let Some(excl) = excluded_out {
        if let Ok(canon_dir) = fs::canonicalize(dir) {
            if canon_dir == excl {
                return Ok(());
            }
        }
    }

    let mut entries: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|de| de.path()))
        .collect();
    entries.sort();

    for path in entries {
        if path.is_dir() {
            walk_dir_jpegs(&path, base_root, excluded_out, seen, results)?;
        } else if path.is_file() && is_jpeg_path(&path) {
            let canon = fs::canonicalize(&path)?;
            if seen.insert(canon) {
                results.push(DiscoveredJpeg {
                    path,
                    base_root: Some(base_root.to_path_buf()),
                });
            }
        }
    }

    Ok(())
}

/// Returns `true` if `path` has a `.jpg` or `.jpeg` extension (case-insensitive).
pub fn is_jpeg_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"))
}
