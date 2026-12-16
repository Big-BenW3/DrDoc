//! Atomic output writing (FR-4.1).
//!
//! Bytes are first written to a hidden `.drdoc-*.tmp` file *in the target
//! directory* and then renamed over the destination. A crash, cancellation,
//! or error mid-write therefore never leaves a truncated/corrupt file at the
//! final path, and the temp file itself is removed on any failure.

use std::io::Write as _;
use std::path::Path;

use crate::error::{DrDocError, Result, classify_io};

/// Write `bytes` to `path` atomically, creating parent directories as needed.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent: &Path = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    std::fs::create_dir_all(parent).map_err(|e| classify_io(&e, path))?;

    let mut tmp = tempfile::Builder::new()
        .prefix(".drdoc-")
        .suffix(".tmp")
        .tempfile_in(parent)
        .map_err(|e| classify_io(&e, path))?;
    tmp.write_all(bytes).map_err(|e| classify_io(&e, path))?;
    tmp.flush().map_err(|e| classify_io(&e, path))?;

    // `persist` renames within the same directory: atomic on the same volume.
    tmp.persist(path).map_err(|err| {
        if matches!(
            err.error.kind(),
            std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem
        ) {
            DrDocError::ReadOnlyOutput(path.display().to_string())
        } else {
            classify_io(&err.error, path)
        }
    })?;
    Ok(())
}

/// Default output path for a derivative of `input`, e.g.
/// `report.pdf` + `"compressed"` -> `report-compressed.pdf`.
pub fn default_output_path(input: &Path, suffix: &str) -> std::path::PathBuf {
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "document".to_owned());
    let file_name = format!("{stem}-{suffix}.pdf");
    match input.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(file_name),
        _ => std::path::PathBuf::from(file_name),
    }
}
