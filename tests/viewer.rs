use std::{
    future::{Future, ready},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use nsh_media_viewer::{
    Backend, BackendFuture, ErrorKind, FakeBackend, MAX_FILES, MediaViewer, ShowDone, ShowParams,
    ViewerError, ViewerResult, ViewerStatus,
};

const ALLOWED: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "avif", "bmp", "tif", "tiff", "mp4",
    "m4v", "mov", "webm", "mkv", "avi", "mp3", "m4a", "aac", "wav", "flac", "ogg", "opus", "pdf",
    "txt", "md", "csv", "rtf", "doc", "docx", "xls", "xlsx", "ppt", "pptx",
];

fn run<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
        .block_on(future)
}

async fn settle(done: impl Fn() -> bool) {
    for _ in 0..1000 {
        if done() {
            return;
        }
        tokio::task::yield_now().await;
    }
    panic!("the viewer never started");
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("nsh-media-viewer-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }

    fn file(&self, name: &str) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, b"sample").unwrap();
        path.to_string_lossy().into_owned()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone, Default)]
struct HeldBackend {
    dones: Arc<Mutex<Vec<Option<ShowDone>>>>,
}

impl HeldBackend {
    fn started(&self) -> usize {
        self.dones.lock().unwrap().len()
    }

    fn answer(&self, show: usize, answer: Result<ViewerResult, ViewerError>) -> bool {
        let done = self
            .dones
            .lock()
            .unwrap()
            .get_mut(show)
            .and_then(Option::take);
        match done {
            Some(done) => {
                done(answer);
                true
            }
            None => false,
        }
    }
}

impl Backend for HeldBackend {
    fn is_available(&self) -> BackendFuture<'_, Result<bool, ViewerError>> {
        Box::pin(ready(Ok::<bool, ViewerError>(true)))
    }

    fn start_show(&self, _params: &ShowParams, done: ShowDone) -> Result<(), ViewerError> {
        self.dones.lock().unwrap().push(Some(done));
        Ok(())
    }
}

fn params(files: Vec<String>) -> ShowParams {
    ShowParams { files, index: 0 }
}

fn closed() -> Result<ViewerResult, ViewerError> {
    Ok(ViewerResult {
        status: ViewerStatus::Closed,
    })
}

fn opened() -> Result<ViewerResult, ViewerError> {
    Ok(ViewerResult {
        status: ViewerStatus::Opened,
    })
}

async fn start(
    viewer: &MediaViewer,
    fake: &FakeBackend,
    show: ShowParams,
) -> tokio::task::JoinHandle<Result<ViewerResult, ViewerError>> {
    let call = viewer.clone();
    let handle = tokio::spawn(async move { call.show(show).await });
    settle(|| fake.pending_show()).await;
    handle
}

async fn answered(
    viewer: &MediaViewer,
    fake: &FakeBackend,
    show: ShowParams,
    answer: Result<ViewerResult, ViewerError>,
) -> Result<ViewerResult, ViewerError> {
    let call = start(viewer, fake, show).await;
    assert!(fake.deliver_show(answer));
    call.await.unwrap()
}

#[test]
fn an_empty_list_is_refused_before_any_other_check() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    run(async {
        let error = viewer.show(ShowParams::default()).await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidArgument);
        assert_eq!(error.code(), "ERR_MEDIA_VIEWER_INVALID_ARGUMENT");
        assert_eq!(fake.shows_started(), 0);
    });
}

#[test]
fn more_than_max_files_is_refused_and_max_is_allowed() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let scratch = Scratch::new("max");
    let pdf = scratch.file("a.pdf");
    run(async {
        let error = viewer
            .show(params(vec![pdf.clone(); MAX_FILES + 1]))
            .await
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidArgument);
        assert_eq!(fake.shows_started(), 0);

        let answer = answered(&viewer, &fake, params(vec![pdf; MAX_FILES]), closed()).await;
        assert_eq!(answer.unwrap().status, ViewerStatus::Closed);
    });
}

#[test]
fn a_relative_path_is_refused_before_its_extension_is_read() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    run(async {
        for files in [
            vec!["notes.txt".to_owned()],
            vec!["file:///tmp/a.pdf".to_owned()],
            vec!["run.exe".to_owned()],
            vec![String::new()],
        ] {
            let error = viewer.show(params(files.clone())).await.unwrap_err();
            assert_eq!(error.kind(), ErrorKind::InvalidArgument, "{files:?}");
        }
        assert_eq!(fake.shows_started(), 0);
    });
}

#[test]
fn an_index_must_point_at_a_listed_file() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let scratch = Scratch::new("index");
    let a = scratch.file("a.pdf");
    let b = scratch.file("b.pdf");
    run(async {
        for index in [2, 5, usize::MAX] {
            let show = ShowParams {
                files: vec![a.clone(), b.clone()],
                index,
            };
            let error = viewer.show(show).await.unwrap_err();
            assert_eq!(error.kind(), ErrorKind::InvalidArgument, "index {index}");
        }
        assert_eq!(fake.shows_started(), 0);

        let show = ShowParams {
            files: vec![a, b],
            index: 1,
        };
        assert!(answered(&viewer, &fake, show, closed()).await.is_ok());
    });
}

#[test]
fn every_allowed_extension_reaches_the_backend() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let scratch = Scratch::new("allowed");
    run(async {
        for extension in ALLOWED {
            let file = scratch.file(&format!("sample.{extension}"));
            let answer = answered(&viewer, &fake, params(vec![file.clone()]), closed()).await;
            assert_eq!(answer.unwrap().status, ViewerStatus::Closed, "{extension}");
            assert_eq!(fake.last_params(), Some(params(vec![file])));
        }
        assert_eq!(fake.shows_started(), ALLOWED.len());
    });
}

#[test]
fn upper_case_extensions_are_allowed() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let scratch = Scratch::new("upper");
    run(async {
        for name in ["PHOTO.JPG", "Clip.Mp4"] {
            let file = scratch.file(name);
            let answer = answered(&viewer, &fake, params(vec![file]), closed()).await;
            assert!(answer.is_ok(), "{name}");
        }
    });
}

#[test]
fn refused_extensions_are_unsupported_type() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let scratch = Scratch::new("refused");
    run(async {
        for name in [
            "run.exe",
            "script.sh",
            "page.html",
            "image.svg",
            "README",
            ".pdf",
            "report.",
            "archive.zip",
            "notes.txt.exe",
        ] {
            let file = scratch.file(name);
            let error = viewer.show(params(vec![file])).await.unwrap_err();
            assert_eq!(error.kind(), ErrorKind::UnsupportedType, "{name}");
            assert_eq!(error.code(), "ERR_MEDIA_VIEWER_UNSUPPORTED_TYPE");
        }
        assert_eq!(fake.shows_started(), 0);
    });
}

#[test]
fn unsupported_type_is_checked_before_existence() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let scratch = Scratch::new("type-first");
    run(async {
        let error = viewer
            .show(params(vec![scratch.path("gone.exe")]))
            .await
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnsupportedType);
    });
}

#[test]
fn a_missing_file_is_file_not_found() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let scratch = Scratch::new("missing");
    let present = scratch.file("here.pdf");
    run(async {
        let error = viewer
            .show(params(vec![present, scratch.path("gone.pdf")]))
            .await
            .unwrap_err();
        assert_eq!(error.kind(), ErrorKind::FileNotFound);
        assert_eq!(error.code(), "ERR_MEDIA_VIEWER_FILE_NOT_FOUND");
        assert_eq!(fake.shows_started(), 0);
    });
}

#[test]
fn a_directory_is_not_a_file() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let scratch = Scratch::new("directory");
    let dir = scratch.path("folder.pdf");
    std::fs::create_dir_all(&dir).unwrap();
    run(async {
        let error = viewer.show(params(vec![dir])).await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::FileNotFound);
        assert_eq!(fake.shows_started(), 0);
    });
}

#[test]
fn a_second_show_is_refused_while_one_is_up() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let scratch = Scratch::new("busy");
    let a = scratch.file("a.pdf");
    let b = scratch.file("b.pdf");
    run(async {
        let first = start(&viewer, &fake, params(vec![a])).await;
        let error = viewer.show(params(vec![b.clone()])).await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InProgress);
        assert_eq!(error.code(), "ERR_MEDIA_VIEWER_IN_PROGRESS");
        assert_eq!(fake.shows_started(), 1);

        assert!(fake.deliver_show(opened()));
        assert_eq!(first.await.unwrap().unwrap().status, ViewerStatus::Opened);
    });
}

#[test]
fn the_checks_run_before_the_in_progress_check() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let scratch = Scratch::new("order");
    let a = scratch.file("a.pdf");
    run(async {
        let first = start(&viewer, &fake, params(vec![a])).await;

        let empty = viewer.show(ShowParams::default()).await.unwrap_err();
        assert_eq!(empty.kind(), ErrorKind::InvalidArgument);

        let exe = viewer
            .show(params(vec![scratch.file("run.exe")]))
            .await
            .unwrap_err();
        assert_eq!(exe.kind(), ErrorKind::UnsupportedType);

        let missing = viewer
            .show(params(vec![scratch.path("gone.pdf")]))
            .await
            .unwrap_err();
        assert_eq!(missing.kind(), ErrorKind::FileNotFound);

        assert!(fake.deliver_show(closed()));
        assert!(first.await.unwrap().is_ok());
    });
}

#[test]
fn a_dropped_show_frees_the_slot() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let scratch = Scratch::new("dropped");
    let a = scratch.file("a.pdf");
    let b = scratch.file("b.pdf");
    run(async {
        let first = start(&viewer, &fake, params(vec![a])).await;
        first.abort();
        let _ = first.await;
        assert!(fake.deliver_show(closed()));

        let next = answered(&viewer, &fake, params(vec![b]), closed()).await;
        assert_eq!(next.unwrap().status, ViewerStatus::Closed);
        assert_eq!(fake.shows_started(), 2);
    });
}

#[test]
fn a_late_answer_from_a_dropped_show_cannot_resolve_the_next_one() {
    let held = HeldBackend::default();
    let viewer = MediaViewer::with_backend(Arc::new(held.clone()));
    let scratch = Scratch::new("late");
    let a = params(vec![scratch.file("a.pdf")]);
    let b = params(vec![scratch.file("b.pdf")]);
    run(async {
        let first = tokio::spawn({
            let call = viewer.clone();
            async move { call.show(a).await }
        });
        settle(|| held.started() == 1).await;
        first.abort();
        let _ = first.await;

        let second = tokio::spawn({
            let call = viewer.clone();
            async move { call.show(b).await }
        });
        settle(|| held.started() == 2).await;

        assert!(held.answer(0, closed()));
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
        assert!(
            !second.is_finished(),
            "the late answer must not resolve the next show"
        );

        assert!(held.answer(1, opened()));
        assert_eq!(second.await.unwrap().unwrap().status, ViewerStatus::Opened);
    });
}

#[test]
fn both_statuses_reach_the_caller() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let scratch = Scratch::new("statuses");
    let a = scratch.file("a.pdf");
    run(async {
        let closed_answer = answered(&viewer, &fake, params(vec![a.clone()]), closed())
            .await
            .unwrap();
        assert_eq!(closed_answer.status.as_str(), "closed");

        let opened_answer = answered(&viewer, &fake, params(vec![a]), opened())
            .await
            .unwrap();
        assert_eq!(opened_answer.status.as_str(), "opened");
    });
}

#[test]
fn a_failed_start_frees_the_slot() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let scratch = Scratch::new("failed-start");
    let a = scratch.file("a.pdf");
    run(async {
        fake.fail_next_show(ViewerError::new(ErrorKind::NoApp));
        let error = viewer.show(params(vec![a.clone()])).await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::NoApp);
        assert_eq!(fake.shows_started(), 0);
        assert!(!fake.pending_show());

        let next = answered(&viewer, &fake, params(vec![a]), closed()).await;
        assert!(next.is_ok());
    });
}

#[test]
fn a_backend_failure_reaches_the_caller_with_its_status() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let scratch = Scratch::new("failure");
    let a = scratch.file("a.pdf");
    run(async {
        let call = start(&viewer, &fake, params(vec![a.clone()])).await;
        assert!(fake.deliver_show(Err(ViewerError::new(ErrorKind::Failed).with_status(-3))));
        let error = call.await.unwrap().unwrap_err();
        assert_eq!(error.kind(), ErrorKind::Failed);
        assert_eq!(error.status(), Some(-3));

        let next = answered(&viewer, &fake, params(vec![a]), closed()).await;
        assert!(next.is_ok());
    });
}

#[test]
fn a_show_answers_once() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let scratch = Scratch::new("once");
    let a = scratch.file("a.pdf");
    run(async {
        let call = start(&viewer, &fake, params(vec![a])).await;
        assert!(fake.deliver_show(closed()));
        assert_eq!(call.await.unwrap().unwrap().status, ViewerStatus::Closed);
        assert!(
            !fake.deliver_show(opened()),
            "nothing waits for a second answer"
        );
    });
}

#[test]
fn availability_passes_through_the_backend() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    run(async {
        assert!(viewer.is_available().await.unwrap());
        fake.set_available(Err(ViewerError::new(ErrorKind::NotAvailable)));
        assert_eq!(
            viewer.is_available().await.unwrap_err().code(),
            "ERR_MEDIA_VIEWER_NOT_AVAILABLE"
        );
    });
}

#[test]
fn the_backend_gets_the_params_as_given() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let scratch = Scratch::new("params");
    let files = vec![scratch.file("a.pdf"), scratch.file("b.mp4")];
    run(async {
        let show = ShowParams {
            files: files.clone(),
            index: 1,
        };
        assert!(answered(&viewer, &fake, show, closed()).await.is_ok());
        assert_eq!(fake.last_params(), Some(ShowParams { files, index: 1 }));
    });
}

#[test]
fn trailing_dots_spaces_and_stream_names_are_unsupported_type() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let scratch = Scratch::new("tricks");
    run(async {
        for name in ["a.pdf.", "a.pdf ", "a.exe:x.pdf", "a.pdf:stream", "a.pdf. "] {
            let error = viewer
                .show(params(vec![scratch.path(name)]))
                .await
                .unwrap_err();
            assert_eq!(error.kind(), ErrorKind::UnsupportedType, "{name:?}");
        }
        assert_eq!(fake.shows_started(), 0);
    });
}

#[cfg(unix)]
#[test]
fn a_link_is_judged_by_the_file_it_points_at() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let scratch = Scratch::new("links");
    let payload = scratch.file("payload.sh");
    let document = scratch.file("document.pdf");
    let disguised = scratch.path("innocent.pdf");
    let honest = scratch.path("alias.pdf");
    std::os::unix::fs::symlink(&payload, &disguised).unwrap();
    std::os::unix::fs::symlink(&document, &honest).unwrap();
    run(async {
        let error = viewer.show(params(vec![disguised])).await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnsupportedType);
        assert_eq!(fake.shows_started(), 0);

        assert!(
            answered(&viewer, &fake, params(vec![honest]), closed())
                .await
                .is_ok()
        );
    });
}

struct DroppingBackend;

impl Backend for DroppingBackend {
    fn is_available(&self) -> BackendFuture<'_, Result<bool, ViewerError>> {
        Box::pin(ready(Ok::<bool, ViewerError>(true)))
    }

    fn start_show(&self, _params: &ShowParams, done: ShowDone) -> Result<(), ViewerError> {
        drop(done);
        Ok(())
    }
}

#[test]
fn a_backend_that_drops_done_unanswered_fails_the_show_and_frees_the_slot() {
    let viewer = MediaViewer::with_backend(Arc::new(DroppingBackend));
    let scratch = Scratch::new("dropping");
    let a = scratch.file("a.pdf");
    run(async {
        for _ in 0..2 {
            let error = viewer.show(params(vec![a.clone()])).await.unwrap_err();
            assert_eq!(error.kind(), ErrorKind::Failed);
        }
    });
}
