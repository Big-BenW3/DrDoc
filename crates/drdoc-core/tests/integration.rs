//! Integration tests. Fixture PDFs are generated in-test with lopdf and the
//! `image` crate — no binary blobs are committed.

use std::io::Cursor;
use std::path::PathBuf;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, Stream};

use drdoc_core::{
    CancellationToken, CompressionPreset, DrDocError, NoopProgress, TempWorkspace, compress_bytes,
    compress_file, derivative_path, doc::serialize_document, inspect, load_document_mem, pages::*,
};

// --- Fixture generation ----------------------------------------------------

fn make_jpeg(width: u32, height: u32) -> Vec<u8> {
    // Deterministic noisy gradient: photo-like entropy that JPEG cannot
    // collapse to almost nothing, so downsampling shows real savings.
    let mut img = image::RgbImage::new(width, height);
    let mut state: u32 = 0x1234_5678;
    let mut next = move || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 24) as u8
    };
    for (x, y, px) in img.enumerate_pixels_mut() {
        let gx = (x * 255 / width.max(1)) as u16;
        let gy = (y * 255 / height.max(1)) as u16;
        let noise = next() as u16;
        px[0] = ((gx + noise / 2) / 2).min(255) as u8;
        px[1] = ((gy + noise / 3) / 2).min(255) as u8;
        px[2] = (((gx + gy) / 2 + noise / 4) / 2).min(255) as u8;
    }
    let mut out = Cursor::new(Vec::new());
    let dyn_img = image::DynamicImage::ImageRgb8(img);
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92);
    use image::ImageEncoder as _;
    encoder
        .write_image(
            dyn_img.as_bytes(),
            width,
            height,
            image::ExtendedColorType::Rgb8,
        )
        .expect("jpeg encode fixture");
    out.into_inner()
}

fn text_op(text: &str, size: i64, x: i64, y: i64) -> Vec<Operation> {
    vec![
        Operation::new("BT", vec![]),
        Operation::new(
            "Tf",
            vec![Object::Name(b"F1".to_vec()), Object::Integer(size)],
        ),
        Operation::new("Td", vec![Object::Real(x as f64), Object::Real(y as f64)]),
        Operation::new(
            "Tj",
            vec![Object::String(
                text.as_bytes().to_vec(),
                lopdf::StringFormat::Literal,
            )],
        ),
        Operation::new("ET", vec![]),
    ]
}

/// Build a PDF with one page per entry in `texts`. When `image` is given,
/// every page shows the same JPEG at 200x150 pt (2400px wide on the
/// big fixture => ~864 effective DPI, far above the Balanced target).
fn make_pdf(texts: &[&str], image: Option<(&[u8], u32, u32)>) -> Vec<u8> {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();

    let mut font = Dictionary::new();
    font.set("Type", Object::Name(b"Font".to_vec()));
    font.set("Subtype", Object::Name(b"Type1".to_vec()));
    font.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
    let font_id = doc.add_object(Object::Dictionary(font));

    let image_id = image.map(|(bytes, w, h)| {
        let mut dict = Dictionary::new();
        dict.set("Type", Object::Name(b"XObject".to_vec()));
        dict.set("Subtype", Object::Name(b"Image".to_vec()));
        dict.set("Width", Object::Integer(i64::from(w)));
        dict.set("Height", Object::Integer(i64::from(h)));
        dict.set("ColorSpace", Object::Name(b"DeviceRGB".to_vec()));
        dict.set("BitsPerComponent", Object::Integer(8));
        dict.set("Filter", Object::Name(b"DCTDecode".to_vec()));
        dict.set("Length", Object::Integer(bytes.len() as i64));
        let stream = Stream {
            dict,
            content: bytes.to_vec(),
            allows_compression: false,
            start_position: None,
        };
        doc.add_object(Object::Stream(stream))
    });

    let mut kids = Vec::new();
    for text in texts {
        let mut ops: Vec<Operation> = Vec::new();
        if let Some((_, w, _)) = image {
            let _ = w;
            ops.push(Operation::new("q", vec![]));
            ops.push(Operation::new(
                "cm",
                vec![
                    Object::Real(200.0),
                    Object::Real(0.0),
                    Object::Real(0.0),
                    Object::Real(150.0),
                    Object::Real(100.0),
                    Object::Real(500.0),
                ],
            ));
            ops.push(Operation::new("Do", vec![Object::Name(b"Im1".to_vec())]));
            ops.push(Operation::new("Q", vec![]));
        }
        ops.extend(text_op(text, 24, 80, 400));
        // Uncompressed filler text: gives the structural pass something to
        // win even on the Lossless preset.
        for i in 0..120 {
            ops.extend(text_op(
                &format!("Filler line {i} with some repeated words"),
                8,
                80,
                380 - i as i64,
            ));
        }
        let content = Content { operations: ops }
            .encode()
            .expect("encode content");
        let content_id = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), content)));

        let mut resources = Dictionary::new();
        if let Some(image_id) = image_id {
            let mut xobjects = Dictionary::new();
            xobjects.set("Im1", Object::Reference(image_id));
            resources.set("XObject", Object::Dictionary(xobjects));
        }
        let mut fonts = Dictionary::new();
        fonts.set("F1", Object::Reference(font_id));
        resources.set("Font", Object::Dictionary(fonts));

        let mut page = Dictionary::new();
        page.set("Type", Object::Name(b"Page".to_vec()));
        page.set("Parent", Object::Reference(pages_id));
        page.set(
            "MediaBox",
            Object::Array(vec![
                Object::Integer(0),
                Object::Integer(0),
                Object::Integer(612),
                Object::Integer(792),
            ]),
        );
        page.set("Contents", Object::Reference(content_id));
        page.set("Resources", Object::Dictionary(resources));
        kids.push(doc.add_object(Object::Dictionary(page)));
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

    let mut cursor = Cursor::new(Vec::new());
    doc.save_modern(&mut cursor).expect("serialize fixture");
    cursor.into_inner()
}

fn text_pdf(texts: &[&str]) -> Vec<u8> {
    make_pdf(texts, None)
}

fn roundtrip(doc: &mut Document) -> Document {
    let bytes = serialize_document(doc).expect("serialize");
    load_document_mem(&bytes).expect("reload")
}

fn extracted_text(doc: &Document, pages: &[u32]) -> String {
    doc.extract_text(pages).expect("extract text")
}

fn test_workspace() -> (TempWorkspace, PathBuf) {
    let ws = TempWorkspace::create().expect("temp workspace");
    let path = ws.path().to_path_buf();
    (ws, path)
}

fn leftover_tmps(dir: &std::path::Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with(".drdoc-") || n.ends_with(".tmp"))
                .collect()
        })
        .unwrap_or_default()
}

// --- Compression -----------------------------------------------------------

#[test]
fn balanced_shrinks_jpeg_heavy_pdf() {
    let jpeg = make_jpeg(2400, 1800);
    let bytes = make_pdf(&["PageOne", "PageTwo"], Some((&jpeg, 2400, 1800)));
    let (out, report) = compress_bytes(
        &bytes,
        CompressionPreset::Balanced,
        &CancellationToken::new(),
        &NoopProgress,
    )
    .expect("compress");
    assert!(
        out.len() < bytes.len() * 2 / 3,
        "expected big shrink: {} -> {} ({}%)",
        bytes.len(),
        out.len(),
        report.saved_percent
    );
    assert!(report.images_downsampled >= 1, "report: {report:?}");
    let doc = load_document_mem(&out).expect("reload compressed");
    assert_eq!(drdoc_core::page_count(&doc), 2);
    assert!(extracted_text(&doc, &[1]).contains("PageOne"));
}

#[test]
fn lossless_keeps_embedded_images() {
    let jpeg = make_jpeg(2400, 1800);
    let bytes = make_pdf(&["PageOne"], Some((&jpeg, 2400, 1800)));
    let (out, report) = compress_bytes(
        &bytes,
        CompressionPreset::Lossless,
        &CancellationToken::new(),
        &NoopProgress,
    )
    .expect("compress lossless");
    assert_eq!(report.images_considered, 0);
    assert!(
        out.len() < bytes.len(),
        "structural pass should shrink filler"
    );
    let needle = &jpeg[..64];
    assert!(
        out.windows(needle.len()).any(|w| w == needle),
        "JPEG bytes must survive the lossless preset"
    );
}

#[test]
fn high_beats_balanced_on_jpeg_heavy_pdf() {
    let jpeg = make_jpeg(1200, 900);
    let bytes = make_pdf(&["PageOne"], Some((&jpeg, 1200, 900)));
    let (balanced, _) = compress_bytes(
        &bytes,
        CompressionPreset::Balanced,
        &CancellationToken::new(),
        &NoopProgress,
    )
    .expect("balanced");
    let (high, _) = compress_bytes(
        &bytes,
        CompressionPreset::High,
        &CancellationToken::new(),
        &NoopProgress,
    )
    .expect("high");
    assert!(
        high.len() <= balanced.len(),
        "high {} balanced {}",
        high.len(),
        balanced.len()
    );
    assert!(high.len() < bytes.len());
}

#[test]
fn compression_never_grows_a_file() {
    // Small text-only PDF: structural overhead can exceed savings, so the
    // original bytes must win.
    let bytes = text_pdf(&["Tiny"]);
    let (out, report) = compress_bytes(
        &bytes,
        CompressionPreset::Balanced,
        &CancellationToken::new(),
        &NoopProgress,
    )
    .expect("compress tiny");
    assert!(
        out.len() <= bytes.len(),
        "{} !<= {}",
        out.len(),
        bytes.len()
    );
    assert_eq!(report.compressed_bytes, out.len() as u64);
}

#[test]
fn compress_file_writes_derivative_and_leaves_no_tmps() {
    let (_ws, dir) = test_workspace();
    let input = dir.join("report.pdf");
    let jpeg = make_jpeg(1200, 900);
    std::fs::write(&input, make_pdf(&["PageOne"], Some((&jpeg, 1200, 900)))).unwrap();
    let (report, out_path) = compress_file(
        &input,
        None,
        CompressionPreset::Balanced,
        &CancellationToken::new(),
        &NoopProgress,
    )
    .expect("compress file");
    assert_eq!(out_path, dir.join("report-compressed.pdf"));
    assert!(out_path.exists());
    assert!(report.saved_bytes >= 0);
    assert!(
        leftover_tmps(&dir).is_empty(),
        "leftovers: {:?}",
        leftover_tmps(&dir)
    );
}

#[test]
fn corrupt_input_is_plain_language_error() {
    let err = compress_bytes(
        b"this is not a pdf",
        CompressionPreset::Balanced,
        &CancellationToken::new(),
        &NoopProgress,
    )
    .expect_err("must fail");
    assert!(matches!(err, DrDocError::CorruptFile(_)), "got {err:?}");
}

#[test]
fn cancelled_compress_writes_nothing_and_leaves_nothing() {
    let (_ws, dir) = test_workspace();
    let input = dir.join("report.pdf");
    std::fs::write(&input, text_pdf(&["PageOne"])).unwrap();
    let token = CancellationToken::new();
    token.cancel();
    let output = dir.join("report-compressed.pdf");
    let err = compress_file(
        &input,
        Some(&output),
        CompressionPreset::Balanced,
        &token,
        &NoopProgress,
    )
    .expect_err("must cancel");
    assert!(matches!(err, DrDocError::Cancelled), "got {err:?}");
    assert!(!output.exists(), "no partial output may appear");
    assert!(leftover_tmps(&dir).is_empty());
}

#[test]
fn missing_input_errors_without_output() {
    let (_ws, dir) = test_workspace();
    let input = dir.join("nope.pdf");
    let output = dir.join("out.pdf");
    let err = compress_file(
        &input,
        Some(&output),
        CompressionPreset::Balanced,
        &CancellationToken::new(),
        &NoopProgress,
    )
    .expect_err("must fail");
    assert!(matches!(err, DrDocError::Io(_)), "got {err:?}");
    assert!(!output.exists());
}

// --- Page ranges -----------------------------------------------------------

#[test]
fn page_range_parsing_table() {
    assert_eq!(parse_page_ranges("1", 5).unwrap(), vec![1]);
    assert_eq!(parse_page_ranges("1-3", 5).unwrap(), vec![1, 2, 3]);
    assert_eq!(
        parse_page_ranges("1-3, 5, 8-10", 10).unwrap(),
        vec![1, 2, 3, 5, 8, 9, 10]
    );
    assert_eq!(parse_page_ranges(" 2 , 4 - 5 ", 5).unwrap(), vec![2, 4, 5]);
    assert_eq!(parse_page_ranges("2,2,1-2", 5).unwrap(), vec![2, 1]);
    for bad in ["", "0", "6", "3-1", "a", "1-", "-3", "1,,2", "1-2-3", "1.5"] {
        assert!(
            parse_page_ranges(bad, 5).is_err(),
            "{bad:?} must be rejected"
        );
    }
    assert!(parse_page_ranges("1", 0).is_err());
}

// --- Page operations -------------------------------------------------------

#[test]
fn split_and_extract_keep_only_selected_pages() {
    let bytes = text_pdf(&["PageOne", "PageTwo", "PageThree"]);
    let doc = load_document_mem(&bytes).unwrap();
    let mut split = split_document(&doc, &[2, 3]).unwrap();
    let split = roundtrip(&mut split);
    assert_eq!(drdoc_core::page_count(&split), 2);
    let text = extracted_text(&split, &[1, 2]);
    assert!(text.contains("PageTwo") && text.contains("PageThree"));
    assert!(!text.contains("PageOne"));
}

#[test]
fn merge_preserves_order_across_documents() {
    let a = load_document_mem(&text_pdf(&["AOne", "ATwo"])).unwrap();
    let b = load_document_mem(&text_pdf(&["BOne"])).unwrap();
    let mut merged = merge_documents(&[a, b]).unwrap();
    let merged = roundtrip(&mut merged);
    assert_eq!(drdoc_core::page_count(&merged), 3);
    let text = extracted_text(&merged, &[1, 2, 3]);
    let p1 = text.find("AOne").unwrap();
    let p2 = text.find("ATwo").unwrap();
    let p3 = text.find("BOne").unwrap();
    assert!(p1 < p2 && p2 < p3, "order wrong: {text:?}");
}

#[test]
fn reorder_delete_rotate_burst() {
    let bytes = text_pdf(&["PageOne", "PageTwo", "PageThree"]);
    let doc = load_document_mem(&bytes).unwrap();

    let mut reordered = reorder_document(&doc, &[3, 1, 2]).unwrap();
    let reordered = roundtrip(&mut reordered);
    let text = extracted_text(&reordered, &[1, 2, 3]);
    assert!(text.find("PageThree").unwrap() < text.find("PageOne").unwrap());
    assert!(reorder_document(&doc, &[1, 1, 2]).is_err());
    assert!(reorder_document(&doc, &[1, 2]).is_err());

    let mut deleted = delete_pages_document(&doc, &[2]).unwrap();
    let deleted = roundtrip(&mut deleted);
    assert_eq!(drdoc_core::page_count(&deleted), 2);
    assert!(delete_pages_document(&doc, &[1, 2, 3]).is_err());

    let mut rotated = rotate_document(&doc, &[2], 90).unwrap();
    let rotated = roundtrip(&mut rotated);
    let pages = rotated.get_pages();
    let page2 = pages[&2];
    let obj = rotated.get_object(page2).unwrap();
    let Object::Dictionary(dict) = obj else {
        panic!("page is dict")
    };
    assert_eq!(*dict.get(b"Rotate").unwrap(), Object::Integer(90));
    assert!(rotate_document(&doc, &[], 45).is_err());

    let singles = burst_document(&doc).unwrap();
    assert_eq!(singles.len(), 3);
    for single in &singles {
        assert_eq!(drdoc_core::page_count(single), 1);
    }
}

#[test]
fn file_page_ops_round_trip() {
    let (_ws, dir) = test_workspace();
    let input = dir.join("doc.pdf");
    std::fs::write(&input, text_pdf(&["PageOne", "PageTwo", "PageThree"])).unwrap();
    let out = split_file(
        &input,
        None,
        "2-3",
        &CancellationToken::new(),
        &NoopProgress,
    )
    .unwrap();
    assert_eq!(out, dir.join("doc-split.pdf"));
    let info = inspect(&out).unwrap();
    assert_eq!(info.page_count, 2);

    let burst_dir = dir.join("pages");
    let paths = burst_file(&input, &burst_dir, &CancellationToken::new(), &NoopProgress).unwrap();
    assert_eq!(paths.len(), 3);
    assert!(paths.iter().all(|p| p.exists()));
}

// --- Temp workspace / inspect ----------------------------------------------

#[test]
fn temp_workspace_cleans_up_on_drop_and_finish() {
    let (ws, dir) = test_workspace();
    std::fs::write(dir.join("scratch.bin"), b"x").unwrap();
    assert!(dir.exists());
    drop(ws);
    assert!(!dir.exists(), "drop must remove the workspace");

    let (ws, dir) = test_workspace();
    std::fs::write(dir.join("scratch.bin"), b"x").unwrap();
    ws.finish().unwrap();
    assert!(!dir.exists(), "finish must remove the workspace");
}

#[test]
fn inspect_reports_pages_and_size() {
    let (_ws, dir) = test_workspace();
    let input = dir.join("doc.pdf");
    let bytes = text_pdf(&["PageOne", "PageTwo"]);
    std::fs::write(&input, &bytes).unwrap();
    let info = inspect(&input).unwrap();
    assert_eq!(info.page_count, 2);
    assert_eq!(info.file_size_bytes, bytes.len() as u64);
    assert!(!info.encrypted);
}

#[test]
fn derivative_paths_match_the_naming_scheme() {
    assert_eq!(
        derivative_path(std::path::Path::new("a/b/report.pdf"), "compressed"),
        PathBuf::from("a/b/report-compressed.pdf")
    );
    assert_eq!(
        derivative_path(std::path::Path::new("report.pdf"), "merged"),
        PathBuf::from("report-merged.pdf")
    );
}
