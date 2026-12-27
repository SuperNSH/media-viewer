use nsh_media_viewer::{MediaViewer, ShowParams, ViewerError, ViewerStatus};

pub async fn open_file(path: String) -> Result<ViewerStatus, ViewerError> {
    let viewer = MediaViewer::new();
    let result = viewer
        .show(ShowParams {
            files: vec![path],
            index: 0,
        })
        .await?;
    Ok(result.status)
}
