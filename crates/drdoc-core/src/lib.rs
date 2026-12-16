//! DrDoc core engine: offline PDF compression and page operations.
//!
//! Pure Rust (`lopdf` + `image`), no network access, no C++ link
//! dependencies. See `AGENTS.md` for the project pillars: documents stay
//! local, writes are non-destructive and atomic, and temporary scratch
//! is always cleaned up.

#![warn(missing_docs)]

pub mod compress;
pub mod doc;
pub mod edit;
pub mod error;
pub mod images_to_pdf;
pub mod pages;
pub mod progress;
pub mod redact;
pub mod temp;
pub mod util;
pub mod watermark;

pub use compress::{
    CompressionPreset, CompressionReport, ImageDecision, compress_bytes, compress_bytes_default,
    compress_bytes_with_password, compress_document, compress_file, compress_file_with_password,
};
pub use doc::{
    DocumentInfo, derivative_path, inspect, load_document, load_document_mem,
    load_document_mem_with_password, load_document_with_password, page_count, save_document,
    serialize_document,
};
pub use edit::{
    DocumentMetadata, FormFieldInfo, PageCrop, crop_document, crop_file, fill_form_document,
    fill_form_file, get_metadata, list_form_fields, metadata_file, set_metadata_document,
};
pub use error::{DrDocError, Result};
pub use images_to_pdf::{ImagesToPdfOptions, PageSize, images_to_document, images_to_pdf_file};
pub use pages::insert_pages_from_document;
pub use pages::{
    burst_document, burst_file, delete_pages_document, delete_pages_file, extract_pages_document,
    extract_pages_file, merge_documents, merge_files, ordered_page_ids, parse_page_ranges,
    reorder_document, reorder_file, rotate_document, rotate_file, split_document, split_file,
};
pub use progress::{CancellationToken, FnProgress, NoopProgress, ProgressSink};
pub use redact::{
    RedactionOptions, RedactionOutcome, RedactionReport, TextReplacementOutcome,
    TextReplacementReport, redact_text_document, redact_text_file, replace_text_document,
    replace_text_file,
};
pub use temp::{TempWorkspace, sweep_stale, sweep_stale_default};
pub use watermark::{
    ImageStampOptions, PageNumberPosition, PageNumbersOptions, StampPosition, WatermarkOptions,
    WatermarkPosition, add_image_stamp_document, add_image_stamp_file, add_page_numbers_document,
    add_page_numbers_file, watermark_document, watermark_file,
};
