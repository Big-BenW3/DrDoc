---
title: CLI reference
description: Every drdoc command, flag, output format and exit code.
---

The `drdoc` binary drives the same engine as the desktop app. All work is
offline and non-destructive: output goes to a new file, written atomically.

## Global options

| Option | Meaning |
| --- | --- |
| `--json` | Machine-readable JSON output on stdout (progress still goes to stderr) |
| `--help` | Show help for DrDoc or one command |
| `--version` | Print the version |

Pressing Ctrl-C cancels cleanly: no partial output file is left behind.

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Success (in batch mode: every file succeeded) |
| `1` | One or more operations failed; the error names the file |
| `2` | Invalid arguments (clap usage error) |
| `130` | Cancelled with Ctrl-C |

## compress

```sh
drdoc compress [OPTIONS] <INPUT>...
```

Shrinks each PDF. Inputs may be files or folders of PDFs.

| Option | Meaning |
| --- | --- |
| `-o, --output <OUTPUT>` | Output file (single input) or output folder (multiple inputs) |
| `-p, --preset <PRESET>` | `lossless`, `balanced` (default, about 150 dpi images) or `high` (about 96 dpi) |
| `--password <PASSWORD>` | Password for encrypted PDFs |

Text output shows before and after sizes with the percentage saved per
file. With `--json` each input produces one report object with `input`,
`output`, `preset`, `original_bytes`, `compressed_bytes`, `saved_bytes`,
`saved_percent`, `pages`, `images_considered`, `images_downsampled`,
`structural_fallback` and per-image decisions. Default output name:
`<name>-compressed.pdf`.

## merge

```sh
drdoc merge [OPTIONS] <INPUT>...
```

Combines PDFs in the order given. `-o, --output` chooses the destination
(default `<first>-merged.pdf` beside the first input; an existing folder
places the file inside it). JSON output contains `output`, `pages` and
`inputs`.

## split

```sh
drdoc split [OPTIONS] <INPUT>
```

| Option | Meaning |
| --- | --- |
| `--pages <PAGES>` | Pages to keep, e.g. `"1-3,5"` (required unless `--burst`) |
| `--burst` | Write one single-page file per page instead |
| `--out-dir <DIR>` | Folder for burst output (default `<stem>-pages` beside the input) |
| `-o, --output <OUTPUT>` | Destination for the kept-pages PDF (not used with `--burst`) |

## watermark

```sh
drdoc watermark [OPTIONS] --text <TEXT> <INPUT>
```

| Option | Meaning |
| --- | --- |
| `-t, --text <TEXT>` | Stamp text, e.g. `DRAFT` (required) |
| `-o, --output <OUTPUT>` | Destination (default `<name>-watermarked.pdf`) |
| `--opacity <0..1>` | Faintness, default `0.3` |
| `--angle <DEGREES>` | Rotation for the center position, default `45` |
| `--font-size <PT>` | Default `48` |
| `--position <POSITION>` | `center` (default), `header` or `footer` |
| `--pages <PAGES>` | Limit to a page range (default: all pages) |

## images-to-pdf

```sh
drdoc images-to-pdf [OPTIONS] <IMAGE>...
```

Converts PNG, JPG/JPEG or WEBP inputs (files or folders) into one PDF with
one image per page.

| Option | Meaning |
| --- | --- |
| `-o, --output <OUTPUT>` | Destination (default `<first-image-stem>-images.pdf`) |
| `--page-size <SIZE>` | `a4` (default), `letter`, or `fit` (page matches each image) |
| `--margin <PT>` | Margin in points for a4/letter, default `36` |

## numbers

```sh
drdoc numbers report.pdf --format "{page} of {pages}" --position bottom-right
```

Stamps page numbers: `--format` (default `{page}`, may include `{pages}`), `--position` (`bottom-center` default, `bottom-right`, `top-center`), `--start-at`, `--font-size`, `--pages`, `-o`.

## edit-text

```sh
drdoc edit-text report.pdf --find Aldermore --replace Bramwell
```

Replaces existing text in place. `--find` and `--replace` are required; `--replace ""` deletes the found text. Longer replacements may shift following words on the same line.

## redact

```sh
drdoc redact report.pdf --text "jane@example.com"
```

Permanently deletes matching text from the copy. JSON output reports `replacements` and `pagesAffected`.

## crop

```sh
drdoc crop report.pdf --left 36 --right 36 --top 72
```

Trims pages with a crop box. `--left`, `--bottom`, `--right`, `--top` are in points (36pt is about 12mm); `--pages` scopes the crop.

## metadata

```sh
drdoc metadata report.pdf                      # print current details
drdoc metadata report.pdf --title "My Doc"     # set fields, save a copy
```

With no field options, prints title, author, subject, keywords, creator and producer (`(none)` when unset). Any of `--title`, `--author`, `--subject`, `--keywords`, `--creator`, `--producer` switches to write mode with `-o` for the destination. An empty value clears that field.

## fill-form

```sh
drdoc fill-form form.pdf --field full_name="Ada Lovelace" --field agree_terms=Yes
```

Repeat `--field NAME=VALUE` per field. Unknown field names are rejected by name. Scanned forms have no fields to fill.

## sign

```sh
drdoc sign contract.pdf --signature signature.png --position bottom-right --width 160
```

Places a signature image (PNG with transparency works best) at `--position` (`bottom-right` default, `bottom-left`, `top-right`, `top-left`, `center`) and `--width` in points, optionally scoped with `--pages`.

## rotate

```sh
drdoc rotate report.pdf --degrees 90 --pages "2-3"
```

Rotates pages by a multiple of 90 degrees (negative allowed). Without `--pages`, every page rotates.

## Errors

Failures are plain-language and never crash the command: password-protected
PDFs, damaged files and unwritable output locations each produce a clear
message naming the file. In batch compress runs, one bad file does not stop
the rest; the summary line reports successes and failures.
---