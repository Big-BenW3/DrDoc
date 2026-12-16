---
title: Getting started
description: Install or build DrDoc, take the first-run tour, and run your first commands.
---

DrDoc is a private offline PDF and document studio for Windows, macOS and
Linux. Grab the [v0.1.0 installers and CLI binaries](https://github.com/Big-BenW3/DrDoc/releases/tag/v0.1.0)
(Windows setup or MSI, macOS Apple Silicon DMG, Linux AppImage or .deb,
plus standalone CLI binaries with SHA256 checksums), or build from source
below. Builds are currently unsigned, so your OS may warn on first launch.

## Build from source

You need Rust 1.88 or newer and Node.js 20 or newer.

```sh
git clone <your-fork-or-clone-url>
cd drdoc

# CLI binary (target/release/drdoc)
cargo build --release -p drdoc-cli

# Desktop app in development mode
cd desktop
npm install
npm run tauri dev
```

To produce a desktop installer instead of running in development mode:

```sh
cd desktop
npm run tauri build
```

On Windows the desktop app uses the Microsoft Edge WebView2 runtime, which
is preinstalled on current Windows 10 and 11 systems.

## First run

The welcome screen lists every tool. Pick one to jump straight in, or press
**Take a tour**: a short walkthrough highlights each tab in the sidebar in
order and shows the matching screen. The welcome screen can be reopened any
time from the **Welcome** item at the bottom of the sidebar.

## Your first commands

```sh
# Shrink a PDF (balanced preset, saved beside the original)
drdoc compress report.pdf

# Smallest possible file, with a JSON report for scripts
drdoc --json compress --preset high report.pdf

# Combine PDFs in order
drdoc merge a.pdf b.pdf -o combined.pdf

# Split by page range, or burst into single pages
drdoc split report.pdf --pages "1-3,5"
drdoc split report.pdf --burst --out-dir pages/
```

Every command writes a new file. Your originals are never modified.

## Next steps

- [User guide](/user-guide/): what every desktop tool does.
- [CLI reference](/cli-reference/): every flag, output format and exit code.
- [Privacy](/privacy/): exactly what stays on your machine, and why.
---