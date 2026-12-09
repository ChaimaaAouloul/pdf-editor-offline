# Watermarks and password protection

Two everyday tasks, both offline and both saving a new file.

## Watermark

Stamp the same text in the centre of some or all pages, corner to corner by
default, in a translucent colour.

```sh
pdf-editor-offline watermark contract.pdf --text "DRAFT" \
  --font-file apps/desktop/assets/fonts/ibm-plex/IBMPlexSans-Regular.ttf \
  --output contract-draft.pdf
```

| Option | Default | Meaning |
| --- | --- | --- |
| `--pages 1-3,7` | every page | Pages to stamp |
| `--font-size 48` | 48 | Text size in points |
| `--color R G B` | `0.5 0.5 0.5` | Colour, each component from 0 to 1 |
| `--opacity 0.25` | 0.25 | 1 is opaque; lower is more see-through |
| `--horizontal` | off | Run the text left to right instead of diagonally |
| `--dry-run` | off | Check everything, write nothing |

The font file must contain every character of the text; nothing is
substituted. Text that does not fit on one line at the chosen size is refused
rather than shrunk or cut — lower `--font-size` or shorten the text. Pages
with any quarter-turn rotation and non-zero crop origins are handled: the
watermark is placed as the page is viewed.

A watermark is new artwork on top of the page. It does not hide, remove or
redact anything underneath, and anyone can extract its text. Library use:
`PdfDocument::add_watermark(&Watermark, font_bytes)`; it is one batch, so a
failure on any page leaves the document unchanged.

## Password protection

`protect` saves an AES-256 encrypted copy (PDF 2.0 standard security handler,
revision 6). Passwords are read from standard input, never from command-line
arguments, so they do not end up in shell history or process listings. Give
two lines: the password needed to open the file, then the owner password.

```sh
printf '%s\n%s\n' "$OPEN_PASSWORD" "$OWNER_PASSWORD" |
  pdf-editor-offline protect report.pdf --password-stdin --output report-locked.pdf
```

An empty first line produces a file that opens without a prompt but still
carries the permission flags below. The owner password is required.

| Option | Effect in readers that honour it |
| --- | --- |
| `--no-print` | Printing disabled |
| `--no-copy` | Copying text and images disabled (accessibility extraction stays allowed) |
| `--no-modify` | Page and content changes disabled |
| `--no-annotate` | Notes and form filling disabled |

Permission flags are a request to the reader, not access control: software
that ignores them can still print or copy once the file is open. Restricting
permissions needs an owner password different from the open password.

`unprotect` saves a plain copy of a protected file whose password you know:

```sh
printf '%s' "$PASSWORD" |
  pdf-editor-offline unprotect report-locked.pdf --password-stdin --output report.pdf
```

To change a password, unprotect and protect again, or in the library call
`protected_bytes` on a document opened with its current password.

### Checks before a file is written

Every protected or unprotected copy is reopened before it is published: with
the new user password (and the owner password) for `protect`, without a
password for `unprotect`. The page count, page boxes, rotation and extracted
text must match the source exactly. The output path must not exist; the source
is never modified.

### What is refused

- Digitally signed documents: re-encrypting rewrites the file and would break
  the signature.
- Passwords longer than 127 bytes (the AES-256 handler would silently cut them)
  or containing control characters.
- `unprotect` on a file that has no password.
