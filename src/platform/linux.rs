use std::{env, future::ready, path::Path, time::Duration};

use gio::prelude::*;

use crate::{
    backend::{Backend, BackendFuture, ShowDone},
    deadline::answer_within,
    error::{ErrorKind, ViewerError},
    mime::{extension_of, static_mime},
    options::ShowParams,
    viewer::{ViewerResult, ViewerStatus},
};

pub(crate) struct NativeBackend;

const LAUNCH_LIMIT: Duration = Duration::from_secs(30);
const UNKNOWN_TYPE: &str = "application/octet-stream";
const FLATPAK_INFO: &str = "/.flatpak-info";

#[derive(Debug, PartialEq, Eq)]
enum Route {
    DefaultApp,
    Portal,
}

fn route(flatpak_info: &Path) -> Route {
    if flatpak_info.exists() {
        Route::Portal
    } else {
        Route::DefaultApp
    }
}

fn has_desktop() -> bool {
    ["DISPLAY", "WAYLAND_DISPLAY"]
        .iter()
        .any(|name| env::var_os(name).is_some_and(|value| !value.is_empty()))
}

fn app_for(path: &str) -> Option<gio::AppInfo> {
    let extension = extension_of(Path::new(path))?;
    let listed =
        static_mime(&extension).and_then(|mime| gio::AppInfo::default_for_type(mime, false));
    listed.or_else(|| {
        let name = format!("file.{extension}");
        let (guessed, _) = gio::content_type_guess(Some(name), None::<&[u8]>);
        if guessed == UNKNOWN_TYPE {
            return None;
        }
        gio::AppInfo::default_for_type(&guessed, false)
    })
}

fn takes_many(command: &str) -> bool {
    command
        .split_whitespace()
        .any(|word| word == "%F" || word == "%U")
}

fn files_for(app: &gio::AppInfo, files: &[String], index: usize) -> Vec<gio::File> {
    let many = app
        .commandline()
        .is_some_and(|command| takes_many(&command.to_string_lossy()));
    let others = files[index + 1..]
        .iter()
        .chain(&files[..index])
        .filter(|file| many && app_for(file).is_some_and(|other| other.equal(app)));
    std::iter::once(&files[index])
        .chain(others)
        .map(gio::File::for_path)
        .collect()
}

fn launch(files: &[String], index: usize) -> Result<(), ViewerError> {
    let app = app_for(&files[index]).ok_or_else(|| ViewerError::new(ErrorKind::NoApp))?;
    app.launch(
        &files_for(&app, files, index),
        None::<&gio::AppLaunchContext>,
    )
    .map_err(|_| ViewerError::new(ErrorKind::Failed))
}

fn launch_through_portal(file: &str) -> Result<(), ViewerError> {
    let uri = gio::File::for_path(file).uri();
    // why: a Flatpak cannot see the desktop's apps, and GIO falls back to the desktop portal in this call.
    gio::AppInfo::launch_default_for_uri(&uri, None::<&gio::AppLaunchContext>)
        .map_err(|_| ViewerError::new(ErrorKind::Failed))
}

fn open(files: &[String], index: usize) -> Result<ViewerResult, ViewerError> {
    match route(Path::new(FLATPAK_INFO)) {
        Route::DefaultApp => launch(files, index)?,
        Route::Portal => launch_through_portal(&files[index])?,
    }
    Ok(ViewerResult {
        status: ViewerStatus::Opened,
    })
}

impl Backend for NativeBackend {
    fn is_available(&self) -> BackendFuture<'_, Result<bool, ViewerError>> {
        Box::pin(ready(Ok::<bool, ViewerError>(has_desktop())))
    }

    fn start_show(&self, params: &ShowParams, done: ShowDone) -> Result<(), ViewerError> {
        if params.index >= params.files.len() {
            return Err(ViewerError::new(ErrorKind::InvalidArgument));
        }
        let ShowParams { files, index } = params.clone();
        answer_within(LAUNCH_LIMIT, done, move || open(&files, index))
    }
}

#[cfg(test)]
mod tests {
    use super::{Route, route, takes_many};

    #[test]
    fn only_a_flatpak_goes_through_the_portal() {
        let marker = std::env::temp_dir().join(format!("flatpak-info-{}", std::process::id()));
        let _ = std::fs::remove_file(&marker);
        assert_eq!(route(&marker), Route::DefaultApp);
        std::fs::write(&marker, "[Application]\n").unwrap();
        assert_eq!(route(&marker), Route::Portal);
        std::fs::remove_file(marker).unwrap();
    }

    #[test]
    fn only_list_field_codes_take_many_files() {
        assert!(takes_many("eog %U"));
        assert!(takes_many("viewer --new %F"));
        assert!(!takes_many("viewer %f"));
        assert!(!takes_many("viewer %u"));
        assert!(!takes_many("viewer %%F-dir"));
    }
}
