//! Error types shared across the DrDoc engine.
//!
//! Every variant carries plain-language text suitable for showing directly to
//! end users (NFR-4): password-protected, damaged, or read-only inputs never
//! crash the caller.

/// Errors returned by `drdoc-core` operations.
#[derive(Debug, thiserror::Error)]
pub enum DrDocError {
    /// The PDF is encrypted and no (or a wrong) password was supplied.
    #[error("This PDF is password-protected. Open it with its password to continue.")]
    LockedPdf,
    /// The input is not a readable/valid PDF.
    #[error("This file is damaged or is not a valid PDF: {0}")]
    CorruptFile(String),
    /// The output path cannot be written (read-only location, permission).
    #[error("The output location cannot be written: {0}")]
    ReadOnlyOutput(String),
    /// The user cancelled the operation.
    #[error("Cancelled.")]
    Cancelled,
    /// Generic I/O failure with context.
    #[error("I/O error: {0}")]
    Io(String),
    /// A PDF manipulation failure that is not a load problem.
    #[error("PDF error: {0}")]
    Pdf(String),
    /// A page range/selection the user typed is invalid.
    #[error("Invalid page selection: {0}")]
    InvalidPageRange(String),
    /// Invalid argument supplied by the caller.
    #[error("Invalid input: {0}")]
    InvalidInput(String),
}

/// Result alias used throughout `drdoc-core`.
pub type Result<T> = std::result::Result<T, DrDocError>;

impl From<lopdf::Error> for DrDocError {
    fn from(e: lopdf::Error) -> Self {
        classify_pdf_error(&e.to_string())
    }
}

/// Map a lopdf error message to the closest plain-language variant.
pub(crate) fn classify_pdf_error(message: &str) -> DrDocError {
    let lower = message.to_ascii_lowercase();
    if lower.contains("encrypt") || lower.contains("password") || lower.contains("decrypt") {
        DrDocError::LockedPdf
    } else {
        DrDocError::CorruptFile(message.to_owned())
    }
}

/// Map an I/O error involving `path` to the closest variant.
pub(crate) fn classify_io(e: &std::io::Error, path: &std::path::Path) -> DrDocError {
    use std::io::ErrorKind;
    match e.kind() {
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => {
            DrDocError::ReadOnlyOutput(path.display().to_string())
        }
        ErrorKind::NotFound => DrDocError::Io(format!("File not found: {}", path.display())),
        _ => DrDocError::Io(format!("{}: {e}", path.display())),
    }
}

impl From<std::io::Error> for DrDocError {
    fn from(e: std::io::Error) -> Self {
        DrDocError::Io(e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_encrypted_errors_as_locked() {
        assert!(matches!(
            classify_pdf_error("Object encrypted with password"),
            DrDocError::LockedPdf
        ));
        assert!(matches!(
            classify_pdf_error("Failed to decrypt stream"),
            DrDocError::LockedPdf
        ));
    }

    #[test]
    fn classifies_other_errors_as_corrupt() {
        assert!(matches!(
            classify_pdf_error("xref table broken"),
            DrDocError::CorruptFile(_)
        ));
    }
}
