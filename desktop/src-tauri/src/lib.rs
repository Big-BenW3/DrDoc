//! DrDoc desktop backend: thin Tauri commands over `drdoc-core`.
//!
//! Every command runs the blocking core operation on a blocking-task
//! thread, streams progress to the UI as `drdoc://progress` events, and
//! shares one cancellation token that the UI's Cancel button trips via
//! `cmd_cancel_current`. On startup, stale `drdoc-*` temp directories
//! from a crashed previous run are swept (zero-leftover guarantee).

// Tauri commands map 1:1 to JS arguments, so several legitimately take
// more than seven parameters. The limit would force artificial bundling.
#![allow(clippy::too_many_arguments)]

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use drdoc_core::{
    add_image_stamp_file, add_page_numbers_file, burst_file, compress_file_with_password,
    crop_file, delete_pages_document, derivative_path, fill_form_file, get_metadata,
    images_to_pdf_file, insert_pages_from_document, list_form_fields, load_document, merge_files,
    metadata_file, page_count, redact_text_file, reorder_document, replace_text_file,
    rotate_document, save_document, split_file, watermark_file, CancellationToken,
    CompressionPreset, CompressionReport, DocumentMetadata, FnProgress, FormFieldInfo,
    ImageStampOptions, ImagesToPdfOptions, PageCrop, PageNumberPosition, PageNumbersOptions,
    PageSize, ProgressSink, RedactionOptions, RedactionOutcome, StampPosition,
    TextReplacementOutcome, WatermarkOptions, WatermarkPosition,
};
use lopdf::{Document, Object, ObjectId};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

pub struct OpState {
    token: Mutex<CancellationToken>,
}

fn begin(state: &State<'_, OpState>) -> CancellationToken {
    let token = CancellationToken::new();
    if let Ok(mut slot) = state.token.lock() {
        *slot = token.clone();
    }
    token
}

/// Progress sink that forwards core progress to the UI as events.
fn progress_sink(app: &AppHandle) -> FnProgress<impl Fn(u64, u64, &str) + Send + Sync> {
    let app = app.clone();
    FnProgress::new(move |done, total, message| {
        let _ = app.emit(
            "drdoc://progress",
            serde_json::json!({ "done": done, "total": total, "message": message }),
        );
    })
}

/// Outcome of a compression run, returned to the UI for before/after display.
#[derive(Serialize)]
pub struct CompressOutcome {
    pub report: CompressionReport,
    pub output: PathBuf,
}

/// One page's display facts for the organizer grid.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageMeta {
    pub index: u32,
    pub width_pt: f64,
    pub height_pt: f64,
    pub rotation: i64,
    pub snippet: String,
}

#[derive(Deserialize)]
pub struct RotationEntry {
    pub page: u32,
    pub degrees: i32,
}

#[tauri::command]
fn cmd_cancel_current(state: State<'_, OpState>) {
    if let Ok(slot) = state.token.lock() {
        slot.cancel();
    }
}

#[tauri::command]
async fn cmd_compress_file(
    app: AppHandle,
    state: State<'_, OpState>,
    input: String,
    output: Option<String>,
    preset: String,
) -> Result<CompressOutcome, String> {
    let token = begin(&state);
    let preset: CompressionPreset = preset.parse().map_err(|e: String| e)?;
    tauri::async_runtime::spawn_blocking(move || {
        let progress = progress_sink(&app);
        let (report, path) = compress_file_with_password(
            Path::new(&input),
            output.as_deref().map(Path::new),
            preset,
            None,
            &token,
            &progress,
        )
        .map_err(|e| e.to_string())?;
        Ok(CompressOutcome {
            report,
            output: path,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_merge_files(
    app: AppHandle,
    state: State<'_, OpState>,
    inputs: Vec<String>,
    output: Option<String>,
) -> Result<PathBuf, String> {
    let token = begin(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let progress = progress_sink(&app);
        let paths: Vec<PathBuf> = inputs.iter().map(PathBuf::from).collect();
        merge_files(&paths, output.as_deref().map(Path::new), &token, &progress)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_split_file(
    app: AppHandle,
    state: State<'_, OpState>,
    input: String,
    output: Option<String>,
    pages: Option<String>,
    burst: bool,
    out_dir: Option<String>,
) -> Result<serde_json::Value, String> {
    let token = begin(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let progress = progress_sink(&app);
        if burst {
            let dir = match out_dir {
                Some(d) => PathBuf::from(d),
                None => {
                    let input_path = Path::new(&input);
                    let stem = input_path
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "document".to_owned());
                    match input_path.parent() {
                        Some(parent) if !parent.as_os_str().is_empty() => {
                            parent.join(format!("{stem}-pages"))
                        }
                        _ => PathBuf::from(format!("{stem}-pages")),
                    }
                }
            };
            let paths = burst_file(Path::new(&input), &dir, &token, &progress)
                .map_err(|e| e.to_string())?;
            return Ok(serde_json::json!({
                "outputs": paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
            }));
        }
        let spec = pages.ok_or_else(|| "missing page range".to_owned())?;
        let path = split_file(
            Path::new(&input),
            output.as_deref().map(Path::new),
            &spec,
            &token,
            &progress,
        )
        .map_err(|e| e.to_string())?;
        Ok(serde_json::json!({ "output": path.display().to_string() }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_watermark_file(
    app: AppHandle,
    state: State<'_, OpState>,
    input: String,
    output: Option<String>,
    text: String,
    opacity: f64,
    angle: f64,
    font_size: f64,
    position: String,
    pages: Option<String>,
) -> Result<PathBuf, String> {
    let token = begin(&state);
    let position: WatermarkPosition = position.parse().map_err(|e: String| e)?;
    tauri::async_runtime::spawn_blocking(move || {
        let progress = progress_sink(&app);
        let options = WatermarkOptions {
            text,
            opacity,
            angle_degrees: angle,
            font_size,
            position,
            pages,
        };
        watermark_file(
            Path::new(&input),
            output.as_deref().map(Path::new),
            &options,
            &token,
            &progress,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_images_to_pdf(
    app: AppHandle,
    state: State<'_, OpState>,
    inputs: Vec<String>,
    output: Option<String>,
    page_size: String,
    margin: f64,
) -> Result<PathBuf, String> {
    let token = begin(&state);
    let page_size: PageSize = page_size.parse().map_err(|e: String| e)?;
    tauri::async_runtime::spawn_blocking(move || {
        let progress = progress_sink(&app);
        let paths: Vec<PathBuf> = inputs.iter().map(PathBuf::from).collect();
        let options = ImagesToPdfOptions {
            page_size,
            margin_pt: margin,
            ..Default::default()
        };
        images_to_pdf_file(
            &paths,
            output.as_deref().map(Path::new),
            &options,
            &token,
            &progress,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_organize_file(
    app: AppHandle,
    state: State<'_, OpState>,
    input: String,
    output: Option<String>,
    order: Vec<u32>,
    rotations: Vec<RotationEntry>,
    deletions: Vec<u32>,
    insert_path: Option<String>,
    insert_at: i32,
) -> Result<PathBuf, String> {
    let token = begin(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let progress = progress_sink(&app);
        let input_path = Path::new(&input);
        let first = load_document(input_path).map_err(|e| e.to_string())?;
        let original_count = page_count(&first) as u32;

        // 1. Rotations (grouped by angle), still on original numbering.
        let mut doc = first;
        for degrees in [90, 180, 270] {
            let group: Vec<u32> = rotations
                .iter()
                .filter(|r| r.degrees.rem_euclid(360) == degrees)
                .map(|r| r.page)
                .collect();
            if !group.is_empty() {
                let token_ref = &token;
                token_ref.check().map_err(|e| e.to_string())?;
                progress.on_progress(0, 0, "Turning pages");
                doc = rotate_document(&doc, &group, degrees).map_err(|e| e.to_string())?;
            }
        }

        // 2. Deletions.
        if !deletions.is_empty() {
            doc = delete_pages_document(&doc, &deletions).map_err(|e| e.to_string())?;
        }

        // 3. Reorder: translate original page numbers to positions in the
        //    post-deletion document.
        let deleted: HashSet<u32> = deletions.iter().copied().collect();
        let remaining: Vec<u32> = (1..=original_count)
            .filter(|n| !deleted.contains(n))
            .collect();
        let position_of: std::collections::HashMap<u32, u32> = remaining
            .iter()
            .enumerate()
            .map(|(i, n)| (*n, i as u32 + 1))
            .collect();
        let permutation: Vec<u32> = order
            .iter()
            .map(|n| position_of.get(n).copied().unwrap_or(0))
            .collect();
        if permutation.iter().all(|&n| n > 0)
            && permutation
                != remaining
                    .iter()
                    .enumerate()
                    .map(|(i, _)| i as u32 + 1)
                    .collect::<Vec<_>>()
        {
            doc = reorder_document(&doc, &permutation).map_err(|e| e.to_string())?;
        }

        // 4. Optional insertion of another document's pages.
        if let Some(insert) = &insert_path {
            let src = load_document(std::path::Path::new(insert)).map_err(|e| e.to_string())?;
            let at = if insert_at < 0 {
                usize::MAX
            } else {
                insert_at as usize
            };
            progress.on_progress(0, 0, "Inserting pages");
            doc = insert_pages_from_document(&doc, &src, at, None).map_err(|e| e.to_string())?;
        }

        let target = output
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| derivative_path(input_path, "organized"));
        progress.on_progress(0, 0, "Saving organized copy");
        save_document(&mut doc, &target).map_err(|e| e.to_string())?;
        Ok(target)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Deserialize)]
pub struct FieldValue {
    pub name: String,
    pub value: String,
}

#[tauri::command]
fn cmd_get_metadata(path: String) -> Result<DocumentMetadata, String> {
    let doc = load_document(std::path::Path::new(&path)).map_err(|e| e.to_string())?;
    Ok(get_metadata(&doc))
}

#[tauri::command]
async fn cmd_set_metadata(
    app: AppHandle,
    state: State<'_, OpState>,
    input: String,
    output: Option<String>,
    title: Option<String>,
    author: Option<String>,
    subject: Option<String>,
    keywords: Option<String>,
    creator: Option<String>,
    producer: Option<String>,
) -> Result<PathBuf, String> {
    let token = begin(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let progress = progress_sink(&app);
        let metadata = DocumentMetadata {
            title,
            author,
            subject,
            keywords,
            creator,
            producer,
        };
        metadata_file(
            std::path::Path::new(&input),
            output.as_deref().map(std::path::Path::new),
            &metadata,
            &token,
            &progress,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_crop(
    app: AppHandle,
    state: State<'_, OpState>,
    input: String,
    output: Option<String>,
    pages: Option<String>,
    left: f64,
    bottom: f64,
    right: f64,
    top: f64,
) -> Result<PathBuf, String> {
    let token = begin(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let progress = progress_sink(&app);
        let crop = PageCrop {
            left,
            bottom,
            right,
            top,
        };
        crop_file(
            std::path::Path::new(&input),
            output.as_deref().map(std::path::Path::new),
            pages.as_deref(),
            &crop,
            &token,
            &progress,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_page_numbers(
    app: AppHandle,
    state: State<'_, OpState>,
    input: String,
    output: Option<String>,
    position: String,
    format: String,
    start_at: u32,
    font_size: f64,
    pages: Option<String>,
) -> Result<PathBuf, String> {
    let token = begin(&state);
    let position: PageNumberPosition = position.parse().map_err(|e: String| e)?;
    tauri::async_runtime::spawn_blocking(move || {
        let progress = progress_sink(&app);
        let options = PageNumbersOptions {
            position,
            format,
            start_at,
            font_size,
            pages,
        };
        add_page_numbers_file(
            std::path::Path::new(&input),
            output.as_deref().map(std::path::Path::new),
            &options,
            &token,
            &progress,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn cmd_list_form_fields(path: String) -> Result<Vec<FormFieldInfo>, String> {
    let doc = load_document(std::path::Path::new(&path)).map_err(|e| e.to_string())?;
    Ok(list_form_fields(&doc))
}

#[tauri::command]
async fn cmd_fill_form(
    app: AppHandle,
    state: State<'_, OpState>,
    input: String,
    output: Option<String>,
    values: Vec<FieldValue>,
) -> Result<PathBuf, String> {
    let token = begin(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let progress = progress_sink(&app);
        let pairs: Vec<(String, String)> = values.into_iter().map(|v| (v.name, v.value)).collect();
        fill_form_file(
            std::path::Path::new(&input),
            output.as_deref().map(std::path::Path::new),
            &pairs,
            &token,
            &progress,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_redact_text(
    app: AppHandle,
    state: State<'_, OpState>,
    input: String,
    output: Option<String>,
    search_text: String,
    pages: Option<String>,
) -> Result<RedactionOutcome, String> {
    let token = begin(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let progress = progress_sink(&app);
        let options = RedactionOptions { search_text, pages };
        redact_text_file(
            std::path::Path::new(&input),
            output.as_deref().map(std::path::Path::new),
            &options,
            &token,
            &progress,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_replace_text(
    app: AppHandle,
    state: State<'_, OpState>,
    input: String,
    output: Option<String>,
    search: String,
    replacement: String,
    pages: Option<String>,
) -> Result<TextReplacementOutcome, String> {
    let token = begin(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let progress = progress_sink(&app);
        replace_text_file(
            std::path::Path::new(&input),
            output.as_deref().map(std::path::Path::new),
            &search,
            &replacement,
            pages.as_deref(),
            &token,
            &progress,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_sign_pdf(
    app: AppHandle,
    state: State<'_, OpState>,
    input: String,
    output: Option<String>,
    png_base64: String,
    position: String,
    width_pt: f64,
    pages: Option<String>,
) -> Result<PathBuf, String> {
    let token = begin(&state);
    let position: StampPosition = position.parse().map_err(|e: String| e)?;
    tauri::async_runtime::spawn_blocking(move || {
        let progress = progress_sink(&app);
        let png_bytes = STANDARD
            .decode(png_base64.as_bytes())
            .map_err(|_| "signature image data is invalid".to_owned())?;
        let options = ImageStampOptions {
            position,
            width_pt,
            opacity: 1.0,
            pages,
        };
        add_image_stamp_file(
            std::path::Path::new(&input),
            output.as_deref().map(std::path::Path::new),
            &png_bytes,
            &options,
            &token,
            &progress,
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn cmd_inspect_pages(path: String) -> Result<Vec<PageMeta>, String> {
    let doc = load_document(Path::new(&path)).map_err(|e| e.to_string())?;
    let pages = doc.get_pages();
    let mut out = Vec::with_capacity(pages.len());
    for (number, page_id) in &pages {
        let (width, height) = page_size(&doc, *page_id);
        let rotation = page_rotation(&doc, *page_id);
        let snippet = doc
            .extract_text(&[*number])
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let snippet: String = snippet.chars().take(140).collect();
        out.push(PageMeta {
            index: *number,
            width_pt: width,
            height_pt: height,
            rotation,
            snippet,
        });
    }
    Ok(out)
}

/// Clone a dictionary, dereferencing references and stream dicts.
fn owned_dict(doc: &Document, obj: &Object) -> lopdf::Dictionary {
    match obj {
        Object::Dictionary(d) => d.clone(),
        Object::Stream(s) => s.dict.clone(),
        Object::Reference(id) => match doc.get_object(*id) {
            Ok(inner) => owned_dict(doc, inner),
            Err(_) => lopdf::Dictionary::new(),
        },
        _ => lopdf::Dictionary::new(),
    }
}

/// The page's own dictionary, if it can be read.
fn page_dict(doc: &Document, page_id: ObjectId) -> Option<lopdf::Dictionary> {
    doc.get_object(page_id).ok().map(|o| owned_dict(doc, o))
}

/// Page size in points from MediaBox, walking up inherited parents.
fn page_size(doc: &Document, page_id: ObjectId) -> (f64, f64) {
    let mut current = Some(page_id);
    while let Some(id) = current {
        let Some(dict) = page_dict(doc, id) else {
            break;
        };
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
                return ((nums[2] - nums[0]).abs(), (nums[3] - nums[1]).abs());
            }
        }
        current = match dict.get(b"Parent") {
            Ok(Object::Reference(parent)) => Some(*parent),
            _ => None,
        };
    }
    (612.0, 792.0)
}

/// The page's /Rotate value in degrees (0 when unset).
fn page_rotation(doc: &Document, page_id: ObjectId) -> i64 {
    match page_dict(doc, page_id) {
        Some(dict) => match dict.get(b"Rotate") {
            Ok(Object::Integer(v)) => *v,
            _ => 0,
        },
        None => 0,
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(OpState {
            token: Mutex::new(CancellationToken::new()),
        })
        .setup(|_| {
            let _ = drdoc_core::sweep_stale_default();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            cmd_compress_file,
            cmd_merge_files,
            cmd_split_file,
            cmd_watermark_file,
            cmd_images_to_pdf,
            cmd_organize_file,
            cmd_inspect_pages,
            cmd_cancel_current,
            cmd_get_metadata,
            cmd_set_metadata,
            cmd_crop,
            cmd_page_numbers,
            cmd_list_form_fields,
            cmd_fill_form,
            cmd_redact_text,
            cmd_replace_text,
            cmd_sign_pdf
        ])
        .run(tauri::generate_context!())
        .expect("error while running DrDoc");
}
