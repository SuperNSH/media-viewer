# Changelog

## [Unreleased]

Added:

- Web: the `showData` overlay has a Download link for the file on screen.

## [0.4.0] - 2026-12-28

Changed behaviour:

- TSX `show` reads each path through the app's `capabilities.fs.read` and accepts `${dataDir}`, `${cacheDir}`, `${homeDir}` and `${pluginDir}` paths. A path the app may not read rejects with the new `ERR_MEDIA_VIEWER_ACCESS_DENIED`, so grant the folders you show files from.
- Web: `show` with a path rejects with `ERR_MEDIA_VIEWER_NOT_AVAILABLE`. Use `showData`.
- Linux: the app is chosen by the file's extension and launched through GIO, or through the desktop portal inside a Flatpak. No app answers `ERR_MEDIA_VIEWER_NO_APP`, and the show no longer waits for the app to quit. `isAvailable` reports whether there is a desktop session.
- Windows: a type with apps but no default shows the "Open with" picker and answers `opened`. A type no app is registered for answers `ERR_MEDIA_VIEWER_NO_APP`. The status is a Win32 error code, or the whole HRESULT for any other failure.
- macOS: a panel that does not appear within 10 seconds answers `ERR_MEDIA_VIEWER_NO_WINDOW`.
- iOS: a format Quick Look cannot render rejects with `ERR_MEDIA_VIEWER_UNSUPPORTED_TYPE`, and a viewer dismissed by the app or the system answers `closed`.
- Apple: a Rust program with no run loop gets `ERR_MEDIA_VIEWER_NO_WINDOW` instead of waiting forever.

Added:

- `showData`, in Rust `show_data`, shows files from names and bytes. On the web it shows pictures, video, audio, PDF and text in an overlay.
- `DataFile`, `ShowDataParams`, `Backend::staging_root`, `Backend::start_show_data` and `FakeBackend::last_data_params`, and in TSX `startShowData` and `lastDataParams`.
- TSX `ViewerError` carries the platform `status` when there is one.

Fixed:

- Android: `show` works. It answers `closed` when it can tell the user came back, else `opened`.
- macOS: closing the Quick Look panel in any way answers the show.
- iOS: files written by `showData` are removed once the viewer answers.
- Windows: forward slashes are accepted.

## [0.3.0] - 2026-12-27

- Require NSH 0.11.1.

## [0.2.0] - 2026-12-24

- Require NSH 0.11.0.

## [0.1.0] - 2026-12-18

- Initial version: shows local media and documents in the system viewer, from Rust and TSX.
- Require NSH 0.10.0.
