---
title: Overview & Installation
summary: Show a Native Shell app's local photos, videos, audio, PDFs and documents in the system viewer.
---

## What it is

`nsh-media-viewer` hands local files to the platform's own viewer, from Rust or TSX. On the web there is no system viewer, so `showData` shows bytes in an in-page overlay. It decodes nothing itself. It is a supernsh library.

## Installation

```bash
# TSX
nsh add nsh-media-viewer

# Rust
cargo add nsh-media-viewer
```

The required NSH release is listed in [`nsh.json`](https://github.com/SuperNSH/media-viewer/blob/master/nsh.json).

## Quick start

Paths must be absolute.

```tsx
import { MediaViewer } from "nsh-media-viewer";

const viewer = new MediaViewer();

export async function preview(path: string) {
  const { status } = await viewer.show({ files: [path], index: 0 });
  return status;
}
```
```rust
use nsh_media_viewer::{MediaViewer, ShowParams, ViewerError, ViewerStatus};

pub async fn preview(path: String) -> Result<ViewerStatus, ViewerError> {
    let result = MediaViewer::new()
        .show(ShowParams {
            files: vec![path],
            index: 0,
        })
        .await?;
    Ok(result.status)
}
```

## Platform support

| Platform | System call | Result | Files shown |
|---|---|---|---|
| iOS | `QLPreviewController` | `closed` | The whole list |
| macOS | `QLPreviewPanel` | `closed` | The whole list |
| Android | `ACTION_VIEW` | `opened` | The file at `index` |
| Windows | `ShellExecuteW` | `opened` | The file at `index` |
| Linux | `xdg-open` | `opened` | The file at `index` |
| Web (`showData`) | in-page overlay | `closed` | The whole list |
| Web (`show`) | none | `ERR_MEDIA_VIEWER_NOT_AVAILABLE` | none |
| Other targets | none | `ERR_MEDIA_VIEWER_NOT_AVAILABLE` | none |

`closed` means the user closed the viewer inside your app. `opened` means the file went to another app, and the call cannot tell when it closes. On the web the overlay offers Previous/Next, arrow keys, Escape and a Download link, and resolves `closed` when it is dismissed.

On the web the browser renders the bytes. Common image, audio, video, text and PDF files show; HEIC and TIFF show only in Safari; Office documents and RTF do not render; some video containers are unsupported. PDF also needs the browser's built-in PDF viewer, which Chrome on Android does not have. A first file the browser cannot render fails with `ERR_MEDIA_VIEWER_NO_APP`; a later file in the list shows a cannot-show message with the Download link still in the bar.

The native platform code is compiled in CI and has not been run on a device. The web overlay runs in the web smoke job in CI.

## Limits

- Local files only, 1 to 100 per call.
- Only the [allowed file types](/media-viewer/latest/docs/guides/showing-files/) are accepted.
- One show at a time across the app.
- There is no call to close a viewer from code.
- The allow list limits file types, not locations. Pass only your app's own files.
- On Android the file is first copied into the app's cache. On native targets `showData` first writes the bytes to a temporary folder. iOS removes it once the viewer answers; elsewhere a later call removes folders older than 24 hours.
- On the web only `showData` shows files; `show` with paths returns `ERR_MEDIA_VIEWER_NOT_AVAILABLE`.

## Next

- [Showing files](/media-viewer/latest/docs/guides/showing-files/)
- [API reference](/media-viewer/latest/docs/api/rust-and-tsx/)
