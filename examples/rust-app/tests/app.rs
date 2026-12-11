use std::sync::OnceLock;

use nsh_core::prelude::*;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_media_viewer::{FakeBackend, MediaViewer};
use nsh_testing::Headless;

static FAKE: OnceLock<FakeBackend> = OnceLock::new();

fn fake() -> FakeBackend {
    FAKE.get_or_init(FakeBackend::new).clone()
}

#[component]
pub fn TestApp() -> impl IntoElement {
    rust_app::screen(
        fake(),
        MediaViewer::with_backend(std::sync::Arc::new(fake())),
    )
}

#[test]
fn shows_and_closes_with_the_fake_backend() -> Result<(), String> {
    let backend = fake();
    let config = EngineConfig {
        clock: Clock::manual(std::time::SystemTime::UNIX_EPOCH),
        ..EngineConfig::new(Root::of::<TestApp>())
    };
    let mut app = Headless::start(config).map_err(|e| format!("the engine did not start: {e}"))?;
    app.wait_for("ready")?;

    app.press("id:show").map_err(|e| e.to_string())?;
    app.wait_for("showing")?;
    app.press("id:close").map_err(|e| e.to_string())?;
    app.wait_for("show closed")?;
    assert_eq!(backend.shows_started(), 1);
    Ok(())
}
