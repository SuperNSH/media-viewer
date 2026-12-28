#![cfg(target_vendor = "apple")]

use std::time::Duration;

use nsh_media_viewer::{ErrorKind, MediaViewer, ShowParams};

#[test]
fn a_show_without_a_run_loop_reports_no_window() {
    let path = std::env::temp_dir().join(format!("nsh-media-viewer-{}.txt", std::process::id()));
    std::fs::write(&path, b"text").unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let answer = runtime.block_on(async {
        tokio::time::timeout(
            Duration::from_secs(40),
            MediaViewer::new().show(ShowParams {
                files: vec![path.to_str().unwrap().to_owned()],
                index: 0,
            }),
        )
        .await
    });
    let _ = std::fs::remove_file(&path);
    let error = answer
        .expect("the show is still pending: nothing runs the main queue")
        .expect_err("there is no window to show in");
    assert_eq!(error.kind(), ErrorKind::NoWindow);
}
