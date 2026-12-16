# DrDoc

**Your private offline PDF and document studio.**

DrDoc compresses, merges, splits, organizes, stamps, signs and converts PDFs
and images on your own machine. There are no accounts, no uploads, no daily
limits and no telemetry: documents never leave your PC.

![Welcome screen](desktop/screenshots/00-welcome.png)

Compressing a scanned report, with the saving shown before you keep the file:

![Compression result](desktop/screenshots/01-compress-result.png)

## Desktop tools

| Tool | What it does |
| --- | --- |
| Shrink File Size | Lossless structural cleanup plus smart image downsampling, with before and after sizes |
| Combine PDFs | Merge several PDFs in a chosen order |
| Split Pages | Keep a page range such as `1-3, 5`, or burst one file per page |
| Organize Pages | Drag to reorder, rotate, remove, and insert pages from another PDF |
| Add Watermark | Text stamp (center, top, bottom) with opacity, angle and size controls |
| Page Numbers | Stamp numbers in `1`, `1 of 12` or `1 / 12` formats |
| Edit Text | Find words in a PDF and replace them in place |
| Sign PDF | Draw a signature on a white pad and place it anywhere on the page |
| Fill Form | Fill real AcroForm fields (text and checkboxes) and save a completed copy |
| True Redact | Permanently delete matching text so it cannot be recovered from the file |
| Crop & Details | Trim page edges with a crop box, and edit title, author, subject, keywords, producer |
| Images to PDF | Convert PNG, JPG/JPEG or WEBP images into a multi-page PDF |

![Organize pages](desktop/screenshots/02-organize-pages.png)

![Signing a document](desktop/screenshots/11-sign-pad.png)

Every tool writes a new file (`name-compressed.pdf`, `name-merged.pdf`,
`name-signed.pdf` and so on). Your originals are never modified.

## Command line

The same engine ships as the `drdoc` CLI:

```sh
drdoc compress report.pdf                 # balanced preset, beside the original
drdoc compress --preset high --json *.pdf # smallest files, JSON report
drdoc merge a.pdf b.pdf -o combined.pdf
drdoc split report.pdf --pages "1-3,5"
drdoc split report.pdf --burst --out-dir pages/
drdoc watermark report.pdf --text DRAFT --opacity 0.3
drdoc images-to-pdf *.png -o scans.pdf
drdoc numbers report.pdf --format "{page} of {pages}"
drdoc edit-text report.pdf --find Aldermore --replace Bramwell
drdoc sign report.pdf --signature sig.png
```

Folders are accepted anywhere files are: a folder expands to its matching
files in sorted order. Exit codes: `0` success, `1` operation failed
(partial failures in batch mode still exit 1 and name the file),
`2` invalid arguments (clap), `130` cancelled with Ctrl-C. `--json` prints a
machine-readable report to stdout; progress goes to stderr.

## Privacy and safety guarantees

- **100% offline.** No network calls during loading, compression, editing,
  conversion or CLI runs.
- **Non-destructive.** Output always goes to a new file through an atomic
  write (hidden temp file in the target folder, then rename), so a crash or
  cancel never leaves a truncated file at the destination.
- **Zero leftovers.** Temporary workspaces are removed on completion,
  cancellation, error and exit, and stale temp folders from a crashed run
  are swept at startup.
- **Real compression.** Structural stream cleanup plus DPI-aware image
  resampling. Output is never larger than the input: if no candidate
  shrinks the file, the original bytes are kept.
- **True redaction.** Matching text is removed from the content streams and
  the copy is rewritten in full, so removed words are absent from the
  saved bytes, not merely covered.

## Build from source

Prerequisites: Rust 1.88 or newer, Node.js 20 or newer.

```sh
# Engine and CLI tests
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check

# CLI only
cargo run -p drdoc-cli -- --help

# Desktop app (development)
cd desktop
npm install
npm run tauri dev

# Desktop frontend checks
npm run typecheck
npm test          # guided-tour click-through test
npm run build
```

## Repository layout

```text
crates/
  drdoc-core/   Pure-Rust PDF engine: compression, page operations,
                watermark and page numbers, signature stamp, crop and
                metadata, form filling, true redaction, text editing,
                temp cleanup. No network access, no C++ dependencies.
  drdoc-cli/    The drdoc binary (compress, merge, split, watermark,
                images-to-pdf) with text and JSON output.
desktop/        Tauri v2 app. React and TypeScript UI over Rust commands
                in desktop/src-tauri that wrap drdoc-core, with progress
                events and one shared cancellation token.
website/        Astro plus Starlight landing page and documentation portal.
```

Contributor rules (offline by default, non-destructive writes, zero-leftover
cleanup, no placeholder features, plain language) live in `AGENTS.md`.
Design tokens and motion rules live in `DESIGN.md`.

## Status and roadmap

- Steps 1 to 4 complete: core engine, CLI, desktop app with eleven tools,
  and the landing page plus documentation portal in `website/`.
- Step 5 (in progress): hardening suites, full CLI parity, a published
  v0.1.0 release (desktop installers plus CLI binaries for Windows, macOS
  and Linux), a universal macOS build in CI, secret-gated signing and
  notarization, and the site deployed on GitHub Pages. Remaining: add
  signing certificates as CI secrets, move the site to a custom domain,
  and optional PDFium page thumbnails.
- Raster page thumbnails via a dedicated `drdoc-render` crate (PDFium) are
  planned after the core flows; page cards currently show real extracted
  page text and dimensions.

## License

Dual-licensed under MIT or Apache-2.0, at your option:

- MIT: see `LICENSE-MIT`
- Apache-2.0: see `LICENSE-APACHE`