---
title: Showing Files
summary: Galleries, allowed types, results, errors and tests.
---

## A list of files

Pass several files and the position to start on. iOS and macOS let the user move through the list. Android, Windows and Linux open only the file at `index`.

```tsx
import { MediaViewer } from "nsh-media-viewer";

export async function gallery(viewer: MediaViewer, files: string[], index: number) {
  if (!(await viewer.isAvailable())) return null;
  return viewer.show({ files, index });
}
```
```rust
use nsh_media_viewer::{MediaViewer, ShowParams, ViewerError, ViewerResult};

pub async fn gallery(
    viewer: &MediaViewer,
    files: Vec<String>,
    index: usize,
) -> Result<Option<ViewerResult>, ViewerError> {
    if !viewer.is_available().await? {
        return Ok(None);
    }
    viewer.show(ShowParams { files, index }).await.map(Some)
}
```

## Allowed types

Case is ignored.

| Kind | Extensions |
|---|---|
| Photos | jpg, jpeg, png, gif, webp, heic, heif, avif, bmp, tif, tiff |
| Video | mp4, m4v, mov, webm, mkv, avi |
| Audio | mp3, m4a, aac, wav, flac, ogg, opus |
| Documents | pdf, txt, md, csv, rtf, doc, docx, xls, xlsx, ppt, pptx |

Anything else fails with `ERR_MEDIA_VIEWER_UNSUPPORTED_TYPE`, including a file with no extension, and a name that ends in a dot or a space or contains a colon. Executables, scripts, HTML and SVG are left off on purpose, because Windows and Linux open a file with its default program.

## Checks

The call checks the file count, that every path is absolute, the index and the types before it starts. Rust then checks that each file exists, and follows symbolic links to check the target's type. The TSX class does not look at the disk, so `ERR_MEDIA_VIEWER_FILE_NOT_FOUND` comes from the Rust side.

## While a viewer is open

A second show fails with `ERR_MEDIA_VIEWER_IN_PROGRESS`. If you drop the Rust future, the slot is freed. On iOS and macOS the viewer stays on screen until the user closes it, so a new show still fails until then.

## Test without a viewer

A show on the memory or fake backend stays pending until you answer it.

```tsx
import { MediaViewer } from "nsh-media-viewer";
import { memoryBackend } from "nsh-media-viewer/memory";

export async function fakeShow() {
  const backend = memoryBackend();
  const viewer = new MediaViewer({ backend });
  const shown = viewer.show({ files: ["/samples/report.pdf"] });
  backend.deliverShow({ status: "closed" });
  return shown;
}
```
```rust
use std::sync::Arc;

use nsh_media_viewer::{FakeBackend, MediaViewer, ViewerResult, ViewerStatus};

pub fn fake_viewer() -> (FakeBackend, MediaViewer) {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    (fake, viewer)
}

pub fn close(fake: &FakeBackend) -> bool {
    fake.deliver_show(Ok(ViewerResult {
        status: ViewerStatus::Closed,
    }))
}
```

The TSX memory backend does not check that files exist. The Rust `FakeBackend` sits behind the same checks as the real one, so its files must exist.
