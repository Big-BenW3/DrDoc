# DrDoc v0.1.0

Your private offline PDF and document studio. First public release, containing both the desktop app and the `drdoc` CLI.

Everything runs locally on your machine. No uploads, no accounts, no telemetry, no daily limits. Original files are never modified: every tool writes a new file through an atomic write.

## Desktop app

Eleven tools in one calm window:

- **Shrink File Size**: lossless structural cleanup plus smart image downsampling, with before and after sizes. The output is never larger than the input.
- **Combine PDFs**: merge files in the order you choose.
- **Split Pages**: keep ranges like `1-3, 5`, or burst one file per page.
- **Organize Pages**: drag to reorder, rotate, remove, and insert pages from another PDF.
- **Add Watermark**: stamp text with opacity, angle, size and position controls.
- **Page Numbers**: number pages as `1`, `1 of 12` or `1 / 12`.
- **Edit Text**: find existing words and replace them in place.
- **Sign PDF**: draw a signature on the white pad and place it on the page, with transparency preserved.
- **Fill Form**: type into real PDF form fields and save a completed copy.
- **True Redact**: permanently delete matching text so it is gone from the file bytes, not just covered.
- **Crop & Details**: trim page edges and edit title, author, subject, keywords, creator and producer.
- **Images to PDF**: convert PNG, JPG/JPEG or WEBP images into a multi-page PDF.

The welcome screen includes a guided tour that walks through every tab.

## CLI

The same engine as `drdoc` (13 subcommands):

```sh
drdoc compress report.pdf                 # shrink, balanced preset
drdoc --json compress --preset high *.pdf # JSON reports for scripts
drdoc merge a.pdf b.pdf -o combined.pdf
drdoc split report.pdf --pages "1-3,5"
drdoc watermark report.pdf --text DRAFT
drdoc numbers report.pdf --format "{page} of {pages}"
drdoc edit-text report.pdf --find Aldermore --replace Bramwell
drdoc redact report.pdf --text "jane@example.com"
drdoc sign contract.pdf --signature signature.png
drdoc images-to-pdf *.png -o scans.pdf
```

Batch folders, per-file progress, `--json` output, Ctrl-C cancellation, and exit codes `0` success, `1` failure, `2` usage error, `130` cancelled.

## Install

Download the installer for your system from the assets below, or take just the CLI binary (`drdoc-windows-x64.exe`, `drdoc-macos-x64` or `drdoc-linux-x64`) and put it on your PATH. Verify downloads against `drdoc-<OS>-SHA256SUMS.txt`.

Note: these first installers are unsigned. Windows SmartScreen and macOS Gatekeeper will warn on first launch. Signed and notarized releases come with the next version.

## Under the hood

Pure-Rust engine (`drdoc-core`, lopdf plus the image crate), Tauri v2 desktop app, and an Astro plus Starlight site in `website/`. Hardening suites cover truncated, garbage and zero-page inputs, unicode metadata, redaction byte absence, and a 40-page pipeline run. Zero temp-file leftovers are asserted on success, error and cancellation paths.

## License

MIT OR Apache-2.0.