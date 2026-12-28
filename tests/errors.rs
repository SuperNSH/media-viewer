use std::{
    future::Future,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use nsh_media_viewer::{
    ErrorKind, FakeBackend, MediaViewer, ShowParams, ViewerError, ViewerResult, ViewerStatus,
};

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

const ALL_KINDS: [(ErrorKind, &str); 9] = [
    (ErrorKind::NotAvailable, "ERR_MEDIA_VIEWER_NOT_AVAILABLE"),
    (
        ErrorKind::InvalidArgument,
        "ERR_MEDIA_VIEWER_INVALID_ARGUMENT",
    ),
    (
        ErrorKind::UnsupportedType,
        "ERR_MEDIA_VIEWER_UNSUPPORTED_TYPE",
    ),
    (ErrorKind::FileNotFound, "ERR_MEDIA_VIEWER_FILE_NOT_FOUND"),
    (ErrorKind::InProgress, "ERR_MEDIA_VIEWER_IN_PROGRESS"),
    (ErrorKind::NoWindow, "ERR_MEDIA_VIEWER_NO_WINDOW"),
    (ErrorKind::NoApp, "ERR_MEDIA_VIEWER_NO_APP"),
    (ErrorKind::AccessDenied, "ERR_MEDIA_VIEWER_ACCESS_DENIED"),
    (ErrorKind::Failed, "ERR_MEDIA_VIEWER_FAILED"),
];

static NEXT_PDF: AtomicUsize = AtomicUsize::new(0);

struct Pdf(PathBuf);

impl Pdf {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "nsh-media-viewer-errors-{}-{}.pdf",
            std::process::id(),
            NEXT_PDF.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::write(&path, b"sample").unwrap();
        Self(path)
    }

    fn params(&self) -> ShowParams {
        ShowParams {
            files: vec![self.0.to_string_lossy().into_owned()],
            index: 0,
        }
    }
}

impl Drop for Pdf {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn every_kind_has_its_code_and_a_message() {
    for (kind, code) in ALL_KINDS {
        assert_eq!(kind.code(), code);
        assert_eq!(kind.to_string(), code, "Display writes the code");
        assert!(!kind.message().is_empty());
        let error = ViewerError::new(kind);
        assert_eq!(error.code(), code);
        assert_eq!(error.kind(), kind);
        assert!(!error.to_string().is_empty());
    }
}

#[test]
fn a_platform_status_is_kept_with_its_error() {
    let error = ViewerError::new(ErrorKind::Failed).with_status(-7);
    assert_eq!(error.status(), Some(-7));
    assert_eq!(error.kind(), ErrorKind::Failed);
    assert_eq!(ViewerError::new(ErrorKind::Failed).status(), None);
}

#[test]
fn every_kind_reaches_the_caller_from_a_failed_start() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let pdf = Pdf::new();
    run(async {
        for (kind, code) in ALL_KINDS {
            fake.fail_next_show(ViewerError::new(kind));
            let error = viewer.show(pdf.params()).await.unwrap_err();
            assert_eq!(error.code(), code, "{code}");
            assert_eq!(error.kind(), kind);
            assert!(!fake.pending_show(), "no viewer was shown for {code}");
        }
        assert_eq!(fake.shows_started(), 0);
    });
}

#[test]
fn every_kind_reaches_the_caller_as_the_system_answer() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let pdf = Pdf::new();
    run(async {
        for (kind, code) in ALL_KINDS {
            let call = tokio::spawn({
                let viewer = viewer.clone();
                let params = pdf.params();
                async move { viewer.show(params).await }
            });
            settle(|| fake.pending_show()).await;
            assert!(fake.deliver_show(Err(ViewerError::new(kind))), "{code}");
            assert_eq!(call.await.unwrap().unwrap_err().code(), code, "{code}");
        }
    });
}

#[test]
fn an_answer_with_a_status_is_an_answer_not_a_success() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let pdf = Pdf::new();
    run(async {
        let call = tokio::spawn({
            let viewer = viewer.clone();
            let params = pdf.params();
            async move { viewer.show(params).await }
        });
        settle(|| fake.pending_show()).await;
        assert!(fake.deliver_show(Ok(ViewerResult {
            status: ViewerStatus::Opened,
        })));
        assert_eq!(call.await.unwrap().unwrap().status, ViewerStatus::Opened);
    });
}
