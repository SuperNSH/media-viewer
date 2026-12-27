mod backend;
#[cfg(any(test, target_os = "linux", target_os = "windows"))]
mod deadline;
mod error;
mod fake;
#[cfg(any(
    test,
    target_os = "linux",
    target_os = "android",
    target_arch = "wasm32"
))]
mod mime;
mod native;
mod options;
mod platform;
#[cfg(not(target_arch = "wasm32"))]
mod staging;
mod viewer;

use nsh_core::prelude::*;

pub use backend::{Backend, BackendFuture, ShowDone};
pub use error::{ErrorKind, ViewerError};
pub use fake::FakeBackend;
pub use native::{
    NativeDataFile, NativeMediaViewer, NativeShowDataParams, NativeShowParams, NativeViewerResult,
};
pub use options::{DataFile, MAX_FILES, ShowDataParams, ShowParams};
pub use viewer::{MediaViewer, ViewerResult, ViewerStatus};

#[native_module("nsh-media-viewer/native")]
fn native(registry: &mut Registry) {
    registry.class::<NativeMediaViewer>();
}
