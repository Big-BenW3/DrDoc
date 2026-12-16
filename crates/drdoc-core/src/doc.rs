//! Document loading, inspection, and saving.
//!
//! Loading is lenient about damaged cross-reference tables (lopdf repairs
//! them where possible) but strict about user-facing failures: encrypted
//! files without a password surface as [`DrDocError::LockedPdf`] and
//! unreadable files as [`DrDocError::CorruptFile`] — never a panic.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use lopdf::{Document, LoadOptions};
use serde::Serialize;

use crate::error::{DrDocError, Result, classify_pdf_error};
use crate::util::atomic::{atomic_write, default_output_path};

/// Summary facts about a PDF, for display before/after compression.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocumentInfo {
    /// Source path, if loaded from disk.
    pub path: Option<PathBuf>,
    /// PDF specification version string (e.g. `"1.7"`).
    pub version: String,
    /// Number of pages.
    pub page_count: usize,
    /// Size of the source file/buffer in bytes.
    pub file_size_bytes: u64,
    /// Whether the document is currently encrypted.
    pub encrypted: bool,
    /// Whether the source file was encrypted at all.
    pub was_encrypted: bool,
}

fn load_options(password: Option<&str>) -> LoadOptions {
    LoadOptions {
        password: password.map(str::to_owned),
        ..Default::default()
    }
}

fn finish_load(doc: Document) -> Result<Document> {
    if doc.is_encrypted() {
        return Err(DrDocError::LockedPdf);
    }
    Ok(doc)
}

/// Load a PDF from `path` without a password.
pub fn load_document(path: &Path) -> Result<Document> {
    load_document_with_password(path, None)
}

/// Load a PDF from `path`, supplying `password` if the file is encrypted.
pub fn load_document_with_password(path: &Path, password: Option<&str>) -> Result<Document> {
    if !path.exists() {
        return Err(DrDocError::Io(format!(
            "File not found: {}",
            path.display()
        )));
    }
    let doc = Document::load_with_options(path, load_options(password))
        .map_err(|e| classify_pdf_error(&e.to_string()))?;
    finish_load(doc)
}

/// Load a PDF from memory without a password.
pub fn load_document_mem(bytes: &[u8]) -> Result<Document> {
    load_document_mem_with_password(bytes, None)
}

/// Load a PDF from memory, supplying `password` if it is encrypted.
pub fn load_document_mem_with_password(bytes: &[u8], password: Option<&str>) -> Result<Document> {
    let doc = Document::load_mem_with_options(bytes, load_options(password))
        .map_err(|e| classify_pdf_error(&e.to_string()))?;
    finish_load(doc)
}

/// Number of pages in `doc`.
pub fn page_count(doc: &Document) -> usize {
    doc.get_pages().len()
}

/// Gather display facts about the PDF at `path`.
pub fn inspect(path: &Path) -> Result<DocumentInfo> {
    let doc = load_document(path)?;
    let file_size_bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    Ok(info_for(&doc, Some(path.to_path_buf()), file_size_bytes))
}

/// Gather display facts about an in-memory document.
pub fn info_for(doc: &Document, path: Option<PathBuf>, file_size_bytes: u64) -> DocumentInfo {
    DocumentInfo {
        path,
        version: doc.version.clone(),
        page_count: page_count(doc),
        file_size_bytes,
        encrypted: doc.is_encrypted(),
        was_encrypted: doc.was_encrypted(),
    }
}

/// Serialize `doc` with modern features (object + cross-reference streams).
pub fn serialize_document(doc: &mut Document) -> Result<Vec<u8>> {
    let mut cursor = Cursor::new(Vec::new());
    doc.save_modern(&mut cursor)
        .map_err(|e| DrDocError::Pdf(e.to_string()))?;
    Ok(cursor.into_inner())
}

/// Serialize `doc` and write it to `path` atomically (never a partial file).
pub fn save_document(doc: &mut Document, path: &Path) -> Result<()> {
    let bytes = serialize_document(doc)?;
    atomic_write(path, &bytes)
}

/// Default derivative path, e.g. `report.pdf` + `"compressed"`.
pub fn derivative_path(input: &Path, suffix: &str) -> PathBuf {
    default_output_path(input, suffix)
}
