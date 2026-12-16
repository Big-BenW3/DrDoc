---
title: User guide
description: Every DrDoc desktop tool explained, with the settings that matter.
---

Open a tool from the sidebar. Drop files onto the window or click to browse.
Every tool saves a new file next to your original; nothing is uploaded and
nothing is overwritten.

## Shrink File Size

Compresses a PDF and shows the exact saving before you keep the result.

- **Balanced (recommended):** crisp text stays crisp, oversized photos are
  reduced to about 150 dpi.
- **High compression:** photos reduced to about 96 dpi, for email and
  upload limits.
- **Lossless only:** tidies the document structure without touching photo
  resolution.

The output is never larger than the input. If no version shrinks the file,
the original bytes are kept.

## Combine PDFs

Add PDFs in the order they should appear, reorder them with the arrow
buttons, and save one combined document.

## Split Pages

Type ranges the way you would say them: `1-3, 5, 8-10`. Or switch to
**One file per page** to burst every page into its own PDF.

## Organize Pages

Drag page cards to reorder them. Each card can be turned (90 degrees at a
time) or removed. **Insert PDF pages** splices another document in at the
end, or after a page number you choose. Save when the order looks right.

Page cards show the real text extracted from each page, so you can confirm
you are moving the right page.

## Add Watermark

Stamp words such as `DRAFT` or `CONFIDENTIAL`, or switch to **Page numbers**
for `1`, `1 of 12` or `1 / 12` formats. Adjust position, faintness, angle
and size while watching the live preview. Scoping to specific pages uses
the same range syntax as Split.

## Edit Text

Find existing words and replace them in place across the document: names,
dates, prices. Longer replacements may shift following words on the same
line because fonts have fixed glyph widths, so check the result afterwards.

## Sign PDF

Draw your signature on the white pad with a mouse, pen or touch, in black
or blue ink. Choose where it lands (any corner or the center), how wide it
is, and which pages get it, then save the signed copy. The signature keeps
its transparent background, so only the ink appears on the page. Clear the
pad between signers.

## Fill Form

If a PDF has real form fields, they appear as inputs here (text fields and
checkboxes). Fill them in and save a completed copy. Scanned forms are
pictures of fields and have nothing to fill: DrDoc says so instead of
pretending.

## True Redact

Deletes matching text from the copy itself, not just covers it with a box.
The text is scrubbed from the saved file bytes, so it cannot be copied back
or uncovered later. This is permanent for the copy: double-check the text
and pages before running it.

## Crop & Details

- **Document details:** title, author, subject, keywords and producer shown
  by readers and file explorers. Clearing a field removes it.
- **Trim page edges:** hide margins on any side, on all pages or a range.
  Content outside the trim is hidden by the crop box, not deleted.

## Images to PDF

Drop PNG, JPG/JPEG or WEBP images (or a folder of them). Each image becomes
one page, fitted whole without cropping, on A4, Letter, or a page sized to
the image itself.

## Page ranges everywhere

Ranges use the same syntax in every tool: `1-3, 5, 8-10`. Empty entries,
reversed ranges such as `5-2`, and pages past the end of the document are
rejected with a plain-language message.
---