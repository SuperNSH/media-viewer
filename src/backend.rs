use std::{future::Future, path::PathBuf, pin::Pin};

use crate::{
    error::{ErrorKind, ViewerError},
    options::{ShowDataParams, ShowParams},
    viewer::ViewerResult,
};

pub type BackendFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

pub type ShowDone = Box<dyn FnOnce(Result<ViewerResult, ViewerError>) + Send>;

pub trait Backend: Send + Sync {
    fn is_available(&self) -> BackendFuture<'_, Result<bool, ViewerError>>;

    fn start_show(&self, params: &ShowParams, done: ShowDone) -> Result<(), ViewerError>;

    fn staging_root(&self) -> Result<Option<PathBuf>, ViewerError> {
        Ok((!cfg!(target_arch = "wasm32")).then(std::env::temp_dir))
    }

    fn start_show_data(
        &self,
        _params: &ShowDataParams,
        _done: ShowDone,
    ) -> Result<(), ViewerError> {
        Err(ViewerError::new(ErrorKind::NotAvailable))
    }
}
