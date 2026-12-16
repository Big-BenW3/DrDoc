//! Everyday editing tools: page numbers, crop, metadata, form filling,
//! true text redaction, and page insertion. Fixtures generated in-test.

use std::io::Cursor;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

use drdoc_core::doc::serialize_document;
use drdoc_core::{
    CancellationToken, DocumentMetadata, ImageStampOptions, NoopProgress, PageCrop,
    PageNumberPosition, PageNumbersOptions, RedactionOptions, StampPosition,
    add_image_stamp_document, add_page_numbers_document, crop_document, fill_form_document,
    get_metadata, insert_pages_from_document, list_form_fields, load_document_mem, page_count,
    redact_text_document, replace_text_document, set_metadata_document,
};

fn text_op(text: &str, y: f64) -> Vec<Operation> {
    vec![
        Operation::new("BT", vec![]),
        Operation::new(
            "Tf",
            vec![Object::Name(b"F1".to_vec()), Object::Integer(18)],
        ),
        Operation::new("Td", vec![Object::Real(80.0), Object::Real(y)]),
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

fn font_object(doc: &mut Document) -> ObjectId {
    let mut font = Dictionary::new();
    font.set("Type", Object::Name(b"Font".to_vec()));
    font.set("Subtype", Object::Name(b"Type1".to_vec()));
    font.set("BaseFont", Object::Name(b"Helvetica".to_vec()));
    doc.add_object(Object::Dictionary(font))
}

fn text_pdf(texts: &[&str]) -> Vec<u8> {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let font_id = font_object(&mut doc);
    let mut kids = Vec::new();
    for text in texts {
        let content = Content {
            operations: text_op(text, 400.0),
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

fn form_pdf() -> Vec<u8> {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let page_id = doc.new_object_id();
    let font_id = font_object(&mut doc);
    let content = Content {
        operations: text_op("Please sign below", 560.0),
    }
    .encode()
    .unwrap();
    let content_id = doc.add_object(Object::Stream(Stream::new(Dictionary::new(), content)));

    let mut field = Dictionary::new();
    field.set("Type", Object::Name(b"Annot".to_vec()));
    field.set("Subtype", Object::Name(b"Widget".to_vec()));
    field.set("FT", Object::Name(b"Tx".to_vec()));
    field.set(
        "T",
        Object::String(b"full_name".to_vec(), lopdf::StringFormat::Literal),
    );
    field.set(
        "V",
        Object::String(Vec::new(), lopdf::StringFormat::Literal),
    );
    field.set(
        "Rect",
        Object::Array(vec![
            Object::Integer(80),
            Object::Integer(500),
            Object::Integer(320),
            Object::Integer(526),
        ]),
    );
    field.set("P", Object::Reference(page_id));
    let field_id = doc.add_object(Object::Dictionary(field));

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
    page.set("Annots", Object::Array(vec![Object::Reference(field_id)]));
    doc.objects.insert(page_id, Object::Dictionary(page));

    let mut pages = Dictionary::new();
    pages.set("Type", Object::Name(b"Pages".to_vec()));
    pages.set("Kids", Object::Array(vec![Object::Reference(page_id)]));
    pages.set("Count", Object::Integer(1));
    doc.objects.insert(pages_id, Object::Dictionary(pages));

    let mut acroform = Dictionary::new();
    acroform.set("Fields", Object::Array(vec![Object::Reference(field_id)]));
    let acroform_id = doc.add_object(Object::Dictionary(acroform));

    let mut catalog = Dictionary::new();
    catalog.set("Type", Object::Name(b"Catalog".to_vec()));
    catalog.set("Pages", Object::Reference(pages_id));
    catalog.set("AcroForm", Object::Reference(acroform_id));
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

#[test]
fn page_numbers_stamp_each_page() {
    let doc = load_document_mem(&text_pdf(&["Alpha", "Beta"])).unwrap();
    let options = PageNumbersOptions {
        format: "{page} of {pages}".to_owned(),
        position: PageNumberPosition::BottomRight,
        ..Default::default()
    };
    let mut out =
        add_page_numbers_document(&doc, &options, &CancellationToken::new(), &NoopProgress)
            .unwrap();
    let out = roundtrip(&mut out);
    assert!(out.extract_text(&[1]).unwrap().contains("1 of 2"));
    assert!(out.extract_text(&[2]).unwrap().contains("2 of 2"));
}

#[test]
fn crop_sets_cropbox_relative_to_mediabox() {
    let doc = load_document_mem(&text_pdf(&["Alpha"])).unwrap();
    let crop = PageCrop {
        left: 36.0,
        bottom: 36.0,
        right: 36.0,
        top: 72.0,
    };
    let mut out =
        crop_document(&doc, None, &crop, &CancellationToken::new(), &NoopProgress).unwrap();
    let out = roundtrip(&mut out);
    let pages = out.get_pages();
    let Object::Dictionary(dict) = out.get_object(pages[&1]).unwrap() else {
        panic!("dict")
    };
    assert_eq!(
        *dict.get(b"CropBox").unwrap(),
        Object::Array(vec![
            Object::Real(36.0),
            Object::Real(36.0),
            Object::Real(576.0),
            Object::Real(720.0)
        ])
    );
    let too_much = PageCrop {
        left: 700.0,
        bottom: 0.0,
        right: 0.0,
        top: 0.0,
    };
    assert!(
        crop_document(
            &doc,
            None,
            &too_much,
            &CancellationToken::new(),
            &NoopProgress
        )
        .is_err()
    );
}

#[test]
fn metadata_set_and_clear() {
    let doc = load_document_mem(&text_pdf(&["Alpha"])).unwrap();
    let meta = DocumentMetadata {
        title: Some("Quarterly Results".to_owned()),
        author: Some("Ada Lovelace".to_owned()),
        ..Default::default()
    };
    let mut out = set_metadata_document(&doc, &meta).unwrap();
    let out = roundtrip(&mut out);
    let got = get_metadata(&out);
    assert_eq!(got.title.as_deref(), Some("Quarterly Results"));
    assert_eq!(got.author.as_deref(), Some("Ada Lovelace"));

    let clear = DocumentMetadata {
        title: Some(String::new()),
        ..Default::default()
    };
    let mut out2 = set_metadata_document(&out, &clear).unwrap();
    let out2 = roundtrip(&mut out2);
    assert_eq!(get_metadata(&out2).title, None);
    assert_eq!(get_metadata(&out2).author.as_deref(), Some("Ada Lovelace"));
}

#[test]
fn form_fields_list_and_fill() {
    let doc = load_document_mem(&form_pdf()).unwrap();
    let fields = list_form_fields(&doc);
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].name, "full_name");
    assert_eq!(fields[0].field_type, "text");
    assert_eq!(fields[0].value, "");

    let mut filled = fill_form_document(
        &doc,
        &[("full_name".to_owned(), "Ada Lovelace".to_owned())],
        &CancellationToken::new(),
        &NoopProgress,
    )
    .unwrap();
    let filled = roundtrip(&mut filled);
    assert_eq!(list_form_fields(&filled)[0].value, "Ada Lovelace");

    assert!(
        fill_form_document(
            &doc,
            &[("nope".to_owned(), "x".to_owned())],
            &CancellationToken::new(),
            &NoopProgress,
        )
        .is_err()
    );
}

#[test]
fn redaction_removes_text_from_saved_bytes() {
    let bytes = text_pdf(&["Contact jane@example.com today", "Nothing here"]);
    let doc = load_document_mem(&bytes).unwrap();
    let options = RedactionOptions {
        search_text: "jane@example.com".to_owned(),
        pages: None,
    };
    let (mut out, report) =
        redact_text_document(&doc, &options, &CancellationToken::new(), &NoopProgress).unwrap();
    assert_eq!(report.replacements, 1);
    assert_eq!(report.pages_affected, 1);
    let saved = serialize_document(&mut out).unwrap();
    let needle = b"jane@example.com";
    assert!(
        !saved.windows(needle.len()).any(|w| w == needle),
        "redacted text must not survive anywhere in the saved bytes"
    );
    let reloaded = load_document_mem(&saved).unwrap();
    let text = reloaded.extract_text(&[1]).unwrap();
    assert!(!text.contains("jane@example.com"));
    assert!(text.contains("Contact"));
    assert!(text.contains("today"));
}

#[test]
fn insert_pages_in_the_middle() {
    let a = load_document_mem(&text_pdf(&["AOne", "ATwo"])).unwrap();
    let b = load_document_mem(&text_pdf(&["BMid"])).unwrap();
    let mut out = insert_pages_from_document(&a, &b, 1, None).unwrap();
    let out = roundtrip(&mut out);
    assert_eq!(page_count(&out), 3);
    let text = out.extract_text(&[1, 2, 3]).unwrap();
    let p1 = text.find("AOne").unwrap();
    let p2 = text.find("BMid").unwrap();
    let p3 = text.find("ATwo").unwrap();
    assert!(p1 < p2 && p2 < p3, "order: {text:?}");
}

#[test]
fn replace_text_edits_existing_words() {
    let doc = load_document_mem(&text_pdf(&["Hello world from DrDoc", "world again"])).unwrap();
    let (mut out, report) = replace_text_document(
        &doc,
        "world",
        "there",
        None,
        &CancellationToken::new(),
        &NoopProgress,
    )
    .unwrap();
    assert_eq!(report.replacements, 2);
    assert_eq!(report.pages_affected, 2);
    let out = roundtrip(&mut out);
    let text = out.extract_text(&[1, 2]).unwrap();
    assert!(text.contains("there"), "{text:?}");
    assert!(!text.contains("world"), "{text:?}");
}

#[test]
fn signature_stamp_embeds_transparent_png() {
    // Transparent PNG with a black diagonal stroke, like a drawn signature.
    let mut img = image::RgbaImage::new(200, 80);
    for i in 0..120u32 {
        img.put_pixel(20 + i, 55 - i / 3, image::Rgba([20, 20, 20, 255]));
    }
    let mut png = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let png_bytes = png.into_inner();

    let doc = load_document_mem(&text_pdf(&["Sign here"])).unwrap();
    let options = ImageStampOptions {
        width_pt: 120.0,
        ..Default::default()
    };
    let mut out = add_image_stamp_document(
        &doc,
        &png_bytes,
        &options,
        &CancellationToken::new(),
        &NoopProgress,
    )
    .unwrap();
    let out = roundtrip(&mut out);
    let pages = out.get_pages();
    let images = out.get_page_images(pages[&1]).unwrap();
    assert_eq!(images.len(), 1);
    assert_eq!(images[0].width, 200);
    assert_eq!(images[0].height, 80);
    let content = out.get_and_decode_page_content(pages[&1]).unwrap();
    let has_sig_do = content.operations.iter().any(|op| {
        op.operator == "Do"
            && matches!(op.operands.first(), Some(Object::Name(n)) if n == b"DrDocSig")
    });
    assert!(has_sig_do, "stamp draw operator missing");
    assert_eq!(StampPosition::BottomRight, StampPosition::BottomRight);
}
