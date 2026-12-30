# Decisions

Each entry says what was chosen and why. `docs/goals.md` lists the behaviors and their tests; `docs/parity.md` compares the platforms.

## Decided

1. **NSH 0.11.1.** The crate pins `nsh-core = "0.11.1"`, and CI installs the v0.10.1 CLI. Staying on one release means CI and every developer run the same version.

2. **The system viewer does the rendering.** The crate hands files to each platform's own viewer (QuickLook on Apple, ACTION_VIEW, ShellExecuteW, xdg-open). It decodes nothing, so it adds no parser to an app.

3. **Closed and opened.** On Apple the viewer runs inside the app, so the call knows when the user closes it (`closed`), and the whole list is shown. On Android, Windows and Linux the file goes to another app, which takes one file, so only the file at `index` is handed over and the call reports `opened`: it cannot know when that app closes.

4. **The allow list is a security rule.** On Windows and Linux the system opens a file with its default program. An extension list is the only guard against running a program, so anything not on it is refused, and no extension is refused too. Case is ignored. HTML and SVG are left off because they carry active content. A name that ends in a dot or a space, or has a colon in it, is refused, because Windows drops the dot or space, or reads the rest as an alternate data stream. In Rust the extension of the link's target is checked too, so a link cannot dress up a script as a document.

5. **Checks run in a fixed order:** count, absolute paths, index, allow list, existence (Rust only), and then the one-show gate. A caller with a bad request learns that before it learns the viewer is busy.

6. **Dropping a show frees the slot but does not close a viewer.** The backend trait has no cancel call, so a viewer already on screen stays open until the user closes it. A late answer from a dropped show is ignored. On iOS and macOS the backend still holds the viewer, so a new show gets `ERR_MEDIA_VIEWER_IN_PROGRESS` until the user closes it, and the old show's answer does nothing. On Android, Windows and Linux the new show opens its own file. A backend that drops its `done` callback without calling it fails the show with `ERR_MEDIA_VIEWER_FAILED`, so a show never hangs.

   iOS presents the controller full screen, so the only way out is its Done button, which calls `previewControllerDidDismiss:`. A swipe-down sheet would not reliably call it.

7. **TSX passes only the app's own files.** The allow list limits types, not locations. TSX does not check that a file exists; Rust does, before any viewer starts.

8. **No crates.io release until a numbered changelog entry exists.** The Changelog Release workflow publishes only for a `## [x.y.z]` heading and exits cleanly while the changelog has only `[Unreleased]`.

9. **The web has its own path.** Browsers cannot hand a local path to the system's viewer or read `file://`, so `show` with paths answers `ERR_MEDIA_VIEWER_NOT_AVAILABLE` on the web. `showData` renders the app's bytes in an in-page overlay with a blob URL for each file, a Download link, and resolves `closed` when the overlay is dismissed. No npm viewer package is used: `nsh add` installs nshm crates into `~/.nsh/nshms` and installs no npm packages, and a TSX nshm there cannot resolve a bare npm import unless the consuming app installs the package itself and aliases it in `nsh.json`. The overlay uses `web-sys`, which the crate already depends on, so `nsh add nsh-media-viewer` needs no other package manager.

## Open

- Whether a dropped show should also close the platform viewer needs a cancel call on the backend trait. Not added here.
- The TSX check that a path is absolute follows the Unix and Windows forms; Rust decides with the platform's own rule. Both give the same error code.

## Versions

| Reference | Version |
|---|---|
| `nsh-core` | 0.11.1 |
| `nsh` CLI | v0.10.1 |
