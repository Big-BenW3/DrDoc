//! drdoc — command-line front end for the DrDoc offline PDF engine.
//!
//! Commands: compress, merge, split, watermark, images-to-pdf, numbers,
//! edit-text, redact, crop, metadata, fill-form, sign, rotate.
//! All document work happens locally via drdoc-core; this binary only
//! parses arguments, drives progress/cancellation, and formats results
//! as text or JSON. Exit codes: 0 success, 1 operation failure,
//! 130 cancelled (Ctrl-C). Argument misuse is handled by clap (exit 2).

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand, ValueEnum};
use drdoc_core::{
    CancellationToken, CompressionPreset, DocumentMetadata, DrDocError, ImageStampOptions,
    ImagesToPdfOptions, PageCrop, PageNumberPosition, PageNumbersOptions, PageSize, ProgressSink,
    RedactionOptions, StampPosition, WatermarkOptions, WatermarkPosition, add_image_stamp_file,
    add_page_numbers_file, burst_file, compress_file_with_password, crop_file, fill_form_file,
    get_metadata, images_to_pdf_file, inspect, load_document, merge_files, metadata_file,
    page_count, parse_page_ranges, redact_text_file, replace_text_file, rotate_file, split_file,
    watermark_file,
};

// --- Argument definitions --------------------------------------------------

#[derive(Debug, Parser)]
#[command(
    name = "drdoc",
    version,
    about = "DrDoc — your private offline PDF & document studio",
    long_about = "Compress, merge, split, watermark and convert PDFs and images, 100% offline."
)]
struct Cli {
    /// Print machine-readable JSON instead of text summaries.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Shrink PDF file sizes (lossless structure + smart image compression).
    Compress(CompressArgs),
    /// Combine multiple PDFs into one, in the order given.
    Merge(MergeArgs),
    /// Split a PDF by page range, or burst it into one file per page.
    Split(SplitArgs),
    /// Stamp a text watermark onto pages.
    Watermark(WatermarkArgs),
    /// Convert PNG/JPEG/WEBP images into a multi-page PDF.
    #[command(name = "images-to-pdf")]
    ImagesToPdf(ImagesArgs),
    /// Stamp page numbers onto pages.
    Numbers(NumbersArgs),
    /// Find and replace existing text.
    #[command(name = "edit-text")]
    EditText(EditTextArgs),
    /// Permanently remove matching text.
    Redact(RedactArgs),
    /// Trim page edges with a crop box.
    Crop(CropArgs),
    /// Read or set document metadata (title, author, and more).
    Metadata(MetadataArgs),
    /// Fill interactive form fields from NAME=VALUE pairs.
    #[command(name = "fill-form")]
    FillForm(FillFormArgs),
    /// Place a signature image (PNG) onto pages.
    Sign(SignArgs),
    /// Rotate pages by a multiple of 90 degrees.
    Rotate(RotateArgs),
}

#[derive(Debug, Clone, Copy, Default, ValueEnum)]
enum PresetArg {
    /// Structural cleanup only; embedded images untouched.
    Lossless,
    /// ~150 dpi images, recommended default.
    #[default]
    Balanced,
    /// ~96 dpi images for email/upload limits.
    High,
}

impl From<PresetArg> for CompressionPreset {
    fn from(value: PresetArg) -> Self {
        match value {
            PresetArg::Lossless => Self::Lossless,
            PresetArg::Balanced => Self::Balanced,
            PresetArg::High => Self::High,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, ValueEnum)]
enum PositionArg {
    #[default]
    Center,
    Header,
    Footer,
}

impl From<PositionArg> for WatermarkPosition {
    fn from(value: PositionArg) -> Self {
        match value {
            PositionArg::Center => Self::Center,
            PositionArg::Header => Self::Header,
            PositionArg::Footer => Self::Footer,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, ValueEnum)]
enum PageSizeArg {
    #[default]
    #[value(name = "a4")]
    A4,
    #[value(name = "letter")]
    Letter,
    #[value(name = "fit")]
    Fit,
}

impl From<PageSizeArg> for PageSize {
    fn from(value: PageSizeArg) -> Self {
        match value {
            PageSizeArg::A4 => Self::A4,
            PageSizeArg::Letter => Self::Letter,
            PageSizeArg::Fit => Self::Fit,
        }
    }
}

#[derive(Debug, Args)]
struct CompressArgs {
    /// PDF files or folders of PDFs to compress.
    #[arg(required = true, value_name = "INPUT")]
    inputs: Vec<PathBuf>,
    /// Output file (single input) or output folder (multiple inputs).
    #[arg(short, long, value_name = "OUTPUT")]
    output: Option<PathBuf>,
    /// Compression preset.
    #[arg(short, long, value_enum, default_value_t = PresetArg::Balanced)]
    preset: PresetArg,
    /// Password for encrypted PDFs.
    #[arg(long)]
    password: Option<String>,
}

#[derive(Debug, Args)]
struct MergeArgs {
    /// PDF files (or folders of PDFs) to combine, in order.
    #[arg(required = true, value_name = "INPUT")]
    inputs: Vec<PathBuf>,
    /// Output PDF path (default: <first>-merged.pdf).
    #[arg(short, long, value_name = "OUTPUT")]
    output: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct SplitArgs {
    /// PDF to split.
    input: PathBuf,
    /// Pages to keep, e.g. "1-3,5" (required unless --burst is used).
    #[arg(long, value_name = "PAGES")]
    pages: Option<String>,
    /// Write one file per page instead of a single output.
    #[arg(long)]
    burst: bool,
    /// Folder for burst output (default: <stem>-pages beside the input).
    #[arg(long, value_name = "DIR")]
    out_dir: Option<PathBuf>,
    /// Output PDF path (not used with --burst).
    #[arg(short, long, value_name = "OUTPUT")]
    output: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct WatermarkArgs {
    /// PDF to watermark.
    input: PathBuf,
    /// Output PDF path (default: <name>-watermarked.pdf).
    #[arg(short, long, value_name = "OUTPUT")]
    output: Option<PathBuf>,
    /// Watermark text, e.g. "DRAFT".
    #[arg(short, long, required = true)]
    text: String,
    /// Opacity from 0 to 1.
    #[arg(long, default_value_t = 0.3)]
    opacity: f64,
    /// Rotation in degrees (center position).
    #[arg(long, default_value_t = 45.0)]
    angle: f64,
    /// Font size in points.
    #[arg(long = "font-size", default_value_t = 48.0)]
    font_size: f64,
    /// Where to place the watermark.
    #[arg(long, value_enum, default_value_t = PositionArg::Center)]
    position: PositionArg,
    /// Only watermark these pages, e.g. "1-3,5" (default: all pages).
    #[arg(long, value_name = "PAGES")]
    pages: Option<String>,
}

#[derive(Debug, Args)]
struct ImagesArgs {
    /// PNG/JPEG/WEBP images or folders of images, in order.
    #[arg(required = true, value_name = "IMAGE")]
    inputs: Vec<PathBuf>,
    /// Output PDF path (default: <first-image>-images.pdf).
    #[arg(short, long, value_name = "OUTPUT")]
    output: Option<PathBuf>,
    /// Page size for the generated PDF.
    #[arg(long = "page-size", value_enum, default_value_t = PageSizeArg::A4)]
    page_size: PageSizeArg,
    /// Margin in points around each image (a4/letter only).
    #[arg(long, default_value_t = 36.0)]
    margin: f64,
}

#[derive(Debug, Clone, Copy, Default, ValueEnum)]
enum PageNumPosArg {
    #[default]
    #[value(name = "bottom-center")]
    BottomCenter,
    #[value(name = "bottom-right")]
    BottomRight,
    #[value(name = "top-center")]
    TopCenter,
}

impl From<PageNumPosArg> for PageNumberPosition {
    fn from(value: PageNumPosArg) -> Self {
        match value {
            PageNumPosArg::BottomCenter => Self::BottomCenter,
            PageNumPosArg::BottomRight => Self::BottomRight,
            PageNumPosArg::TopCenter => Self::TopCenter,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, ValueEnum)]
enum StampPosArg {
    #[default]
    #[value(name = "bottom-right")]
    BottomRight,
    #[value(name = "bottom-left")]
    BottomLeft,
    #[value(name = "top-right")]
    TopRight,
    #[value(name = "top-left")]
    TopLeft,
    #[value(name = "center")]
    Center,
}

impl From<StampPosArg> for StampPosition {
    fn from(value: StampPosArg) -> Self {
        match value {
            StampPosArg::BottomRight => Self::BottomRight,
            StampPosArg::BottomLeft => Self::BottomLeft,
            StampPosArg::TopRight => Self::TopRight,
            StampPosArg::TopLeft => Self::TopLeft,
            StampPosArg::Center => Self::Center,
        }
    }
}

#[derive(Debug, Args)]
struct NumbersArgs {
    /// PDF to stamp.
    input: PathBuf,
    /// Output PDF path (default: <name>-numbered.pdf).
    #[arg(short, long, value_name = "OUTPUT")]
    output: Option<PathBuf>,
    /// Format containing {page} and optionally {pages}.
    #[arg(long, default_value = "{page}")]
    format: String,
    /// Where the numbers go.
    #[arg(long, value_enum, default_value_t = PageNumPosArg::BottomCenter)]
    position: PageNumPosArg,
    /// Number shown on the first page.
    #[arg(long = "start-at", default_value_t = 1)]
    start_at: u32,
    /// Font size in points.
    #[arg(long = "font-size", default_value_t = 11.0)]
    font_size: f64,
    /// Only number these pages, e.g. "1-3,5" (default: all pages).
    #[arg(long, value_name = "PAGES")]
    pages: Option<String>,
}

#[derive(Debug, Args)]
struct EditTextArgs {
    /// PDF to edit.
    input: PathBuf,
    /// Output PDF path (default: <name>-edited-text.pdf).
    #[arg(short, long, value_name = "OUTPUT")]
    output: Option<PathBuf>,
    /// Text to find.
    #[arg(long = "find", required = true)]
    find_text: String,
    /// Replacement text (may be empty to delete).
    #[arg(long = "replace", required = true)]
    replacement: String,
    /// Only edit these pages, e.g. "1-3,5" (default: all pages).
    #[arg(long, value_name = "PAGES")]
    pages: Option<String>,
}

#[derive(Debug, Args)]
struct RedactArgs {
    /// PDF to redact.
    input: PathBuf,
    /// Output PDF path (default: <name>-redacted.pdf).
    #[arg(short, long, value_name = "OUTPUT")]
    output: Option<PathBuf>,
    /// Exact text to remove permanently.
    #[arg(short, long = "text", required = true)]
    text: String,
    /// Only redact these pages, e.g. "1-3,5" (default: all pages).
    #[arg(long, value_name = "PAGES")]
    pages: Option<String>,
}

#[derive(Debug, Args)]
struct CropArgs {
    /// PDF to crop.
    input: PathBuf,
    /// Output PDF path (default: <name>-cropped.pdf).
    #[arg(short, long, value_name = "OUTPUT")]
    output: Option<PathBuf>,
    /// Only crop these pages, e.g. "1-3,5" (default: all pages).
    #[arg(long, value_name = "PAGES")]
    pages: Option<String>,
    /// Trim from the left edge, in points.
    #[arg(long, default_value_t = 0.0)]
    left: f64,
    /// Trim from the bottom edge, in points.
    #[arg(long, default_value_t = 0.0)]
    bottom: f64,
    /// Trim from the right edge, in points.
    #[arg(long, default_value_t = 0.0)]
    right: f64,
    /// Trim from the top edge, in points.
    #[arg(long, default_value_t = 0.0)]
    top: f64,
}

#[derive(Debug, Args)]
struct MetadataArgs {
    /// PDF to read (or update, when a field option is given).
    input: PathBuf,
    /// Output PDF path when setting fields (default: <name>-edited.pdf).
    #[arg(short, long, value_name = "OUTPUT")]
    output: Option<PathBuf>,
    /// New title (empty string clears it).
    #[arg(long)]
    title: Option<String>,
    /// New author.
    #[arg(long)]
    author: Option<String>,
    /// New subject.
    #[arg(long)]
    subject: Option<String>,
    /// New keywords.
    #[arg(long)]
    keywords: Option<String>,
    /// New creator.
    #[arg(long)]
    creator: Option<String>,
    /// New producer.
    #[arg(long)]
    producer: Option<String>,
}

#[derive(Debug, Args)]
struct FillFormArgs {
    /// PDF form to fill.
    input: PathBuf,
    /// Output PDF path (default: <name>-filled.pdf).
    #[arg(short, long, value_name = "OUTPUT")]
    output: Option<PathBuf>,
    /// One field assignment, as NAME=VALUE. Repeat for each field.
    #[arg(long = "field", required = true, value_name = "NAME=VALUE")]
    fields: Vec<String>,
}

#[derive(Debug, Args)]
struct SignArgs {
    /// PDF to sign.
    input: PathBuf,
    /// Output PDF path (default: <name>-signed.pdf).
    #[arg(short, long, value_name = "OUTPUT")]
    output: Option<PathBuf>,
    /// Signature image file (PNG with transparency works best).
    #[arg(long = "signature", required = true, value_name = "IMAGE")]
    signature: PathBuf,
    /// Where the signature goes.
    #[arg(long, value_enum, default_value_t = StampPosArg::BottomRight)]
    position: StampPosArg,
    /// Signature width in points.
    #[arg(long = "width", default_value_t = 160.0)]
    width_pt: f64,
    /// Only sign these pages, e.g. "1-3,5" (default: all pages).
    #[arg(long, value_name = "PAGES")]
    pages: Option<String>,
}

#[derive(Debug, Args)]
struct RotateArgs {
    /// PDF to rotate.
    input: PathBuf,
    /// Output PDF path (default: <name>-rotated.pdf).
    #[arg(short, long, value_name = "OUTPUT")]
    output: Option<PathBuf>,
    /// Only rotate these pages, e.g. "1-3,5" (default: all pages).
    #[arg(long, value_name = "PAGES")]
    pages: Option<String>,
    /// Degrees to rotate by (multiple of 90; negative allowed).
    #[arg(long, required = true)]
    degrees: i32,
}

// --- Errors / context ------------------------------------------------------

#[derive(Debug)]
struct CliError(DrDocError);

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for CliError {}

impl From<DrDocError> for CliError {
    fn from(e: DrDocError) -> Self {
        Self(e)
    }
}

impl From<std::io::Error> for CliError {
    fn from(e: std::io::Error) -> Self {
        Self(DrDocError::from(e))
    }
}

type CliResult<T> = Result<T, CliError>;

struct Ctx {
    json: bool,
    token: CancellationToken,
}

impl Ctx {
    fn progress(&self) -> CliProgress {
        CliProgress { json: self.json }
    }
    fn finish_progress(&self) {
        if !self.json {
            eprintln!();
        }
    }
}

struct CliProgress {
    json: bool,
}

impl ProgressSink for CliProgress {
    fn on_progress(&self, done: u64, total: u64, message: &str) {
        if self.json {
            return;
        }
        if total > 0 {
            eprint!("\r{message} {done}/{total}");
        } else {
            eprint!("\r{message}");
        }
        let _ = std::io::stderr().flush();
    }
}

// --- Helpers ---------------------------------------------------------------

fn human_bytes(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = n as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{n} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "document".to_owned())
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| extensions.iter().any(|ext| e.eq_ignore_ascii_case(ext)))
}

/// Expand file arguments: folders contribute their matching files in
/// sorted order; anything else is passed through unchanged (so a missing
/// path produces a clear downstream error naming it).
fn expand_inputs(inputs: &[PathBuf], extensions: &[&str]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for input in inputs {
        if input.is_dir() {
            let mut entries: Vec<PathBuf> = match std::fs::read_dir(input) {
                Ok(read) => read
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_file() && has_extension(p, extensions))
                    .collect(),
                Err(_) => Vec::new(),
            };
            entries.sort();
            out.extend(entries);
        } else {
            out.push(input.clone());
        }
    }
    out
}

fn print_json(value: &serde_json::Value) {
    println!(
        "{}",
        serde_json::to_string_pretty(value).unwrap_or_default()
    );
}

// --- Commands --------------------------------------------------------------

/// Compress each input, continuing past per-file failures.
fn run_compress(args: CompressArgs, ctx: &Ctx) -> CliResult<i32> {
    let files = expand_inputs(&args.inputs, &["pdf"]);
    if files.is_empty() {
        return Err(
            DrDocError::InvalidInput("no PDF files found in the given paths".to_owned()).into(),
        );
    }
    let progress = ctx.progress();
    let output_is_dir = args.output.is_some()
        && (files.len() > 1 || args.output.as_ref().is_some_and(|p| p.is_dir()));
    if output_is_dir && let Some(dir) = &args.output {
        std::fs::create_dir_all(dir)?;
    }

    let mut entries: Vec<serde_json::Value> = Vec::new();
    let mut succeeded = 0usize;
    let mut failed = 0usize;
    let mut cancelled = false;

    for file in &files {
        if ctx.token.is_cancelled() {
            cancelled = true;
            break;
        }
        if !ctx.json {
            eprintln!("Compressing {}", file.display());
        }
        let target: Option<PathBuf> = if output_is_dir {
            args.output
                .as_ref()
                .map(|dir| dir.join(format!("{}-compressed.pdf", file_stem(file))))
        } else if files.len() == 1 {
            args.output.clone()
        } else {
            None
        };
        match compress_file_with_password(
            file,
            target.as_deref(),
            args.preset.into(),
            args.password.as_deref(),
            &ctx.token,
            &progress,
        ) {
            Ok((report, written)) => {
                succeeded += 1;
                ctx.finish_progress();
                if ctx.json {
                    let mut entry =
                        serde_json::to_value(&report).unwrap_or(serde_json::Value::Null);
                    if let serde_json::Value::Object(map) = &mut entry {
                        map.insert(
                            "input".to_owned(),
                            serde_json::Value::String(file.display().to_string()),
                        );
                        map.insert(
                            "output".to_owned(),
                            serde_json::Value::String(written.display().to_string()),
                        );
                    }
                    entries.push(entry);
                } else {
                    println!(
                        "{} -> {}: {} -> {} (saved {:.1}%)",
                        file.display(),
                        written.display(),
                        human_bytes(report.original_bytes),
                        human_bytes(report.compressed_bytes),
                        report.saved_percent
                    );
                }
            }
            Err(DrDocError::Cancelled) => {
                cancelled = true;
                break;
            }
            Err(e) => {
                failed += 1;
                ctx.finish_progress();
                if ctx.json {
                    entries.push(serde_json::json!({
                        "input": file.display().to_string(),
                        "error": e.to_string(),
                    }));
                } else {
                    eprintln!("error: {}: {}", file.display(), e);
                }
            }
        }
    }

    if ctx.json {
        print_json(&serde_json::Value::Array(entries));
    } else if succeeded > 0 || failed > 0 {
        println!("Done: {succeeded} compressed, {failed} failed.");
    }
    if cancelled {
        return Err(DrDocError::Cancelled.into());
    }
    Ok(if failed > 0 { 1 } else { 0 })
}

/// Merge the expanded input list into one document.
fn run_merge(args: MergeArgs, ctx: &Ctx) -> CliResult<i32> {
    let files = expand_inputs(&args.inputs, &["pdf"]);
    if files.is_empty() {
        return Err(
            DrDocError::InvalidInput("no PDF files found in the given paths".to_owned()).into(),
        );
    }
    let output = resolve_output_dir(&args.output, &files[0], "merged");
    let written = merge_files(&files, output.as_deref(), &ctx.token, &ctx.progress())?;
    ctx.finish_progress();
    let pages = inspect(&written).map(|i| i.page_count).ok();
    if ctx.json {
        print_json(&serde_json::json!({
            "output": written.display().to_string(),
            "pages": pages,
            "inputs": files.iter().map(|f| f.display().to_string()).collect::<Vec<_>>(),
        }));
    } else {
        match pages {
            Some(n) => println!(
                "Merged {} PDF(s) into {} ({} pages)",
                files.len(),
                written.display(),
                n
            ),
            None => println!("Merged {} PDF(s) into {}", files.len(), written.display()),
        }
    }
    Ok(0)
}

/// Split to the requested pages, or burst into single pages.
fn run_split(args: SplitArgs, ctx: &Ctx) -> CliResult<i32> {
    let progress = ctx.progress();
    if args.burst {
        if args.output.is_some() {
            return Err(DrDocError::InvalidInput(
                "--output cannot be used with --burst; use --out-dir".to_owned(),
            )
            .into());
        }
        let out_dir = args
            .out_dir
            .clone()
            .unwrap_or_else(|| burst_dir_for(&args.input));
        let paths = burst_file(&args.input, &out_dir, &ctx.token, &progress)?;
        ctx.finish_progress();
        if ctx.json {
            print_json(&serde_json::json!({
                "input": args.input.display().to_string(),
                "outputs": paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
            }));
        } else {
            println!(
                "Split {} into {} single-page PDFs in {}",
                args.input.display(),
                paths.len(),
                out_dir.display()
            );
            for p in &paths {
                println!("  {}", p.display());
            }
        }
        return Ok(0);
    }

    let spec = args.pages.ok_or_else(|| {
        CliError(DrDocError::InvalidInput(
            "--pages is required unless --burst is used (for example --pages \"1-3,5\")".to_owned(),
        ))
    })?;
    let written = split_file(
        &args.input,
        args.output.as_deref(),
        &spec,
        &ctx.token,
        &progress,
    )?;
    ctx.finish_progress();
    let pages = inspect(&written).map(|i| i.page_count).ok();
    if ctx.json {
        print_json(&serde_json::json!({
            "input": args.input.display().to_string(),
            "output": written.display().to_string(),
            "pages": pages,
        }));
    } else {
        match pages {
            Some(n) => println!(
                "Split {} into {} ({} pages kept)",
                args.input.display(),
                written.display(),
                n
            ),
            None => println!("Split {} into {}", args.input.display(), written.display()),
        }
    }
    Ok(0)
}

/// Apply watermark options and save a stamped copy.
fn run_watermark(args: WatermarkArgs, ctx: &Ctx) -> CliResult<i32> {
    let options = WatermarkOptions {
        text: args.text.clone(),
        opacity: args.opacity,
        angle_degrees: args.angle,
        font_size: args.font_size,
        position: args.position.into(),
        pages: args.pages.clone(),
    };
    let written = watermark_file(
        &args.input,
        args.output.as_deref(),
        &options,
        &ctx.token,
        &ctx.progress(),
    )?;
    ctx.finish_progress();
    if ctx.json {
        print_json(&serde_json::json!({
            "input": args.input.display().to_string(),
            "output": written.display().to_string(),
            "text": args.text,
        }));
    } else {
        println!("Added watermark {:?} to {}", args.text, written.display());
    }
    Ok(0)
}

/// Convert the expanded image list into one PDF.
fn run_images(args: ImagesArgs, ctx: &Ctx) -> CliResult<i32> {
    let files = expand_inputs(&args.inputs, &["png", "jpg", "jpeg", "webp"]);
    if files.is_empty() {
        return Err(DrDocError::InvalidInput(
            "no image files (png/jpg/jpeg/webp) found in the given paths".to_owned(),
        )
        .into());
    }
    let options = ImagesToPdfOptions {
        page_size: args.page_size.into(),
        margin_pt: args.margin,
        ..Default::default()
    };
    let written = images_to_pdf_file(
        &files,
        args.output.as_deref(),
        &options,
        &ctx.token,
        &ctx.progress(),
    )?;
    ctx.finish_progress();
    if ctx.json {
        print_json(&serde_json::json!({
            "output": written.display().to_string(),
            "pages": files.len(),
            "inputs": files.iter().map(|f| f.display().to_string()).collect::<Vec<_>>(),
        }));
    } else {
        println!(
            "Converted {} image(s) into {} ({} pages)",
            files.len(),
            written.display(),
            files.len()
        );
    }
    Ok(0)
}

/// If the requested output is an existing folder, place the derivative
/// inside it; otherwise use the path as-is.
fn resolve_output_dir(
    output: &Option<PathBuf>,
    first_input: &Path,
    suffix: &str,
) -> Option<PathBuf> {
    match output {
        Some(p) if p.is_dir() => Some(p.join(format!("{}-{suffix}.pdf", file_stem(first_input)))),
        other => other.clone(),
    }
}

fn burst_dir_for(input: &Path) -> PathBuf {
    let stem = file_stem(input);
    match input.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(format!("{stem}-pages")),
        _ => PathBuf::from(format!("{stem}-pages")),
    }
}

/// Stamp page numbers onto the selected pages.
fn run_numbers(args: NumbersArgs, ctx: &Ctx) -> CliResult<i32> {
    let options = PageNumbersOptions {
        position: args.position.into(),
        format: args.format,
        start_at: args.start_at,
        font_size: args.font_size,
        pages: args.pages,
    };
    let written = add_page_numbers_file(
        &args.input,
        args.output.as_deref(),
        &options,
        &ctx.token,
        &ctx.progress(),
    )?;
    ctx.finish_progress();
    if ctx.json {
        print_json(&serde_json::json!({
            "input": args.input.display().to_string(),
            "output": written.display().to_string(),
        }));
    } else {
        println!("Added page numbers to {}", written.display());
    }
    Ok(0)
}

/// Find and replace existing text, reporting the outcome.
fn run_edit_text(args: EditTextArgs, ctx: &Ctx) -> CliResult<i32> {
    let outcome = replace_text_file(
        &args.input,
        args.output.as_deref(),
        &args.find_text,
        &args.replacement,
        args.pages.as_deref(),
        &ctx.token,
        &ctx.progress(),
    )?;
    ctx.finish_progress();
    if ctx.json {
        let mut entry = serde_json::to_value(&outcome).unwrap_or(serde_json::Value::Null);
        if let serde_json::Value::Object(map) = &mut entry {
            map.insert(
                "input".to_owned(),
                serde_json::Value::String(args.input.display().to_string()),
            );
        }
        print_json(&entry);
    } else {
        println!(
            "Replaced {} occurrence(s) on {} page(s): {}",
            outcome.replacements,
            outcome.pages_affected,
            outcome.output.display()
        );
    }
    Ok(0)
}

/// Permanently remove matching text from a copy.
fn run_redact(args: RedactArgs, ctx: &Ctx) -> CliResult<i32> {
    let options = RedactionOptions {
        search_text: args.text,
        pages: args.pages,
    };
    let outcome = redact_text_file(
        &args.input,
        args.output.as_deref(),
        &options,
        &ctx.token,
        &ctx.progress(),
    )?;
    ctx.finish_progress();
    if ctx.json {
        let mut entry = serde_json::to_value(&outcome).unwrap_or(serde_json::Value::Null);
        if let serde_json::Value::Object(map) = &mut entry {
            map.insert(
                "input".to_owned(),
                serde_json::Value::String(args.input.display().to_string()),
            );
        }
        print_json(&entry);
    } else {
        println!(
            "Removed {} occurrence(s) from {} page(s): {}",
            outcome.replacements,
            outcome.pages_affected,
            outcome.output.display()
        );
    }
    Ok(0)
}

/// Apply a crop box to the selected pages.
fn run_crop(args: CropArgs, ctx: &Ctx) -> CliResult<i32> {
    let crop = PageCrop {
        left: args.left,
        bottom: args.bottom,
        right: args.right,
        top: args.top,
    };
    let written = crop_file(
        &args.input,
        args.output.as_deref(),
        args.pages.as_deref(),
        &crop,
        &ctx.token,
        &ctx.progress(),
    )?;
    ctx.finish_progress();
    if ctx.json {
        print_json(&serde_json::json!({
            "input": args.input.display().to_string(),
            "output": written.display().to_string(),
        }));
    } else {
        println!("Cropped copy saved to {}", written.display());
    }
    Ok(0)
}

/// Read metadata, or update it when a field option is present.
fn run_metadata(args: MetadataArgs, ctx: &Ctx) -> CliResult<i32> {
    let metadata = DocumentMetadata {
        title: args.title.clone(),
        author: args.author.clone(),
        subject: args.subject.clone(),
        keywords: args.keywords.clone(),
        creator: args.creator.clone(),
        producer: args.producer.clone(),
    };
    let any_set = args.title.is_some()
        || args.author.is_some()
        || args.subject.is_some()
        || args.keywords.is_some()
        || args.creator.is_some()
        || args.producer.is_some();
    let (shown, written_path) = if any_set {
        let written = metadata_file(
            &args.input,
            args.output.as_deref(),
            &metadata,
            &ctx.token,
            &ctx.progress(),
        )?;
        ctx.finish_progress();
        let doc = load_document(&written)?;
        (get_metadata(&doc), Some(written))
    } else {
        let doc = load_document(&args.input)?;
        (get_metadata(&doc), None)
    };
    if ctx.json {
        let mut entry = serde_json::to_value(&shown).unwrap_or(serde_json::Value::Null);
        if let (serde_json::Value::Object(map), Some(written)) = (&mut entry, &written_path) {
            map.insert(
                "output".to_owned(),
                serde_json::Value::String(written.display().to_string()),
            );
        }
        print_json(&entry);
    } else {
        if let Some(written) = &written_path {
            println!("Saved details to {}", written.display());
        }
        let fields = [
            ("Title", &shown.title),
            ("Author", &shown.author),
            ("Subject", &shown.subject),
            ("Keywords", &shown.keywords),
            ("Creator", &shown.creator),
            ("Producer", &shown.producer),
        ];
        for (label, value) in fields {
            match value {
                Some(v) => println!("{label}: {v}"),
                None => println!("{label}: (none)"),
            }
        }
    }
    Ok(0)
}

/// Parse NAME=VALUE pairs first, then fill the named fields.
fn run_fill_form(args: FillFormArgs, ctx: &Ctx) -> CliResult<i32> {
    let mut pairs: Vec<(String, String)> = Vec::with_capacity(args.fields.len());
    for raw in &args.fields {
        match raw.split_once('=') {
            Some((name, value)) => pairs.push((name.to_owned(), value.to_owned())),
            None => {
                return Err(DrDocError::InvalidInput(format!(
                    "expected --field NAME=VALUE, got '{raw}'"
                ))
                .into());
            }
        }
    }
    let count = pairs.len();
    let written = fill_form_file(
        &args.input,
        args.output.as_deref(),
        &pairs,
        &ctx.token,
        &ctx.progress(),
    )?;
    ctx.finish_progress();
    if ctx.json {
        print_json(&serde_json::json!({
            "input": args.input.display().to_string(),
            "output": written.display().to_string(),
            "fields": count,
        }));
    } else {
        println!("Filled {count} field(s): {}", written.display());
    }
    Ok(0)
}

/// Place a signature image onto the selected pages.
fn run_sign(args: SignArgs, ctx: &Ctx) -> CliResult<i32> {
    let png_bytes = std::fs::read(&args.signature).map_err(|e| {
        DrDocError::Io(format!(
            "cannot read signature image {}: {e}",
            args.signature.display()
        ))
    })?;
    let options = ImageStampOptions {
        position: args.position.into(),
        width_pt: args.width_pt,
        opacity: 1.0,
        pages: args.pages,
    };
    let written = add_image_stamp_file(
        &args.input,
        args.output.as_deref(),
        &png_bytes,
        &options,
        &ctx.token,
        &ctx.progress(),
    )?;
    ctx.finish_progress();
    if ctx.json {
        print_json(&serde_json::json!({
            "input": args.input.display().to_string(),
            "output": written.display().to_string(),
        }));
    } else {
        println!("Signed copy saved to {}", written.display());
    }
    Ok(0)
}

/// Rotate pages by the requested multiple of 90 degrees.
fn run_rotate(args: RotateArgs, ctx: &Ctx) -> CliResult<i32> {
    let pages: Vec<u32> = match &args.pages {
        Some(spec) => {
            let doc = load_document(&args.input)?;
            parse_page_ranges(spec, page_count(&doc))?
        }
        None => Vec::new(),
    };
    let written = rotate_file(
        &args.input,
        args.output.as_deref(),
        &pages,
        args.degrees,
        &ctx.token,
        &ctx.progress(),
    )?;
    ctx.finish_progress();
    if ctx.json {
        print_json(&serde_json::json!({
            "input": args.input.display().to_string(),
            "output": written.display().to_string(),
            "degrees": args.degrees,
        }));
    } else {
        println!("Rotated copy saved to {}", written.display());
    }
    Ok(0)
}

// --- Entry point -----------------------------------------------------------

fn run(cli: Cli, ctx: &Ctx) -> CliResult<i32> {
    match cli.command {
        Commands::Compress(args) => run_compress(args, ctx),
        Commands::Merge(args) => run_merge(args, ctx),
        Commands::Split(args) => run_split(args, ctx),
        Commands::Watermark(args) => run_watermark(args, ctx),
        Commands::ImagesToPdf(args) => run_images(args, ctx),
        Commands::Numbers(args) => run_numbers(args, ctx),
        Commands::EditText(args) => run_edit_text(args, ctx),
        Commands::Redact(args) => run_redact(args, ctx),
        Commands::Crop(args) => run_crop(args, ctx),
        Commands::Metadata(args) => run_metadata(args, ctx),
        Commands::FillForm(args) => run_fill_form(args, ctx),
        Commands::Sign(args) => run_sign(args, ctx),
        Commands::Rotate(args) => run_rotate(args, ctx),
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let token = CancellationToken::new();
    {
        let handler_token = token.clone();
        let _ = ctrlc::set_handler(move || handler_token.cancel());
    }
    let ctx = Ctx {
        json: cli.json,
        token,
    };
    match run(cli, &ctx) {
        Ok(code) => ExitCode::from(code.clamp(0, 255) as u8),
        Err(e) if matches!(e.0, DrDocError::Cancelled) => {
            eprintln!("Cancelled.");
            ExitCode::from(130)
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(1)
        }
    }
}
