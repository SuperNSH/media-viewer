use std::{future::Future, pin::Pin};

use crate::{error::ViewerError, options::ShowParams, viewer::ViewerResult};

pub type BackendFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

pub type ShowDone = Box<dyn FnOnce(Result<ViewerResult, ViewerError>) + Send>;

pub trait Backend: Send + Sync {
    fn is_available(&self) -> BackendFuture<'_, Result<bool, ViewerError>>;

    fn start_show(&self, params: &ShowParams, done: ShowDone) -> Result<(), ViewerError>;
}
