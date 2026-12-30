---
title: Rust & TSX API
summary: Public exports of nsh-media-viewer in Rust and TSX.
---

## TSX exports

From `"nsh-media-viewer"`:

- **Classes**: `MediaViewer`, `ViewerError`.
- **Functions**: `rustBackend`, `memoryBackend`, `asViewerError`, `viewerError`.
- **Constant**: `MAX_FILES`.
- **Types**: `MediaViewerArgs`, `ViewerBackend`, `Result2`, `ShowParams`, `ShowDataParams`, `DataFile`, `ViewerResult`, `ViewerStatus`, `ViewerErrorCode`, `MemoryViewer`, `MemoryViewerConfig`.

From `"nsh-media-viewer/rust"`: `rustBackend`. From `"nsh-media-viewer/memory"`: `memoryBackend`, `MemoryViewer`, `MemoryViewerConfig`.

| Member | Shape |
|---|---|
| `new MediaViewer({ backend? })` | Uses `rustBackend()` by default |
| `isAvailable()` | `Promise<boolean>` |
| `show({ files, index? })` | `Promise<{ status: "closed" \| "opened" }>` |
| `showData({ files, index? })` | `Promise<{ status: "closed" \| "opened" }>`; the web entry point |

## Rust exports (`nsh_media_viewer`)

- **Viewer**: `MediaViewer` (`new`, `with_backend`, `is_available`, `show`, `show_data`).
- **Data**: `ShowParams` (`files`, `index`), `ShowDataParams`, `DataFile` (`name`, `data`), `ViewerResult`, `ViewerStatus`, `MAX_FILES`.
- **Backend**: `Backend`, `BackendFuture`, `ShowDone`, `FakeBackend`.
- **Errors**: `ViewerError`, `ErrorKind`.
- **Native module**: `NativeMediaViewer`, `NativeShowParams`, `NativeViewerResult`, registered as `nsh-media-viewer/native`.

## Error codes

| Code | Meaning |
|---|---|
| `ERR_MEDIA_VIEWER_NOT_AVAILABLE` | No viewer on this target, or path `show` on the web |
| `ERR_MEDIA_VIEWER_INVALID_ARGUMENT` | Wrong file count, relative path, bad data file name or bad index |
| `ERR_MEDIA_VIEWER_UNSUPPORTED_TYPE` | Extension not on the allow list |
| `ERR_MEDIA_VIEWER_FILE_NOT_FOUND` | A file is missing or is not a file |
| `ERR_MEDIA_VIEWER_IN_PROGRESS` | Another show is running |
| `ERR_MEDIA_VIEWER_NO_WINDOW` | No window to present in |
| `ERR_MEDIA_VIEWER_NO_APP` | No app can open the file, or the browser cannot render it |
| `ERR_MEDIA_VIEWER_ACCESS_DENIED` | The app may not read the file |
| `ERR_MEDIA_VIEWER_FAILED` | The platform viewer failed |

Source: [`tsx/index.ts`](https://github.com/SuperNSH/media-viewer/blob/master/tsx/index.ts) and [`src/lib.rs`](https://github.com/SuperNSH/media-viewer/blob/master/src/lib.rs).
