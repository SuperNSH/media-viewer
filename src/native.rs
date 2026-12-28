use nsh_core::{
    element::{JsError, codes},
    prelude::*,
};

use crate::{
    DataFile, ErrorKind, MediaViewer, ShowDataParams, ShowParams, ViewerError, ViewerResult,
    viewer::{check_request, is_absolute},
};

#[derive(JsObject, Clone, Debug, Default)]
pub struct NativeShowParams {
    pub files: Option<Vec<String>>,
    pub index: Option<u64>,
}

#[derive(JsObject, Clone, Debug, Default)]
pub struct NativeDataFile {
    pub name: String,
    pub data: Vec<u8>,
}

#[derive(JsObject, Clone, Debug, Default)]
pub struct NativeShowDataParams {
    pub files: Option<Vec<NativeDataFile>>,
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
        system: System,
    ) -> Result<NativeViewerResult, JsError> {
        let viewer = this.with(|native| native.viewer.clone());
        let params = granted(to_show_params(params.unwrap_or_default()), |path| {
            system.readable_file(path)
        })
        .map_err(into_js)?;
        viewer
            .show(params)
            .await
            .map(native_result)
            .map_err(into_js)
    }

    pub async fn show_data(
        this: Instance<Self>,
        params: Option<NativeShowDataParams>,
    ) -> Result<NativeViewerResult, JsError> {
        let viewer = this.with(|native| native.viewer.clone());
        viewer
            .show_data(to_data_params(params.unwrap_or_default()))
            .await
            .map(native_result)
            .map_err(into_js)
    }
}

impl Default for NativeMediaViewer {
    fn default() -> Self {
        Self::new()
    }
}

fn into_js(error: ViewerError) -> JsError {
    let js = JsError::Error(error.message().to_owned()).with_code(error.code());
    match error.status() {
        Some(status) => js.with("status", status),
        None => js,
    }
}

fn refusal(error: &JsError) -> ViewerError {
    let kind = match error.code() {
        Some(codes::ACCESS_DENIED) => ErrorKind::AccessDenied,
        Some(codes::UNAVAILABLE) => ErrorKind::NotAvailable,
        Some("ENOENT" | "ENOTDIR" | "EISDIR" | "EINVAL") => ErrorKind::FileNotFound,
        _ if matches!(error, JsError::Type(_)) => ErrorKind::InvalidArgument,
        _ => ErrorKind::Failed,
    };
    ViewerError::new(kind)
}

fn granted(
    params: ShowParams,
    readable: impl Fn(&str) -> Result<std::path::PathBuf, JsError>,
) -> Result<ShowParams, ViewerError> {
    check_request(&params, |file| file.starts_with("${") || is_absolute(file))?;
    let files = params
        .files
        .iter()
        .map(|file| {
            readable(file)
                .map(|real| real.to_string_lossy().into_owned())
                .map_err(|error| refusal(&error))
        })
        .collect::<Result<_, _>>()?;
    Ok(ShowParams {
        files,
        index: params.index,
    })
}

fn to_index(index: Option<u64>) -> usize {
    index.map_or(0, |index| usize::try_from(index).unwrap_or(usize::MAX))
}

fn to_show_params(params: NativeShowParams) -> ShowParams {
    ShowParams {
        files: params.files.unwrap_or_default(),
        index: to_index(params.index),
    }
}

fn to_data_params(params: NativeShowDataParams) -> ShowDataParams {
    ShowDataParams {
        files: params
            .files
            .unwrap_or_default()
            .into_iter()
            .map(|file| DataFile {
                name: file.name,
                data: file.data,
            })
            .collect(),
        index: to_index(params.index),
    }
}

fn native_result(result: ViewerResult) -> NativeViewerResult {
    NativeViewerResult {
        status: result.status.as_str().to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    use crate::ViewerStatus;

    fn request(files: &[&str]) -> ShowParams {
        ShowParams {
            files: files.iter().map(|file| (*file).to_owned()).collect(),
            index: 0,
        }
    }

    #[test]
    fn unset_params_are_empty_at_index_zero() {
        assert_eq!(
            to_show_params(NativeShowParams::default()),
            ShowParams::default()
        );
        assert_eq!(
            to_data_params(NativeShowDataParams::default()),
            ShowDataParams::default()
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
        let data = to_data_params(NativeShowDataParams {
            files: Some(vec![NativeDataFile {
                name: "a.txt".to_owned(),
                data: vec![1, 2],
            }]),
            index: Some(0),
        });
        assert_eq!(data.files[0].name, "a.txt");
        assert_eq!(data.files[0].data, vec![1, 2]);
    }

    #[test]
    fn a_placeholder_is_read_as_the_app_may_read_it() {
        let params = granted(request(&["${dataDir}/a.pdf"]), |path| {
            assert_eq!(path, "${dataDir}/a.pdf");
            Ok(PathBuf::from("/real/a.pdf"))
        })
        .unwrap();
        assert_eq!(params.files, ["/real/a.pdf"]);
    }

    #[test]
    fn a_bad_request_is_refused_before_any_file_is_read() {
        let unread = |_: &str| -> Result<PathBuf, JsError> { panic!("no file is read") };
        let kind = |files: &[&str]| granted(request(files), unread).unwrap_err().kind();
        assert_eq!(kind(&["a.pdf"]), ErrorKind::InvalidArgument);
        assert_eq!(kind(&[]), ErrorKind::InvalidArgument);
        assert_eq!(kind(&["${dataDir}/a.exe"]), ErrorKind::UnsupportedType);
    }

    #[test]
    fn a_refused_read_has_its_viewer_code() {
        let kind = |error: JsError| {
            granted(request(&["${dataDir}/a.pdf"]), |_| Err(error.clone()))
                .unwrap_err()
                .kind()
        };
        assert_eq!(
            kind(JsError::access_denied("no", "fs", "/a.pdf")),
            ErrorKind::AccessDenied
        );
        assert_eq!(
            kind(std::io::Error::from(std::io::ErrorKind::NotFound).into()),
            ErrorKind::FileNotFound
        );
        assert_eq!(
            kind(JsError::Error("no".to_owned()).with_code(codes::UNAVAILABLE)),
            ErrorKind::NotAvailable
        );
        assert_eq!(
            kind(JsError::Type("bad root".to_owned())),
            ErrorKind::InvalidArgument
        );
    }

    #[test]
    fn an_error_rejects_with_its_stable_code_and_status() {
        let error = into_js(ViewerError::new(ErrorKind::NoWindow));
        assert_eq!(error.code(), Some("ERR_MEDIA_VIEWER_NO_WINDOW"));
        assert_eq!(error.message(), ErrorKind::NoWindow.message());
        let failed = into_js(ViewerError::new(ErrorKind::Failed).with_status(5));
        assert_eq!(failed.code(), Some("ERR_MEDIA_VIEWER_FAILED"));
        assert!(format!("{failed:?}").contains("status"), "{failed:?}");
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
