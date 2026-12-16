//! Text watermarking (FR-3.1).
//!
//! Adds a diagonal (default), header, or footer text watermark drawn on
//! top of existing page content, with adjustable opacity, rotation, font
//! size, and page selection. The watermark is ordinary page text placed
//! under a transparent ExtGState, so it stays selectable/copyable in the
//! output — use *True Redact* (frontend step), not watermarking, to hide
//! content.

use std::path::{Path, PathBuf};

use lopdf::content::Operation;
use lopdf::{Dictionary, Document, Object, ObjectId};

use crate::compress::images::page_resources;
use crate::doc::{derivative_path, load_document, page_count, save_document};
use crate::error::{DrDocError, Result};
use crate::pages::{ordered_page_ids, parse_page_ranges};
use crate::progress::{CancellationToken, ProgressSink};

/// Where on the page the watermark sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatermarkPosition {
    /// Rotated text across the page centre.
    Center,
    /// Horizontal text along the top edge.
    Header,
    /// Horizontal text along the bottom edge.
    Footer,
}

impl std::str::FromStr for WatermarkPosition {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "center" | "centre" | "diagonal" => Ok(Self::Center),
            "header" | "top" => Ok(Self::Header),
            "footer" | "bottom" => Ok(Self::Footer),
            other => Err(format!(
                "unknown watermark position '{other}' (expected center, header, or footer)"
            )),
        }
    }
}

/// Options for [`watermark_document`].
#[derive(Debug, Clone)]
pub struct WatermarkOptions {
    /// Text to draw, e.g. `"DRAFT"` or `"CONFIDENTIAL"`.
    pub text: String,
    /// Opacity from 0.0 (invisible) to 1.0 (solid).
    pub opacity: f64,
    /// Rotation in degrees for the centre position.
    pub angle_degrees: f64,
    /// Font size in points.
    pub font_size: f64,
    /// Page placement.
    pub position: WatermarkPosition,
    /// Page-range spec (`"1-3, 5"`), or `None` for every page.
    pub pages: Option<String>,
}

impl Default for WatermarkOptions {
    fn default() -> Self {
        Self {
            text: String::new(),
            opacity: 0.3,
            angle_degrees: 45.0,
            font_size: 48.0,
            position: WatermarkPosition::Center,
            pages: None,
        }
    }
}

impl WatermarkOptions {
    fn validate(&self) -> Result<()> {
        if self.text.trim().is_empty() {
            return Err(DrDocError::InvalidInput(
                "watermark text is empty".to_owned(),
            ));
        }
        if !(0.0..=1.0).contains(&self.opacity) {
            return Err(DrDocError::InvalidInput(format!(
                "watermark opacity must be between 0 and 1 (got {})",
                self.opacity
            )));
        }
        if self.font_size <= 0.0 || !self.font_size.is_finite() {
            return Err(DrDocError::InvalidInput(format!(
                "watermark font size must be positive (got {})",
                self.font_size
            )));
        }
        if !self.angle_degrees.is_finite() {
            return Err(DrDocError::InvalidInput(
                "watermark angle must be a number".to_owned(),
            ));
        }
        Ok(())
    }
}

/// Return a copy of `doc` with the watermark applied.
pub fn watermark_document(
    doc: &Document,
    options: &WatermarkOptions,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<Document> {
    options.validate()?;
    let count = page_count(doc);
    let targets: Vec<u32> = match &options.pages {
        Some(spec) => parse_page_ranges(spec, count)?,
        None => (1..=count as u32).collect(),
    };

    let mut dst = doc.clone();
    let font_id = {
        let mut font = Dictionary::new();
        font.set("Type", Object::Name(b"Font".to_vec()));
        font.set("Subtype", Object::Name(b"Type1".to_vec()));
        font.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
        font.set("Encoding", Object::Name(b"WinAnsiEncoding".to_vec()));
        dst.add_object(Object::Dictionary(font))
    };
    let gs_id = {
        let mut gs = Dictionary::new();
        gs.set("Type", Object::Name(b"ExtGState".to_vec()));
        gs.set("CA", Object::Real(options.opacity));
        gs.set("ca", Object::Real(options.opacity));
        dst.add_object(Object::Dictionary(gs))
    };

    let ordered = ordered_page_ids(&dst);
    let total = targets.len() as u64;
    for (i, &n) in targets.iter().enumerate() {
        token.check()?;
        progress.on_progress(i as u64 + 1, total, "Adding watermark");
        let page_id = ordered[(n - 1) as usize];
        ensure_watermark_resources(&mut dst, page_id, font_id, gs_id)?;
        let ops = build_operations(&dst, page_id, options);
        dst.add_to_page_content(page_id, lopdf::content::Content { operations: ops })
            .map_err(DrDocError::from)?;
    }
    Ok(dst)
}

/// Watermark the PDF at `input`; output defaults to `<name>-watermarked.pdf`.
pub fn watermark_file(
    input: &Path,
    output: Option<&Path>,
    options: &WatermarkOptions,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<PathBuf> {
    token.check()?;
    let doc = load_document(input)?;
    let mut out = watermark_document(&doc, options, token, progress)?;
    token.check()?;
    let target = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| derivative_path(input, "watermarked"));
    save_document(&mut out, &target)?;
    Ok(target)
}

fn owned_dict(doc: &Document, obj: &Object) -> Dictionary {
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

/// Give the page its own Resources dictionary containing the watermark
/// font and graphics state (inherited/shared resource dicts are cloned,
/// never mutated in place).
fn ensure_watermark_resources(
    doc: &mut Document,
    page_id: ObjectId,
    font_id: ObjectId,
    gs_id: ObjectId,
) -> Result<()> {
    let mut resources = page_resources(doc, page_id).unwrap_or_default();
    let mut fonts = match resources.get(b"Font") {
        Ok(existing) => owned_dict(doc, existing),
        Err(_) => Dictionary::new(),
    };
    fonts.set("DrDocWMFont", Object::Reference(font_id));
    resources.set("Font", Object::Dictionary(fonts));

    let mut states = match resources.get(b"ExtGState") {
        Ok(existing) => owned_dict(doc, existing),
        Err(_) => Dictionary::new(),
    };
    states.set("DrDocWM", Object::Reference(gs_id));
    resources.set("ExtGState", Object::Dictionary(states));

    let obj = doc.get_object_mut(page_id).map_err(DrDocError::from)?;
    let dict = match obj {
        Object::Dictionary(d) => d,
        Object::Stream(s) => &mut s.dict,
        _ => {
            return Err(DrDocError::Pdf(
                "page object is not a dictionary".to_owned(),
            ));
        }
    };
    dict.set("Resources", Object::Dictionary(resources));
    Ok(())
}

fn page_size(doc: &Document, page_id: ObjectId) -> (f64, f64) {
    let mut current = Some(page_id);
    while let Some(id) = current {
        let Ok(obj) = doc.get_object(id) else { break };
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

/// Where page numbers are stamped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageNumberPosition {
    /// Centred along the top edge.
    TopCenter,
    /// Centred along the bottom edge.
    BottomCenter,
    /// Bottom-right corner.
    BottomRight,
}

impl std::str::FromStr for PageNumberPosition {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "top-center" | "top" => Ok(Self::TopCenter),
            "bottom-center" | "bottom" => Ok(Self::BottomCenter),
            "bottom-right" | "right" => Ok(Self::BottomRight),
            other => Err(format!(
                "unknown page number position '{other}' (expected top-center, bottom-center, or bottom-right)"
            )),
        }
    }
}

/// Options for [`add_page_numbers_document`].
#[derive(Debug, Clone)]
pub struct PageNumbersOptions {
    /// Where the numbers go.
    pub position: PageNumberPosition,
    /// Template containing `{page}` and optionally `{pages}`.
    pub format: String,
    /// Number shown on the first page (usually 1).
    pub start_at: u32,
    /// Font size in points.
    pub font_size: f64,
    /// Page-range spec, or `None` for every page.
    pub pages: Option<String>,
}

impl Default for PageNumbersOptions {
    fn default() -> Self {
        Self {
            position: PageNumberPosition::BottomCenter,
            format: "{page}".to_owned(),
            start_at: 1,
            font_size: 11.0,
            pages: None,
        }
    }
}

/// Return a copy of `doc` with page numbers stamped on the selected pages.
pub fn add_page_numbers_document(
    doc: &Document,
    options: &PageNumbersOptions,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<Document> {
    if !options.format.contains("{page}") {
        return Err(DrDocError::InvalidInput(
            "page number format must contain {page}".to_owned(),
        ));
    }
    if options.font_size <= 0.0 || !options.font_size.is_finite() {
        return Err(DrDocError::InvalidInput(format!(
            "page number size must be positive (got {})",
            options.font_size
        )));
    }
    let count = page_count(doc);
    let targets: Vec<u32> = match &options.pages {
        Some(spec) => parse_page_ranges(spec, count)?,
        None => (1..=count as u32).collect(),
    };
    let mut dst = doc.clone();
    let font_id = {
        let mut font = Dictionary::new();
        font.set("Type", Object::Name(b"Font".to_vec()));
        font.set("Subtype", Object::Name(b"Type1".to_vec()));
        font.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
        font.set("Encoding", Object::Name(b"WinAnsiEncoding".to_vec()));
        dst.add_object(Object::Dictionary(font))
    };
    let gs_id = {
        let mut gs = Dictionary::new();
        gs.set("Type", Object::Name(b"ExtGState".to_vec()));
        gs.set("CA", Object::Real(1.0));
        gs.set("ca", Object::Real(1.0));
        dst.add_object(Object::Dictionary(gs))
    };
    let ordered = ordered_page_ids(&dst);
    let total = targets.len() as u64;
    for (i, &n) in targets.iter().enumerate() {
        token.check()?;
        progress.on_progress(i as u64 + 1, total, "Adding page numbers");
        let page_id = ordered[(n - 1) as usize];
        ensure_watermark_resources(&mut dst, page_id, font_id, gs_id)?;
        let shown = options.start_at + (n - 1);
        let text = options
            .format
            .replace("{pages}", &count.to_string())
            .replace("{page}", &shown.to_string());
        let ops = build_number_operations(&dst, page_id, options, &text);
        dst.add_to_page_content(page_id, lopdf::content::Content { operations: ops })
            .map_err(DrDocError::from)?;
    }
    Ok(dst)
}

/// Add page numbers to the PDF at `input`; output defaults to
/// `<name>-numbered.pdf`.
pub fn add_page_numbers_file(
    input: &Path,
    output: Option<&Path>,
    options: &PageNumbersOptions,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<PathBuf> {
    token.check()?;
    let doc = load_document(input)?;
    let mut out = add_page_numbers_document(&doc, options, token, progress)?;
    token.check()?;
    let target = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| derivative_path(input, "numbered"));
    save_document(&mut out, &target)?;
    Ok(target)
}

fn build_number_operations(
    doc: &Document,
    page_id: ObjectId,
    options: &PageNumbersOptions,
    text: &str,
) -> Vec<Operation> {
    let (page_w, page_h) = page_size(doc, page_id);
    let est_width = options.font_size * 0.55 * text.chars().count() as f64;
    let margin = 30.0f64;
    let (x, y) = match options.position {
        PageNumberPosition::TopCenter => (
            page_w / 2.0 - est_width / 2.0,
            page_h - margin - options.font_size,
        ),
        PageNumberPosition::BottomCenter => (page_w / 2.0 - est_width / 2.0, margin),
        PageNumberPosition::BottomRight => (page_w - margin - est_width, margin),
    };
    vec![
        Operation::new("q", vec![]),
        Operation::new("gs", vec![Object::Name(b"DrDocWM".to_vec())]),
        Operation::new("g", vec![Object::Real(0.3)]),
        Operation::new("BT", vec![]),
        Operation::new(
            "Tf",
            vec![
                Object::Name(b"DrDocWMFont".to_vec()),
                Object::Real(options.font_size),
            ],
        ),
        Operation::new("Td", vec![Object::Real(x), Object::Real(y)]),
        Operation::new(
            "Tj",
            vec![Object::String(
                text.as_bytes().to_vec(),
                lopdf::StringFormat::Literal,
            )],
        ),
        Operation::new("ET", vec![]),
        Operation::new("Q", vec![]),
    ]
}

/// Where an image stamp (signature) is placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StampPosition {
    /// Bottom-right corner.
    BottomRight,
    /// Bottom-left corner.
    BottomLeft,
    /// Top-right corner.
    TopRight,
    /// Top-left corner.
    TopLeft,
    /// Page centre.
    Center,
}

impl std::str::FromStr for StampPosition {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "bottom-right" | "right" => Ok(Self::BottomRight),
            "bottom-left" | "left" => Ok(Self::BottomLeft),
            "top-right" => Ok(Self::TopRight),
            "top-left" => Ok(Self::TopLeft),
            "center" | "centre" => Ok(Self::Center),
            other => Err(format!(
                "unknown stamp position '{other}' (expected bottom-right, bottom-left, top-right, top-left, or center)"
            )),
        }
    }
}

/// Options for [`add_image_stamp_document`].
#[derive(Debug, Clone)]
pub struct ImageStampOptions {
    /// Corner/centre placement on each page.
    pub position: StampPosition,
    /// Stamp width in points (height follows the image aspect ratio).
    pub width_pt: f64,
    /// Opacity from 0.0 to 1.0.
    pub opacity: f64,
    /// Page-range spec, or `None` for every page.
    pub pages: Option<String>,
}

impl Default for ImageStampOptions {
    fn default() -> Self {
        Self {
            position: StampPosition::BottomRight,
            width_pt: 160.0,
            opacity: 1.0,
            pages: None,
        }
    }
}

/// Stamp an image (for example a captured signature PNG, transparency
/// preserved via an SMask) onto the selected pages of a copy of `doc`.
pub fn add_image_stamp_document(
    doc: &Document,
    png_bytes: &[u8],
    options: &ImageStampOptions,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<Document> {
    if options.width_pt <= 0.0 || !options.width_pt.is_finite() {
        return Err(DrDocError::InvalidInput(format!(
            "stamp width must be positive (got {})",
            options.width_pt
        )));
    }
    if !(0.0..=1.0).contains(&options.opacity) {
        return Err(DrDocError::InvalidInput(format!(
            "stamp opacity must be between 0 and 1 (got {})",
            options.opacity
        )));
    }
    let decoded = image::ImageReader::new(std::io::Cursor::new(png_bytes))
        .with_guessed_format()
        .map_err(|e| DrDocError::InvalidInput(format!("stamp image could not be read: {e}")))?
        .decode()
        .map_err(|e| DrDocError::InvalidInput(format!("stamp image could not be decoded: {e}")))?;
    let rgba = decoded.to_rgba8();
    let (img_w, img_h) = (rgba.width(), rgba.height());
    if img_w == 0 || img_h == 0 {
        return Err(DrDocError::InvalidInput(
            "stamp image has no pixels".to_owned(),
        ));
    }
    let stamp_h = options.width_pt * f64::from(img_h) / f64::from(img_w);

    let count = page_count(doc);
    let targets: Vec<u32> = match &options.pages {
        Some(spec) => parse_page_ranges(spec, count)?,
        None => (1..=count as u32).collect(),
    };

    let mut dst = doc.clone();

    // Alpha (SMask) stream first so the image object can reference it.
    let mut alpha_raw = Vec::with_capacity((img_w * img_h) as usize);
    let mut rgb_raw = Vec::with_capacity((img_w * img_h * 3) as usize);
    for px in rgba.pixels() {
        rgb_raw.extend_from_slice(&px.0[0..3]);
        alpha_raw.push(px.0[3]);
    }
    let mut smask_dict = Dictionary::new();
    smask_dict.set("Type", Object::Name(b"XObject".to_vec()));
    smask_dict.set("Subtype", Object::Name(b"Image".to_vec()));
    smask_dict.set("Width", Object::Integer(i64::from(img_w)));
    smask_dict.set("Height", Object::Integer(i64::from(img_h)));
    smask_dict.set("ColorSpace", Object::Name(b"DeviceGray".to_vec()));
    smask_dict.set("BitsPerComponent", Object::Integer(8));
    let mut smask = lopdf::Stream::new(smask_dict, alpha_raw);
    smask
        .compress()
        .map_err(|e| DrDocError::Pdf(e.to_string()))?;
    let smask_id = dst.add_object(Object::Stream(smask));

    let mut image_dict = Dictionary::new();
    image_dict.set("Type", Object::Name(b"XObject".to_vec()));
    image_dict.set("Subtype", Object::Name(b"Image".to_vec()));
    image_dict.set("Width", Object::Integer(i64::from(img_w)));
    image_dict.set("Height", Object::Integer(i64::from(img_h)));
    image_dict.set("ColorSpace", Object::Name(b"DeviceRGB".to_vec()));
    image_dict.set("BitsPerComponent", Object::Integer(8));
    image_dict.set("SMask", Object::Reference(smask_id));
    let mut image_stream = lopdf::Stream::new(image_dict, rgb_raw);
    image_stream
        .compress()
        .map_err(|e| DrDocError::Pdf(e.to_string()))?;
    let image_id = dst.add_object(Object::Stream(image_stream));

    let gs_id = {
        let mut gs = Dictionary::new();
        gs.set("Type", Object::Name(b"ExtGState".to_vec()));
        gs.set("CA", Object::Real(options.opacity));
        gs.set("ca", Object::Real(options.opacity));
        dst.add_object(Object::Dictionary(gs))
    };

    let ordered = ordered_page_ids(&dst);
    let total = targets.len() as u64;
    for (i, &n) in targets.iter().enumerate() {
        token.check()?;
        progress.on_progress(i as u64 + 1, total, "Placing stamp");
        let page_id = ordered[(n - 1) as usize];
        ensure_stamp_resources(&mut dst, page_id, image_id, gs_id)?;
        let (page_w, page_h) = page_size(&dst, page_id);
        let margin = 36.0f64;
        let (x, y) = match options.position {
            StampPosition::BottomRight => (page_w - margin - options.width_pt, margin),
            StampPosition::BottomLeft => (margin, margin),
            StampPosition::TopRight => (
                page_w - margin - options.width_pt,
                page_h - margin - stamp_h,
            ),
            StampPosition::TopLeft => (margin, page_h - margin - stamp_h),
            StampPosition::Center => ((page_w - options.width_pt) / 2.0, (page_h - stamp_h) / 2.0),
        };
        let ops = vec![
            Operation::new("q", vec![]),
            Operation::new("gs", vec![Object::Name(b"DrDocSigGS".to_vec())]),
            Operation::new(
                "cm",
                vec![
                    Object::Real(options.width_pt),
                    Object::Real(0.0),
                    Object::Real(0.0),
                    Object::Real(stamp_h),
                    Object::Real(x),
                    Object::Real(y),
                ],
            ),
            Operation::new("Do", vec![Object::Name(b"DrDocSig".to_vec())]),
            Operation::new("Q", vec![]),
        ];
        dst.add_to_page_content(page_id, lopdf::content::Content { operations: ops })
            .map_err(DrDocError::from)?;
    }
    Ok(dst)
}

/// Stamp an image onto the PDF at `input`; output defaults to
/// `<name>-signed.pdf`.
pub fn add_image_stamp_file(
    input: &Path,
    output: Option<&Path>,
    png_bytes: &[u8],
    options: &ImageStampOptions,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<PathBuf> {
    token.check()?;
    let doc = load_document(input)?;
    let mut out = add_image_stamp_document(&doc, png_bytes, options, token, progress)?;
    token.check()?;
    let target = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| derivative_path(input, "signed"));
    save_document(&mut out, &target)?;
    Ok(target)
}

fn ensure_stamp_resources(
    doc: &mut Document,
    page_id: ObjectId,
    image_id: ObjectId,
    gs_id: ObjectId,
) -> Result<()> {
    let mut resources = page_resources(doc, page_id).unwrap_or_default();
    let mut xobjects = match resources.get(b"XObject") {
        Ok(existing) => owned_dict(doc, existing),
        Err(_) => Dictionary::new(),
    };
    xobjects.set("DrDocSig", Object::Reference(image_id));
    resources.set("XObject", Object::Dictionary(xobjects));
    let mut states = match resources.get(b"ExtGState") {
        Ok(existing) => owned_dict(doc, existing),
        Err(_) => Dictionary::new(),
    };
    states.set("DrDocSigGS", Object::Reference(gs_id));
    resources.set("ExtGState", Object::Dictionary(states));
    let obj = doc.get_object_mut(page_id).map_err(DrDocError::from)?;
    let dict = match obj {
        Object::Dictionary(d) => d,
        Object::Stream(s) => &mut s.dict,
        _ => {
            return Err(DrDocError::Pdf(
                "page object is not a dictionary".to_owned(),
            ));
        }
    };
    dict.set("Resources", Object::Dictionary(resources));
    Ok(())
}

fn build_operations(
    doc: &Document,
    page_id: ObjectId,
    options: &WatermarkOptions,
) -> Vec<Operation> {
    let (page_w, page_h) = page_size(doc, page_id);
    // Helvetica average glyph advance is roughly 0.55–0.6 em; close enough
    // for centring a watermark.
    let est_width = options.font_size * 0.6 * options.text.chars().count() as f64;
    let centre_x = page_w / 2.0;

    let mut ops: Vec<Operation> = Vec::new();
    ops.push(Operation::new("q", vec![]));
    ops.push(Operation::new(
        "gs",
        vec![Object::Name(b"DrDocWM".to_vec())],
    ));
    ops.push(Operation::new("g", vec![Object::Real(0.5)]));

    let (text_x, text_y) = match options.position {
        WatermarkPosition::Center => {
            let rad = options.angle_degrees.to_radians();
            let (sin, cos) = rad.sin_cos();
            ops.push(Operation::new(
                "cm",
                vec![
                    Object::Real(cos),
                    Object::Real(sin),
                    Object::Real(-sin),
                    Object::Real(cos),
                    Object::Real(centre_x),
                    Object::Real(page_h / 2.0),
                ],
            ));
            (-est_width / 2.0, -options.font_size * 0.35)
        }
        WatermarkPosition::Header => (centre_x - est_width / 2.0, page_h - options.font_size * 1.2),
        WatermarkPosition::Footer => (centre_x - est_width / 2.0, options.font_size * 0.8),
    };

    ops.push(Operation::new("BT", vec![]));
    ops.push(Operation::new(
        "Tf",
        vec![
            Object::Name(b"DrDocWMFont".to_vec()),
            Object::Real(options.font_size),
        ],
    ));
    ops.push(Operation::new(
        "Td",
        vec![Object::Real(text_x), Object::Real(text_y)],
    ));
    ops.push(Operation::new(
        "Tj",
        vec![Object::String(
            options.text.as_bytes().to_vec(),
            lopdf::StringFormat::Literal,
        )],
    ));
    ops.push(Operation::new("ET", vec![]));
    ops.push(Operation::new("Q", vec![]));
    ops
}
