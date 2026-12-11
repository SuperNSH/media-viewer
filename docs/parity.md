# Parity

How each platform opens a file, and how Rust and TSX check a request. No external package is compared here.

## Platforms

| Platform | System call | Result | Files |
|---|---|---|---|
| iOS | `QLPreviewController` | `closed` | all listed files, swipe between them |
| macOS | `QLPreviewPanel` | `closed` | all listed files, swipe between them |
| Android | `ACTION_VIEW` on a content URI | `opened` | file at `index` |
| Windows | `ShellExecuteW` with verb `open` | `opened` | file at `index` |
| Linux | `xdg-open` | `opened` | file at `index` |
| Web, other | none | `ERR_MEDIA_VIEWER_NOT_AVAILABLE` | none |

No row has run on a device. Each bridge compiles in CI in the job that owns its target.

## Checks

| Check | Rust | TSX |
|---|---|---|
| 1 to 100 files | yes | yes |
| Absolute paths | yes | yes |
| `index` in range | yes | yes, integer only |
| Allow list (case-insensitive) | yes | yes |
| Names ending in a dot or space, or with a colon | yes | yes |
| Link target checked against the allow list | yes | no, Rust answers it |
| File exists and is a file | yes | no, Rust answers it |
| One show at a time | yes | yes |
| Error codes | same eight | same eight |
