//! True text redaction (FR-3.2).
//!
//! Removes matching text from page content streams in the saved copy, so
//! the redacted words are no longer present in the file at all: they
//! cannot be copied out or uncovered by deleting a cover box. Matches are
//! found in the decoded text-showing operators (`Tj`, `TJ`, `'`, `"`);
//! text split across glyph operators element-by-element is matched per
//! element. The saved copy is rewritten in full (no incremental update),
//! so removed bytes do not linger in old revisions.

use std::path::{Path, PathBuf};

use lopdf::{Document, Object};
use serde::Serialize;

use crate::doc::{derivative_path, load_document, page_count, save_document};
use crate::error::{DrDocError, Result};
use crate::pages::{ordered_page_ids, parse_page_ranges};
use crate::progress::{CancellationToken, ProgressSink};

/// Options for [`redact_text_document`].
#[derive(Debug, Clone)]
pub struct RedactionOptions {
    /// Exact text to remove permanently, e.g. an email address or ID number.
    pub search_text: String,
    /// Page-range spec (`"1-3, 5"`), or `None` for every page.
    pub pages: Option<String>,
}

/// What a redaction run removed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactionReport {
    /// Individual matching occurrences removed.
    pub replacements: usize,
    /// Pages that had at least one occurrence.
    pub pages_affected: usize,
    /// The text that was removed.
    pub search_text: String,
}

/// Remove every occurrence of `options.search_text` from the selected
/// pages. Returns the redacted document and a report.
pub fn redact_text_document(
    doc: &Document,
    options: &RedactionOptions,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<(Document, RedactionReport)> {
    let needle = options.search_text.as_bytes();
    if needle.is_empty() {
        return Err(DrDocError::InvalidInput(
            "enter the text to remove".to_owned(),
        ));
    }
    let count = page_count(doc);
    let targets: Vec<u32> = match &options.pages {
        Some(spec) => parse_page_ranges(spec, count)?,
        None => (1..=count as u32).collect(),
    };

    let mut dst = doc.clone();
    let ordered = ordered_page_ids(&dst);
    let mut replacements = 0usize;
    let mut pages_affected = 0usize;
    let total = targets.len() as u64;

    for (i, &n) in targets.iter().enumerate() {
        token.check()?;
        progress.on_progress(i as u64 + 1, total, "Removing matching text");
        let page_id = ordered[(n - 1) as usize];
        let Ok(mut content) = dst.get_and_decode_page_content(page_id) else {
            continue;
        };
        let mut page_replacements = 0usize;
        for op in &mut content.operations {
            match op.operator.as_str() {
                "Tj" | "'" => {
                    if let Some(Object::String(bytes, fmt)) = op.operands.first_mut() {
                        let (new_bytes, hits) = remove_occurrences(bytes, needle);
                        if hits > 0 {
                            *bytes = new_bytes;
                            page_replacements += hits;
                        }
                        let _ = fmt;
                    }
                }
                "\"" => {
                    if let Some(Object::String(bytes, _)) = op.operands.last_mut() {
                        let (new_bytes, hits) = remove_occurrences(bytes, needle);
                        if hits > 0 {
                            *bytes = new_bytes;
                            page_replacements += hits;
                        }
                    }
                }
                "TJ" => {
                    if let Some(Object::Array(items)) = op.operands.first_mut() {
                        for item in items.iter_mut() {
                            if let Object::String(bytes, _) = item {
                                let (new_bytes, hits) = remove_occurrences(bytes, needle);
                                if hits > 0 {
                                    *bytes = new_bytes;
                                    page_replacements += hits;
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if page_replacements > 0 {
            let encoded = content
                .encode()
                .map_err(|e| DrDocError::Pdf(e.to_string()))?;
            dst.change_page_content(page_id, encoded)
                .map_err(DrDocError::from)?;
            replacements += page_replacements;
            pages_affected += 1;
        }
    }

    Ok((
        dst,
        RedactionReport {
            replacements,
            pages_affected,
            search_text: options.search_text.clone(),
        },
    ))
}

/// Outcome of a file redaction: report numbers plus the output path.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RedactionOutcome {
    /// Individual matching occurrences removed.
    pub replacements: usize,
    /// Pages that had at least one occurrence.
    pub pages_affected: usize,
    /// Path of the redacted copy.
    pub output: PathBuf,
}

/// Redact text in the PDF at `input`; output defaults to
/// `<name>-redacted.pdf`. The original file is never modified.
pub fn redact_text_file(
    input: &Path,
    output: Option<&Path>,
    options: &RedactionOptions,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<RedactionOutcome> {
    token.check()?;
    let doc = load_document(input)?;
    let (mut out, report) = redact_text_document(&doc, options, token, progress)?;
    token.check()?;
    progress.on_progress(1, 1, "Saving redacted copy");
    let target = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| derivative_path(input, "redacted"));
    save_document(&mut out, &target)?;
    Ok(RedactionOutcome {
        replacements: report.replacements,
        pages_affected: report.pages_affected,
        output: target,
    })
}

/// What a find-and-replace run changed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextReplacementReport {
    /// Occurrences replaced.
    pub replacements: usize,
    /// Pages that had at least one occurrence.
    pub pages_affected: usize,
}

/// Outcome of a file text replacement: report numbers plus output path.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextReplacementOutcome {
    /// Occurrences replaced.
    pub replacements: usize,
    /// Pages that had at least one occurrence.
    pub pages_affected: usize,
    /// Path of the edited copy.
    pub output: PathBuf,
}

/// Make a PDF editable by replacing existing text in place:
/// every occurrence of `search` becomes `replacement` on the selected
/// pages (or all pages when `pages` is `None`). Uses lopdf's partial
/// text replacement, which keeps surrounding layout intact where the
/// font allows; very different lengths may shift following text.
pub fn replace_text_document(
    doc: &Document,
    search: &str,
    replacement: &str,
    pages: Option<&str>,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<(Document, TextReplacementReport)> {
    if search.is_empty() {
        return Err(DrDocError::InvalidInput(
            "enter the text to find".to_owned(),
        ));
    }
    let count = page_count(doc);
    let targets: Vec<u32> = match pages {
        Some(spec) => parse_page_ranges(spec, count)?,
        None => (1..=count as u32).collect(),
    };
    let mut dst = doc.clone();
    let mut replacements = 0usize;
    let mut pages_affected = 0usize;
    let total = targets.len() as u64;
    for (i, &n) in targets.iter().enumerate() {
        token.check()?;
        progress.on_progress(i as u64 + 1, total, "Editing text");
        match dst.replace_partial_text(n, search, replacement, Some(" ")) {
            Ok(hits) if hits > 0 => {
                replacements += hits;
                pages_affected += 1;
            }
            Ok(_) => {}
            Err(e) => return Err(DrDocError::Pdf(e.to_string())),
        }
    }
    Ok((
        dst,
        TextReplacementReport {
            replacements,
            pages_affected,
        },
    ))
}

/// Replace text in the PDF at `input`; output defaults to
/// `<name>-edited-text.pdf`. The original is never modified.
pub fn replace_text_file(
    input: &Path,
    output: Option<&Path>,
    search: &str,
    replacement: &str,
    pages: Option<&str>,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<TextReplacementOutcome> {
    token.check()?;
    let doc = load_document(input)?;
    let (mut out, report) =
        replace_text_document(&doc, search, replacement, pages, token, progress)?;
    token.check()?;
    progress.on_progress(1, 1, "Saving edited copy");
    let target = output
        .map(Path::to_path_buf)
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| derivative_path(input, "edited-text"));
    save_document(&mut out, &target)?;
    Ok(TextReplacementOutcome {
        replacements: report.replacements,
        pages_affected: report.pages_affected,
        output: target,
    })
}

/// Remove non-overlapping occurrences of `needle` from `haystack`.
/// Returns the cleaned bytes and how many occurrences were removed.
fn remove_occurrences(haystack: &[u8], needle: &[u8]) -> (Vec<u8>, usize) {
    if needle.is_empty() || haystack.len() < needle.len() {
        return (haystack.to_vec(), 0);
    }
    let mut out = Vec::with_capacity(haystack.len());
    let mut hits = 0usize;
    let mut i = 0usize;
    while i < haystack.len() {
        if i + needle.len() <= haystack.len() && &haystack[i..i + needle.len()] == needle {
            hits += 1;
            i += needle.len();
        } else {
            out.push(haystack[i]);
            i += 1;
        }
    }
    if hits == 0 {
        (haystack.to_vec(), 0)
    } else {
        (out, hits)
    }
}
