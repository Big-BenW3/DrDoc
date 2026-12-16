//! Pass B — DPI-aware embedded-image downsampling (FR-1.2).
//!
//! Scanned and graphic-heavy PDFs usually store already-JPEG-compressed
//! (`DCTDecode`) images, so structural compression alone saves almost
//! nothing. This pass works out each image's *effective* DPI (pixels versus
//! its on-page display size, via the `cm` matrix in effect at each `Do`),
//! downsamples only images far above the preset target, and re-encodes
//! them as JPEG. An image is only replaced when the new stream is smaller.
//!
//! Safety rules:
//! - Images with `/SMask` or alpha are never touched (JPEG has no alpha and
//!   would turn transparency solid black).
//! - 1-bit (CCITT/G4 fax, `ImageMask`) and JPEG 2000 streams are skipped.
//! - CMYK and ICCBased images are skipped (no safe re-encode path).
//! - Images painted inside Form XObjects are not measured in this pass and
//!   are left untouched (correct, just not optimized).

use std::collections::HashMap;
use std::io::Cursor;

use image::{
    DynamicImage, GenericImageView, ImageBuffer, ImageEncoder, ImageReader,
    codecs::jpeg::JpegEncoder, imageops::FilterType,
};
use lopdf::{Document, Object, ObjectId};

use crate::compress::report::{CompressionPreset, ImageDecision};
use crate::error::Result;
use crate::progress::{CancellationToken, ProgressSink};

/// Largest on-page display size (inches) observed for an image.
#[derive(Debug, Clone, Copy)]
struct Placement {
    max_width_in: f64,
    max_height_in: f64,
}

/// Facts read from an image XObject stream dictionary.
#[derive(Debug, Clone)]
struct ImageInfo {
    width: u32,
    height: u32,
    encoded_bytes: u64,
    filters: Vec<String>,
    color_space: String,
    bits_per_component: i64,
    has_smask: bool,
    is_image_mask: bool,
}

/// Downsample over-resolution images in `doc` in place.
///
/// Returns one [`ImageDecision`] per placed image XObject considered.
/// The caller runs the structural pass afterwards and compares sizes.
pub fn downsample_images(
    doc: &mut Document,
    preset: CompressionPreset,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<Vec<ImageDecision>> {
    let placements = collect_placements(doc, token, progress)?;
    let mut ids: Vec<ObjectId> = placements.keys().copied().collect();
    ids.sort_unstable();

    let mut decisions = Vec::with_capacity(ids.len());
    for (i, id) in ids.iter().enumerate() {
        token.check()?;
        progress.on_progress(i as u64 + 1, ids.len() as u64, "Checking embedded images");
        let placement = placements[id];
        decisions.push(process_image(doc, *id, placement, preset));
    }
    Ok(decisions)
}

fn process_image(
    doc: &mut Document,
    id: ObjectId,
    placement: Placement,
    preset: CompressionPreset,
) -> ImageDecision {
    let object = format!("{} {}", id.0, id.1);
    let base = |info: &ImageInfo, reason: Option<&str>| ImageDecision {
        object: object.clone(),
        original_width: info.width,
        original_height: info.height,
        final_width: info.width,
        final_height: info.height,
        original_bytes: info.encoded_bytes,
        final_bytes: info.encoded_bytes,
        downsampled: false,
        skipped_reason: reason.map(str::to_owned),
    };

    let Some(info) = image_info(doc, id) else {
        return ImageDecision {
            object,
            original_width: 0,
            original_height: 0,
            final_width: 0,
            final_height: 0,
            original_bytes: 0,
            final_bytes: 0,
            downsampled: false,
            skipped_reason: Some("not an image XObject".to_owned()),
        };
    };

    if info.has_smask || info.is_image_mask {
        return base(&info, Some("image has transparency; left untouched"));
    }
    if info.bits_per_component != 8 {
        return base(&info, Some("not an 8-bit image; left untouched"));
    }
    if info.color_space != "DeviceRGB" && info.color_space != "DeviceGray" {
        return base(&info, Some("unsupported color space; left untouched"));
    }
    if info
        .filters
        .iter()
        .any(|f| f.eq_ignore_ascii_case("JPXDecode") || f.eq_ignore_ascii_case("CCITTFaxDecode"))
    {
        return base(&info, Some("JPEG 2000 / fax image; left untouched"));
    }
    if placement.max_width_in <= 0.0 || placement.max_height_in <= 0.0 {
        return base(&info, Some("image size on page is unknown; left untouched"));
    }

    // Effective DPI on the largest place it is displayed.
    let dpi_x = f64::from(info.width) / placement.max_width_in;
    let dpi_y = f64::from(info.height) / placement.max_height_in;
    let target = f64::from(preset.target_dpi().min(10_000));
    let scale = (target / dpi_x).min(target / dpi_y);
    if scale >= 0.98 {
        return base(&info, Some("already at a suitable resolution"));
    }
    let new_width = ((info.width as f64 * scale).round() as u32).max(1);
    let new_height = ((info.height as f64 * scale).round() as u32).max(1);
    if new_width >= info.width && new_height >= info.height {
        return base(&info, Some("already at a suitable resolution"));
    }

    let Some(decoded) = decode_image(doc, id, &info) else {
        return base(&info, Some("image could not be decoded; left untouched"));
    };
    let Some(jpeg) = reencode_jpeg(&decoded, new_width, new_height, preset.jpeg_quality()) else {
        return base(&info, Some("image could not be re-encoded; left untouched"));
    };
    if (jpeg.len() as u64) >= info.encoded_bytes {
        return base(&info, Some("re-encoding would not make it smaller"));
    }

    replace_image_stream(doc, id, new_width, new_height, &jpeg);
    ImageDecision {
        object,
        original_width: info.width,
        original_height: info.height,
        final_width: new_width,
        final_height: new_height,
        original_bytes: info.encoded_bytes,
        final_bytes: jpeg.len() as u64,
        downsampled: true,
        skipped_reason: None,
    }
}

fn replace_image_stream(doc: &mut Document, id: ObjectId, width: u32, height: u32, jpeg: &[u8]) {
    let Ok(obj) = doc.get_object_mut(id) else {
        return;
    };
    let Object::Stream(stream) = obj else { return };
    let dict = &mut stream.dict;
    dict.set("Width", Object::Integer(i64::from(width)));
    dict.set("Height", Object::Integer(i64::from(height)));
    dict.set("ColorSpace", Object::Name(b"DeviceRGB".to_vec()));
    dict.set("BitsPerComponent", Object::Integer(8));
    dict.set("Filter", Object::Name(b"DCTDecode".to_vec()));
    dict.set("Length", Object::Integer(jpeg.len() as i64));
    for key in [
        b"DecodeParms".as_slice(),
        b"DP".as_slice(),
        b"Length1".as_slice(),
        b"F".as_slice(),
        b"DL".as_slice(),
        b"SMask".as_slice(),
    ] {
        dict.remove(key);
    }
    stream.content = jpeg.to_vec();
    stream.allows_compression = false;
}

fn image_info(doc: &Document, id: ObjectId) -> Option<ImageInfo> {
    let Object::Stream(stream) = doc.get_object(id).ok()? else {
        return None;
    };
    let dict = &stream.dict;
    if !dict.has(b"Subtype")
        || !matches!(dict.get(b"Subtype"), Ok(Object::Name(n)) if n == b"Image")
    {
        return None;
    }
    let width = int_value(dict, b"Width")?;
    let height = int_value(dict, b"Height")?;
    if width <= 0 || height <= 0 {
        return None;
    }
    let filters = stream
        .filters()
        .unwrap_or_default()
        .iter()
        .map(|f| String::from_utf8_lossy(f).into_owned())
        .collect();
    Some(ImageInfo {
        width: width as u32,
        height: height as u32,
        encoded_bytes: stream.content.len() as u64,
        filters,
        color_space: color_space_name(doc, dict),
        bits_per_component: int_value(dict, b"BitsPerComponent").unwrap_or(8),
        has_smask: dict.has(b"SMask"),
        is_image_mask: matches!(dict.get(b"ImageMask"), Ok(Object::Boolean(true))),
    })
}

fn color_space_name(doc: &Document, dict: &lopdf::Dictionary) -> String {
    match dict.get(b"ColorSpace") {
        Ok(Object::Name(n)) => String::from_utf8_lossy(n).into_owned(),
        Ok(Object::Array(items)) => items
            .first()
            .and_then(|first| match first {
                Object::Name(n) => Some(String::from_utf8_lossy(n).into_owned()),
                Object::Reference(id) => match doc.get_object(*id) {
                    Ok(Object::Name(n)) => Some(String::from_utf8_lossy(n).into_owned()),
                    _ => None,
                },
                _ => None,
            })
            .unwrap_or_default(),
        Ok(Object::Reference(id)) => match doc.get_object(*id) {
            Ok(Object::Name(n)) => String::from_utf8_lossy(n).into_owned(),
            Ok(Object::Array(items)) => items
                .first()
                .and_then(|first| match first {
                    Object::Name(n) => Some(String::from_utf8_lossy(n).into_owned()),
                    _ => None,
                })
                .unwrap_or_default(),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

fn decode_image(doc: &Document, id: ObjectId, info: &ImageInfo) -> Option<DynamicImage> {
    let Object::Stream(stream) = doc.get_object(id).ok()? else {
        return None;
    };
    let is_jpeg = info
        .filters
        .iter()
        .any(|f| f.eq_ignore_ascii_case("DCTDecode"));
    if is_jpeg {
        return ImageReader::new(Cursor::new(&stream.content))
            .with_guessed_format()
            .ok()?
            .decode()
            .ok();
    }
    // Raw samples (FlateDecode / no filter): reconstruct from the dictionary.
    let components: usize = match info.color_space.as_str() {
        "DeviceGray" => 1,
        "DeviceRGB" => 3,
        _ => return None,
    };
    let expected = (info.width as usize) * (info.height as usize) * components;
    if expected == 0 || expected > 512 * 1024 * 1024 {
        return None;
    }
    let limit = expected.saturating_mul(2).saturating_add(1024 * 1024);
    let mut raw = stream.get_plain_content_with_limit(limit).ok()?;
    raw.truncate(expected);
    if raw.len() < expected {
        return None;
    }
    if components == 1 {
        ImageBuffer::from_raw(info.width, info.height, raw).map(DynamicImage::ImageLuma8)
    } else {
        ImageBuffer::from_raw(info.width, info.height, raw).map(DynamicImage::ImageRgb8)
    }
}

fn reencode_jpeg(img: &DynamicImage, width: u32, height: u32, quality: u8) -> Option<Vec<u8>> {
    let resized = if img.dimensions() == (width, height) {
        img.clone()
    } else {
        img.resize_exact(width, height, FilterType::Lanczos3)
    };
    let rgb = resized.to_rgb8();
    let mut out = Cursor::new(Vec::new());
    let encoder = JpegEncoder::new_with_quality(&mut out, quality);
    encoder
        .write_image(rgb.as_raw(), width, height, image::ExtendedColorType::Rgb8)
        .ok()?;
    Some(out.into_inner())
}

// --- Placement discovery ---------------------------------------------------

type Matrix = [f64; 6]; // [a b c d e f] PDF row-vector convention

const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn multiply(m: &Matrix, n: &Matrix) -> Matrix {
    // m ∘ n in PDF matrix terms: applies n first, then m.
    [
        m[0] * n[0] + m[1] * n[2],
        m[0] * n[1] + m[1] * n[3],
        m[2] * n[0] + m[3] * n[2],
        m[2] * n[1] + m[3] * n[3],
        m[4] * n[0] + m[5] * n[2] + n[4],
        m[4] * n[1] + m[5] * n[3] + n[5],
    ]
}

fn object_number(obj: &Object) -> Option<f64> {
    match obj {
        Object::Integer(i) => Some(*i as f64),
        Object::Real(r) => Some(*r),
        _ => None,
    }
}

fn int_value(dict: &lopdf::Dictionary, key: &[u8]) -> Option<i64> {
    match dict.get(key) {
        Ok(Object::Integer(i)) => Some(*i),
        Ok(Object::Real(r)) => Some(*r as i64),
        _ => None,
    }
}

fn deref_dict<'a>(doc: &'a Document, obj: &'a Object) -> Option<&'a lopdf::Dictionary> {
    match obj {
        Object::Dictionary(d) => Some(d),
        Object::Stream(s) => Some(&s.dict),
        Object::Reference(id) => match doc.get_object(*id) {
            Ok(inner) => deref_dict(doc, inner),
            Err(_) => None,
        },
        _ => None,
    }
}

/// Effective Resources dictionary for a page, walking up the Pages tree
/// for inherited resources.
pub(crate) fn page_resources(doc: &Document, page_id: ObjectId) -> Option<lopdf::Dictionary> {
    let mut current = Some(page_id);
    while let Some(id) = current {
        let dict = deref_dict(doc, doc.get_object(id).ok()?)?;
        if let Ok(resources) = dict.get(b"Resources")
            && let Some(found) = deref_dict(doc, resources)
        {
            return Some(found.clone());
        }
        current = match dict.get(b"Parent") {
            Ok(Object::Reference(parent)) => Some(*parent),
            _ => None,
        };
    }
    None
}

fn collect_placements(
    doc: &Document,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<HashMap<ObjectId, Placement>> {
    let mut placements: HashMap<ObjectId, Placement> = HashMap::new();
    let pages = doc.get_pages();
    let total = pages.len() as u64;

    for (done, (_, page_id)) in pages.iter().enumerate() {
        token.check()?;
        progress.on_progress(done as u64 + 1, total, "Measuring images on page");
        let Ok(content) = doc.get_and_decode_page_content(*page_id) else {
            continue;
        };
        let Some(resources) = page_resources(doc, *page_id) else {
            continue;
        };
        let xobjects = resources
            .get(b"XObject")
            .ok()
            .and_then(|o| deref_dict(doc, o).cloned());
        let Some(xobjects) = xobjects else { continue };

        let mut stack: Vec<Matrix> = vec![IDENTITY];
        for op in &content.operations {
            match op.operator.as_str() {
                "q" => stack.push(*stack.last().unwrap_or(&IDENTITY)),
                "Q" => {
                    if stack.len() > 1 {
                        stack.pop();
                    }
                }
                "cm" if op.operands.len() == 6 => {
                    let mut m = [0.0f64; 6];
                    let mut ok = true;
                    for (slot, operand) in m.iter_mut().zip(&op.operands) {
                        match object_number(operand) {
                            Some(v) => *slot = v,
                            None => ok = false,
                        }
                    }
                    if ok {
                        let current = *stack.last().unwrap_or(&IDENTITY);
                        let combined = multiply(&m, &current);
                        match stack.last_mut() {
                            Some(top) => *top = combined,
                            None => stack.push(combined),
                        }
                    }
                }
                "Do" => {
                    let Some(Object::Name(name)) = op.operands.first() else {
                        continue;
                    };
                    let Ok(Object::Reference(image_id)) = xobjects.get(name) else {
                        continue;
                    };
                    let ctm = *stack.last().unwrap_or(&IDENTITY);
                    // Unit square corners transformed by the CTM, in points.
                    let width_in = (ctm[0] * ctm[0] + ctm[1] * ctm[1]).sqrt() / 72.0;
                    let height_in = (ctm[2] * ctm[2] + ctm[3] * ctm[3]).sqrt() / 72.0;
                    let entry = placements.entry(*image_id).or_insert(Placement {
                        max_width_in: 0.0,
                        max_height_in: 0.0,
                    });
                    entry.max_width_in = entry.max_width_in.max(width_in);
                    entry.max_height_in = entry.max_height_in.max(height_in);
                }
                _ => {}
            }
        }
    }
    Ok(placements)
}
