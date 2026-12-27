use std::{
    fs, io,
    io::Write as _,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use crate::{
    backend::{Backend, ShowDone},
    error::{ErrorKind, ViewerError},
    options::{DataFile, ShowDataParams, ShowParams},
};

const PREFIX: &str = "nsh-media-viewer-";
const KEEP: Duration = Duration::from_secs(24 * 60 * 60);
// why: Quick Look on macOS offers to open the file in another app, which may still be reading it after the panel closes.
const REMOVE_ONCE_ANSWERED: bool = cfg!(target_os = "ios");

static COUNTER: AtomicU64 = AtomicU64::new(0);

pub(crate) fn io_error(error: io::Error) -> ViewerError {
    let kind = if error.kind() == io::ErrorKind::NotFound {
        ErrorKind::FileNotFound
    } else {
        ErrorKind::Failed
    };
    let viewer = ViewerError::new(kind);
    match error.raw_os_error() {
        Some(status) => viewer.with_status(i64::from(status)),
        None => viewer,
    }
}

pub(crate) fn fresh_dir(root: &Path) -> io::Result<PathBuf> {
    sweep(root);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = root.join(format!(
        "{PREFIX}{nanos:x}-{:x}-{count:x}",
        std::process::id()
    ));
    private_dir(&dir)?;
    Ok(dir)
}

#[cfg(unix)]
fn private_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt as _;
    fs::DirBuilder::new().mode(0o700).create(dir)
}

#[cfg(not(unix))]
fn private_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir(dir)
}

fn sweep(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with(PREFIX) {
            continue;
        }
        let stale = entry
            .metadata()
            .ok()
            .filter(fs::Metadata::is_dir)
            .and_then(|meta| meta.modified().ok())
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age > KEEP);
        if stale {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

fn write_files(root: &Path, files: &[DataFile]) -> io::Result<(PathBuf, Vec<String>)> {
    let dir = fresh_dir(root)?;
    let paths = files
        .iter()
        .enumerate()
        .map(|(number, file)| {
            let folder = dir.join(number.to_string());
            fs::create_dir(&folder)?;
            let path = folder.join(&file.name);
            fs::File::create_new(&path)?.write_all(&file.data)?;
            Ok(path.to_string_lossy().into_owned())
        })
        .collect::<io::Result<_>>()?;
    Ok((dir, paths))
}

type Slot = Arc<Mutex<Option<ShowDone>>>;

fn take(slot: &Slot) -> Option<ShowDone> {
    slot.lock().unwrap_or_else(PoisonError::into_inner).take()
}

pub(crate) fn show_data(
    backend: Arc<dyn Backend>,
    root: PathBuf,
    params: ShowDataParams,
    done: ShowDone,
) -> Result<(), ViewerError> {
    let slot: Slot = Arc::new(Mutex::new(Some(done)));
    thread::Builder::new()
        .name("nsh-media-viewer-data".to_owned())
        .spawn(move || {
            let started = write_files(&root, &params.files)
                .map_err(io_error)
                .and_then(|(dir, files)| {
                    let waiting = Arc::clone(&slot);
                    let params = ShowParams {
                        files,
                        index: params.index,
                    };
                    backend.start_show(
                        &params,
                        Box::new(move |answer| {
                            if let Some(done) = take(&waiting) {
                                if REMOVE_ONCE_ANSWERED {
                                    let _ = fs::remove_dir_all(&dir);
                                }
                                done(answer);
                            }
                        }),
                    )
                });
            if let Err(error) = started
                && let Some(done) = take(&slot)
            {
                done(Err(error));
            }
        })
        .map(|_| ())
        .map_err(|_| ViewerError::new(ErrorKind::Failed))
}

#[cfg(test)]
mod tests {
    use std::{future::ready, path::Path, sync::Arc, sync::mpsc, time::Duration};

    use super::{DataFile, show_data, write_files};
    use crate::{
        backend::{Backend, BackendFuture, ShowDone},
        error::ViewerError,
        options::{ShowDataParams, ShowParams},
        viewer::{ViewerResult, ViewerStatus},
    };

    struct ClosesAtOnce;

    impl Backend for ClosesAtOnce {
        fn is_available(&self) -> BackendFuture<'_, Result<bool, ViewerError>> {
            Box::pin(ready(Ok(true)))
        }

        fn start_show(&self, params: &ShowParams, done: ShowDone) -> Result<(), ViewerError> {
            assert!(params.files.iter().all(|file| Path::new(file).is_file()));
            done(Ok(ViewerResult {
                status: ViewerStatus::Closed,
            }));
            Ok(())
        }
    }

    #[test]
    fn only_ios_removes_shown_files_once_the_viewer_closes() {
        let root = root("closed");
        let params = ShowDataParams {
            files: vec![DataFile {
                name: "a.txt".to_owned(),
                data: b"one".to_vec(),
            }],
            index: 0,
        };
        let (sender, answered) = mpsc::channel();
        show_data(
            Arc::new(ClosesAtOnce),
            root.clone(),
            params,
            Box::new(move |answer| sender.send(answer).unwrap()),
        )
        .unwrap();
        let answer = answered.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(answer.unwrap().status, ViewerStatus::Closed);
        let kept = std::fs::read_dir(&root).unwrap().count();
        assert_eq!(kept, usize::from(!cfg!(target_os = "ios")));
        std::fs::remove_dir_all(root).unwrap();
    }

    fn root(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("staging-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn files_keep_their_names_even_when_they_repeat() {
        let root = root("names");
        let file = |data: &[u8]| DataFile {
            name: "a.txt".to_owned(),
            data: data.to_vec(),
        };
        let (_, paths) = write_files(&root, &[file(b"one"), file(b"two")]).unwrap();
        assert_ne!(paths[0], paths[1]);
        for (path, data) in paths.iter().zip([b"one", b"two"]) {
            assert!(path.ends_with("a.txt"), "{path}");
            assert_eq!(std::fs::read(path).unwrap(), data);
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_is_private_and_an_old_one_is_removed() {
        use std::os::unix::fs::PermissionsExt as _;

        use super::{KEEP, fresh_dir};

        let root = root("sweep");
        let old = fresh_dir(&root).unwrap();
        assert_eq!(
            std::fs::metadata(&old).unwrap().permissions().mode() & 0o777,
            0o700
        );
        let other = root.join("someone-elses");
        std::fs::create_dir(&other).unwrap();
        let then = std::time::SystemTime::now() - KEEP * 2;
        for dir in [&old, &other] {
            std::fs::File::open(dir)
                .unwrap()
                .set_modified(then)
                .unwrap();
        }
        let new = fresh_dir(&root).unwrap();
        assert!(!old.exists());
        assert!(other.exists() && new.exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
