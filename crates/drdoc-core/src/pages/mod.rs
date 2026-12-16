//! Page operations (FR-2): merge, split/extract, burst, reorder, delete,
//! and rotate — plus the `1-3, 5, 8-10` page-range parser.
//!
//! In-memory functions take a loaded [`Document`] and return a new one;
//! file functions load, delegate, and save atomically to a derivative path
//! so sources are never mutated (FR-4.1). Outlines/bookmarks are dropped
//! when pages are rearranged, since their targets may no longer exist.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use lopdf::{Document, Object, ObjectId};

use crate::doc::{derivative_path, load_document, save_document};
use crate::error::{DrDocError, Result};
use crate::progress::{CancellationToken, ProgressSink};

// --- Page-range parsing ----------------------------------------------------

/// Parse a page-range spec such as `"1-3, 5, 8-10"` into 1-based page
/// numbers, in the order given, with duplicates removed.
///
/// # Errors
/// Empty specs, malformed segments, reversed ranges (`5-2`), and pages
/// outside `1..=page_count` are rejected with plain-language messages.
pub fn parse_page_ranges(spec: &str, page_count: usize) -> Result<Vec<u32>> {
    if page_count == 0 {
        return Err(DrDocError::InvalidPageRange(
            "this document has no pages".to_owned(),
        ));
    }
    let mut pages: Vec<u32> = Vec::new();
    let mut seen: HashSet<u32> = HashSet::new();
    for segment in spec.split(',') {
        let segment = segment.trim();
        if segment.is_empty() {
            return Err(DrDocError::InvalidPageRange(format!(
                "empty entry in \"{spec}\""
            )));
        }
        let mut push = |n: u32| -> Result<()> {
            if n == 0 || n as usize > page_count {
                return Err(DrDocError::InvalidPageRange(format!(
                    "page {n} is out of range (the document has {page_count} page{})",
                    if page_count == 1 { "" } else { "s" }
                )));
            }
            if seen.insert(n) {
                pages.push(n);
            }
            Ok(())
        };
        let parts: Vec<&str> = segment.split('-').collect();
        match parts.as_slice() {
            [single] => {
                let n = parse_page_number(single, spec)?;
                push(n)?;
            }
            [start, end] => {
                let start = parse_page_number(start, spec)?;
                let end = parse_page_number(end, spec)?;
                if start > end {
                    return Err(DrDocError::InvalidPageRange(format!(
                        "range {start}-{end} is reversed; write it low-to-high"
                    )));
                }
                for n in start..=end {
                    push(n)?;
                }
            }
            _ => {
                return Err(DrDocError::InvalidPageRange(format!(
                    "cannot understand \"{segment}\" in \"{spec}\""
                )));
            }
        }
    }
    if pages.is_empty() {
        return Err(DrDocError::InvalidPageRange(format!(
            "no pages selected in \"{spec}\""
        )));
    }
    Ok(pages)
}

fn parse_page_number(text: &str, spec: &str) -> Result<u32> {
    text.trim().parse::<u32>().map_err(|_| {
        DrDocError::InvalidPageRange(format!(
            "cannot understand \"{}\" in \"{spec}\" (use page numbers like 1, 1-3, 5)",
            text.trim()
        ))
    })
}

fn validate_pages(pages: &[u32], page_count: usize) -> Result<()> {
    if pages.is_empty() {
        return Err(DrDocError::InvalidPageRange("no pages selected".to_owned()));
    }
    for &n in pages {
        if n == 0 || n as usize > page_count {
            return Err(DrDocError::InvalidPageRange(format!(
                "page {n} is out of range (the document has {page_count} pages)"
            )));
        }
    }
    Ok(())
}

// --- Tree helpers ----------------------------------------------------------

/// Page object ids in document order.
pub fn ordered_page_ids(doc: &Document) -> Vec<ObjectId> {
    doc.get_pages().into_values().collect()
}

fn root_pages_id(doc: &Document) -> Result<ObjectId> {
    let catalog = doc
        .catalog()
        .map_err(|e| DrDocError::Pdf(format!("document has no catalog: {e}")))?;
    match catalog.get(b"Pages") {
        Ok(Object::Reference(id)) => Ok(*id),
        _ => Err(DrDocError::Pdf(
            "document catalog has no Pages entry".to_owned(),
        )),
    }
}

/// Replace the page tree with a flat Kids list in the given order and
/// reparent every listed page to the root Pages node.
fn set_pages(doc: &mut Document, page_ids: &[ObjectId]) -> Result<()> {
    let root = root_pages_id(doc)?;
    {
        let obj = doc.get_object_mut(root).map_err(DrDocError::from)?;
        let dict = match obj {
            Object::Dictionary(d) => d,
            Object::Stream(s) => &mut s.dict,
            _ => return Err(DrDocError::Pdf("Pages node is not a dictionary".to_owned())),
        };
        dict.set("Type", Object::Name(b"Pages".to_vec()));
        dict.set(
            "Kids",
            Object::Array(page_ids.iter().map(|id| Object::Reference(*id)).collect()),
        );
        dict.set("Count", Object::Integer(page_ids.len() as i64));
    }
    for page_id in page_ids {
        let obj = doc.get_object_mut(*page_id).map_err(DrDocError::from)?;
        let dict = match obj {
            Object::Dictionary(d) => d,
            Object::Stream(s) => &mut s.dict,
            _ => continue,
        };
        dict.set("Parent", Object::Reference(root));
    }
    Ok(())
}

fn finish_rearranged(doc: &mut Document) {
    let _ = doc.delete_outlines();
    doc.prune_objects();
    doc.renumber_objects();
}

fn selection_ids(doc: &Document, pages: &[u32]) -> Result<Vec<ObjectId>> {
    let ordered = ordered_page_ids(doc);
    validate_pages(pages, ordered.len())?;
    Ok(pages.iter().map(|&n| ordered[(n - 1) as usize]).collect())
}

// --- Cross-document page import (merge / burst) ----------------------------

fn collect_reachable(src: &Document, page_id: ObjectId) -> Vec<ObjectId> {
    let mut seen: HashSet<ObjectId> = HashSet::new();
    let mut order: Vec<ObjectId> = Vec::new();
    let mut stack: Vec<ObjectId> = vec![page_id];
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Ok(obj) = src.get_object(id) else {
            continue;
        };
        order.push(id);
        collect_refs(obj, &mut stack);
    }
    order
}

fn collect_refs(obj: &Object, stack: &mut Vec<ObjectId>) {
    match obj {
        Object::Reference(id) => stack.push(*id),
        Object::Array(items) => {
            for item in items {
                collect_refs(item, stack);
            }
        }
        Object::Dictionary(dict) => {
            for (key, value) in dict.iter() {
                if key.as_slice() != b"Parent" {
                    collect_refs(value, stack);
                }
            }
        }
        Object::Stream(stream) => {
            for (key, value) in stream.dict.iter() {
                if key.as_slice() != b"Parent" {
                    collect_refs(value, stack);
                }
            }
        }
        _ => {}
    }
}

fn remap_object(obj: &Object, map: &std::collections::HashMap<ObjectId, ObjectId>) -> Object {
    match obj {
        Object::Reference(id) => match map.get(id) {
            Some(new_id) => Object::Reference(*new_id),
            None => Object::Null,
        },
        Object::Array(items) => Object::Array(items.iter().map(|i| remap_object(i, map)).collect()),
        Object::Dictionary(dict) => Object::Dictionary(remap_dict(dict, map)),
        Object::Stream(stream) => Object::Stream(lopdf::Stream {
            dict: remap_dict(&stream.dict, map),
            content: stream.content.clone(),
            allows_compression: stream.allows_compression,
            start_position: None,
        }),
        other => other.clone(),
    }
}

fn remap_dict(
    dict: &lopdf::Dictionary,
    map: &std::collections::HashMap<ObjectId, ObjectId>,
) -> lopdf::Dictionary {
    let mut out = lopdf::Dictionary::new();
    for (key, value) in dict.iter() {
        if key.as_slice() == b"Parent" {
            continue;
        }
        out.set(key.clone(), remap_object(value, map));
    }
    out
}

/// Copy a page (and everything it references) from `src` into `dst`,
/// returning the new page object id in `dst`. Shared resources are
/// duplicated per page; correctness over compactness.
fn import_page(src: &Document, dst: &mut Document, page_id: ObjectId) -> Result<ObjectId> {
    let reachable = collect_reachable(src, page_id);
    if reachable.is_empty() {
        return Err(DrDocError::Pdf("page object is missing".to_owned()));
    }
    let mut map: std::collections::HashMap<ObjectId, ObjectId> = std::collections::HashMap::new();
    for old in &reachable {
        let new_id = dst
            .try_new_object_id()
            .map_err(|e| DrDocError::Pdf(e.to_string()))?;
        map.insert(*old, new_id);
    }
    for old in &reachable {
        if let Ok(obj) = src.get_object(*old) {
            let cloned = remap_object(obj, &map);
            dst.objects.insert(map[old], cloned);
        }
    }
    map.get(&page_id)
        .copied()
        .ok_or_else(|| DrDocError::Pdf("page import failed".to_owned()))
}

// --- In-memory operations --------------------------------------------------

/// Merge several documents into one, preserving page order.
pub fn merge_documents(docs: &[Document]) -> Result<Document> {
    let (first, rest) = docs
        .split_first()
        .ok_or_else(|| DrDocError::InvalidInput("no documents to merge".to_owned()))?;
    let mut dst = first.clone();
    let mut all_pages: Vec<ObjectId> = ordered_page_ids(first);
    for doc in rest {
        for page_id in ordered_page_ids(doc) {
            all_pages.push(import_page(doc, &mut dst, page_id)?);
        }
    }
    set_pages(&mut dst, &all_pages)?;
    finish_rearranged(&mut dst);
    Ok(dst)
}

/// Keep only `pages` (1-based, in the given order) in a new document.
pub fn split_document(doc: &Document, pages: &[u32]) -> Result<Document> {
    let ids = selection_ids(doc, pages)?;
    let mut dst = doc.clone();
    set_pages(&mut dst, &ids)?;
    finish_rearranged(&mut dst);
    Ok(dst)
}

/// Extract `pages` (1-based) into a new document. Alias of
/// [`split_document`] with extract-oriented naming for callers.
pub fn extract_pages_document(doc: &Document, pages: &[u32]) -> Result<Document> {
    split_document(doc, pages)
}

/// Reorder pages. `order` must list every page exactly once.
pub fn reorder_document(doc: &Document, order: &[u32]) -> Result<Document> {
    let count = ordered_page_ids(doc).len();
    if order.len() != count {
        return Err(DrDocError::InvalidPageRange(format!(
            "reorder must list all {count} pages exactly once"
        )));
    }
    let unique: HashSet<u32> = order.iter().copied().collect();
    if unique.len() != order.len() {
        return Err(DrDocError::InvalidPageRange(
            "reorder lists a page more than once".to_owned(),
        ));
    }
    split_document(doc, order)
}

/// Delete `pages` (1-based). Refuses to delete every page.
pub fn delete_pages_document(doc: &Document, pages: &[u32]) -> Result<Document> {
    let count = crate::doc::page_count(doc);
    validate_pages(pages, count)?;
    let delete: HashSet<u32> = pages.iter().copied().collect();
    let remaining: Vec<u32> = (1..=count as u32).filter(|n| !delete.contains(n)).collect();
    if remaining.is_empty() {
        return Err(DrDocError::InvalidInput(
            "cannot delete every page in the document".to_owned(),
        ));
    }
    split_document(doc, &remaining)
}

/// Rotate pages by `degrees` (multiples of 90; negative allowed).
/// An empty `pages` slice means every page.
pub fn rotate_document(doc: &Document, pages: &[u32], degrees: i32) -> Result<Document> {
    let normalized = degrees.rem_euclid(360);
    if normalized % 90 != 0 {
        return Err(DrDocError::InvalidInput(
            "rotation must be a multiple of 90 degrees".to_owned(),
        ));
    }
    let count = crate::doc::page_count(doc);
    let targets: Vec<u32> = if pages.is_empty() {
        (1..=count as u32).collect()
    } else {
        validate_pages(pages, count)?;
        pages.to_vec()
    };
    let mut dst = doc.clone();
    let ordered = ordered_page_ids(&dst);
    for n in targets {
        let page_id = ordered[(n - 1) as usize];
        let obj = dst.get_object_mut(page_id).map_err(DrDocError::from)?;
        let dict = match obj {
            Object::Dictionary(d) => d,
            Object::Stream(s) => &mut s.dict,
            _ => continue,
        };
        let current = match dict.get(b"Rotate") {
            Ok(Object::Integer(v)) => *v as i32,
            _ => 0,
        };
        let next = (current + normalized).rem_euclid(360);
        dict.set("Rotate", Object::Integer(i64::from(next)));
    }
    Ok(dst)
}

/// One single-page document per page, in order (for bursting).
pub fn burst_document(doc: &Document) -> Result<Vec<Document>> {
    let mut skeleton = doc.clone();
    let _ = skeleton.delete_outlines();
    set_pages(&mut skeleton, &[])?;
    skeleton.prune_objects();
    skeleton.renumber_objects();

    let mut out = Vec::new();
    for page_id in ordered_page_ids(doc) {
        let mut single = skeleton.clone();
        let new_page = import_page(doc, &mut single, page_id)?;
        set_pages(&mut single, &[new_page])?;
        finish_rearranged(&mut single);
        out.push(single);
    }
    Ok(out)
}

/// Insert pages from `source` into `target` at 0-based position `at`
/// (clamped to the end). `source_pages` selects which source pages to
/// insert in order; `None` inserts the whole document.
pub fn insert_pages_from_document(
    target: &Document,
    source: &Document,
    at: usize,
    source_pages: Option<&[u32]>,
) -> Result<Document> {
    let mut dst = target.clone();
    let mut ids = ordered_page_ids(&dst);
    let src_ids: Vec<ObjectId> = match source_pages {
        Some(pages) => selection_ids(source, pages)?,
        None => ordered_page_ids(source),
    };
    let pos = at.min(ids.len());
    for (offset, src_id) in src_ids.iter().enumerate() {
        ids.insert(pos + offset, import_page(source, &mut dst, *src_id)?);
    }
    set_pages(&mut dst, &ids)?;
    finish_rearranged(&mut dst);
    Ok(dst)
}

// --- File operations -------------------------------------------------------

/// Merge files into `output` (or `<first>-merged.pdf`).
pub fn merge_files(
    inputs: &[PathBuf],
    output: Option<&Path>,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<PathBuf> {
    if inputs.is_empty() {
        return Err(DrDocError::InvalidInput("no documents to merge".to_owned()));
    }
    let mut docs = Vec::with_capacity(inputs.len());
    for (i, input) in inputs.iter().enumerate() {
        token.check()?;
        progress.on_progress(
            i as u64 + 1,
            inputs.len() as u64,
            "Loading documents to merge",
        );
        docs.push(load_document(input)?);
    }
    let mut merged = merge_documents(&docs)?;
    token.check()?;
    let target = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| derivative_path(&inputs[0], "merged"));
    save_document(&mut merged, &target)?;
    Ok(target)
}

/// Split `input` to the pages named by `spec` (e.g. `"1-3, 5"`).
pub fn split_file(
    input: &Path,
    output: Option<&Path>,
    spec: &str,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<PathBuf> {
    token.check()?;
    let doc = load_document(input)?;
    let pages = parse_page_ranges(spec, crate::doc::page_count(&doc))?;
    let mut out = split_document(&doc, &pages)?;
    token.check()?;
    progress.on_progress(1, 1, "Saving split document");
    let target = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| derivative_path(input, "split"));
    save_document(&mut out, &target)?;
    Ok(target)
}

/// Extract `pages` (1-based) from `input` into a new PDF.
pub fn extract_pages_file(
    input: &Path,
    output: Option<&Path>,
    pages: &[u32],
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<PathBuf> {
    token.check()?;
    let doc = load_document(input)?;
    let mut out = extract_pages_document(&doc, pages)?;
    token.check()?;
    progress.on_progress(1, 1, "Saving extracted pages");
    let target = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| derivative_path(input, "extracted"));
    save_document(&mut out, &target)?;
    Ok(target)
}

/// Burst every page of `input` into its own file inside `out_dir`,
/// named `<stem>-page-001.pdf`, `<stem>-page-002.pdf`, …
pub fn burst_file(
    input: &Path,
    out_dir: &Path,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<Vec<PathBuf>> {
    token.check()?;
    let doc = load_document(input)?;
    let singles = burst_document(&doc)?;
    std::fs::create_dir_all(out_dir).map_err(|e| crate::error::classify_io(&e, out_dir))?;
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "document".to_owned());
    let width = singles.len().to_string().len().max(3);
    let mut paths = Vec::with_capacity(singles.len());
    for (i, mut single) in singles.into_iter().enumerate() {
        token.check()?;
        progress.on_progress(
            i as u64 + 1,
            paths.capacity() as u64,
            "Writing single pages",
        );
        let target = out_dir.join(format!("{stem}-page-{:0width$}.pdf", i + 1, width = width));
        save_document(&mut single, &target)?;
        paths.push(target);
    }
    Ok(paths)
}

/// Reorder the pages of `input` according to `order` (1-based permutation).
pub fn reorder_file(
    input: &Path,
    output: Option<&Path>,
    order: &[u32],
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<PathBuf> {
    token.check()?;
    let doc = load_document(input)?;
    let mut out = reorder_document(&doc, order)?;
    token.check()?;
    progress.on_progress(1, 1, "Saving reordered document");
    let target = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| derivative_path(input, "reordered"));
    save_document(&mut out, &target)?;
    Ok(target)
}

/// Delete `pages` (1-based) from `input`.
pub fn delete_pages_file(
    input: &Path,
    output: Option<&Path>,
    pages: &[u32],
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<PathBuf> {
    token.check()?;
    let doc = load_document(input)?;
    let mut out = delete_pages_document(&doc, pages)?;
    token.check()?;
    progress.on_progress(1, 1, "Saving document without deleted pages");
    let target = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| derivative_path(input, "edited"));
    save_document(&mut out, &target)?;
    Ok(target)
}

/// Rotate `pages` (empty = all) in `input` by `degrees` (multiple of 90).
pub fn rotate_file(
    input: &Path,
    output: Option<&Path>,
    pages: &[u32],
    degrees: i32,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<PathBuf> {
    token.check()?;
    let doc = load_document(input)?;
    let mut out = rotate_document(&doc, pages, degrees)?;
    token.check()?;
    progress.on_progress(1, 1, "Saving rotated document");
    let target = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| derivative_path(input, "rotated"));
    save_document(&mut out, &target)?;
    Ok(target)
}
