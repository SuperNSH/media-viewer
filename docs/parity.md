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
| Web (`showData`) | in-page DOM overlay over blob URLs: `<img>`, `<video>`, `<audio>`, `<iframe>` (PDF), `<pre>` (text) | `closed` | all listed files, Previous/Next and arrow keys |
| Web (`show`) | none | `ERR_MEDIA_VIEWER_NOT_AVAILABLE` | none |
| Other | none | `ERR_MEDIA_VIEWER_NOT_AVAILABLE` | none |

The web overlay runs in the web smoke job in CI. No native row has run on a device; each native bridge compiles in CI in the job that owns its target. On the web the browser decides which image, audio, video, PDF and text formats render; an allowed file the browser cannot render fails the first file with `ERR_MEDIA_VIEWER_NO_APP`, and a later file shows the cannot-show message with the Download link still in the bar.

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
| Data file names plain (no separators or control characters, 255 bytes) | yes | yes |
| One show at a time | yes | yes |
| Error codes | same nine | same nine |
