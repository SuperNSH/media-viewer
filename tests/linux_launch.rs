#![cfg(target_os = "linux")]

use std::{
    env, fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use nsh_media_viewer::{MediaViewer, ShowParams, ViewerStatus};

const PATIENCE: Duration = Duration::from_secs(10);
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01\x08\x02\0\0\0";

struct Desktop {
    root: PathBuf,
}

impl Desktop {
    fn new() -> Self {
        let root = env::temp_dir().join(format!("nsh-media-viewer-desktop-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for dir in ["data/applications", "system", "config", "etc", "files"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        symlink("/usr/share/mime", root.join("system/mime")).unwrap();
        let handler = root.join("handler.sh");
        fs::write(
            &handler,
            format!(
                "#!/bin/sh\ntag=$1\nshift\nprintf '%s\\n' \"$tag $*\" >> '{}'\n[ \"$tag\" != slow ] || exec sleep 30\n",
                root.join("log").display()
            ),
        )
        .unwrap();
        fs::set_permissions(&handler, fs::Permissions::from_mode(0o755)).unwrap();
        Self { root }
    }

    fn register(&self, apps: &[(&str, &str, &str)]) {
        let applications = self.root.join("data/applications");
        let handler = self.root.join("handler.sh");
        let mut cache = String::from("[MIME Cache]\n");
        let mut defaults = String::from("[Default Applications]\n");
        for (tag, mime, field) in apps {
            fs::write(
                applications.join(format!("{tag}.desktop")),
                format!(
                    "[Desktop Entry]\nType=Application\nName={tag}\nExec={} {tag} {field}\nMimeType={mime};\n",
                    handler.display()
                ),
            )
            .unwrap();
            cache.push_str(&format!("{mime}={tag}.desktop;\n"));
            defaults.push_str(&format!("{mime}={tag}.desktop\n"));
        }
        fs::write(applications.join("mimeinfo.cache"), cache).unwrap();
        fs::write(self.root.join("config/mimeapps.list"), defaults).unwrap();
    }

    fn file(&self, name: &str, bytes: &[u8]) -> String {
        let path = self.root.join("files").join(name);
        fs::write(&path, bytes).unwrap();
        path.to_str().unwrap().to_owned()
    }

    fn launched(&self) -> String {
        let log = self.root.join("log");
        let asked = Instant::now();
        loop {
            let text = fs::read_to_string(&log).unwrap_or_default();
            if text.ends_with('\n') || asked.elapsed() > PATIENCE {
                let _ = fs::remove_file(&log);
                return text.trim_end().to_owned();
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn set_env(name: &str, value: impl AsRef<Path>) {
    // SAFETY: this test binary holds one test, which sets the environment before it starts anything.
    unsafe { env::set_var(name, value.as_ref()) };
}

fn show(files: Vec<String>, index: usize) -> Result<ViewerStatus, &'static str> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let answer = runtime.block_on(async {
        tokio::time::timeout(
            PATIENCE,
            MediaViewer::new().show(ShowParams { files, index }),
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
fn the_desktop_opens_files_by_their_extension() {
    let desktop = Desktop::new();
    set_env("XDG_DATA_HOME", desktop.root.join("data"));
    set_env("XDG_DATA_DIRS", desktop.root.join("system"));
    set_env("XDG_CONFIG_HOME", desktop.root.join("config"));
    set_env("XDG_CONFIG_DIRS", desktop.root.join("etc"));
    set_env("DISPLAY", ":99");
    set_env("BROWSER", "false");
    for name in [
        "XDG_CURRENT_DESKTOP",
        "DESKTOP_SESSION",
        "DE",
        "WAYLAND_DISPLAY",
    ] {
        // SAFETY: as in set_env.
        unsafe { env::remove_var(name) };
    }
    desktop.register(&[
        ("plain", "text/plain", "%f"),
        ("slow", "audio/x-wav", "%f"),
        ("slow-wav", "audio/wav", "%f"),
        ("gallery", "image/png", "%F"),
        ("single", "image/jpeg", "%f"),
    ]);
    let mut failures = Vec::new();
    let mut check = |name: &str, got: String, want: String| {
        if got != want {
            failures.push(format!("{name}: got {got:?}, want {want:?}"));
        }
    };

    let notes = desktop.file("notes.txt", PNG);
    check(
        "the type comes from the extension: answer",
        format!("{:?}", show(vec![notes.clone()], 0)),
        format!("{:?}", Ok::<_, &str>(ViewerStatus::Opened)),
    );
    check(
        "the type comes from the extension: app",
        desktop.launched(),
        format!("plain {notes}"),
    );

    let sound = desktop.file("song.wav", b"RIFF\x24\0\0\0WAVEfmt ");
    check(
        "an app that stays open: answer",
        format!("{:?}", show(vec![sound], 0)),
        format!("{:?}", Ok::<_, &str>(ViewerStatus::Opened)),
    );
    let _ = desktop.launched();

    let pictures: Vec<String> = ["a.png", "b.png", "c.png"]
        .iter()
        .map(|name| desktop.file(name, PNG))
        .collect();
    check(
        "a list for an app that takes many files: answer",
        format!("{:?}", show(pictures.clone(), 1)),
        format!("{:?}", Ok::<_, &str>(ViewerStatus::Opened)),
    );
    check(
        "a list for an app that takes many files: arguments",
        desktop.launched(),
        format!("gallery {} {} {}", pictures[1], pictures[2], pictures[0]),
    );

    let photos: Vec<String> = ["a.jpg", "b.jpg"]
        .iter()
        .map(|name| desktop.file(name, b"\xff\xd8\xff"))
        .collect();
    check(
        "a list for an app that takes one file: answer",
        format!("{:?}", show(photos.clone(), 1)),
        format!("{:?}", Ok::<_, &str>(ViewerStatus::Opened)),
    );
    check(
        "a list for an app that takes one file: arguments",
        desktop.launched(),
        format!("single {}", photos[1]),
    );

    set_env("XDG_CURRENT_DESKTOP", "GNOME");
    let lone = desktop.file("track.flac", b"fLaC");
    check(
        "a type no app handles",
        format!("{:?}", show(vec![lone], 0)),
        format!("{:?}", Err::<ViewerStatus, _>("ERR_MEDIA_VIEWER_NO_APP")),
    );

    let _ = fs::remove_dir_all(&desktop.root);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
