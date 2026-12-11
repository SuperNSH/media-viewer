# Media viewer: brief

Shows the local photos, videos, audio, PDFs and documents of a Native Shell app in the system's own viewer, from Rust and TSX.

## Scope

- Files the app has on disk, given as absolute paths: 1 to 100 per call.
- The system renders the file. The crate does not decode media or documents.
- iOS and macOS show the whole list and let the user swipe between files. Android, Windows and Linux hand over the file at `index` to another app.
- One show at a time.
- Only the allow list of file types can be shown.

## Out of scope

- A viewer of the crate's own: zoom, editing, annotation, page navigation.
- Remote files, thumbnails, and sending files to other apps.
- Anything beyond opening a file in the system's viewer.
