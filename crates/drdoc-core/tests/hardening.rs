//! Step 5 hardening: hostile and edge-case inputs must fail with plain
//! errors or succeed safely, never panic, hang, or corrupt output.

use std::io::Cursor;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, Stream};

use drdoc_core::doc::serialize_document;
use drdoc_core::{
    CancellationToken, CompressionPreset, DocumentMetadata, ImageStampOptions, NoopProgress,
    PageCrop, RedactionOptions, add_image_stamp_document, compress_bytes, crop_document,
    get_metadata, inspect, load_document_mem, page_count, redact_text_document,
    replace_text_document, set_metadata_document,
};

fn text_pdf(text: &str) -> Vec<u8> {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut font = Dictionary::new();
    font.set("Type", Object::Name(b"Font".to_vec()));
    font.set("Subtype", Object::Name(b"Type1".to_vec()));
    font.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
    let font_id = doc.add_object(Object::Dictionary(font));
    let content = Content {
        operations: vec![
            Operation::new("BT", vec![]),
            Operation::new(
                "Tf",
                vec![Object::Name(b"F1".to_vec()), Object::Integer(18)],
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
        ],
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
    let page_id = doc.add_object(Object::Dictionary(page));
    let mut pages = Dictionary::new();
    pages.set("Type", Object::Name(b"Pages".to_vec()));
    pages.set("Kids", Object::Array(vec![Object::Reference(page_id)]));
    pages.set("Count", Object::Integer(1));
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

fn token() -> CancellationToken {
    CancellationToken::new()
}

#[test]
fn truncated_and_garbage_inputs_error_without_panic() {
    let valid = text_pdf("Hello");
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty", Vec::new()),
        ("truncated-10", valid[..10].to_vec()),
        ("truncated-half", valid[..valid.len() / 2].to_vec()),
        ("garbage", b"%PDF-1.7 not really a pdf at all".to_vec()),
        ("text", b"just some text\n".to_vec()),
    ];
    for (label, bytes) in cases {
        let result = compress_bytes(&bytes, CompressionPreset::Balanced, &token(), &NoopProgress);
        assert!(result.is_err(), "{label} must be rejected, got Ok");
        let err = result.unwrap_err();
        assert!(
            matches!(
                err,
                drdoc_core::DrDocError::CorruptFile(_) | drdoc_core::DrDocError::Io(_)
            ),
            "{label}: unexpected error variant {err:?}"
        );
    }
}

#[test]
fn trailing_garbage_after_eof_still_loads() {
    let mut bytes = text_pdf("Survivor");
    bytes.extend_from_slice(b"\nGARBAGE AFTER EOF\x00\x01\x02");
    let doc = load_document_mem(&bytes).expect("lenient load must survive trailing garbage");
    assert_eq!(page_count(&doc), 1);
    assert!(doc.extract_text(&[1]).unwrap().contains("Survivor"));
}

#[test]
fn zero_page_document_inspects_without_panic() {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut pages = Dictionary::new();
    pages.set("Type", Object::Name(b"Pages".to_vec()));
    pages.set("Kids", Object::Array(vec![]));
    pages.set("Count", Object::Integer(0));
    doc.objects.insert(pages_id, Object::Dictionary(pages));
    let mut catalog = Dictionary::new();
    catalog.set("Type", Object::Name(b"Catalog".to_vec()));
    catalog.set("Pages", Object::Reference(pages_id));
    let catalog_id = doc.add_object(Object::Dictionary(catalog));
    doc.trailer.set("Root", Object::Reference(catalog_id));
    let mut cursor = Cursor::new(Vec::new());
    doc.save_modern(&mut cursor).unwrap();
    let bytes = cursor.into_inner();

    let dir = std::env::temp_dir().join(format!("drdoc-hardening-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("zero-pages.pdf");
    std::fs::write(&path, &bytes).unwrap();
    let info = inspect(&path).expect("zero-page PDF should inspect");
    assert_eq!(info.page_count, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unicode_metadata_round_trips() {
    let doc = load_document_mem(&text_pdf("Hello")).unwrap();
    let meta = DocumentMetadata {
        title: Some("Cafe Review 2026".to_owned()),
        author: Some("Jose Nunez".to_owned()),
        ..Default::default()
    };
    let mut out = set_metadata_document(&doc, &meta).unwrap();
    let bytes = serialize_document(&mut out).unwrap();
    let reloaded = load_document_mem(&bytes).unwrap();
    let got = get_metadata(&reloaded);
    assert_eq!(got.title.as_deref(), Some("Cafe Review 2026"));
    assert_eq!(got.author.as_deref(), Some("Jose Nunez"));
}

#[test]
fn redaction_with_no_match_is_a_clean_noop() {
    let doc = load_document_mem(&text_pdf("Nothing to hide here")).unwrap();
    let options = RedactionOptions {
        search_text: "absent-string".to_owned(),
        pages: None,
    };
    let (mut out, report) = redact_text_document(&doc, &options, &token(), &NoopProgress).unwrap();
    assert_eq!(report.replacements, 0);
    assert_eq!(report.pages_affected, 0);
    let bytes = serialize_document(&mut out).unwrap();
    let reloaded = load_document_mem(&bytes).unwrap();
    assert!(
        reloaded
            .extract_text(&[1])
            .unwrap()
            .contains("Nothing to hide")
    );
}

#[test]
fn replace_with_empty_replacement_deletes_text() {
    let doc = load_document_mem(&text_pdf("Remove secretword please")).unwrap();
    let (mut out, report) =
        replace_text_document(&doc, "secretword", "", None, &token(), &NoopProgress).unwrap();
    assert_eq!(report.replacements, 1);
    let bytes = serialize_document(&mut out).unwrap();
    let reloaded = load_document_mem(&bytes).unwrap();
    let text = reloaded.extract_text(&[1]).unwrap();
    assert!(!text.contains("secretword"), "{text:?}");
    assert!(text.contains("Remove"));
}

#[test]
fn invalid_stamp_inputs_error_clearly() {
    let doc = load_document_mem(&text_pdf("Hello")).unwrap();
    let options = ImageStampOptions::default();
    let err = add_image_stamp_document(&doc, b"not an image", &options, &token(), &NoopProgress)
        .expect_err("garbage stamp bytes must be rejected");
    assert!(
        matches!(err, drdoc_core::DrDocError::InvalidInput(_)),
        "{err:?}"
    );
    let bad_width = ImageStampOptions {
        width_pt: -5.0,
        ..Default::default()
    };
    let png = {
        let mut buf = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image::RgbaImage::new(4, 4))
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        buf.into_inner()
    };
    assert!(add_image_stamp_document(&doc, &png, &bad_width, &token(), &NoopProgress).is_err());
}

#[test]
fn crop_everything_is_rejected() {
    let doc = load_document_mem(&text_pdf("Hello")).unwrap();
    let crop = PageCrop {
        left: 400.0,
        bottom: 0.0,
        right: 400.0,
        top: 0.0,
    };
    assert!(crop_document(&doc, None, &crop, &token(), &NoopProgress).is_err());
    let negative = PageCrop {
        left: -1.0,
        bottom: 0.0,
        right: 0.0,
        top: 0.0,
    };
    assert!(crop_document(&doc, None, &negative, &token(), &NoopProgress).is_err());
}

#[test]
fn many_page_document_survives_full_pipeline() {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut font = Dictionary::new();
    font.set("Type", Object::Name(b"Font".to_vec()));
    font.set("Subtype", Object::Name(b"Type1".to_vec()));
    font.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
    let font_id = doc.add_object(Object::Dictionary(font));
    let mut kids = Vec::new();
    for i in 1..=40u32 {
        let body = format!("Page {i} body text that compresses well when repeated");
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new(
                    "Tf",
                    vec![Object::Name(b"F1".to_vec()), Object::Integer(14)],
                ),
                Operation::new("Td", vec![Object::Real(72.0), Object::Real(720.0)]),
                Operation::new(
                    "Tj",
                    vec![Object::String(
                        body.into_bytes(),
                        lopdf::StringFormat::Literal,
                    )],
                ),
                Operation::new("ET", vec![]),
            ],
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
    pages.set("Count", Object::Integer(40));
    doc.objects.insert(pages_id, Object::Dictionary(pages));
    let mut catalog = Dictionary::new();
    catalog.set("Type", Object::Name(b"Catalog".to_vec()));
    catalog.set("Pages", Object::Reference(pages_id));
    let catalog_id = doc.add_object(Object::Dictionary(catalog));
    doc.trailer.set("Root", Object::Reference(catalog_id));
    let mut cursor = Cursor::new(Vec::new());
    doc.save_modern(&mut cursor).unwrap();
    let bytes = cursor.into_inner();

    let (compressed, report) =
        compress_bytes(&bytes, CompressionPreset::Balanced, &token(), &NoopProgress).unwrap();
    assert!(compressed.len() <= bytes.len());
    assert_eq!(report.pages, 40);
    let reloaded = load_document_mem(&compressed).unwrap();
    assert_eq!(page_count(&reloaded), 40);
    assert!(reloaded.extract_text(&[40]).unwrap().contains("Page 40"));
}
