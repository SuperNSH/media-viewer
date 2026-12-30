mod viewer;

use nsh_core::element::System;
use nsh_core::prelude::*;
use nsh_media_viewer::{MediaViewer, ShowParams};

#[native_module("smoke-native")]
fn native(registry: &mut Registry) {
    registry.module::<Probe>();
}

#[module]
pub struct Probe;

#[module]
impl Probe {
    pub async fn front() {
        viewer::front().await;
    }

    pub async fn viewer() -> String {
        viewer::shown().await
    }

    pub async fn download() -> String {
        viewer::download().await
    }

    pub async fn dismiss(how: String) {
        viewer::dismiss(how).await;
    }

    pub async fn rust_show(path: String, system: System) -> String {
        let path = system
            .readable_file(&path)
            .map_or(path, |real| real.to_string_lossy().into_owned());
        let params = ShowParams {
            files: vec![path],
            index: 0,
        };
        match MediaViewer::new().show(params).await {
            Ok(result) => result.status.as_str().to_owned(),
            Err(error) => error.code().to_owned(),
        }
    }
}
