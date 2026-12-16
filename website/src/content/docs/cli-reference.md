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

## Errors

Failures are plain-language and never crash the command: password-protected
PDFs, damaged files and unwritable output locations each produce a clear
message naming the file. In batch compress runs, one bad file does not stop
the rest; the summary line reports successes and failures.
---