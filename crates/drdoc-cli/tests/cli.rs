//! End-to-end CLI tests: run the real `drdoc` binary against fixture
//! PDFs/images generated in-test.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, Stream};

fn drdoc(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_drdoc"))
        .args(args)
        .output()
        .expect("run drdoc")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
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
        let mut ops = vec![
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
        ];
        for i in 0..40 {
            ops.push(Operation::new("BT", vec![]));
            ops.push(Operation::new(
                "Tf",
                vec![Object::Name(b"F1".to_vec()), Object::Integer(8)],
            ));
            ops.push(Operation::new(
                "Td",
                vec![Object::Real(80.0), Object::Real(380.0 - i as f64)],
            ));
            ops.push(Operation::new(
                "Tj",
                vec![Object::String(
                    format!("filler line {i} repeated words").into_bytes(),
                    lopdf::StringFormat::Literal,
                )],
            ));
            ops.push(Operation::new("ET", vec![]));
        }
        let content = Content { operations: ops }.encode().unwrap();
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

fn test_dir(tag: &str) -> (drdoc_core::TempWorkspace, PathBuf) {
    let ws = drdoc_core::TempWorkspace::create().expect("temp workspace");
    let dir = ws.path().join(tag);
    std::fs::create_dir_all(&dir).unwrap();
    (ws, dir)
}

fn write_pdf(dir: &Path, name: &str, texts: &[&str]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, text_pdf(texts)).unwrap();
    path
}

#[test]
fn compress_text_and_json_modes() {
    let (_ws, dir) = test_dir("compress");
    let input = write_pdf(&dir, "report.pdf", &["Alpha", "Beta"]);

    let out = drdoc(&["compress", input.to_str().unwrap()]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("->"), "summary: {text}");
    assert!(text.contains("saved"), "summary: {text}");
    let compressed = dir.join("report-compressed.pdf");
    assert!(compressed.exists());

    let json_out = dir.join("json-out.pdf");
    let out = drdoc(&[
        "--json",
        "compress",
        "-o",
        json_out.to_str().unwrap(),
        input.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    let value: serde_json::Value = serde_json::from_str(&stdout(&out)).expect("json stdout");
    let entries = value.as_array().expect("array");
    assert_eq!(entries.len(), 1);
    assert!(entries[0]["saved_percent"].is_number());
    assert_eq!(entries[0]["preset"], "balanced");
    assert!(json_out.exists());
}

#[test]
fn merge_and_split_commands() {
    let (_ws, dir) = test_dir("merge-split");
    let a = write_pdf(&dir, "a.pdf", &["AOne", "ATwo"]);
    let b = write_pdf(&dir, "b.pdf", &["BOne"]);

    let merged = dir.join("merged.pdf");
    let out = drdoc(&[
        "merge",
        "-o",
        merged.to_str().unwrap(),
        a.to_str().unwrap(),
        b.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    assert_eq!(drdoc_core::inspect(&merged).unwrap().page_count, 3);

    let split = dir.join("split.pdf");
    let out = drdoc(&[
        "split",
        "--pages",
        "2-3",
        "-o",
        split.to_str().unwrap(),
        merged.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    assert_eq!(drdoc_core::inspect(&split).unwrap().page_count, 2);

    let burst_dir = dir.join("pages");
    let out = drdoc(&[
        "split",
        "--burst",
        "--out-dir",
        burst_dir.to_str().unwrap(),
        merged.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    assert_eq!(std::fs::read_dir(&burst_dir).unwrap().count(), 3);
}

#[test]
fn watermark_and_images_commands() {
    let (_ws, dir) = test_dir("wm-images");
    let input = write_pdf(&dir, "memo.pdf", &["Alpha"]);
    let marked = dir.join("marked.pdf");
    let out = drdoc(&[
        "watermark",
        "--text",
        "DRAFT",
        "-o",
        marked.to_str().unwrap(),
        input.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    let doc = drdoc_core::load_document(&marked).unwrap();
    assert!(doc.extract_text(&[1]).unwrap().contains("DRAFT"));

    let png = dir.join("one.png");
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        100,
        80,
        image::Rgb([10_u8, 20, 30]),
    ))
    .save(&png)
    .unwrap();
    let jpg = dir.join("two.jpg");
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        90,
        60,
        image::Rgb([200_u8, 20, 30]),
    ))
    .save(&jpg)
    .unwrap();
    let pdf_out = dir.join("images.pdf");
    let out = drdoc(&[
        "images-to-pdf",
        "-o",
        pdf_out.to_str().unwrap(),
        png.to_str().unwrap(),
        jpg.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    assert_eq!(drdoc_core::inspect(&pdf_out).unwrap().page_count, 2);
}

#[test]
fn failures_are_clear_nonzero_and_write_nothing() {
    let (_ws, dir) = test_dir("failures");
    let missing = dir.join("nope.pdf");
    let out = drdoc(&["compress", missing.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("not found"),
        "stderr: {}",
        stderr(&out)
    );

    let junk = dir.join("junk.pdf");
    std::fs::write(&junk, b"not a pdf").unwrap();
    let junk_out = dir.join("junk-compressed.pdf");
    let out = drdoc(&[
        "compress",
        "-o",
        junk_out.to_str().unwrap(),
        junk.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("damaged"), "stderr: {}", stderr(&out));
    assert!(!junk_out.exists());

    let real = write_pdf(&dir, "real.pdf", &["Alpha"]);
    let out = drdoc(&["split", real.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("--pages is required"),
        "stderr: {}",
        stderr(&out)
    );
}

#[test]
fn editing_commands_round_trip() {
    let (_ws, dir) = test_dir("editing");
    let input = write_pdf(&dir, "doc.pdf", &["Alpha", "Beta"]);

    let numbered = dir.join("numbered.pdf");
    let out = drdoc(&[
        "numbers",
        "--format",
        "{page} of {pages}",
        "-o",
        numbered.to_str().unwrap(),
        input.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    let doc = drdoc_core::load_document(&numbered).unwrap();
    assert!(doc.extract_text(&[1]).unwrap().contains("1 of 2"));

    let edited = dir.join("edited.pdf");
    let out = drdoc(&[
        "edit-text",
        "--find",
        "Alpha",
        "--replace",
        "Omega",
        "-o",
        edited.to_str().unwrap(),
        input.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    let doc = drdoc_core::load_document(&edited).unwrap();
    let text = doc.extract_text(&[1]).unwrap();
    assert!(
        text.contains("Omega") && !text.contains("Alpha"),
        "{text:?}"
    );

    let redacted = dir.join("redacted.pdf");
    let out = drdoc(&[
        "--json",
        "redact",
        "--text",
        "Beta",
        "-o",
        redacted.to_str().unwrap(),
        input.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    let doc = drdoc_core::load_document(&redacted).unwrap();
    assert!(!doc.extract_text(&[2]).unwrap().contains("Beta"));

    let out = drdoc(&["metadata", input.to_str().unwrap()]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    assert!(stdout(&out).contains("Title:"));
    let with_meta = dir.join("with-meta.pdf");
    let out = drdoc(&[
        "metadata",
        "--title",
        "My Doc",
        "-o",
        with_meta.to_str().unwrap(),
        input.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    assert!(stdout(&out).contains("Title: My Doc"));
    let doc = drdoc_core::load_document(&with_meta).unwrap();
    assert_eq!(
        drdoc_core::get_metadata(&doc).title.as_deref(),
        Some("My Doc")
    );

    let cropped = dir.join("cropped.pdf");
    let out = drdoc(&[
        "crop",
        "--left",
        "36",
        "--right",
        "36",
        "-o",
        cropped.to_str().unwrap(),
        input.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    assert_eq!(drdoc_core::inspect(&cropped).unwrap().page_count, 2);

    let rotated = dir.join("rotated.pdf");
    let out = drdoc(&[
        "rotate",
        "--degrees",
        "90",
        "-o",
        rotated.to_str().unwrap(),
        input.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    let doc = drdoc_core::load_document(&rotated).unwrap();
    let pages = doc.get_pages();
    let obj = doc.get_object(pages[&1]).unwrap().clone();
    let lopdf::Object::Dictionary(dict) = obj else {
        panic!("page dict")
    };
    assert_eq!(*dict.get(b"Rotate").unwrap(), lopdf::Object::Integer(90));

    let sig = dir.join("sig.png");
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        120,
        40,
        image::Rgba([10_u8, 10, 10, 255]),
    ))
    .save(&sig)
    .unwrap();
    let signed = dir.join("signed.pdf");
    let out = drdoc(&[
        "sign",
        "--signature",
        sig.to_str().unwrap(),
        "-o",
        signed.to_str().unwrap(),
        input.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "stderr: {}", stderr(&out));
    let doc = drdoc_core::load_document(&signed).unwrap();
    let pages = doc.get_pages();
    assert_eq!(doc.get_page_images(pages[&1]).unwrap().len(), 1);

    let out = drdoc(&[
        "fill-form",
        "--field",
        "no-equals-sign",
        input.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("NAME=VALUE"),
        "stderr: {}",
        stderr(&out)
    );
}

#[test]
fn help_lists_all_commands() {
    let out = drdoc(&["--help"]);
    assert!(out.status.success());
    let text = stdout(&out);
    for cmd in [
        "compress",
        "merge",
        "split",
        "watermark",
        "images-to-pdf",
        "numbers",
        "edit-text",
        "redact",
        "crop",
        "metadata",
        "fill-form",
        "sign",
        "rotate",
    ] {
        assert!(text.contains(cmd), "help missing {cmd}: {text}");
    }
}
