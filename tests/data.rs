use std::{
    future::{Future, ready},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use nsh_media_viewer::{
    Backend, BackendFuture, DataFile, ErrorKind, FakeBackend, MAX_FILES, MediaViewer,
    ShowDataParams, ShowDone, ShowParams, ViewerError, ViewerResult, ViewerStatus,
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
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the viewer never started");
}

fn data(names: &[&str], index: usize) -> ShowDataParams {
    ShowDataParams {
        files: names
            .iter()
            .map(|name| DataFile {
                name: (*name).to_owned(),
                data: name.as_bytes().to_vec(),
            })
            .collect(),
        index,
    }
}

fn closed() -> Result<ViewerResult, ViewerError> {
    Ok(ViewerResult {
        status: ViewerStatus::Closed,
    })
}

type Shows = Vec<(ShowParams, Option<ShowDone>)>;

#[derive(Clone, Default)]
struct PathBackend {
    shown: Arc<Mutex<Shows>>,
}

impl PathBackend {
    fn started(&self) -> usize {
        self.shown.lock().unwrap().len()
    }

    fn params(&self) -> ShowParams {
        self.shown.lock().unwrap()[0].0.clone()
    }

    fn answer(&self) {
        let done = self.shown.lock().unwrap()[0].1.take().unwrap();
        done(closed());
    }
}

impl Backend for PathBackend {
    fn is_available(&self) -> BackendFuture<'_, Result<bool, ViewerError>> {
        Box::pin(ready(Ok::<bool, ViewerError>(true)))
    }

    fn start_show(&self, params: &ShowParams, done: ShowDone) -> Result<(), ViewerError> {
        self.shown
            .lock()
            .unwrap()
            .push((params.clone(), Some(done)));
        Ok(())
    }
}

#[test]
fn bad_data_is_refused_before_the_backend() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    let long = format!("{}.pdf", "a".repeat(252));
    run(async {
        let kind =
            async |params: ShowDataParams| viewer.show_data(params).await.unwrap_err().kind();
        for name in [
            "",
            ".",
            "..",
            "a/b.pdf",
            "a\\b.pdf",
            "a\u{7}.pdf",
            long.as_str(),
        ] {
            let got = kind(data(&[name], 0)).await;
            assert_eq!(got, ErrorKind::InvalidArgument, "{name:?}");
        }
        assert_eq!(kind(data(&[], 0)).await, ErrorKind::InvalidArgument);
        let many = vec!["a.pdf"; MAX_FILES + 1];
        assert_eq!(kind(data(&many, 0)).await, ErrorKind::InvalidArgument);
        assert_eq!(kind(data(&["a.pdf"], 1)).await, ErrorKind::InvalidArgument);
        for name in ["page.html", "a.exe:x.pdf", "a.pdf.", "run.exe"] {
            let got = kind(data(&[name], 0)).await;
            assert_eq!(got, ErrorKind::UnsupportedType, "{name:?}");
        }
        assert_eq!(fake.shows_started(), 0);
    });
}

#[test]
fn a_fake_gets_the_bytes_and_holds_the_one_show() {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    run(async {
        let first = tokio::spawn({
            let viewer = viewer.clone();
            async move { viewer.show_data(data(&["a.pdf"], 0)).await }
        });
        settle(|| fake.pending_show()).await;
        assert_eq!(fake.last_data_params(), Some(data(&["a.pdf"], 0)));
        let error = viewer.show_data(data(&["b.pdf"], 0)).await.unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InProgress);
        assert!(fake.deliver_show(closed()));
        assert_eq!(first.await.unwrap().unwrap().status, ViewerStatus::Closed);
    });
}

#[test]
fn a_backend_of_paths_is_given_files_with_the_names_and_bytes() {
    let backend = PathBackend::default();
    let viewer = MediaViewer::with_backend(Arc::new(backend.clone()));
    run(async {
        let call = tokio::spawn({
            let viewer = viewer.clone();
            async move { viewer.show_data(data(&["a.pdf", "b.txt"], 1)).await }
        });
        settle(|| backend.started() == 1).await;
        let params = backend.params();
        assert_eq!(params.index, 1);
        let paths: Vec<PathBuf> = params.files.iter().map(PathBuf::from).collect();
        for (path, name) in paths.iter().zip(["a.pdf", "b.txt"]) {
            assert_eq!(path.file_name().unwrap(), name);
            assert_eq!(std::fs::read(path).unwrap(), name.as_bytes());
        }
        backend.answer();
        assert_eq!(call.await.unwrap().unwrap().status, ViewerStatus::Closed);
        let folder = paths[0]
            .parent()
            .and_then(|parent| parent.parent())
            .unwrap();
        if cfg!(target_os = "ios") {
            assert!(!folder.exists());
        } else {
            std::fs::remove_dir_all(folder).unwrap();
        }
    });
}
