//! drdoc — command-line front end for the DrDoc offline PDF engine.
//!
//! Commands: compress, merge, split, watermark, images-to-pdf.
//! All document work happens locally via drdoc-core; this binary only
//! parses arguments, drives progress/cancellation, and formats results
//! as text or JSON. Exit codes: 0 success, 1 operation failure,
//! 130 cancelled (Ctrl-C). Argument misuse is handled by clap (exit 2).

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand, ValueEnum};
use drdoc_core::{
    CancellationToken, CompressionPreset, DrDocError, ImagesToPdfOptions, PageSize, ProgressSink,
    WatermarkOptions, WatermarkPosition, burst_file, compress_file_with_password,
    images_to_pdf_file, inspect, merge_files, split_file, watermark_file,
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

// --- Entry point -----------------------------------------------------------

fn run(cli: Cli, ctx: &Ctx) -> CliResult<i32> {
    match cli.command {
        Commands::Compress(args) => run_compress(args, ctx),
        Commands::Merge(args) => run_merge(args, ctx),
        Commands::Split(args) => run_split(args, ctx),
        Commands::Watermark(args) => run_watermark(args, ctx),
        Commands::ImagesToPdf(args) => run_images(args, ctx),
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
