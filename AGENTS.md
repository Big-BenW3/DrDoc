# DrDoc — contributor rules

DrDoc is an open-source, 100% offline PDF & document studio (Tauri v2 desktop,
`drdoc` CLI, Rust engine). These rules are load-bearing; reviewers check them.

## Pillars

1. **Offline & private by default.** Zero outbound network calls during document
   inspection, compression, editing, or CLI execution. No telemetry, accounts,
   or cloud uploads — ever.
2. **Non-destructive.** Never mutate a source file in place unless the user
   explicitly asks. Default output names: `<name>-compressed.pdf`,
   `<name>-merged.pdf`, etc. All writes go through the atomic writer
   (`crates/drdoc-core/src/util/atomic.rs`).
3. **Zero-leftover cleanup.** Temporary renders, previews, and scratch files
   must be removed on completion, cancellation, error, and process exit
   (`TempWorkspace` RAII guard + stale-dir sweep). A change that can orphan
   temp files is not mergeable.
4. **No placeholder stubs.** Every visible control maps to a real implemented
   feature. Do not add UI or CLI surface that does nothing.
5. **Plain language.** User-facing labels and errors avoid jargon
   (*Shrink File Size*, *Combine PDFs*, *True Redact*…). Errors are surfaced
   without crashing the UI or CLI and with clear exit codes.

## Layout

- `crates/drdoc-core/` — PDF engine (compression, page ops, redaction/watermark,
  temp cleanup). Pure Rust.
- `crates/drdoc-cli/` — `drdoc` CLI binary (`compress`, `merge`, `split`,
  `watermark`, `images-to-pdf`; `--json` and clear exit codes 0/1/130).
- `desktop/` — Tauri v2 + React/TypeScript/Tailwind app. Rust commands in
  `desktop/src-tauri/` wrap `drdoc-core` (progress events, one shared
  cancellation token, startup temp sweep). Page cards show real extracted
  page text; PDFium thumbnail rendering is a later `drdoc-render` crate.
- `website/` — Astro + Starlight landing page and docs. Download cards point
  to source builds until Step 5 packaging ships signed installers.

PDFium/raster rendering belongs in a future `crates/drdoc-render/` crate behind
the `render` feature — keep `drdoc-core` and `drdoc-cli` free of C++ link deps.

## Build & test

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --all -- --check
```

Fixtures for tests are generated in-test with lopdf — do not commit binary
PDF blobs. License: MIT OR Apache-2.0.
