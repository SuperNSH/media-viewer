use nsh_core::prelude::*;

use crate::{MediaViewer, ShowParams, ViewerError, ViewerResult};

#[derive(JsObject, Clone, Debug, Default)]
pub struct NativeShowParams {
    pub files: Option<Vec<String>>,
    pub index: Option<u64>,
}

#[derive(JsObject, Clone, Debug, Default)]
pub struct NativeViewerResult {
    pub status: String,
}

#[class]
pub struct NativeMediaViewer {
    viewer: MediaViewer,
}

#[class]
impl NativeMediaViewer {
    pub fn new() -> NativeMediaViewer {
        NativeMediaViewer {
            viewer: MediaViewer::new(),
        }
    }

    pub async fn is_available(this: Instance<Self>) -> Result<bool, JsError> {
        let viewer = this.with(|native| native.viewer.clone());
        viewer.is_available().await.map_err(into_js)
    }

    pub async fn show(
        this: Instance<Self>,
        params: Option<NativeShowParams>,
    ) -> Result<NativeViewerResult, JsError> {
        let viewer = this.with(|native| native.viewer.clone());
        let answer = viewer
            .show(to_show_params(params.unwrap_or_default()))
            .await
            .map_err(into_js)?;
        Ok(native_result(answer))
    }
}

impl Default for NativeMediaViewer {
    fn default() -> Self {
        Self::new()
    }
}

fn into_js(error: ViewerError) -> JsError {
    JsError::Error(error.message().to_owned()).with_code(error.code())
}

fn to_show_params(params: NativeShowParams) -> ShowParams {
    ShowParams {
        files: params.files.unwrap_or_default(),
        index: params
            .index
            .map_or(0, |index| usize::try_from(index).unwrap_or(usize::MAX)),
    }
}

fn native_result(result: ViewerResult) -> NativeViewerResult {
    NativeViewerResult {
        status: result.status.as_str().to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::{ErrorKind, ViewerStatus};

    #[test]
    fn unset_params_are_empty_at_index_zero() {
        assert_eq!(
            to_show_params(NativeShowParams::default()),
            ShowParams::default()
        );
    }

    #[test]
    fn set_params_carry_through() {
        let params = to_show_params(NativeShowParams {
            files: Some(vec!["/photos/a.jpg".to_owned(), "/docs/b.pdf".to_owned()]),
            index: Some(1),
        });
        assert_eq!(
            params,
            ShowParams {
                files: vec!["/photos/a.jpg".to_owned(), "/docs/b.pdf".to_owned()],
                index: 1,
            }
        );
    }

    #[test]
    fn an_error_rejects_with_its_stable_code() {
        let error = into_js(ViewerError::new(ErrorKind::NoWindow));
        assert_eq!(error.code(), Some("ERR_MEDIA_VIEWER_NO_WINDOW"));
        assert_eq!(error.message(), ErrorKind::NoWindow.message());
    }

    #[test]
    fn a_result_carries_its_status_name() {
        let opened = native_result(ViewerResult {
            status: ViewerStatus::Opened,
        });
        assert_eq!(opened.status, "opened");
        let closed = native_result(ViewerResult {
            status: ViewerStatus::Closed,
        });
        assert_eq!(closed.status, "closed");
    }
}
