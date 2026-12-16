# Changelog

All notable changes to DrDoc are documented here, following
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-16

First public release: desktop app, CLI, and website.

### Added

- Desktop app (Tauri v2) with eleven tools: Shrink File Size, Combine PDFs,
  Split Pages, Organize Pages, Add Watermark, Page Numbers, Edit Text,
  Sign PDF, Fill Form, True Redact, Crop & Details, and Images to PDF.
  Includes a welcome screen and guided tour.
- `drdoc` CLI with 13 subcommands, batch and folder inputs, plain and
  `--json` output, password support for compression, and exit codes
  0 (success), 1 (failure), 2 (usage) and 130 (cancelled).
- Core engine (`drdoc-core`): lossless structural compression plus
  DPI-aware image compression presets, merge/split/organize primitives,
  watermark and page-number stamping, signature image placement with
  transparency, crop boxes, document metadata, AcroForm filling, true
  text redaction, and in-place text replacement.
- Safety guarantees: atomic non-destructive writes, originals never
  modified, and zero-leftover temp cleanup on success, error,
  cancellation and exit.
- Landing page and documentation site (Astro plus Starlight) in `website/`.
- CI release workflow producing Windows, macOS (universal) and Linux
  installers plus standalone CLI binaries with SHA256 checksums.

### Notes

- Installers are unsigned in this release: Windows SmartScreen and macOS
  Gatekeeper will warn on first launch. macOS builds are Apple Silicon
  (arm64 DMG; universal CLI binary).