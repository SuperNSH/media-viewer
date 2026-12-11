use std::sync::Arc;

use nsh_base::theme;
use nsh_core::element::desktop::window;
use nsh_core::prelude::*;
use nsh_media_viewer::{FakeBackend, MediaViewer, ShowParams, ViewerResult, ViewerStatus};

const SAMPLE_NAMES: [&str; 4] = [
    "sunrise.jpg",
    "walk.mp4",
    "field-recording.wav",
    "report.pdf",
];

#[native_module("rust-app/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

#[component]
pub fn App() -> impl IntoElement {
    let fake = FakeBackend::new();
    let viewer = MediaViewer::with_backend(Arc::new(fake.clone()));
    window()
        .id("main")
        .content(move || screen(fake.clone(), viewer.clone()))
}

fn samples() -> std::io::Result<Vec<String>> {
    let dir = std::env::temp_dir().join("nsh-media-viewer-samples");
    std::fs::create_dir_all(&dir)?;
    SAMPLE_NAMES
        .iter()
        .map(|name| -> std::io::Result<String> {
            let path = dir.join(name);
            std::fs::write(&path, b"sample")?;
            Ok(path.to_string_lossy().into_owned())
        })
        .collect()
}

pub fn screen(fake: FakeBackend, viewer: MediaViewer) -> impl IntoElement {
    let owner = Owner::current();
    let (files, initial) = match samples() {
        Ok(files) => (files, "ready".to_owned()),
        Err(error) => (Vec::new(), format!("no samples: {error}")),
    };
    let status = signal(initial);
    let show_task = stored(None::<Spawned<()>>);
    let listing = SAMPLE_NAMES.join("\n");

    let on_show = {
        let viewer = viewer.clone();
        let files = files.clone();
        move || {
            let viewer = viewer.clone();
            let files = files.clone();
            let task = owner.run(|| {
                spawn(async move {
                    status.set("showing".to_owned());
                    let params = ShowParams { files, index: 0 };
                    match viewer.show(params).await {
                        Ok(result) => status.set(format!("show {}", result.status.as_str())),
                        Err(error) => status.set(error.code().to_owned()),
                    }
                })
            });
            drop(show_task.replace(Some(task)));
        }
    };

    let on_close = {
        let fake = fake.clone();
        move || {
            let answer = Ok(ViewerResult {
                status: ViewerStatus::Closed,
            });
            if !fake.deliver_show(answer) {
                status.set("no viewer is up".to_owned());
            }
        }
    };

    view()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_6()
        .bg(move || theme().background)
        .text_color(move || theme().foreground)
        .child(text("nsh-media-viewer"))
        .child(text(move || listing.clone()))
        .child(text(move || status.get()))
        .child(button("show", "Show", on_show))
        .child(button("close", "Close viewer", on_close))
}

fn button(
    id: &'static str,
    label: &'static str,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .test_id(id)
        .role(AccessibilityRole::Button)
        .label(label)
        .on_press(on_press)
        .child(text(label))
}
