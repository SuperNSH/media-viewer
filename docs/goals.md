# Goals

nsh-media-viewer does one thing: open local files in the system's viewer and report whether the viewer was closed by the user (`closed`) or the file was handed to another app (`opened`). On the web there is no system viewer: `showData` shows a file's bytes in an in-page overlay and resolves `closed` when the user closes it, and `show` with paths answers `ERR_MEDIA_VIEWER_NOT_AVAILABLE`.

One facade runs on every platform and is tested through a fake backend (Rust) and a memory backend (TSX) on every CI runner. Each bridge compiles in CI in the job that owns its target, and the web smoke job runs the overlay in headless Chromium. Native viewers are not verified on a device.

## Exactly once

Every show call resolves exactly once: a result or a coded error. A call that was dropped in Rust frees the slot, and a late answer from it cannot resolve the next call.

## Acceptance criteria

CI is the judge; nothing is accepted on a developer machine. The gates, from `.github/workflows/ci.yml`:

- `cargo fmt --all -- --check`, and `cargo fmt --check` in `examples/rust-app`
- `cargo clippy -p nsh-media-viewer --all-targets --all-features -- -D warnings` and `cargo test -p nsh-media-viewer --all-features --no-fail-fast`
- clippy and tests in `examples/rust-app`
- a cross-check clippy for iOS, the iOS simulator, Android and wasm
- `scripts/publish-crates.sh verify` and `scripts/check-nsh-add.sh`
- in `examples/tsx-app`: `nsh check`, `nsh build` and `nsh test`; `nsh check` in `examples/demo`
- the smoke app on the web target: `showData` list, keyboard navigation, re-entry, Download link, browser-unsupported file, and path `show` refused

Passing means the facade, the checks and the error mapping are proven against the fakes in both languages, every bridge compiles for its target, and the web overlay runs in the web smoke job. It does not mean a viewer was shown on a device.

## Error codes

Nine stable codes, in `src/error.rs` and `tsx/errors.ts`.

| Code | Trigger |
|---|---|
| `ERR_MEDIA_VIEWER_NOT_AVAILABLE` | The target has no viewer, or the web is asked to `show` paths |
| `ERR_MEDIA_VIEWER_INVALID_ARGUMENT` | Not 1 to 100 files, a path that is not absolute, a bad data file name, or an `index` outside the list |
| `ERR_MEDIA_VIEWER_UNSUPPORTED_TYPE` | An extension that is not on the allow list |
| `ERR_MEDIA_VIEWER_FILE_NOT_FOUND` | A path that does not exist or is not a file (Rust checks it; TSX leaves it to Rust) |
| `ERR_MEDIA_VIEWER_IN_PROGRESS` | A second show while one runs |
| `ERR_MEDIA_VIEWER_NO_WINDOW` | iOS or macOS has no window to present in, or the web page has no body |
| `ERR_MEDIA_VIEWER_NO_APP` | Android, Windows or Linux has no app for the file, or the browser cannot render its bytes |
| `ERR_MEDIA_VIEWER_ACCESS_DENIED` | The app may not read a path, granted in `capabilities.fs.read` |
| `ERR_MEDIA_VIEWER_FAILED` | The platform call failed with nothing more specific |

## Edge cases

Each name is the name of its test. The Rust test is in `tests/viewer.rs` or `tests/errors.rs`; the TypeScript test of the same name is in `examples/tsx-app/tests/`.

| Case | What must happen | Test |
|---|---|---|
| `an_empty_list_is_refused_before_any_other_check` | No files: `INVALID_ARGUMENT`, no viewer starts | `viewer.rs`; `viewer.test.ts` |
| `more_than_max_files_is_refused_and_max_is_allowed` | 101 files refused, 100 accepted | `viewer.rs`; `viewer.test.ts` |
| `a_relative_path_is_refused_before_its_extension_is_read` | Relative, `file:` and empty paths are refused, even with a bad extension | `viewer.rs`; `viewer.test.ts` |
| `an_index_must_point_at_a_listed_file` | Out-of-range or non-integer `index` is refused | `viewer.rs`; `viewer.test.ts` |
| `every_allowed_extension_reaches_the_backend` | All 35 allowed extensions pass | `viewer.rs`; `viewer.test.ts` |
| `upper_case_extensions_are_allowed` | `PHOTO.JPG` passes | `viewer.rs`; `viewer.test.ts` |
| `refused_extensions_are_unsupported_type` | exe, sh, html, svg, no extension, dotfile, trailing dot, and others are refused | `viewer.rs`; `viewer.test.ts` |
| `trailing_dots_spaces_and_stream_names_are_unsupported_type` | `a.pdf.`, `a.pdf `, `a.exe:x.pdf` are refused | `viewer.rs` |
| `a_link_is_judged_by_the_file_it_points_at` | A `.pdf` link to a script is refused (unix) | `viewer.rs` |
| `a_backend_that_drops_done_unanswered_fails_the_show_and_frees_the_slot` | A dropped callback fails the show, never hangs | `viewer.rs` |
| `unsupported_type_is_checked_before_existence` | A missing file with a bad extension is `UNSUPPORTED_TYPE` | `viewer.rs` |
| `a_missing_file_is_file_not_found` | A missing path fails before any viewer starts | `viewer.rs` |
| `a_directory_is_not_a_file` | A directory named `*.pdf` is `FILE_NOT_FOUND` | `viewer.rs` |
| `a_second_show_is_refused_while_one_is_up` | `IN_PROGRESS`; the first show still resolves | `viewer.rs`; `viewer.test.ts` |
| `the_checks_run_before_the_in_progress_check` | Argument, type and file checks answer before `IN_PROGRESS` | `viewer.rs`; `viewer.test.ts` |
| `a_dropped_show_frees_the_slot` | Dropping a show in Rust lets the next show start | `viewer.rs` |
| `a_late_answer_from_a_dropped_show_cannot_resolve_the_next_one` | A stale answer is ignored | `viewer.rs` |
| `both_statuses_reach_the_caller` | `closed` and `opened` both resolve | `viewer.rs`; `viewer.test.ts` |
| `a_failed_start_frees_the_slot` | A failed start does not leave the viewer busy | `viewer.rs`; `viewer.test.ts` |
| `a_backend_failure_reaches_the_caller_with_its_status` | A platform failure keeps its status in Rust | `viewer.rs` |
| `a_show_answers_once` | A second answer is dropped | `viewer.rs`; `viewer.test.ts` |
| `availability_passes_through_the_backend` | `is_available` reports the backend's answer | `viewer.rs`; `viewer.test.ts` |
| `the_backend_gets_the_params_as_given` | Files and index reach the backend, with `index` 0 by default in TSX | `viewer.rs`; `viewer.test.ts` |
| `platform_unsupported_reports_not_available` | The unsupported target answers `NOT_AVAILABLE` | `src/platform/unsupported.rs` (lib unit test) |

`tests/errors.rs` and `errors.test.ts` cover the code table: every kind has its code and message, each code reaches the caller from a failed start and as the system's answer, and a result with a status is an answer, not an error.

The web smoke job (`examples/smoke`) checks the overlay over a two-image `showData` list, keyboard stepping and Escape, a second show during one (`ERR_MEDIA_VIEWER_IN_PROGRESS`), the Download link's blob URL and file name, a later file the browser cannot render (cannot-show message, Download still present), a first file the browser cannot render (`ERR_MEDIA_VIEWER_NO_APP`), and path `show` (`ERR_MEDIA_VIEWER_NOT_AVAILABLE`).
