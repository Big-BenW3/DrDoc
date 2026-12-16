//! Images to PDF (FR-3.3).
//!
//! Converts PNG/JPEG/WEBP images into a multi-page PDF, one image per
//! page. Images are decoded with the pure-Rust `image` crate and embedded
//! as JPEG (alpha is flattened onto white first); each image is scaled to
//! fit the page size with the requested margin, centred, and never
//! cropped.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::{DynamicImage, ImageEncoder, RgbImage};
use lopdf::content::Operation;
use lopdf::{Dictionary, Document, Object, Stream};

use crate::doc::{derivative_path, save_document};
use crate::error::{DrDocError, Result};
use crate::progress::{CancellationToken, ProgressSink};

/// Page size for image conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageSize {
    /// A4 (595 × 842 pt).
    A4,
    /// US Letter (612 × 792 pt).
    Letter,
    /// Page matches each image's pixel size at 96 dpi (margin ignored).
    Fit,
}

impl PageSize {
    fn points(self) -> Option<(f64, f64)> {
        match self {
            Self::A4 => Some((595.28, 841.89)),
            Self::Letter => Some((612.0, 792.0)),
            Self::Fit => None,
        }
    }
}

impl std::str::FromStr for PageSize {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "a4" => Ok(Self::A4),
            "letter" => Ok(Self::Letter),
            "fit" => Ok(Self::Fit),
            other => Err(format!(
                "unknown page size '{other}' (expected a4, letter, or fit)"
            )),
        }
    }
}

/// Options for [`images_to_document`].
#[derive(Debug, Clone, Copy)]
pub struct ImagesToPdfOptions {
    /// Page size to place images on.
    pub page_size: PageSize,
    /// Margin in points kept clear on every side (A4/Letter only).
    pub margin_pt: f64,
    /// JPEG quality for embedded images (1–100).
    pub jpeg_quality: u8,
}

impl Default for ImagesToPdfOptions {
    fn default() -> Self {
        Self {
            page_size: PageSize::A4,
            margin_pt: 36.0,
            jpeg_quality: 90,
        }
    }
}

/// Build a PDF document from image files, one image per page, in order.
pub fn images_to_document(
    inputs: &[PathBuf],
    options: &ImagesToPdfOptions,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<Document> {
    if inputs.is_empty() {
        return Err(DrDocError::InvalidInput("no images given".to_owned()));
    }
    if options.page_size != PageSize::Fit
        && !(options.margin_pt >= 0.0 && options.margin_pt.is_finite())
    {
        return Err(DrDocError::InvalidInput(format!(
            "margin must be a non-negative number (got {})",
            options.margin_pt
        )));
    }

    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut kids: Vec<lopdf::ObjectId> = Vec::with_capacity(inputs.len());

    for (i, input) in inputs.iter().enumerate() {
        token.check()?;
        progress.on_progress(
            i as u64 + 1,
            inputs.len() as u64,
            "Converting image to page",
        );
        let (page_id, ..) = add_image_page(&mut doc, pages_id, input, i, options)?;
        kids.push(page_id);
    }

    let mut pages = Dictionary::new();
    pages.set("Type", Object::Name(b"Pages".to_vec()));
    pages.set(
        "Kids",
        Object::Array(kids.iter().map(|id| Object::Reference(*id)).collect()),
    );
    pages.set("Count", Object::Integer(kids.len() as i64));
    doc.objects.insert(pages_id, Object::Dictionary(pages));

    let mut catalog = Dictionary::new();
    catalog.set("Type", Object::Name(b"Catalog".to_vec()));
    catalog.set("Pages", Object::Reference(pages_id));
    let catalog_id = doc.add_object(Object::Dictionary(catalog));
    doc.trailer.set("Root", Object::Reference(catalog_id));
    Ok(doc)
}

/// Convert image files to a PDF on disk. Output defaults to
/// `<first-image-stem>-images.pdf` beside the first input.
pub fn images_to_pdf_file(
    inputs: &[PathBuf],
    output: Option<&Path>,
    options: &ImagesToPdfOptions,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<PathBuf> {
    let first = inputs
        .first()
        .ok_or_else(|| DrDocError::InvalidInput("no images given".to_owned()))?;
    let mut doc = images_to_document(inputs, options, token, progress)?;
    token.check()?;
    let target = output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| derivative_path(first, "images"));
    save_document(&mut doc, &target)?;
    Ok(target)
}

fn add_image_page(
    doc: &mut Document,
    pages_id: lopdf::ObjectId,
    input: &Path,
    index: usize,
    options: &ImagesToPdfOptions,
) -> Result<(lopdf::ObjectId, u32, u32)> {
    let img = image::open(input)
        .map_err(|e| DrDocError::Io(format!("cannot open image {}: {e}", input.display())))?;
    let (width, height) = (img.width(), img.height());
    if width == 0 || height == 0 {
        return Err(DrDocError::InvalidInput(format!(
            "image {} has no pixels",
            input.display()
        )));
    }
    let rgb = flatten_to_rgb(&img);
    let jpeg = encode_jpeg(&rgb, options.jpeg_quality);

    let mut image_dict = Dictionary::new();
    image_dict.set("Type", Object::Name(b"XObject".to_vec()));
    image_dict.set("Subtype", Object::Name(b"Image".to_vec()));
    image_dict.set("Width", Object::Integer(i64::from(width)));
    image_dict.set("Height", Object::Integer(i64::from(height)));
    image_dict.set("ColorSpace", Object::Name(b"DeviceRGB".to_vec()));
    image_dict.set("BitsPerComponent", Object::Integer(8));
    image_dict.set("Filter", Object::Name(b"DCTDecode".to_vec()));
    image_dict.set("Length", Object::Integer(jpeg.len() as i64));
    let image_obj = doc.add_object(Object::Stream(Stream {
        dict: image_dict,
        content: jpeg,
        allows_compression: false,
        start_position: None,
    }));

    let (page_w, page_h, disp_w, disp_h, x, y) = layout(width, height, options);
    let name = format!("Im{index}");
    let ops = vec![
        Operation::new("q", vec![]),
        Operation::new(
            "cm",
            vec![
                Object::Real(disp_w),
                Object::Real(0.0),
                Object::Real(0.0),
                Object::Real(disp_h),
                Object::Real(x),
                Object::Real(y),
            ],
        ),
        Operation::new("Do", vec![Object::Name(name.as_bytes().to_vec())]),
        Operation::new("Q", vec![]),
    ];
    let content = lopdf::content::Content { operations: ops }
        .encode()
        .map_err(|e| DrDocError::Pdf(e.to_string()))?;
    let content_id = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), content)));

    let mut xobjects = Dictionary::new();
    xobjects.set(name.as_str(), Object::Reference(image_obj));
    let mut resources = Dictionary::new();
    resources.set("XObject", Object::Dictionary(xobjects));

    let mut page = Dictionary::new();
    page.set("Type", Object::Name(b"Page".to_vec()));
    page.set("Parent", Object::Reference(pages_id));
    page.set(
        "MediaBox",
        Object::Array(vec![
            Object::Real(0.0),
            Object::Real(0.0),
            Object::Real(page_w),
            Object::Real(page_h),
        ]),
    );
    page.set("Contents", Object::Reference(content_id));
    page.set("Resources", Object::Dictionary(resources));
    let page_id = doc.add_object(Object::Dictionary(page));
    Ok((page_id, width, height))
}

fn layout(width: u32, height: u32, options: &ImagesToPdfOptions) -> (f64, f64, f64, f64, f64, f64) {
    let (w, h) = (f64::from(width), f64::from(height));
    match options.page_size.points() {
        Some((page_w, page_h)) => {
            let avail_w = (page_w - 2.0 * options.margin_pt).max(1.0);
            let avail_h = (page_h - 2.0 * options.margin_pt).max(1.0);
            let scale = (avail_w / w).min(avail_h / h);
            let disp_w = w * scale;
            let disp_h = h * scale;
            (
                page_w,
                page_h,
                disp_w,
                disp_h,
                (page_w - disp_w) / 2.0,
                (page_h - disp_h) / 2.0,
            )
        }
        None => {
            // Fit: 96 px per inch -> points (x0.75).
            let page_w = w * 0.75;
            let page_h = h * 0.75;
            (page_w, page_h, page_w, page_h, 0.0, 0.0)
        }
    }
}

/// Flatten to RGB, compositing any alpha over white (JPEG has no alpha).
fn flatten_to_rgb(img: &DynamicImage) -> RgbImage {
    if matches!(
        img,
        DynamicImage::ImageRgba8(_) | DynamicImage::ImageLumaA8(_)
    ) {
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        let mut out = RgbImage::new(w, h);
        for (x, y, px) in out.enumerate_pixels_mut() {
            let src = rgba.get_pixel(x, y);
            let a = u32::from(src[3]);
            for c in 0..3 {
                let fg = u32::from(src[c]);
                px[c] = ((fg * a + 255 * (255 - a)) / 255) as u8;
            }
        }
        out
    } else {
        img.to_rgb8()
    }
}

fn encode_jpeg(rgb: &RgbImage, quality: u8) -> Vec<u8> {
    let (w, h) = rgb.dimensions();
    let mut out = Cursor::new(Vec::new());
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
    encoder
        .write_image(rgb.as_raw(), w, h, image::ExtendedColorType::Rgb8)
        .expect("in-memory JPEG encode cannot fail");
    out.into_inner()
}
