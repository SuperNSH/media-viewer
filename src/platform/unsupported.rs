use std::{future::ready, path::PathBuf};

use crate::{
    backend::{Backend, BackendFuture, ShowDone},
    error::{ErrorKind, ViewerError},
    options::ShowParams,
};

pub(crate) struct NativeBackend;

impl Backend for NativeBackend {
    fn is_available(&self) -> BackendFuture<'_, Result<bool, ViewerError>> {
        Box::pin(ready(Ok::<bool, ViewerError>(false)))
    }

    fn start_show(&self, _params: &ShowParams, _done: ShowDone) -> Result<(), ViewerError> {
        Err(ViewerError::new(ErrorKind::NotAvailable))
    }

    fn staging_root(&self) -> Result<Option<PathBuf>, ViewerError> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;

    use crate::backend::Backend;

    fn run<F: Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(future)
    }

    #[test]
    fn platform_unsupported_reports_not_available() {
        run(async {
            assert!(!super::NativeBackend.is_available().await.unwrap());
            let shown = super::NativeBackend.start_show(
                &crate::ShowParams::default(),
                Box::new(|_| panic!("no viewer was shown, so done is never called")),
            );
            assert_eq!(shown.unwrap_err().code(), "ERR_MEDIA_VIEWER_NOT_AVAILABLE");
        });
    }
}
