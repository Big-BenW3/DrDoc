//! Step 2 core features: watermarking (FR-3.1) and images-to-PDF (FR-3.3).
//! Fixtures are generated in-test; no binary blobs are committed.

use std::io::Cursor;
use std::path::PathBuf;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, Stream};

use drdoc_core::{
    CancellationToken, ImagesToPdfOptions, NoopProgress, PageSize, TempWorkspace, WatermarkOptions,
    WatermarkPosition, doc::serialize_document, images_to_document, images_to_pdf_file,
    load_document_mem, page_count, watermark_document, watermark_file,
};

fn text_op(text: &str) -> Vec<Operation> {
    vec![
        Operation::new("BT", vec![]),
        Operation::new(
            "Tf",
            vec![Object::Name(b"F1".to_vec()), Object::Integer(24)],
        ),
        Operation::new("Td", vec![Object::Real(80.0), Object::Real(400.0)]),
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

fn text_pdf(texts: &[&str]) -> Vec<u8> {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut font = Dictionary::new();
    font.set("Type", Object::Name(b"Font".to_vec()));
    font.set("Subtype", Object::Name(b"Type1".to_vec()));
    font.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
    let font_id = doc.add_object(Object::Dictionary(font));
    let mut kids = Vec::new();
    for text in texts {
        let content = Content {
            operations: text_op(text),
        }
        .encode()
        .unwrap();
        let content_id = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), content)));
        let mut fonts = Dictionary::new();
        fonts.set("F1", Object::Reference(font_id));
        let mut resources = Dictionary::new();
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
    doc.save_modern(&mut cursor).unwrap();
    cursor.into_inner()
}

fn roundtrip(doc: &mut Document) -> Document {
    let bytes = serialize_document(doc).expect("serialize");
    load_document_mem(&bytes).expect("reload")
}

fn wm(text: &str) -> WatermarkOptions {
    WatermarkOptions {
        text: text.to_owned(),
        ..Default::default()
    }
}

#[test]
fn watermark_lands_on_every_page_by_default() {
    let doc = load_document_mem(&text_pdf(&["Alpha", "Beta"])).unwrap();
    let mut out =
        watermark_document(&doc, &wm("DRAFT"), &CancellationToken::new(), &NoopProgress).unwrap();
    let out = roundtrip(&mut out);
    let p1 = out.extract_text(&[1]).unwrap();
    let p2 = out.extract_text(&[2]).unwrap();
    assert!(p1.contains("DRAFT") && p1.contains("Alpha"), "p1: {p1:?}");
    assert!(p2.contains("DRAFT") && p2.contains("Beta"), "p2: {p2:?}");
}

#[test]
fn watermark_respects_page_selection() {
    let doc = load_document_mem(&text_pdf(&["Alpha", "Beta"])).unwrap();
    let opts = WatermarkOptions {
        pages: Some("2".to_owned()),
        ..wm("DRAFT")
    };
    let mut out =
        watermark_document(&doc, &opts, &CancellationToken::new(), &NoopProgress).unwrap();
    let out = roundtrip(&mut out);
    assert!(!out.extract_text(&[1]).unwrap().contains("DRAFT"));
    assert!(out.extract_text(&[2]).unwrap().contains("DRAFT"));
}

#[test]
fn watermark_header_and_footer_positions() {
    let doc = load_document_mem(&text_pdf(&["Alpha"])).unwrap();
    for position in [WatermarkPosition::Header, WatermarkPosition::Footer] {
        let opts = WatermarkOptions {
            position,
            ..wm("HEADERMARK")
        };
        let mut out =
            watermark_document(&doc, &opts, &CancellationToken::new(), &NoopProgress).unwrap();
        let out = roundtrip(&mut out);
        assert!(
            out.extract_text(&[1]).unwrap().contains("HEADERMARK"),
            "{position:?}"
        );
    }
}

#[test]
fn watermark_rejects_invalid_options() {
    let doc = load_document_mem(&text_pdf(&["Alpha"])).unwrap();
    assert!(watermark_document(&doc, &wm(""), &CancellationToken::new(), &NoopProgress).is_err());
    assert!(
        watermark_document(&doc, &wm("   "), &CancellationToken::new(), &NoopProgress).is_err()
    );
    let bad_opacity = WatermarkOptions {
        opacity: 1.5,
        ..wm("DRAFT")
    };
    assert!(
        watermark_document(&doc, &bad_opacity, &CancellationToken::new(), &NoopProgress).is_err()
    );
    let bad_pages = WatermarkOptions {
        pages: Some("9".to_owned()),
        ..wm("DRAFT")
    };
    assert!(
        watermark_document(&doc, &bad_pages, &CancellationToken::new(), &NoopProgress).is_err()
    );
}

#[test]
fn watermark_file_uses_derivative_name() {
    let ws = TempWorkspace::create().unwrap();
    let dir: PathBuf = ws.path().to_path_buf();
    let input = dir.join("memo.pdf");
    std::fs::write(&input, text_pdf(&["Alpha"])).unwrap();
    let out = watermark_file(
        &input,
        None,
        &wm("DRAFT"),
        &CancellationToken::new(),
        &NoopProgress,
    )
    .unwrap();
    assert_eq!(out, dir.join("memo-watermarked.pdf"));
    assert!(out.exists());
}

fn write_test_images(dir: &std::path::Path) -> (PathBuf, PathBuf) {
    let png_path = dir.join("first.png");
    let jpg_path = dir.join("second.jpg");
    let png = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        200,
        100,
        image::Rgb([200_u8, 30, 30]),
    ));
    png.save(&png_path).unwrap();
    let jpg = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        120,
        80,
        image::Rgb([30_u8, 30, 200]),
    ));
    jpg.save(&jpg_path).unwrap();
    (png_path, jpg_path)
}

fn media_box_width(doc: &Document, page: u32) -> f64 {
    let pages = doc.get_pages();
    let obj = doc.get_object(pages[&page]).unwrap();
    let Object::Dictionary(dict) = obj else {
        panic!("page dict")
    };
    let Object::Array(items) = dict.get(b"MediaBox").unwrap() else {
        panic!("mediabox array")
    };
    match &items[2] {
        Object::Real(r) => *r,
        Object::Integer(i) => *i as f64,
        other => panic!("unexpected mediabox value {other:?}"),
    }
}

#[test]
fn images_to_pdf_a4_and_fit_layouts() {
    let ws = TempWorkspace::create().unwrap();
    let dir = ws.path().to_path_buf();
    let (png, jpg) = write_test_images(&dir);
    let inputs = vec![png.clone(), jpg.clone()];

    let mut doc = images_to_document(
        &inputs,
        &ImagesToPdfOptions::default(),
        &CancellationToken::new(),
        &NoopProgress,
    )
    .unwrap();
    let doc = roundtrip(&mut doc);
    assert_eq!(page_count(&doc), 2);
    assert!((media_box_width(&doc, 1) - 595.28).abs() < 0.01, "A4 width");

    let mut fit = images_to_document(
        &inputs[..1],
        &ImagesToPdfOptions {
            page_size: PageSize::Fit,
            ..Default::default()
        },
        &CancellationToken::new(),
        &NoopProgress,
    )
    .unwrap();
    let fit = roundtrip(&mut fit);
    // 200 px at 96 dpi = 150 pt wide.
    assert!((media_box_width(&fit, 1) - 150.0).abs() < 0.01);
}

#[test]
fn images_to_pdf_file_defaults_and_errors() {
    let ws = TempWorkspace::create().unwrap();
    let dir = ws.path().to_path_buf();
    let (png, jpg) = write_test_images(&dir);
    let out = images_to_pdf_file(
        &[png, jpg],
        None,
        &ImagesToPdfOptions::default(),
        &CancellationToken::new(),
        &NoopProgress,
    )
    .unwrap();
    assert_eq!(out, dir.join("first-images.pdf"));
    let info = drdoc_core::inspect(&out).unwrap();
    assert_eq!(info.page_count, 2);

    let missing = dir.join("nope.png");
    assert!(
        images_to_pdf_file(
            &[missing],
            None,
            &ImagesToPdfOptions::default(),
            &CancellationToken::new(),
            &NoopProgress
        )
        .is_err()
    );
    assert!(
        images_to_document(
            &[],
            &ImagesToPdfOptions::default(),
            &CancellationToken::new(),
            &NoopProgress
        )
        .is_err()
    );
}
