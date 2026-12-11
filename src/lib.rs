mod backend;
mod error;
mod fake;
mod native;
mod options;
mod platform;
mod viewer;

use nsh_core::prelude::*;

pub use backend::{Backend, BackendFuture, ShowDone};
pub use error::{ErrorKind, ViewerError};
pub use fake::FakeBackend;
pub use native::{NativeMediaViewer, NativeShowParams, NativeViewerResult};
pub use options::{MAX_FILES, ShowParams};
pub use viewer::{MediaViewer, ViewerResult, ViewerStatus};

#[native_module("nsh-media-viewer/native")]
fn native(registry: &mut Registry) {
    registry.class::<NativeMediaViewer>();
}
