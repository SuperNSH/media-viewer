use std::{
    env,
    future::ready,
    os::unix::fs::PermissionsExt,
    process::{Command, Stdio},
    thread,
};

use crate::{
    backend::{Backend, BackendFuture, ShowDone},
    error::{ErrorKind, ViewerError},
    options::ShowParams,
    viewer::{ViewerResult, ViewerStatus},
};

pub(crate) struct NativeBackend;

fn in_path(name: &str) -> bool {
    let Some(paths) = env::var_os("PATH") else {
        return false;
    };
    env::split_paths(&paths).any(|dir| {
        let Ok(metadata) = dir.join(name).metadata() else {
            return false;
        };
        !metadata.is_dir() && (metadata.permissions().mode() & 0o111) != 0
    })
}

fn outcome(code: Option<i32>) -> Result<(), ViewerError> {
    match code {
        Some(0) => Ok(()),
        Some(2) => Err(ViewerError::new(ErrorKind::FileNotFound)),
        Some(3) => Err(ViewerError::new(ErrorKind::NoApp)),
        _ => Err(ViewerError::new(ErrorKind::Failed)),
    }
}

fn open(path: &str) -> Result<ViewerResult, ViewerError> {
    let mut child = Command::new("xdg-open")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => ViewerError::new(ErrorKind::NotAvailable),
            _ => ViewerError::new(ErrorKind::Failed),
        })?;
    let status = child
        .wait()
        .map_err(|_| ViewerError::new(ErrorKind::Failed))?;
    outcome(status.code()).map(|()| ViewerResult {
        status: ViewerStatus::Opened,
    })
}

impl Backend for NativeBackend {
    fn is_available(&self) -> BackendFuture<'_, Result<bool, ViewerError>> {
        Box::pin(ready(Ok::<bool, ViewerError>(in_path("xdg-open"))))
    }

    fn start_show(&self, params: &ShowParams, done: ShowDone) -> Result<(), ViewerError> {
        let Some(path) = params.files.get(params.index).cloned() else {
            return Err(ViewerError::new(ErrorKind::InvalidArgument));
        };
        thread::Builder::new()
            .name("nsh-media-viewer-open".to_owned())
            .spawn(move || done(open(&path)))
            .map(|_| ())
            .map_err(|_| ViewerError::new(ErrorKind::Failed))
    }
}

#[cfg(test)]
mod tests {
    use super::{ErrorKind, outcome};

    #[test]
    fn exit_codes_map_to_viewer_errors() {
        assert!(outcome(Some(0)).is_ok());
        assert_eq!(
            outcome(Some(2)).err().map(|error| error.kind()),
            Some(ErrorKind::FileNotFound)
        );
        assert_eq!(
            outcome(Some(3)).err().map(|error| error.kind()),
            Some(ErrorKind::NoApp)
        );
        assert_eq!(
            outcome(Some(1)).err().map(|error| error.kind()),
            Some(ErrorKind::Failed)
        );
        assert_eq!(
            outcome(None).err().map(|error| error.kind()),
            Some(ErrorKind::Failed)
        );
    }
}
