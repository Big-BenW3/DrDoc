---
title: Privacy
description: What DrDoc guarantees about your documents, and what happens to temporary files.
---

## Your documents never leave your machine

DrDoc performs zero network calls while loading, inspecting, compressing,
editing, signing or converting documents, in both the desktop app and the
CLI. There are no accounts, no cloud processing, no analytics and no update
beacons in the document engine. (Fetching dependencies happens once, at
build time, when you build from source.)

## Originals are never modified

Every operation writes a new file through an atomic write: content is first
written to a hidden temporary file in the target folder and then renamed
over the destination. A crash or cancellation mid-write cannot leave a
half-written file at the destination, and the original is untouched either
way. Default names make derivatives obvious: `-compressed`, `-merged`,
`-split`, `-watermarked`, `-signed`, `-redacted`, `-cropped`, `-edited`.

## Zero leftover temp files

Scratch work lives in dedicated temp workspaces that are deleted on
completion, on cancellation, on error and on exit. If a process is killed
mid-run, leftover `drdoc-*` folders are swept automatically at the next
startup once they are stale. Test suites assert that successful, cancelled
and failed runs all leave nothing behind.

## Redaction means removed

True Redact deletes matching text from the page content streams and
rewrites the whole file, so the removed words do not survive anywhere in
the saved bytes (no incremental leftovers to recover them from). A cover
box drawn by other tools is not redaction; DrDoc does not pretend otherwise.

## Watermarks and signatures

Watermarks are ordinary text drawn over your pages: anyone who can open the
file can read them, which is the point of a stamp. Signatures are images
placed on the page and are not cryptographic proof. For legally binding
signatures use a dedicated signing service, accepting that your document
will leave your machine.
---