---
title: Contributing
description: Repository layout, development setup, quality gates, and how to add a tool.
---

## Repository layout

```text
crates/
  drdoc-core/   Pure-Rust PDF engine (compression, page operations,
                watermark and stamps, crop and metadata, forms,
                redaction, text replacement, temp cleanup)
  drdoc-cli/    The drdoc binary
desktop/        Tauri v2 app (src-tauri backend plus React frontend)
website/        This site (Astro plus Starlight)
```

The engine is deliberately free of C++ dependencies. Raster page rendering
will live in a future `drdoc-render` crate so the core and CLI stay pure
Rust.

## Project rules

These are load-bearing; reviewers check them:

1. Offline and private by default. No network calls in the engine or CLI.
2. Non-destructive. Never mutate a source file in place; write derivatives
   through the atomic writer.
3. Zero leftovers. Temp work must clean up on success, error, cancel and
   exit.
4. No placeholder stubs. Every visible control maps to a real feature.
5. Plain language in labels and errors. No jargon in user-facing text.

## Development setup

Prerequisites: Rust 1.88+, Node.js 20+.

```sh
# Engine and CLI
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check

# Desktop backend
cd desktop/src-tauri
cargo clippy --all-targets -- -D warnings
cargo fmt -- --check

# Desktop frontend
cd desktop
npm install
npm run typecheck
npm test
npm run build

# This website
cd website
npm install
npm run dev
npm run build
```

Test fixtures are generated in-test with lopdf and the image crate. Please
do not commit binary PDF blobs.

## Adding a tool

1. Implement the operation in `drdoc-core` with integration tests,
   including at least one failure or edge case (cancelled, corrupt,
   out-of-range).
2. Expose it in the CLI if it belongs there, with the usual plain and
   `--json` reporting and exit-code behaviour.
3. Add a thin Tauri command in `desktop/src-tauri/src/lib.rs` (private
   function, progress events, shared cancellation token).
4. Build the screen in `desktop/src/App.tsx`: plain-language labels,
   progress with Cancel, before/after facts where they exist, and an entry
   in the welcome grid and guided tour copy.
5. Update this documentation and the README tool list.

## License

DrDoc is dual-licensed under MIT or Apache-2.0, at your option.
---