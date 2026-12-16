---
title: Troubleshooting
description: Fixes for the problems DrDoc can actually run into.
---

## "This PDF is password-protected"

Encrypted PDFs need their password. In the CLI, pass it to compress:

```sh
drdoc compress --password secret locked.pdf
```

Other operations currently refuse encrypted files with the same clear
message instead of crashing halfway through.

## "This file is damaged or is not a valid PDF"

The file could not be parsed even after cross-reference repair. Try opening
it in your usual reader first: if the reader also struggles, re-export it
from the source application and retry. DrDoc will not guess at content it
cannot read safely.

## A form shows no fillable fields

Scanned forms are pictures of fields, not form fields. Fill Form reports
this directly. Options: ask the sender for the interactive version, or use
Sign PDF to place a signature and Add Watermark to stamp text such as
"Completed copy" on the scan.

## Replaced text shifts the line

PDF fonts have fixed glyph widths. Replacing words with much longer or
shorter text can shift following words on the same line. Check the edited
copy page by page; for layout-critical edits, re-export from the source
document instead.

## The output location cannot be written

DrDoc reports read-only folders and permission problems by name. Pick a
folder you can write to; the atomic writer needs to create a temp file
there first, then rename it.

## Desktop app does not start on Windows

Install the Microsoft Edge WebView2 runtime (preinstalled on current
Windows versions), then start DrDoc again.

## Build problems from source

- Rust errors mentioning MSRV: update with `rustup update`.
- Frontend errors: run `npm install` inside `desktop/` again; the app and
  its tests share one `node_modules`.
- Tauri errors about missing libraries: follow the
  [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS,
  then run `cargo check` inside `desktop/src-tauri`.
---