//! Everyday page/document editing (FR-2/FR-3 support): crop boxes,
//! document metadata, and interactive form filling.
//!
//! Everything here returns a new document (or writes a derivative file);
//! source files are never mutated.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use lopdf::{Dictionary, Document, Object, ObjectId};
use serde::{Deserialize, Serialize};

use crate::doc::{derivative_path, load_document, page_count, save_document};
use crate::error::{DrDocError, Result};
use crate::pages::{ordered_page_ids, parse_page_ranges};
use crate::progress::{CancellationToken, ProgressSink};

// --- Shared helpers ---------------------------------------------------------

pub(crate) fn owned_dict(doc: &Document, obj: &Object) -> Dictionary {
    match obj {
        Object::Dictionary(d) => d.clone(),
        Object::Stream(s) => s.dict.clone(),
        Object::Reference(id) => match doc.get_object(*id) {
            Ok(inner) => owned_dict(doc, inner),
            Err(_) => Dictionary::new(),
        },
        _ => Dictionary::new(),
    }
}

/// Encode a string as PDF text-string bytes (ASCII literal, or UTF-16BE
/// with BOM for anything non-ASCII).
pub(crate) fn encode_pdf_string(s: &str) -> Vec<u8> {
    if s.is_ascii() {
        s.as_bytes().to_vec()
    } else {
        let mut out = vec![0xFE, 0xFF];
        for unit in s.encode_utf16() {
            out.extend_from_slice(&unit.to_be_bytes());
        }
        out
    }
}

/// Decode PDF text-string bytes (UTF-16BE with BOM, else lossy/ASCII).
pub(crate) fn decode_pdf_string(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        match std::str::from_utf8(bytes) {
            Ok(s) => s.to_owned(),
            Err(_) => bytes.iter().map(|b| *b as char).collect(),
        }
    }
}

fn string_value(dict: &Dictionary, key: &[u8]) -> Option<String> {
    match dict.get(key) {
        Ok(Object::String(bytes, _)) => Some(decode_pdf_string(bytes)),
        _ => None,
    }
}

fn name_value(dict: &Dictionary, key: &[u8]) -> Option<String> {
    match dict.get(key) {
        Ok(Object::Name(n)) => Some(String::from_utf8_lossy(n).into_owned()),
        _ => None,
    }
}

fn media_box_4(doc: &Document, page_id: ObjectId) -> Option<[f64; 4]> {
    let mut current = Some(page_id);
    while let Some(id) = current {
        let obj = doc.get_object(id).ok()?;
        let dict = owned_dict(doc, obj);
        if let Ok(Object::Array(items)) = dict.get(b"MediaBox") {
            let nums: Vec<f64> = items
                .iter()
                .filter_map(|item| match item {
                    Object::Integer(i) => Some(*i as f64),
                    Object::Real(r) => Some(*r),
                    Object::Reference(rid) => match doc.get_object(*rid) {
                        Ok(Object::Integer(i)) => Some(*i as f64),
                        Ok(Object::Real(r)) => Some(*r),
                        _ => None,
                    },
                    _ => None,
                })
                .collect();
            if nums.len() >= 4 {
                return Some([nums[0], nums[1], nums[2], nums[3]]);
            }
        }
        current = match dict.get(b"Parent") {
            Ok(Object::Reference(parent)) => Some(*parent),
            _ => None,
        };
    }
    None
}

// --- Crop -------------------------------------------------------------------

/// Amounts to trim from each page edge, in PDF points (1/72 inch).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageCrop {
    /// Trim from the left edge.
    pub left: f64,
    /// Trim from the bottom edge.
    pub bottom: f64,
    /// Trim from the right edge.
    pub right: f64,
    /// Trim from the top edge.
    pub top: f64,
}

/// Return a copy of `doc` with a CropBox applied to the selected pages
/// (`pages` is a range spec like `"1-3, 5"`, or `None` for all pages).
/// The crop is relative to each page's MediaBox; content is not deleted,
/// only the visible page area shrinks (standard PDF crop behaviour).
pub fn crop_document(
    doc: &Document,
    pages: Option<&str>,
    crop: &PageCrop,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<Document> {
    for (label, value) in [
        ("left", crop.left),
        ("bottom", crop.bottom),
        ("right", crop.right),
        ("top", crop.top),
    ] {
        if !value.is_finite() || value < 0.0 {
            return Err(DrDocError::InvalidInput(format!(
                "crop amount for the {label} edge must be zero or more"
            )));
        }
    }
    let count = page_count(doc);
    let targets: Vec<u32> = match pages {
        Some(spec) => parse_page_ranges(spec, count)?,
        None => (1..=count as u32).collect(),
    };
    let mut dst = doc.clone();
    let ordered = ordered_page_ids(&dst);
    let total = targets.len() as u64;
    for (i, &n) in targets.iter().enumerate() {
        token.check()?;
        progress.on_progress(i as u64 + 1, total, "Cropping page");
        let page_id = ordered[(n - 1) as usize];
        let Some([x0, y0, x1, y1]) = media_box_4(&dst, page_id) else {
            continue;
        };
        let (nx0, ny0, nx1, ny1) = (
            x0 + crop.left,
            y0 + crop.bottom,
            x1 - crop.right,
            y1 - crop.top,
        );
        if nx1 <= nx0 || ny1 <= ny0 {
            return Err(DrDocError::InvalidInput(format!(
                "crop is larger than page {n}; nothing would remain visible"
            )));
        }
        let obj = dst.get_object_mut(page_id).map_err(DrDocError::from)?;
        let dict = match obj {
            Object::Dictionary(d) => d,
            Object::Stream(s) => &mut s.dict,
            _ => continue,
        };
        dict.set(
            "CropBox",
            Object::Array(vec![
                Object::Real(nx0),
                Object::Real(ny0),
                Object::Real(nx1),
                Object::Real(ny1),
            ]),
        );
    }
    Ok(dst)
}

/// Crop the PDF at `input`; output defaults to `<name>-cropped.pdf`.
pub fn crop_file(
    input: &Path,
    output: Option<&Path>,
    pages: Option<&str>,
    crop: &PageCrop,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<PathBuf> {
    token.check()?;
    let doc = load_document(input)?;
    let mut out = crop_document(&doc, pages, crop, token, progress)?;
    token.check()?;
    let target = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| derivative_path(input, "cropped"));
    save_document(&mut out, &target)?;
    Ok(target)
}

// --- Metadata -----------------------------------------------------------------

/// Document information fields. `None` leaves a field unchanged when
/// setting; `Some("")` clears it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentMetadata {
    /// Document title.
    pub title: Option<String>,
    /// Main author.
    pub author: Option<String>,
    /// Subject/topic.
    pub subject: Option<String>,
    /// Keywords (free text).
    pub keywords: Option<String>,
    /// Creating application.
    pub creator: Option<String>,
    /// Producing tool/library.
    pub producer: Option<String>,
}

type MetadataField = fn(&DocumentMetadata) -> &Option<String>;

const METADATA_KEYS: [(&[u8], MetadataField); 6] = [
    (b"Title", |m| &m.title),
    (b"Author", |m| &m.author),
    (b"Subject", |m| &m.subject),
    (b"Keywords", |m| &m.keywords),
    (b"Creator", |m| &m.creator),
    (b"Producer", |m| &m.producer),
];

fn info_dict(doc: &Document) -> Option<Dictionary> {
    match doc.trailer.get(b"Info") {
        Ok(obj) => Some(owned_dict(doc, obj)),
        Err(_) => None,
    }
}

/// Read the document information dictionary fields.
pub fn get_metadata(doc: &Document) -> DocumentMetadata {
    let dict = info_dict(doc).unwrap_or_default();
    let get = |key: &[u8]| string_value(&dict, key);
    DocumentMetadata {
        title: get(b"Title"),
        author: get(b"Author"),
        subject: get(b"Subject"),
        keywords: get(b"Keywords"),
        creator: get(b"Creator"),
        producer: get(b"Producer"),
    }
}

/// Return a copy of `doc` with metadata fields applied (empty clears).
pub fn set_metadata_document(doc: &Document, metadata: &DocumentMetadata) -> Result<Document> {
    if METADATA_KEYS.iter().all(|(_, get)| get(metadata).is_none()) {
        return Ok(doc.clone());
    }
    let mut dst = doc.clone();
    // Locate or create the Info dictionary object.
    let info_id = match dst.trailer.get(b"Info") {
        Ok(Object::Reference(id)) => Some(*id),
        _ => None,
    };
    let info_id = match info_id {
        Some(id) => id,
        None => {
            let id = dst.add_object(Object::Dictionary(Dictionary::new()));
            dst.trailer.set("Info", Object::Reference(id));
            id
        }
    };
    let obj = dst.get_object_mut(info_id).map_err(DrDocError::from)?;
    let dict = match obj {
        Object::Dictionary(d) => d,
        Object::Stream(s) => &mut s.dict,
        _ => {
            return Err(DrDocError::Pdf(
                "document Info object is not a dictionary".to_owned(),
            ));
        }
    };
    for (key, get) in METADATA_KEYS {
        if let Some(value) = get(metadata) {
            make_string_entry(dict, key, value);
        }
    }
    Ok(dst)
}

fn make_string_entry(dict: &mut Dictionary, key: &[u8], value: &str) {
    if value.is_empty() {
        dict.remove(key);
    } else {
        dict.set(
            key,
            Object::String(encode_pdf_string(value), lopdf::StringFormat::Literal),
        );
    }
}

/// Set metadata on the PDF at `input`; output defaults to
/// `<name>-edited.pdf`.
pub fn metadata_file(
    input: &Path,
    output: Option<&Path>,
    metadata: &DocumentMetadata,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<PathBuf> {
    token.check()?;
    let doc = load_document(input)?;
    let mut out = set_metadata_document(&doc, metadata)?;
    token.check()?;
    progress.on_progress(1, 1, "Saving document details");
    let target = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| derivative_path(input, "edited"));
    save_document(&mut out, &target)?;
    Ok(target)
}

// --- Form filling -------------------------------------------------------------

/// One interactive form field found in a document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormFieldInfo {
    /// Dotted field name (AcroForm partial names joined with '.').
    pub name: String,
    /// Field kind: "text", "checkbox", "choice", "signature", or "other".
    pub field_type: String,
    /// Current value ("Yes"/"Off" for checkboxes).
    pub value: String,
}

fn field_type_name(ft: &str) -> String {
    match ft {
        "Tx" => "text",
        "Btn" => "checkbox",
        "Ch" => "choice",
        "Sig" => "signature",
        _ => "other",
    }
    .to_owned()
}

fn collect_fields(
    doc: &Document,
    id: ObjectId,
    prefix: &str,
    inherited_ft: Option<String>,
    out: &mut Vec<(String, ObjectId, String, String)>,
) {
    let Ok(obj) = doc.get_object(id) else { return };
    let dict = owned_dict(doc, obj);
    let own_name = string_value(&dict, b"T");
    let full_name = match &own_name {
        Some(part) if prefix.is_empty() => part.clone(),
        Some(part) => format!("{prefix}.{part}"),
        None => prefix.to_owned(),
    };
    let ft = name_value(&dict, b"FT").or(inherited_ft);
    if let (Some(ft_name), Some(_)) = (&ft, &own_name) {
        let value = string_value(&dict, b"V").unwrap_or_default();
        out.push((full_name.clone(), id, ft_name.clone(), value));
        return;
    }
    if let Ok(Object::Array(kids)) = dict.get(b"Kids") {
        for kid in kids {
            if let Object::Reference(kid_id) = kid {
                collect_fields(doc, *kid_id, &full_name, ft.clone(), out);
            }
        }
    }
}

fn form_field_entries(doc: &Document) -> Vec<(String, ObjectId, String, String)> {
    let mut out = Vec::new();
    let Ok(catalog) = doc.catalog() else {
        return out;
    };
    let Ok(acroform_obj) = catalog.get(b"AcroForm") else {
        return out;
    };
    let acroform = owned_dict(doc, acroform_obj);
    if let Ok(Object::Array(fields)) = acroform.get(b"Fields") {
        for field in fields {
            if let Object::Reference(id) = field {
                collect_fields(doc, *id, "", None, &mut out);
            }
        }
    }
    out
}

/// List the interactive form fields in `doc`, in document order.
pub fn list_form_fields(doc: &Document) -> Vec<FormFieldInfo> {
    form_field_entries(doc)
        .into_iter()
        .map(|(name, _, ft, value)| FormFieldInfo {
            name,
            field_type: field_type_name(&ft),
            value,
        })
        .collect()
}

/// Return a copy of `doc` with the given form fields filled in.
/// Unknown field names are rejected. Appearance streams are left to the
/// viewer by setting `/NeedAppearances` on the AcroForm.
pub fn fill_form_document(
    doc: &Document,
    values: &[(String, String)],
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<Document> {
    let entries = form_field_entries(doc);
    let by_name: HashMap<&str, ObjectId> = entries
        .iter()
        .map(|(name, id, _, _)| (name.as_str(), *id))
        .collect();
    for (name, _) in values {
        if !by_name.contains_key(name.as_str()) {
            return Err(DrDocError::InvalidInput(format!(
                "this PDF has no form field named '{name}'"
            )));
        }
    }
    let mut dst = doc.clone();
    let total = values.len() as u64;
    for (i, (name, value)) in values.iter().enumerate() {
        token.check()?;
        progress.on_progress(i as u64 + 1, total, "Filling form field");
        let id = by_name[name.as_str()];
        let obj = dst.get_object_mut(id).map_err(DrDocError::from)?;
        let dict = match obj {
            Object::Dictionary(d) => d,
            Object::Stream(s) => &mut s.dict,
            _ => continue,
        };
        dict.set(
            "V",
            Object::String(encode_pdf_string(value), lopdf::StringFormat::Literal),
        );
    }
    // Ask viewers to regenerate field appearances from the new values.
    if let Ok(catalog) = dst.catalog_mut() {
        let acro_id = match catalog.get(b"AcroForm") {
            Ok(Object::Reference(id)) => Some(*id),
            _ => None,
        };
        if let Some(id) = acro_id
            && let Ok(obj) = dst.get_object_mut(id)
        {
            let dict = match obj {
                Object::Dictionary(d) => d,
                Object::Stream(s) => &mut s.dict,
                _ => return Ok(dst),
            };
            dict.set("NeedAppearances", Object::Boolean(true));
        }
    }
    Ok(dst)
}

/// Fill form fields in the PDF at `input`; output defaults to
/// `<name>-filled.pdf`.
pub fn fill_form_file(
    input: &Path,
    output: Option<&Path>,
    values: &[(String, String)],
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<PathBuf> {
    token.check()?;
    let doc = load_document(input)?;
    let mut out = fill_form_document(&doc, values, token, progress)?;
    token.check()?;
    let target = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| derivative_path(input, "filled"));
    save_document(&mut out, &target)?;
    Ok(target)
}
