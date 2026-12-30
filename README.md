# nsh-media-viewer

Shows the local photos, videos, audio, PDFs and documents of a [Native Shell](https://nsh.dev) app in the system's own viewer, from Rust and from TSX. On the web there is no system viewer, so `showData` shows the bytes in an in-page overlay.

It is on crates.io: `nsh add nsh-media-viewer` adds it to an app, and `cargo add nsh-media-viewer` to a Rust crate. The example below uses a path dependency on a checkout.

## Install

In the app's `nsh.json`:

```json
{
  "name": "My app",
  "id": "dev.supernsh.media-viewer.app",
  "version": "0.1.0",
  "build": 1,
  "entry": "App.tsx",
  "dependencies": {
    "nsh-media-viewer": { "path": "path/to/media-viewer" }
  }
}
```

In Rust, add the same path to `Cargo.toml`: `nsh-media-viewer = { path = "path/to/media-viewer" }`.

## Use

Rust:

```rust
use nsh_media_viewer::{MediaViewer, ShowParams};

let viewer = MediaViewer::new();
let result = viewer
    .show(ShowParams {
        files: vec!["/Users/me/Pictures/cat.jpg".to_owned()],
        index: 0,
    })
    .await?;
println!("{}", result.status.as_str());
```

TSX:

```tsx
import { MediaViewer } from "nsh-media-viewer";

const viewer = new MediaViewer();
const { status } = await viewer.show({ files: [path], index: 0 });
```

`showData` (Rust `show_data`) shows files given as a name and bytes instead of a path. It is the web entry point and also works on the native platforms.

Rust:

```rust
use nsh_media_viewer::{DataFile, MediaViewer, ShowDataParams};

let viewer = MediaViewer::new();
let result = viewer
    .show_data(ShowDataParams {
        files: vec![DataFile {
            name: "notes.txt".to_owned(),
            data: b"hello".to_vec(),
        }],
        index: 0,
    })
    .await?;
```

TSX:

```tsx
const { status } = await viewer.showData({
  files: [{ name: "notes.txt", data: new TextEncoder().encode("hello") }],
  index: 0,
});
```

`show` paths must be absolute; `showData` names are plain file names (no slash, backslash or control character, at most 255 bytes). A call takes 1 to 100 files and an `index` that points at one of them. Only one show runs at a time; a second call fails with `ERR_MEDIA_VIEWER_IN_PROGRESS`. If the Rust future of a show is dropped, the slot is freed. On iOS and macOS the viewer stays on screen until the user closes it, and a new show fails with `ERR_MEDIA_VIEWER_IN_PROGRESS` until then. On the other platforms the new show opens its own file. On the web the overlay stays up until Close, Escape, or until its root element is removed from the page.

## Platforms

| Platform | System call | Result | Files shown |
|---|---|---|---|
| iOS | `QLPreviewController`, presented full screen | `closed` | every file in the list, swipe between them |
| macOS | `QLPreviewPanel` | `closed` | every file in the list, swipe between them |
| Android | `ACTION_VIEW` through a content URI | `opened` | only the file at `index` |
| Windows | `ShellExecuteW` with the `open` verb | `opened` | only the file at `index` |
| Linux | `xdg-open` | `opened` | only the file at `index` |
| Web (`showData`) | in-page overlay: `<img>`, `<video>`, `<audio>`, `<iframe>` for PDF, `<pre>` for text | `closed` | every file in the list, Previous/Next and arrow keys |
| Web (`show`) | none | `ERR_MEDIA_VIEWER_NOT_AVAILABLE` | none |
| Other targets | none | `ERR_MEDIA_VIEWER_NOT_AVAILABLE` | none |

- `closed`: the file was shown inside the app, and the user closed the viewer. On the web this is the overlay's Close button, Escape, or its root being removed from the page.
- `opened`: the file was handed to another app. The call does not know when that app closes.
- On the web the browser renders the file, so support follows the browser: common image, audio, video, text and PDF files show; HEIC and TIFF show only in Safari; Office documents and RTF do not render; some video containers are unsupported. PDF also needs the browser's built-in PDF viewer, which Chrome on Android does not have. If the first file at `index` cannot be rendered, `showData` fails with `ERR_MEDIA_VIEWER_NO_APP`. If a later file in the list cannot be rendered, the overlay says so and keeps its Download link. Every file in the overlay has a Download link to its blob URL.

## Allowed file types

Matching ignores case, so `PHOTO.JPG` is allowed.

- Photos: jpg, jpeg, png, gif, webp, heic, heif, avif, bmp, tif, tiff
- Video: mp4, m4v, mov, webm, mkv, avi
- Audio: mp3, m4a, aac, wav, flac, ogg, opus
- Documents: pdf, txt, md, csv, rtf, doc, docx, xls, xlsx, ppt, pptx

On the web the same list is enforced, then the browser decides whether it can render the bytes: see the platform notes above. Any other extension is refused with `ERR_MEDIA_VIEWER_UNSUPPORTED_TYPE`, and so is a file with no extension. A file name that ends in a dot or a space, or that contains a colon (a Windows alternate data stream such as `a.exe:x.pdf`), is refused too. In Rust a symbolic link is judged by the file it points at, so a link named `a.pdf` that points at a script is refused. The list is a security rule. On Windows and Linux the system opens a file with its default program, so a file that the system would run as a program must never reach it. Executables, scripts, and documents that carry active content, such as HTML and SVG, are left off the list.

## Security

TSX can show any file the app itself can read. The allow list limits the file types, not the locations, so an app should pass only its own files.

## Errors

| Code | Meaning |
|---|---|
| `ERR_MEDIA_VIEWER_NOT_AVAILABLE` | The target has no viewer, or `show` with paths is called on the web |
| `ERR_MEDIA_VIEWER_INVALID_ARGUMENT` | Not 1 to 100 files, a path that is not absolute, a bad data file name, or an `index` that is not one of them |
| `ERR_MEDIA_VIEWER_UNSUPPORTED_TYPE` | An extension that is not on the allow list |
| `ERR_MEDIA_VIEWER_FILE_NOT_FOUND` | A file does not exist or is not a file (checked in Rust only) |
| `ERR_MEDIA_VIEWER_IN_PROGRESS` | Another show is running |
| `ERR_MEDIA_VIEWER_NO_WINDOW` | No window to show the viewer in |
| `ERR_MEDIA_VIEWER_NO_APP` | No app on the device can open the file, or the browser cannot render it |
| `ERR_MEDIA_VIEWER_ACCESS_DENIED` | The app may not read the file; grant it in `capabilities.fs.read` |
| `ERR_MEDIA_VIEWER_FAILED` | The platform's viewer failed |

## Status

Nothing has run on a device. The platform bridges compile in CI, and the Rust and TSX logic is tested through a fake and a memory backend. The web smoke job exercises the overlay in headless Chromium in CI; native platform behavior is not verified on a device.

## Layout

- `src/`: the Rust crate, the native module, the fake backend and the platform bridges under `src/platform/`, including the web overlay in `web.rs`.
- `tsx/`: the TypeScript module, with `rust.ts` and `memory.ts` backends.
- `tests/`: Rust integration tests.
- `examples/demo/`: a demo app over the memory backend.
- `examples/tsx-app/`: TSX example and `nsh test` suite.
- `examples/rust-app/`: Rust example and headless test.
- `docs/`: `brief.md`, `goals.md`, `decisions.md`, `parity.md`.

## Development

Nothing builds on a developer's machine. CI compiles, tests and packages everything, and results are read with `gh run`. `cargo fmt` is the only local command the repo expects.

## License

MIT, as in [LICENSE](LICENSE).
