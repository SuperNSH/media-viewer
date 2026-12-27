#![cfg(target_os = "windows")]

use std::{
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

use nsh_media_viewer::{MediaViewer, ShowParams, ViewerStatus};

const PATIENCE: Duration = Duration::from_secs(30);
const PROGID: &str = r"HKCU\Software\Classes\NshMediaViewerTest";
const EXTENSION: &str = r"HKCU\Software\Classes\.md";

fn reg(args: &[&str]) {
    let status = Command::new("reg").args(args).status().unwrap();
    assert!(status.success() || args[0] == "delete", "reg {args:?}");
}

fn show(path: String) -> Result<ViewerStatus, &'static str> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let answer = runtime.block_on(async {
        tokio::time::timeout(
            PATIENCE,
            MediaViewer::new().show(ShowParams {
                files: vec![path],
                index: 0,
            }),
        )
        .await
    });
    match answer {
        Ok(Ok(result)) => Ok(result.status),
        Ok(Err(error)) => Err(error.code()),
        Err(_) => Err("still pending"),
    }
}

#[test]
fn the_shell_opens_the_file_it_was_given() {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("nsh media viewer {}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let marker = dir.join("opened.txt");
    let handler = dir.join("handler.cmd");
    std::fs::write(&handler, format!("@echo %~1> \"{}\"\r\n", marker.display())).unwrap();
    let command = format!("\"{}\" \"%1\"", handler.display());
    reg(&[
        "add",
        &format!(r"{PROGID}\shell\open\command"),
        "/ve",
        "/d",
        &command,
        "/f",
    ]);
    reg(&["add", EXTENSION, "/ve", "/d", "NshMediaViewerTest", "/f"]);

    let file = dir.join("notes file.md");
    std::fs::write(&file, "text").unwrap();
    let forward = file.to_str().unwrap().replace('\\', "/");
    let answer = show(forward);
    let asked = Instant::now();
    let mut opened = String::new();
    while opened.trim().is_empty() && asked.elapsed() < PATIENCE {
        std::thread::sleep(Duration::from_millis(100));
        opened = std::fs::read_to_string(&marker).unwrap_or_default();
    }

    let unknown = dir.join("track.opus");
    std::fs::write(&unknown, "OggS").unwrap();
    let refused = show(unknown.to_str().unwrap().to_owned());

    reg(&["delete", EXTENSION, "/f"]);
    reg(&["delete", PROGID, "/f"]);
    let _ = std::fs::remove_dir_all(&dir);

    let given = opened.trim();
    assert_eq!(answer, Ok(ViewerStatus::Opened));
    assert!(!given.contains('/'), "the handler got {given}");
    assert!(
        given.ends_with(r"\notes file.md"),
        "the handler got {given}"
    );
    assert_eq!(refused, Err("ERR_MEDIA_VIEWER_NO_APP"));
}
