//! PDF compression (FR-1): structural pass plus optional image
//! downsampling, with a before/after [`CompressionReport`].
//!
//! Pipeline: structural-only bytes are always computed first. For the
//! Balanced/High presets an image-optimized candidate is then built; it is
//! used only when it is strictly smaller, otherwise the structural result
//! is kept (`structural_fallback`). At the file layer, if even that is not
//! smaller than the input, the original bytes are written unchanged, so a
//! compression run never grows a file.

pub mod images;
pub mod report;
pub mod structure;

pub use report::{CompressionPreset, CompressionReport, ImageDecision};

use std::path::{Path, PathBuf};

use lopdf::Document;

use crate::doc::{derivative_path, load_document_mem_with_password, serialize_document};
use crate::error::{DrDocError, Result, classify_io};
use crate::progress::{CancellationToken, ProgressSink};
use crate::util::atomic::atomic_write;

/// Compress an in-memory document. Returns the output bytes and a report.
///
/// `original_bytes` is the size of the source PDF, used for the report.
pub fn compress_document(
    doc: &Document,
    preset: CompressionPreset,
    original_bytes: u64,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<(Vec<u8>, CompressionReport)> {
    token.check()?;
    let pages = crate::doc::page_count(doc);

    // Candidate 1: structural only (always available, always safe).
    let mut structural_doc = doc.clone();
    structure::structural_pass(&mut structural_doc, token, progress)?;
    let structural_bytes = serialize_document(&mut structural_doc)?;

    if preset == CompressionPreset::Lossless {
        let report = CompressionReport::new(
            preset,
            original_bytes,
            structural_bytes.len() as u64,
            pages,
            Vec::new(),
            false,
        );
        return Ok((structural_bytes, report));
    }

    // Candidate 2: image downsampling + structural pass.
    let mut image_doc = doc.clone();
    let decisions = images::downsample_images(&mut image_doc, preset, token, progress)?;
    token.check()?;
    structure::structural_pass(&mut image_doc, token, progress)?;
    let image_bytes = serialize_document(&mut image_doc)?;

    if (image_bytes.len() as u64) < (structural_bytes.len() as u64) {
        let size = image_bytes.len() as u64;
        let report = CompressionReport::new(preset, original_bytes, size, pages, decisions, false);
        Ok((image_bytes, report))
    } else {
        // Keep the structural result; reflect that in the decisions.
        let decisions = decisions
            .into_iter()
            .map(|mut d| {
                if d.downsampled {
                    d.downsampled = false;
                    d.final_width = d.original_width;
                    d.final_height = d.original_height;
                    d.final_bytes = d.original_bytes;
                    d.skipped_reason = Some(
                        "kept structural-only result; re-encoding did not shrink it".to_owned(),
                    );
                }
                d
            })
            .collect();
        let size = structural_bytes.len() as u64;
        let report = CompressionReport::new(preset, original_bytes, size, pages, decisions, true);
        Ok((structural_bytes, report))
    }
}

/// Compress PDF bytes in memory. The output is never larger than the input:
/// if no candidate shrinks the file, the original bytes are returned.
pub fn compress_bytes(
    bytes: &[u8],
    preset: CompressionPreset,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<(Vec<u8>, CompressionReport)> {
    compress_bytes_with_password(bytes, preset, None, token, progress)
}

/// [`compress_bytes`] with an optional password for encrypted PDFs.
pub fn compress_bytes_with_password(
    bytes: &[u8],
    preset: CompressionPreset,
    password: Option<&str>,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<(Vec<u8>, CompressionReport)> {
    let doc = load_document_mem_with_password(bytes, password)?;
    let (mut out, mut report) =
        compress_document(&doc, preset, bytes.len() as u64, token, progress)?;
    if out.len() as u64 >= report.original_bytes && report.original_bytes > 0 {
        out = bytes.to_vec();
        report = fallback_to_original(report);
    }
    Ok((out, report))
}

/// Compress the PDF at `input`, writing to `output` (or
/// `<name>-compressed.pdf` beside the input when `None`).
///
/// Returns the report and the path written. The output is never larger
/// than the input and is written atomically.
pub fn compress_file(
    input: &Path,
    output: Option<&Path>,
    preset: CompressionPreset,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<(CompressionReport, PathBuf)> {
    compress_file_with_password(input, output, preset, None, token, progress)
}

/// [`compress_file`] with an optional password for encrypted PDFs.
pub fn compress_file_with_password(
    input: &Path,
    output: Option<&Path>,
    preset: CompressionPreset,
    password: Option<&str>,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<(CompressionReport, PathBuf)> {
    token.check()?;
    let bytes = std::fs::read(input).map_err(|e| classify_io(&e, input))?;
    let doc = load_document_mem_with_password(&bytes, password)?;
    let (mut out, mut report) =
        compress_document(&doc, preset, bytes.len() as u64, token, progress)?;
    if out.len() as u64 >= report.original_bytes && report.original_bytes > 0 {
        out = bytes;
        report = fallback_to_original(report);
    }
    let target = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| derivative_path(input, "compressed"));
    atomic_write(&target, &out)?;
    Ok((report, target))
}

/// Adjust a report after falling back to the untouched original bytes.
fn fallback_to_original(mut report: CompressionReport) -> CompressionReport {
    report.structural_fallback = true;
    report.compressed_bytes = report.original_bytes;
    report.saved_bytes = 0;
    report.saved_percent = 0.0;
    for decision in &mut report.images {
        if decision.downsampled {
            decision.downsampled = false;
            decision.final_width = decision.original_width;
            decision.final_height = decision.original_height;
            decision.final_bytes = decision.original_bytes;
            decision.skipped_reason =
                Some("kept original file; no smaller output was produced".to_owned());
        }
    }
    report
}

/// Convenience wrapper used by callers without a token/progress consumer.
pub fn compress_bytes_default(
    bytes: &[u8],
    preset: CompressionPreset,
) -> Result<(Vec<u8>, CompressionReport)> {
    compress_bytes(
        bytes,
        preset,
        &CancellationToken::new(),
        &crate::progress::NoopProgress,
    )
}

/// Placeholder-free error for callers that probe before compressing.
pub fn ensure_not_encrypted(doc: &Document) -> Result<()> {
    if doc.is_encrypted() {
        Err(DrDocError::LockedPdf)
    } else {
        Ok(())
    }
}
